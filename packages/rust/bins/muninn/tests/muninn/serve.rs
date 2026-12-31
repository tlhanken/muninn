//! What an agent can reach through Gate. The tests play the part of Gate.

use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::common::Household;

pub struct Gate {
    household: Arc<Household>,
    socket: PathBuf,
}

impl Gate {
    /// Starts a server that listens to the user who runs the tests, or to the
    /// next one.
    pub fn new(stranger: bool) -> Self {
        let household = Arc::new(Household::new());
        let me = household.folder.path().metadata().expect("a folder").uid();
        let user = (me + u32::from(stranger)).to_string();
        let socket = household.path("gate.sock");
        // What a stopped server leaves behind.
        drop(UnixListener::bind(&socket).expect("a socket"));
        let (server, path) = (Arc::clone(&household), socket.clone());
        thread::spawn(move || {
            let path = path.to_str().expect("a UTF-8 path");
            server.run(&["serve", "--socket", path, "--gate-user", &user], "")
        });
        let start = Instant::now();
        while UnixStream::connect(&socket).is_err() {
            assert!(start.elapsed() < Duration::from_secs(20), "no server");
            thread::sleep(Duration::from_millis(5));
        }
        Self { household, socket }
    }

    fn raw(&self, request: &str) -> String {
        let mut stream = UnixStream::connect(&self.socket).expect("a connection");
        // A stranger's connection may be closed before anything is written.
        stream.write_all(request.as_bytes()).ok();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).ok();
        answer
    }

    fn post(&self, headers: &[(&str, &str)], body: &str) -> (u16, Value) {
        let headers: String = headers
            .iter()
            .map(|(n, v)| format!("{n}: {v}\r\n"))
            .collect();
        let length = body.len();
        let answer = self.raw(&format!(
            "POST /mcp HTTP/1.1\r\nHost: muninn\r\nConnection: close\r\n{headers}Content-Length: {length}\r\n\r\n{body}"
        ));
        let (head, body) = answer.split_once("\r\n\r\n").expect("an answer");
        let status = head[9..12].parse().expect("a status");
        (
            status,
            serde_json::from_str(body).unwrap_or_else(|_| json!(body)),
        )
    }

    /// Calls a tool the way a current client does.
    pub fn call(&self, caller: &Value, tool: &str, arguments: Value) -> (bool, Value) {
        let (headers, body) = request(tool, &arguments);
        let caller = encode(caller);
        let mut headers: Vec<_> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
        headers.push(("Gate-Caller", &caller));
        let (status, answer) = self.post(&headers, &body);
        assert_eq!(status, 200, "{answer}");
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().expect("text");
        let value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        (result["isError"] == true, value)
    }

    fn found(&self, caller: &Value, query: &str) -> usize {
        let (_, found) = self.call(caller, "search", json!({"query": query}));
        found["entries"].as_array().expect("entries").len()
    }
}

fn encode(caller: &Value) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(caller.to_string())
}

pub fn caller(instance: &str, people: &[&str], clearance: &str) -> Value {
    json!({"version": 1, "instance": instance, "agent": "muninn", "people": people,
        "clearance": clearance})
}

fn request(tool: &str, arguments: &Value) -> (Vec<(&'static str, String)>, String) {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": tool, "arguments": arguments,
        "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}});
    let headers = vec![
        ("MCP-Protocol-Version", "2026-07-28".to_owned()),
        ("Mcp-Method", "tools/call".to_owned()),
        ("Mcp-Name", tool.to_owned()),
    ];
    (headers, body.to_string())
}

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

#[cfg_attr(any(), bloomery("MUNINN-MCP-GATE-001"))]
#[test]
fn other_users_are_not_answered() {
    let gate = Gate::new(true);
    let known = encode(&caller("run-1", &["robin"], "private"));
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: muninn\r\nConnection: close\r\nGate-Caller: {known}\r\nContent-Length: {}\r\n\r\n{PING}",
        PING.len()
    );
    assert_eq!(gate.raw(&request), "");
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-GATE-002"))]
#[test]
fn a_request_without_one_clear_caller_is_refused() {
    let gate = Gate::new(false);
    let good = caller("coder-1-20261229t083000z-7k2m", &["robin"], "private");
    let encoded = encode(&good);
    assert_eq!(gate.post(&[("Gate-Caller", &encoded)], PING).0, 200);
    assert_eq!(gate.post(&[], PING).0, 403);
    let twice = [("Gate-Caller", encoded.as_str()), ("gate-caller", &encoded)];
    assert_eq!(gate.post(&twice, PING).0, 403);
    assert_eq!(gate.post(&[("Gate-Caller", "{}")], PING).0, 403);
    for (field, value) in [
        ("version", json!(2)),
        ("version", Value::Null),
        ("instance", json!("")),
        ("instance", json!("a".repeat(101))),
        ("agent", json!("p_robin")),
        ("agent", json!("stranger")),
        ("people", json!(["a_muninn"])),
        ("people", json!(["Robin"])),
        ("people", json!(["stranger"])),
        ("people", json!("robin")),
        ("clearance", json!("everything")),
        ("extra", json!(1)),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        let status = gate.post(&[("Gate-Caller", &encode(&bad))], PING).0;
        assert_eq!(status, 403, "{bad}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-GATE-003"))]
#[test]
fn each_request_is_judged_by_its_own_caller() {
    let gate = Gate::new(false);
    let robin = caller("run-1", &["robin"], "private");
    let (failed, _) = gate.call(&robin, "note", json!({"text": "Robin likes kites"}));
    assert!(!failed);
    assert_eq!(gate.found(&robin, "kites"), 1);
    assert_eq!(
        gate.found(&caller("run-2", &["robin"], "private"), "kites"),
        1
    );
    assert_eq!(
        gate.found(&caller("run-3", &["sam"], "private"), "kites"),
        0
    );
    let both = caller("run-4", &["robin", "sam"], "private");
    assert_eq!(gate.found(&both, "kites"), 0);
    // The note is private, and a missing clearance means open.
    let mut open = caller("run-5", &["robin"], "open");
    assert_eq!(gate.found(&open, "kites"), 0);
    open.as_object_mut().expect("an object").remove("clearance");
    assert_eq!(gate.found(&open, "kites"), 0);
    let verified = gate.household.ok(&["verify"], "");
    assert_eq!(verified, "0 problems\n");
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-GATE-004"))]
#[test]
fn an_unknown_audience_gets_nothing() {
    let gate = Gate::new(false);
    let nobody = caller("run-1", &[], "private");
    for (tool, arguments) in [
        ("note", json!({"text": "kites"})),
        ("search", json!({"query": "kites"})),
        ("recall", json!({"question": "kites"})),
    ] {
        let (failed, text) = gate.call(&nobody, tool, arguments);
        assert!(failed, "{text}");
        assert!(text.as_str().expect("text").starts_with("NobodyPresent"));
    }
    let spaces = gate.household.path("home/spaces");
    assert_eq!(spaces.read_dir().expect("a folder").count(), 0);
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-GATE-005"))]
#[test]
fn headers_and_body_have_to_agree() {
    let gate = Gate::new(false);
    let known = encode(&caller("run-1", &["robin"], "private"));
    let (headers, body) = request("search", &json!({"query": "kites"}));
    for changed in 0..headers.len() {
        for value in [None, Some("other")] {
            let mut sent = vec![("Gate-Caller", known.as_str())];
            for (index, (name, right)) in headers.iter().enumerate() {
                let value = if index == changed {
                    value
                } else {
                    Some(right.as_str())
                };
                sent.extend(value.map(|value| (*name, value)));
            }
            let (status, answer) = gate.post(&sent, &body);
            assert_eq!((status, &answer["error"]["code"]), (400, &json!(-32020)));
        }
    }
    // Older clients send only their version, and not at first.
    let caller = ("Gate-Caller", known.as_str());
    let version = |version| [caller, ("MCP-Protocol-Version", version)];
    let start = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#;
    assert_eq!(
        gate.post(&[caller], start).1["result"]["protocolVersion"],
        "2025-11-25"
    );
    assert_eq!(gate.post(&version("2025-11-25"), PING).0, 200);
    assert_eq!(
        gate.post(&version("2026-07-28"), PING).1["error"]["code"],
        -32020
    );
    assert_eq!(
        gate.post(&version("1900-01-01"), PING).1["error"]["code"],
        -32022
    );
    let told = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(gate.post(&[caller], told), (202, json!("")));
    let unknown = r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#;
    assert_eq!(gate.post(&[caller], unknown).0, 404);
    assert_eq!(gate.post(&[caller], "nonsense").0, 400);
    assert_eq!(
        gate.post(&[caller, ("Origin", "http://localhost")], PING).0,
        403
    );
    assert_eq!(gate.post(&[caller], &" ".repeat(1024 * 1024 + 1)).0, 413);
    let get = gate.raw("GET /mcp HTTP/1.1\r\nHost: muninn\r\nConnection: close\r\n\r\n");
    assert!(get.starts_with("HTTP/1.1 405"), "{get}");
}

#[test]
fn the_socket_never_replaces_anything_else() {
    let gate = Gate::new(false);
    let file = gate.household.path("notes.md");
    std::fs::write(&file, "mine").expect("a file");
    for path in [&file, &gate.socket] {
        let path = path.to_str().expect("a UTF-8 path");
        let args = ["serve", "--socket", path, "--gate-user", "0"];
        let (status, _, problem) = gate.household.run(&args, "");
        assert_eq!(status, 2);
        assert!(problem.starts_with("InUse"), "{problem}");
    }
    assert_eq!(std::fs::read_to_string(&file).expect("a file"), "mine");
}
