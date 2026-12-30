//! What is sent to a judge in Jev's format, and what is made of its answer. A
//! small server in the test plays the judge.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use muninn_judge::{Jev, Judge, Settings};
use serde_json::{Value, json};

/// Answers one request, after a while.
fn server(answer: &Value, wait: u64) -> (Settings, JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let settings = json!({
        "address": format!("http://{address}/v1/systemone"),
        "model": "made-up",
        "seconds": 0.5,
    });
    let settings = serde_json::from_value(settings).expect("settings");
    let answer = answer.to_string();
    let work = move || {
        let (stream, _) = listener.accept().expect("a connection");
        let mut reader = BufReader::new(stream);
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("a line");
            if line.trim().is_empty() {
                break;
            }
            if let Some(count) = line.to_lowercase().strip_prefix("content-length:") {
                length = count.trim().parse().expect("a number");
            }
        }
        let mut sent = vec![0; length];
        reader.read_exact(&mut sent).expect("a body");
        thread::sleep(Duration::from_millis(wait));
        let size = answer.len();
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n{answer}");
        // Nobody may be waiting any more.
        drop(reader.get_mut().write_all(reply.as_bytes()));
        serde_json::from_slice(&sent).expect("JSON")
    };
    (settings, thread::spawn(work))
}

fn questions() -> [String; 2] {
    ["Does note 1 help?", "Does note 2 help?"].map(str::to_owned)
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-001"))]
#[test]
fn a_question_is_sent_for_every_note() {
    let answers = json!({"answers": {
        "2": {"type": "noul", "noul": 0.25}, "1": {"type": "noul", "noul": 1.0},
    }});
    let (settings, work) = server(&answers, 0);
    let judge = Jev::new(settings).expect("a judge");
    let answers = judge.judge("Notes", &questions()).expect("answers");
    assert!(answers.iter().map(|chance| chance * 4.0).eq([4.0, 1.0]));
    let ask = |number| json!({"type": "noul", "instructions": format!("Does note {number} help?")});
    let expected = json!({
        "model": "made-up", "state": "Notes", "questions": {"1": ask(1), "2": ask(2)},
    });
    assert_eq!(work.join().expect("the judge"), expected);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-004"))]
#[test]
fn a_judge_that_failed_is_left_alone() {
    let missing = json!({"answers": {"1": {"noul": 1.0}}});
    let nonsense = json!({"answers": {"1": {"noul": 1.0}, "2": {"noul": 7.0}}});
    let fine = json!({"answers": {"1": {"noul": 1.0}, "2": {"noul": 1.0}}});
    for (answer, wait) in [(missing, 0), (nonsense, 0), (fine, 1500)] {
        let (settings, work) = server(&answer, wait);
        let judge = Jev::new(settings).expect("a judge");
        let start = Instant::now();
        assert!(judge.judge("Notes", &questions()).is_err());
        assert!(start.elapsed() < Duration::from_millis(1200));
        // The server is gone, so only a new request would say so.
        let again = judge.judge("Notes", &questions());
        let told = again.expect_err("a refusal").to_string();
        assert!(told.contains("a moment ago"), "{told}");
        work.join().expect("the judge");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-003"))]
#[test]
fn words_travel_only_encrypted() {
    let settings = |address: &str, enough: f64| -> Settings {
        let settings = json!({"address": address, "model": "m", "enough": enough});
        serde_json::from_value(settings).expect("settings")
    };
    assert!(Jev::new(settings("http://judge.example/v1/systemone", 0.5)).is_err());
    assert!(Jev::new(settings("https://judge.example/v1/systemone", 0.5)).is_ok());
    assert!(Jev::new(settings("https://judge.example/v1/systemone", 1.5)).is_err());
}
