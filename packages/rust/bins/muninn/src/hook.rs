//! `muninn hook`: one JSON request, one JSON answer.
//!
//! This is for programs that see the conversation itself, such as the Hermes
//! adapter. They are believed when they say who typed something, so an agent
//! must never be given this command.

use std::collections::BTreeSet;

use muninn_index::{FactHit, Found, Hit, Item, Mode, Recommended};
use muninn_store::{Error, Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin, Trust};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::args::Args;
use crate::memory::Memory;
use crate::{Failure, Streams, now};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Save {
        session: String,
        people: BTreeSet<String>,
        messages: Vec<Message>,
    },
    Recall {
        session: String,
        people: BTreeSet<String>,
        clearance: Option<String>,
        question: String,
        limit: Option<usize>,
        /// Also return untrusted entries, because the agent asked.
        #[serde(default)]
        untrusted: bool,
    },
    End {
        session: String,
        people: BTreeSet<String>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    by: String,
    text: String,
    source: Option<String>,
    level: Option<String>,
    at: Option<String>,
    key: Option<String>,
}

pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Result<u8, Failure> {
    let mut text = String::new();
    streams.input.read_to_string(&mut text)?;
    let answer = args.home().and_then(|home| Ok(answer(&home, &text)?));
    let (status, answer) = match answer {
        Ok(answer) => (0, answer),
        Err(Failure::Store(error)) => {
            // A client may send a request again only when the request itself
            // was fine.
            let retry = !matches!(error, Error::Refused(..));
            let message = error.to_string();
            let error = json!({"code": error.code(), "message": message, "retry": retry});
            (1, json!({"ok": false, "error": error}))
        }
        Err(failure) => return Err(failure),
    };
    writeln!(streams.out, "{answer}")?;
    Ok(status)
}

fn answer(home: &Home, text: &str) -> Result<Value, Error> {
    let request = serde_json::from_str(text)
        .map_err(|error| Error::Refused("InvalidRequest", error.to_string()))?;
    match request {
        Request::Save {
            session,
            people,
            messages,
        } => {
            let visit = visit(session, people, None)?;
            let messages: Result<Vec<_>, _> = messages.into_iter().map(entry).collect();
            let saved = save(&home.lock()?, &visit, messages?, now())?;
            Ok(json!({
                "ok": true,
                "stored": saved.stored,
                "duplicates": saved.duplicates,
                "secrets": saved.secrets,
            }))
        }
        Request::Recall {
            session,
            people,
            clearance,
            question,
            limit,
            untrusted,
        } => {
            let visit = visit(session, people, clearance)?;
            // Loading a model takes a moment, so the home is locked after it.
            let memory = Memory::open(home.clone())?;
            let limit = limit.unwrap_or(5);
            let found = if untrusted {
                let home = home.lock()?;
                let index = memory.index(&home)?;
                index.recall(&home, &visit, &question, limit, Mode::Search, now())?
            } else {
                memory.recall(&visit, &question, limit)?
            };
            let mut answer = offered_json(&found);
            answer["ok"] = json!(true);
            Ok(answer)
        }
        Request::End { session, people } => {
            let closed = end(&home.lock()?, &visit(session, people, None)?, now())?;
            Ok(json!({"ok": true, "closed": closed}))
        }
    }
}

/// Facts and entries as clients see them.
pub(crate) fn found_json(found: &Found) -> Value {
    let facts: Vec<_> = found.facts.iter().map(describe_fact).collect();
    let entries: Vec<_> = found.entries.iter().map(describe).collect();
    json!({"facts": facts, "entries": entries})
}

/// The same, with what is known about the people present and what else may
/// help.
pub(crate) fn offered_json(found: &Found) -> Value {
    let mut answer = found_json(found);
    answer["profile"] = found.profile.iter().map(describe_fact).collect();
    answer["recommended"] = found.recommended.iter().map(describe_recommended).collect();
    answer
}

fn describe_recommended(recommended: &Recommended) -> Value {
    let (kind, mut value) = match &recommended.item {
        Item::Fact(fact) => ("fact", describe_fact(fact)),
        Item::Entry(hit) => ("entry", describe(hit)),
    };
    value["kind"] = json!(kind);
    value["why"] = json!(recommended.why);
    value
}

fn describe_fact(fact: &FactHit) -> Value {
    json!({
        "id": fact.id,
        "file": fact.path,
        "line": fact.line,
        "about": fact.about,
        "text": fact.text,
        "since": fact.since,
        "until": fact.until,
        "confidence": fact.confidence.as_str(),
        "trusted": fact.trust == Trust::Trusted,
        "from": fact.evidence,
    })
}

fn describe(hit: &Hit) -> Value {
    json!({
        "id": format!("{}#m_{}", hit.episode, hit.number),
        "file": hit.path,
        "line": hit.line,
        "by": hit.by,
        "at": hit.at.to_string(),
        "source": hit.origin.as_str(),
        "trusted": hit.trust == Trust::Trusted,
        "text": hit.text,
    })
}

fn visit(
    session: String,
    people: BTreeSet<String>,
    clearance: Option<String>,
) -> Result<Visit, Error> {
    let clearance = word(clearance, Level::parse)?.unwrap_or(Level::Open);
    Ok(Visit {
        session,
        people,
        clearance,
    })
}

fn entry(message: Message) -> Result<NewEntry, Error> {
    Ok(NewEntry {
        by: message.by,
        text: message.text,
        origin: word(message.source, Origin::parse)?,
        level: word(message.level, Level::parse)?,
        at: word(message.at, Timestamp::parse)?,
        key: message.key,
    })
}

fn word<T>(word: Option<String>, parse: fn(&str) -> Option<T>) -> Result<Option<T>, Error> {
    let Some(word) = word else {
        return Ok(None);
    };
    let unknown = || Error::Refused("InvalidRequest", format!("cannot read `{word}`"));
    parse(&word).map(Some).ok_or_else(unknown)
}
