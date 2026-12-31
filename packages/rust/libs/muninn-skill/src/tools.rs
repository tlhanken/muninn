//! The tools with which an agent's program saves a conversation and uses
//! skills.

use muninn_disk::{Error, Result};
use muninn_store::{Locked, NewEntry, Visit, save, save_claimed, standing};
use muninn_transcript::Timestamp;
use muninn_vocab::Origin;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::page::{LONGEST_DESCRIPTION, LONGEST_TEXT};
use crate::{Draft, Shelf, Side};

/// The most skills in one list, and how many there are without a limit.
const MOST: usize = 50;

/// Who calls a tool.
#[derive(Debug)]
pub struct Caller<'a> {
    /// The conversation.
    pub visit: &'a Visit,
    /// The agent.
    pub agent: &'a str,
    /// Whoever started the program vouches for what it says about who typed
    /// something.
    pub vouched: bool,
    /// It is in a sandbox and came through Gate.
    pub sandboxed: bool,
}

#[derive(Deserialize)]
struct Messages {
    messages: Vec<Message>,
}

#[derive(Deserialize)]
struct Message {
    key: String,
    by: Speaker,
    text: String,
    at: Option<String>,
    /// Which person, when several are present.
    person: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Speaker {
    Person,
    Pasted,
    Agent,
    Tool,
}

#[derive(Deserialize)]
struct List {
    task: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct Open {
    name: String,
    #[serde(rename = "use", default)]
    using: bool,
}

#[derive(Deserialize)]
struct Write {
    key: Option<String>,
    name: String,
    about: String,
    text: String,
    base: Option<u32>,
    #[serde(default)]
    because: Vec<String>,
}

#[derive(Deserialize)]
struct Undo {
    name: String,
    version: u32,
}

#[derive(Deserialize)]
struct Report {
    name: String,
    worked: bool,
    key: Option<String>,
}

/// Calls one of the tools, or returns `None` when there is none by that name.
/// The outer error says what is wrong with the arguments.
pub fn call(
    home: &Locked<'_>,
    caller: &Caller<'_>,
    (tool, arguments): (&str, &Value),
    now: Timestamp,
) -> Option<std::result::Result<Result<Value>, String>> {
    let side = if caller.sandboxed {
        Side::Sandbox
    } else {
        Side::Outside
    };
    let shelf = Shelf::new(home, caller.visit, side);
    let by = caller.agent;
    Some(match tool {
        "save_messages" => read(arguments).map(|m: Messages| keep(home, caller, m, now)),
        "list_skills" => read(arguments).map(|l: List| list(&shelf, &l, now)),
        "open_skill" => read(arguments).map(|o: Open| open(&shelf, &o, by, now)),
        "write_skill" => read(arguments).map(|w: Write| write(&shelf, w, by, now)),
        "undo_skill" => read(arguments).map(|u: Undo| {
            let before = shelf.undo(&u.name, u.version, by, now)?;
            Ok(json!({"version": before}))
        }),
        "report_skill" => read(arguments).map(|r: Report| {
            let new = shelf.report(&r.name, r.worked, (by, r.key.as_deref()), now)?;
            Ok(json!({"recorded": new}))
        }),
        _ => return None,
    })
}

fn read<T: serde::de::DeserializeOwned>(arguments: &Value) -> std::result::Result<T, String> {
    let empty = json!({});
    let arguments = if arguments.is_null() {
        &empty
    } else {
        arguments
    };
    T::deserialize(arguments).map_err(|error| error.to_string())
}

fn keep(home: &Locked<'_>, caller: &Caller<'_>, sent: Messages, now: Timestamp) -> Result<Value> {
    // They come in order, so none is older than what was saved before it.
    // Otherwise a page's words could be made to look like the agent's own.
    let said = standing(home, caller.visit)?.said;
    let mut last = said.last().map(|said| said.entry.at);
    let entry = |message: Message| {
        let at = message.at.as_deref().map(|at| {
            let unknown = || Error::Refused("InvalidRequest", format!("cannot read `{at}`"));
            // Nothing was said in the future.
            Timestamp::parse(at)
                .ok_or_else(unknown)
                .map(|at| at.min(now))
        });
        let at = at.transpose()?.unwrap_or(now);
        let at = last.map_or(at, |last| at.max(last));
        last = Some(at);
        let by = match message.by {
            Speaker::Person | Speaker::Pasted => person(caller.visit, message.person)?,
            Speaker::Agent | Speaker::Tool => caller.agent.to_owned(),
        };
        Ok(NewEntry {
            by,
            text: message.text,
            origin: match message.by {
                // The store tells typing from pasting by the length.
                Speaker::Person if caller.vouched => None,
                Speaker::Person => Some(Origin::Imported),
                Speaker::Pasted => Some(Origin::Pasted),
                Speaker::Agent => Some(Origin::Agent),
                Speaker::Tool => Some(Origin::Tool),
            },
            level: None,
            at: Some(at),
            key: Some(message.key),
        })
    };
    let entries: Result<Vec<_>> = sent.messages.into_iter().map(entry).collect();
    let save = if caller.vouched { save } else { save_claimed };
    let saved = save(home, caller.visit, entries?, now)?;
    Ok(json!({
        "stored": saved.stored,
        "duplicates": saved.duplicates,
        "secrets removed": saved.secrets,
    }))
}

/// The person who spoke. With several present, the program has to say which.
fn person(visit: &Visit, named: Option<String>) -> Result<String> {
    let refuse = |message: &str| Err(Error::Refused("InvalidRequest", message.to_owned()));
    let mut people = visit.people.iter().filter(|id| id.starts_with("p_"));
    match (named, people.next(), people.next()) {
        (Some(id), _, _) if id.starts_with("p_") && visit.people.contains(&id) => Ok(id),
        (Some(_), _, _) => refuse("`person` is not someone who is present"),
        (None, Some(only), None) => Ok(only.clone()),
        (None, _, _) => refuse("`person` should say which of those present it was"),
    }
}

fn list(shelf: &Shelf<'_>, list: &List, now: Timestamp) -> Result<Value> {
    let task = list.task.as_deref().unwrap_or_default();
    let limit = list.limit.unwrap_or(MOST).min(MOST);
    let (skills, _) = shelf.list(task, now)?;
    let skills: Vec<_> = skills.into_iter().take(limit).collect();
    shelf.shown(skills.iter().map(|(skill, _)| skill), now)?;
    let skills = skills.iter().map(|(skill, fits)| {
        json!({
            "name": skill.page.name,
            "about": skill.page.description,
            "version": skill.page.version,
            "by": writer(skill),
            "fits": fits,
            "stale": skill.stale(now),
            "uses": skill.uses(),
            "failures": skill.failures(),
        })
    });
    Ok(json!({"skills": skills.collect::<Vec<_>>()}))
}

fn open(shelf: &Shelf<'_>, open: &Open, by: &str, now: Timestamp) -> Result<Value> {
    let skill = shelf.open(&open.name, open.using, by, now)?;
    Ok(json!({
        "name": skill.page.name,
        "about": skill.page.description,
        "text": skill.page.text,
        "version": skill.page.version,
        "by": writer(&skill),
    }))
}

fn write(shelf: &Shelf<'_>, write: Write, by: &str, now: Timestamp) -> Result<Value> {
    let draft = Draft {
        name: write.name,
        description: write.about,
        text: write.text,
        base: write.base,
        key: write.key,
        because: write.because,
    };
    let written = shelf.learn(&draft, by, now)?;
    Ok(json!({"version": written.version, "secrets removed": written.secrets}))
}

fn writer(skill: &crate::Skill) -> &'static str {
    if skill.by_person() { "person" } else { "agent" }
}

/// The tools as the Model Context Protocol lists them, by name.
pub fn described() -> Vec<Value> {
    let text = json!({"type": "string"});
    let name = json!({"type": "string", "pattern": "^[a-z0-9][a-z0-9-]{0,63}$"});
    let version = json!({"type": "integer", "minimum": 1});
    let tool = |name: &str, description: &str, properties: Value, required: Value| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": required},
        })
    };
    let mut list = tool(
        "list_skills",
        "The skills that can be opened, one line each. With a task, what fits it comes first.",
        json!({"task": text, "limit": {"type": "integer", "minimum": 1, "maximum": MOST}}),
        json!([]),
    );
    list["annotations"] = json!({"readOnlyHint": true});
    vec![
        list,
        tool(
            "open_skill",
            "Read a skill. Say use: true when you are going to follow it.",
            json!({"name": name, "use": {"type": "boolean"}}),
            json!(["name"]),
        ),
        tool(
            "report_skill",
            "Say whether work that followed a skill went well. A key that was reported before is \
    passed over.",
            json!({"name": name, "worked": {"type": "boolean"}, "key": text}),
            json!(["name", "worked"]),
        ),
        tool(
            "save_messages",
            "Save what was said, in order. For programs that see the whole conversation. A key \
    that was saved before is passed over.",
            json!({"messages": {"type": "array", "items": {
                "type": "object",
                "properties": {
                    "key": text,
                    "by": {"enum": ["person", "pasted", "agent", "tool"]},
                    "person": {"type": "string", "description": "Who, when several are present."},
                    "text": text,
                    "at": text,
                },
                "required": ["key", "by", "text"],
            }}}),
            json!(["messages"]),
        ),
        tool(
            "undo_skill",
            "Take back the version of a skill that is in use. Undoing the first one puts the \
    skill away.",
            json!({"name": name, "version": version}),
            json!(["name", "version"]),
        ),
        tool(
            "write_skill",
            "Save a skill learned in this conversation, or change one. It is in use at once. \
    Change a skill that exists before making another, and open it first: base is the version you \
    read. because holds 1 to 5 quotes, word for word, of what was said here that taught it.",
            json!({
                "key": text,
                "name": name,
                "about": {"type": "string", "maxLength": LONGEST_DESCRIPTION},
                "text": {"type": "string", "maxLength": LONGEST_TEXT},
                "base": version,
                "because": {"type": "array", "items": text, "minItems": 1, "maxItems": 5},
            }),
            json!(["name", "about", "text", "because"]),
        ),
    ]
}
