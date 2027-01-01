//! `muninn hook`: one JSON request on each line, one JSON answer for each.
//!
//! This is for programs that see the conversation itself, such as the Hermes
//! adapter. They are believed when they say who is present and who typed
//! something, so an agent must never be given this command.

use std::collections::BTreeSet;

use muninn_agent::{Memory, Server};
use muninn_store::{Error, Home, Visit, end, settle};
use muninn_vocab::Level;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::args::Args;
use crate::{Failure, Streams, now};

/// The tool that only writes, so it works even when the search is broken.
const SAVE: &str = "save_messages";

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    /// Use one of the tools that agents have.
    Call {
        session: String,
        people: BTreeSet<String>,
        agent: String,
        clearance: Option<String>,
        tool: String,
        #[serde(default)]
        arguments: Value,
    },
    /// The conversation is over.
    End {
        session: String,
        people: BTreeSet<String>,
    },
}

pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Result<u8, Failure> {
    let mut hook = Hook {
        home: args.home()?,
        memory: None,
    };
    let mut status = 0;
    let mut line = String::new();
    loop {
        line.clear();
        if streams.input.read_line(&mut line)? == 0 {
            return Ok(status);
        }
        if line.trim().is_empty() {
            continue;
        }
        let answer = hook.answer(&line).unwrap_or_else(|error| {
            status = 1;
            let (code, message) = (error.code(), error.to_string());
            json!({"ok": false, "error": {"code": code, "message": message, "retry": error.may_pass()}})
        });
        writeln!(streams.out, "{answer}")?;
        streams.out.flush()?;
    }
}

struct Hook {
    home: Home,
    /// Opened by the first request that searches, because loading a model
    /// takes a moment.
    memory: Option<Memory>,
}

impl Hook {
    fn answer(&mut self, line: &str) -> Result<Value, Error> {
        let request = serde_json::from_str(line)
            .map_err(|error| Error::Refused("InvalidRequest", error.to_string()))?;
        match request {
            Request::Call {
                session,
                people,
                agent,
                clearance,
                tool,
                arguments,
            } => {
                if !agent.starts_with("a_") || !people.contains(&agent) {
                    let message = format!("`{agent}` should be an agent that is present");
                    return Err(Error::Refused("NotAnAgent", message));
                }
                let server = Server {
                    memory: self.memory(&tool)?,
                    visit: visit(session, people, clearance.as_deref())?,
                    agent,
                    vouched: true,
                    sandboxed: false,
                };
                let params = json!({"name": tool, "arguments": arguments});
                let result = server.use_tool(&params).map_err(|fault| {
                    Error::Refused("InvalidRequest", fault.message().to_owned())
                })??;
                Ok(json!({"ok": true, "result": result}))
            }
            Request::End { session, people } => {
                let home = self.home.lock()?;
                let closed = end(&home, &visit(session, people, None)?, now())?;
                // Others may have stopped without saying goodbye.
                settle(&home, now())?;
                Ok(json!({"ok": true, "closed": closed}))
            }
        }
    }

    fn memory(&mut self, tool: &str) -> Result<Memory, Error> {
        if let Some(memory) = &self.memory {
            return Ok(memory.clone());
        }
        if tool == SAVE {
            return Ok(Memory::without_search(self.home.clone()));
        }
        let memory = Memory::open(self.home.clone())?;
        self.memory = Some(memory.clone());
        Ok(memory)
    }
}

fn visit(
    session: String,
    people: BTreeSet<String>,
    clearance: Option<&str>,
) -> Result<Visit, Error> {
    let clearance = match clearance {
        None => Level::Open,
        Some(word) => Level::parse(word).ok_or_else(|| {
            Error::Refused("InvalidRequest", format!("cannot read `{word}`"))
        })?,
    };
    Ok(Visit {
        session,
        people,
        clearance,
    })
}
