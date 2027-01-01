//! Runs the command with text in and text out.

use std::path::PathBuf;

use muninn::Streams;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The exit status, the output and the problems.
pub fn run(args: &[&str], input: &str) -> (u8, String, String) {
    let args: Vec<_> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut streams = Streams {
        input: &mut input.as_bytes(),
        out: &mut out,
        err: &mut err,
    };
    let status = muninn::run(&args, None, &mut streams).expect("output");
    let text = |bytes| String::from_utf8(bytes).expect("text");
    (status, text(out), text(err))
}

/// A made-up household on disk.
pub struct Household {
    pub folder: TempDir,
}

impl Household {
    pub fn new() -> Self {
        let household = Self {
            folder: TempDir::new().expect("a folder"),
        };
        household.ok(&["init"], "");
        for (id, name) in [
            ("p_robin", "Robin"),
            ("p_sam", "Sam"),
            ("a_muninn", "Muninn"),
        ] {
            household.ok(&["person", id, name], "");
        }
        household
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub fn run(&self, args: &[&str], input: &str) -> (u8, String, String) {
        let home = self.path("home");
        let mut args = args.to_vec();
        args.extend(["--home", home.to_str().expect("a UTF-8 path")]);
        run(&args, input)
    }

    /// Runs a command that should succeed.
    pub fn ok(&self, args: &[&str], input: &str) -> String {
        let (status, out, err) = self.run(args, input);
        assert_eq!(status, 0, "{args:?}: {out}{err}");
        out
    }

    pub fn hook(&self, request: &Value) -> Value {
        let (_, out, err) = self.run(&["hook"], &request.to_string());
        serde_json::from_str(&out).unwrap_or_else(|_| panic!("{out}{err}"))
    }

    /// Uses a tool as the Hermes plugin does, with p_robin and a_muninn present.
    pub fn tool(&self, session: &str, tool: &str, arguments: &Value) -> Value {
        let answer = self.hook(&json!({
            "op": "call", "session": session, "people": ["p_robin", "a_muninn"],
            "agent": "a_muninn", "clearance": "private", "tool": tool, "arguments": arguments,
        }));
        assert_eq!(answer["ok"], true, "{answer}");
        answer["result"].clone()
    }

    pub fn save(&self, session: &str, messages: &Value) -> Value {
        self.tool(session, "save_messages", &json!({"messages": messages}))
    }
}
