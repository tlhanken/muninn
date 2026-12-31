//! `muninn serve`: every agent that comes through Gate, over a Unix socket.
//!
//! The kernel says which user is at the other end of a connection. Only
//! Gate's user is listened to, so there is no key that could leak.
//!
//! Each POST holds one request and gets one JSON answer. Nothing is
//! remembered from one request to the next.

use std::convert::Infallible;
use std::fs;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixStream as Probe;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{ALLOW, CONTENT_TYPE, HeaderMap, ORIGIN};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use muninn_agent::{self as mcp, Fault, Memory, reply};
use muninn_store::{Error, settle};
use serde_json::Value;
use tokio::net::{UnixListener, UnixStream};
use tokio::task::spawn_blocking;

use crate::args::Args;
use crate::{Failure, Streams, gate, now};

const PATH: &str = "/mcp";
const LARGEST_BODY: usize = 1024 * 1024;
/// How often conversations that went quiet are closed.
const SETTLE: Duration = Duration::from_secs(600);
/// The headers and the body say different things.
const MISMATCH: i64 = -32020;

type Answer = Response<Full<Bytes>>;

pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Result<u8, Failure> {
    let memory = args.memory()?;
    let gate = user(args.require("gate-user")?)?;
    let socket = Path::new(args.require("socket")?);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = listen(socket)?;
        writeln!(streams.out, "listening on {}", socket.display())?;
        streams.out.flush()?;
        let mut timer = tokio::time::interval(SETTLE);
        loop {
            tokio::select! {
                connection = listener.accept() => match connection {
                    Ok((stream, _)) if is_from(&stream, gate) => {
                        tokio::spawn(talk(stream, memory.clone()));
                    }
                    Ok(_) => writeln!(streams.err, "refused a connection that is not from Gate")?,
                    Err(error) => {
                        writeln!(streams.err, "{}: {error}", socket.display())?;
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                },
                _ = timer.tick() => {
                    let home = memory.home.clone();
                    let settled = spawn_blocking(move || {
                        let home = home.lock()?;
                        settle(&home, now())?;
                        muninn_skill::tidy(&home, now())
                    })
                    .await;
                    if let Ok(Err(error)) = settled {
                        writeln!(streams.err, "{error}")?;
                    }
                }
            }
        }
    })
}

fn is_from(stream: &UnixStream, user: u32) -> bool {
    stream.peer_cred().is_ok_and(|peer| peer.uid() == user)
}

/// A user's number, from the number itself or from a name.
fn user(name: &str) -> Result<u32, Failure> {
    let users = || fs::read_to_string("/etc/passwd").unwrap_or_default();
    let find = |users: String| {
        let line = users
            .lines()
            .find(|line| line.split(':').next() == Some(name));
        line?.split(':').nth(2)?.parse().ok()
    };
    let id = name.parse().ok().or_else(|| find(users()));
    id.ok_or_else(|| Failure::Usage(format!("there is no user `{name}`")))
}

/// Takes the place of a socket that a stopped server left behind, and of
/// nothing else.
fn listen(path: &Path) -> Result<UnixListener, Error> {
    if let Ok(found) = fs::symlink_metadata(path) {
        if !found.file_type().is_socket() || Probe::connect(path).is_ok() {
            let message = format!("{} is in use", path.display());
            return Err(Error::Refused("InUse", message));
        }
        fs::remove_file(path).map_err(Error::io(path))?;
    }
    let listener = UnixListener::bind(path).map_err(Error::io(path))?;
    // Gate has a user of its own, so it has to be able to open the socket.
    // Who may talk is decided for each connection.
    let open = fs::Permissions::from_mode(0o666);
    fs::set_permissions(path, open).map_err(Error::io(path))?;
    Ok(listener)
}

async fn talk(stream: UnixStream, memory: Memory) {
    let memory = Arc::new(memory);
    let service = service_fn(move |request| {
        let memory = Arc::clone(&memory);
        async move { Ok::<_, Infallible>(answer(request, &memory).await) }
    });
    // A connection that breaks concerns only its own caller.
    let connection = http1::Builder::new().serve_connection(TokioIo::new(stream), service);
    connection.await.ok();
}

async fn answer(request: Request<Incoming>, memory: &Memory) -> Answer {
    if request.uri().path() != PATH {
        return plain(StatusCode::NOT_FOUND, "the only path is /mcp");
    }
    if request.method() != Method::POST {
        let mut answer = plain(StatusCode::METHOD_NOT_ALLOWED, "only POST is answered");
        let post = hyper::header::HeaderValue::from_static("POST");
        answer.headers_mut().insert(ALLOW, post);
        return answer;
    }
    let (parts, body) = request.into_parts();
    // No web page has any business here.
    if parts.headers.contains_key(ORIGIN) {
        return plain(StatusCode::FORBIDDEN, "requests from web pages are refused");
    }
    let Ok(body) = Limited::new(body, LARGEST_BODY).collect().await else {
        return plain(StatusCode::PAYLOAD_TOO_LARGE, "the request is too large");
    };
    let (body, memory) = (body.to_bytes(), memory.clone());
    let work = move || respond(&parts.headers, &body, memory);
    let failed = |_| plain(StatusCode::INTERNAL_SERVER_ERROR, "the request failed");
    spawn_blocking(work).await.unwrap_or_else(failed)
}

fn respond(headers: &HeaderMap, body: &[u8], memory: Memory) -> Answer {
    let server = match gate::admit(headers, memory) {
        Ok(server) => server,
        Err(problem) => return plain(StatusCode::FORBIDDEN, &problem),
    };
    let Ok(request) = serde_json::from_slice::<Value>(body) else {
        let fault = Fault::new(mcp::NOT_JSON, "not JSON");
        return json(StatusCode::BAD_REQUEST, &reply(&Value::Null, Err(fault)));
    };
    if let Err(fault) = compare(headers, &request) {
        let id = request.get("id").unwrap_or(&Value::Null);
        return json(StatusCode::BAD_REQUEST, &reply(id, Err(fault)));
    }
    let Some(answer) = server.respond(&request) else {
        return plain(StatusCode::ACCEPTED, "");
    };
    let code = answer.pointer("/error/code").and_then(Value::as_i64);
    let status = match code {
        Some(mcp::UNSUPPORTED | mcp::NOT_A_REQUEST) => StatusCode::BAD_REQUEST,
        Some(mcp::NO_METHOD) => StatusCode::NOT_FOUND,
        _ => StatusCode::OK,
    };
    json(status, &answer)
}

/// Since 2026-07-28 the headers repeat parts of the body, and have to agree
/// with it. Older clients send at most their version.
fn compare(headers: &HeaderMap, request: &Value) -> Result<(), Fault> {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let version = header("mcp-protocol-version");
    let in_body = request
        .pointer("/params/_meta")
        .and_then(|meta| meta.get(mcp::VERSION_KEY));
    if in_body.is_none() {
        return match version {
            None => Ok(()),
            Some(version) if mcp::OLDER.contains(&version) => Ok(()),
            Some(mcp::CURRENT) => Err(mismatch("MCP-Protocol-Version")),
            Some(version) => Err(Fault::unsupported(&version.into())),
        };
    }
    let body = |place| request.pointer(place).and_then(Value::as_str);
    if version != in_body.and_then(Value::as_str) {
        return Err(mismatch("MCP-Protocol-Version"));
    }
    if header("mcp-method").is_none() || header("mcp-method") != body("/method") {
        return Err(mismatch("Mcp-Method"));
    }
    // Our tools have plain names, so an encoded one is never right.
    let is_call = body("/method") == Some("tools/call");
    if is_call && (header("mcp-name").is_none() || header("mcp-name") != body("/params/name")) {
        return Err(mismatch("Mcp-Name"));
    }
    Ok(())
}

fn mismatch(header: &str) -> Fault {
    Fault::new(MISMATCH, format!("{header} does not match the body"))
}

fn json(status: StatusCode, body: &Value) -> Answer {
    with_type(status, "application/json", body.to_string())
}

fn plain(status: StatusCode, body: &str) -> Answer {
    with_type(status, "text/plain; charset=utf-8", body.to_owned())
}

fn with_type(status: StatusCode, kind: &'static str, body: String) -> Answer {
    let mut answer = Response::new(Full::new(Bytes::from(body)));
    *answer.status_mut() = status;
    let kind = hyper::header::HeaderValue::from_static(kind);
    answer.headers_mut().insert(CONTENT_TYPE, kind);
    answer
}
