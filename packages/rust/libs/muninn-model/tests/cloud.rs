//! What is sent to a model and what is made of its reply. A small server in
//! the test plays the part of the provider.

use std::fs::{self, Permissions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::thread::{self, JoinHandle};

use muninn_model::{Ask, Cloud, Model, Settings};
use muninn_vocab::Level;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Answers one request after another and returns what was sent.
fn provider(replies: Vec<(u16, Value)>) -> (String, JoinHandle<Vec<(String, Value)>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}/v1", listener.local_addr().expect("an address"));
    let work = move || {
        let mut seen = Vec::new();
        for (status, body) in replies {
            let (stream, _) = listener.accept().expect("a connection");
            let mut reader = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("a line");
                if line.trim().is_empty() {
                    break;
                }
                let lower = line.to_lowercase();
                if let Some(count) = lower.strip_prefix("content-length:") {
                    length = count.trim().parse().expect("a number");
                }
                head += &line;
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).expect("a body");
            seen.push((head, serde_json::from_slice(&sent).expect("JSON")));
            let body = body.to_string();
            let reply = format!(
                "HTTP/1.1 {status} X\r\nRetry-After: 0\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            reader.get_mut().write_all(reply.as_bytes()).expect("sent");
        }
        seen
    };
    (address, thread::spawn(work))
}

fn write(folder: &Path, address: &str, more: &str) -> std::path::PathBuf {
    let key = folder.join("key");
    fs::write(&key, "sk-made-up\n").expect("a key file");
    fs::set_permissions(&key, Permissions::from_mode(0o600)).expect("permissions");
    let path = folder.join("model.toml");
    let text = format!(
        "address = \"{address}\"\nmodel = \"maker/small\"\nkey_file = \"{}\"\ndaily_limit_usd = 0.5\ninput_usd = 0.1\noutput_usd = 0.4\n{more}",
        key.display()
    );
    fs::write(&path, text).expect("settings");
    path
}

fn ask(path: &Path) -> muninn_disk::Result<muninn_model::Reply> {
    let model = Cloud::new(Settings::read(path)?)?;
    let schema = json!({"type": "object"});
    model.ask(&Ask {
        name: "test",
        task: "Do it",
        text: "words",
        schema: &schema,
    })
}

fn said(text: &str, usage: Value) -> Value {
    json!({"choices": [{"finish_reason": "stop", "message": {"content": text}}], "usage": usage})
}

#[cfg_attr(any(), bloomery("MUNINN-MODEL-SETTINGS-001"))]
#[test]
fn the_settings_decide_what_is_sent() {
    let folder = TempDir::new().expect("a folder");
    let usage = json!({"prompt_tokens": 1000, "completion_tokens": 10, "cost": 0.000_123_4});
    let (address, work) = provider(vec![(200, said("{\"a\": 1}", usage))]);
    let more = "clearance = \"private\"\nkeep_questions = true\n[extra.provider]\nzdr = true\n";
    let path = write(folder.path(), &address, more);
    let model = Cloud::new(Settings::read(&path).expect("settings")).expect("a model");
    assert_eq!(model.clearance(), Level::Private);
    assert_eq!(model.daily_limit(), 500_000);
    assert!(model.keeps_questions());
    let reply = ask(&path).expect("a reply");
    assert_eq!(reply.answer, Ok(json!({"a": 1})));
    assert_eq!((reply.input, reply.output, reply.cost), (1000, 10, 124));
    let (head, body) = work.join().expect("the provider").remove(0);
    assert!(
        head.to_lowercase()
            .contains("authorization: bearer sk-made-up")
    );
    assert_eq!(body["model"], "maker/small");
    assert_eq!(body["provider"], json!({"zdr": true}));
    assert_eq!(body["messages"][1]["content"], "words");
    assert_eq!(body["response_format"]["json_schema"]["strict"], true);
}

#[cfg_attr(any(), bloomery("MUNINN-MODEL-SETTINGS-002"))]
#[test]
fn a_key_others_can_read_is_refused() {
    let folder = TempDir::new().expect("a folder");
    let path = write(folder.path(), "http://127.0.0.1:9/v1", "");
    let key = folder.path().join("key");
    fs::set_permissions(&key, Permissions::from_mode(0o644)).expect("permissions");
    let error = ask(&path).expect_err("a refusal");
    assert_eq!(error.code(), "KeyNotPrivate");
    fs::set_permissions(&key, Permissions::from_mode(0o600)).expect("permissions");
    let unreachable = ask(&path).expect_err("nobody there");
    assert_eq!(unreachable.code(), "ModelUnreachable");
    assert!(!unreachable.to_string().contains("sk-made-up"));
    // A key is never sent over the network in the clear.
    let path = write(folder.path(), "http://example.com/v1", "");
    assert_eq!(ask(&path).expect_err("a refusal").code(), "ModelSettings");
    let path = write(folder.path(), "http://localhost.example.com/v1", "");
    assert_eq!(ask(&path).expect_err("a refusal").code(), "ModelSettings");
}

#[cfg_attr(any(), bloomery("MUNINN-MODEL-ASK-001"))]
#[test]
fn a_busy_provider_is_asked_again_and_a_refusal_is_not() {
    let folder = TempDir::new().expect("a folder");
    let good = said(
        "```json\n{}\n```",
        json!({"prompt_tokens": 1000, "completion_tokens": 10}),
    );
    let (address, work) = provider(vec![(429, json!({})), (503, json!({})), (200, good)]);
    let reply = ask(&write(folder.path(), &address, "")).expect("a reply");
    // Without a cost in the reply, it is worked out from the prices.
    assert_eq!((reply.answer, reply.cost), (Ok(json!({})), 104));
    assert_eq!(work.join().expect("the provider").len(), 3);
    let (address, work) = provider(vec![(402, json!({"error": "no credit"}))]);
    let error = ask(&write(folder.path(), &address, "")).expect_err("a refusal");
    assert_eq!(error.code(), "ModelRefused");
    assert_eq!(work.join().expect("the provider").len(), 1);
}

#[cfg_attr(any(), bloomery("MUNINN-MODEL-ASK-002"))]
#[test]
fn an_answer_that_cannot_be_used_still_has_its_cost() {
    let folder = TempDir::new().expect("a folder");
    let usage = json!({"prompt_tokens": 0, "completion_tokens": 100});
    let cut = json!({"choices": [{"finish_reason": "length", "message": {"content": "{"}}], "usage": usage});
    for reply in [cut, said("sorry", usage.clone()), json!({"usage": usage})] {
        let (address, work) = provider(vec![(200, reply)]);
        let reply = ask(&write(folder.path(), &address, "")).expect("a reply");
        assert!(reply.answer.is_err());
        assert_eq!(reply.cost, 40);
        work.join().expect("the provider");
    }
}
