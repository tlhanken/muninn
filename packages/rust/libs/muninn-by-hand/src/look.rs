//! How a person reads their memory.

use std::fmt::Write as _;

use muninn_index::{FactHit, Found, Hit, Index, Item, Mode, Work};
use muninn_store::{Home, Locked, Result, Visit};
use muninn_transcript::Timestamp;
use muninn_vocab::Trust;
use serde_json::{Value, json};

use crate::browse::{Conversation, Listed, conversations, pages, show};
use crate::describe::{found_json, offered_json};
use crate::told::Told;

const fn mark(trust: Trust) -> &'static str {
    match trust {
        Trust::Trusted => "",
        Trust::Untrusted => " (untrusted)",
    }
}

pub(crate) fn fact(fact: &FactHit) -> String {
    let (path, line, id, trust) = (&fact.path, fact.line, &fact.id, mark(fact.trust));
    let place = format!("{path}:{line}  {id} {}{trust}\n", fact.confidence);
    format!("{place}    {}: {}\n", fact.about, fact.text)
}

fn entry(hit: &Hit) -> String {
    let (path, line, trust) = (&hit.path, hit.line, mark(hit.trust));
    let id = format!("{}#m_{}", hit.episode, hit.number);
    let mut text = format!("{path}:{line}  {id} {} {}{trust}\n", hit.at, hit.by);
    for line in hit.text.lines() {
        let _ = writeln!(text, "    {line}");
    }
    text
}

/// Everything in the order it was found, and a count.
fn list(facts: &[FactHit], entries: &[Hit]) -> String {
    let facts_text: String = facts.iter().map(fact).collect();
    let entries_text: String = entries.iter().map(entry).collect();
    let count = facts.len() + entries.len();
    format!("{facts_text}{entries_text}{count} found\n")
}

/// Someone who looks at a memory, and may see what the visit allows.
pub struct Reader<'a> {
    /// The home.
    pub home: &'a Locked<'a>,
    /// Its index.
    pub index: Index<'a>,
    /// Who will see it, and what they may read.
    pub visit: &'a Visit,
}

impl Reader<'_> {
    /// Finds what is known and what was said.
    pub fn search(&self, question: &str, limit: usize, now: Timestamp) -> Result<Told> {
        let mode = Mode::Search;
        let found = self
            .index
            .recall(self.home, self.visit, question, limit, mode, now)?;
        let text = list(&found.facts, &found.entries);
        Ok(Told::new(text, found_json(&found)))
    }

    /// What an agent would be offered. It is not logged, because no agent
    /// sees it.
    pub fn recall(
        &self,
        question: &str,
        limit: usize,
        project: Option<&str>,
        now: Timestamp,
    ) -> Result<Told> {
        let work = Work {
            question,
            limit,
            earlier: &[],
            project,
            seen: &[],
        };
        let found = muninn_offer::preview(&self.index, self.home, self.visit, &work, now)?;
        Ok(Told::new(offered(&found), offered_json(&found)))
    }

    /// Everything with this ID, or about the page with this title.
    pub fn show(&self, id: &str) -> Result<Told> {
        let (facts, entries) = show(&self.index, self.home, self.visit, id)?;
        let nothing = facts.is_empty() && entries.is_empty();
        let mut text = String::new();
        for hit in &facts {
            text += &fact(hit);
            let _ = writeln!(text, "    from: {}", hit.evidence.join(", "));
        }
        text.extend(entries.iter().map(entry));
        if nothing {
            text = format!(
                "These people have nothing called {id} that they may see at this clearance\n"
            );
        }
        let found = Found {
            facts,
            entries,
            ..Found::default()
        };
        Ok(Told::new(text, found_json(&found)).unless(nothing))
    }

    /// Every conversation, newest first.
    pub fn conversations(&self) -> Result<Told> {
        let all = conversations(&self.index, self.home, self.visit)?;
        let mut text = String::new();
        for one in &all {
            let (id, first, space) = (&one.id, one.first, &one.space);
            let _ = writeln!(text, "{id}  {first}  {space}  {} messages", one.messages);
        }
        let _ = writeln!(text, "{} conversations", all.len());
        let json = |one: &Conversation| {
            json!({
                "id": one.id, "space": one.space, "file": one.path, "messages": one.messages,
                "first": one.first.to_string(), "last": one.last.to_string(),
            })
        };
        let all: Vec<Value> = all.iter().map(json).collect();
        Ok(Told::new(text, json!({"conversations": all})))
    }

    /// Every page.
    pub fn pages(&self) -> Result<Told> {
        let all = pages(&self.index, self.home, self.visit)?;
        let mut text = String::new();
        for page in &all {
            let _ = writeln!(text, "{}  {}  {} facts", page.path, page.title, page.facts);
        }
        let _ = writeln!(text, "{} pages", all.len());
        let json = |page: &Listed| json!({"title": page.title, "space": page.space, "file": page.path, "facts": page.facts});
        let all: Vec<Value> = all.iter().map(json).collect();
        Ok(Told::new(text, json!({"pages": all})))
    }
}

fn offered(found: &Found) -> String {
    let mut text = String::new();
    let mut part = |title: &str, lines: String| {
        if !lines.is_empty() {
            let _ = write!(text, "{title}\n{lines}\n");
        }
    };
    part(
        "About the people present",
        found.profile.iter().map(fact).collect(),
    );
    let fits: String = found.facts.iter().map(fact).collect();
    let said: String = found.entries.iter().map(entry).collect();
    part("Fits the question", fits + &said);
    let recommended = found.recommended.iter().map(|recommended| {
        let item = match &recommended.item {
            Item::Fact(hit) => fact(hit),
            Item::Entry(hit) => entry(hit),
        };
        format!("{item}    why: {}\n", recommended.why)
    });
    part("May help with the work", recommended.collect());
    if text.is_empty() {
        text.push_str("An agent would be offered nothing.\n");
    }
    text
}

/// Everyone who is registered.
pub fn people(home: &Home) -> Result<Told> {
    let people = home.people()?;
    let line = |person: &muninn_store::Person| format!("{}  {}\n", person.id, person.name);
    let json = |person: &muninn_store::Person| json!({"id": person.id, "name": person.name});
    let all: Vec<Value> = people.iter().map(json).collect();
    let text: String = people.iter().map(line).collect();
    Ok(Told::new(text, json!({"people": all})))
}

/// Every space and who can read it.
pub fn spaces(home: &Home) -> Result<Told> {
    let mut text = String::new();
    let mut all = Vec::new();
    for space in home.spaces()? {
        let members = space.members();
        // The first members have been there since the start of time.
        let start = |since: &str| since.starts_with("1970-01-01T00:00:00");
        let name = |member: &muninn_store::Member| match start(&member.since) {
            true => member.id.clone(),
            false => format!("{} (from {})", member.id, member.since),
        };
        let names: Vec<_> = members.iter().map(name).collect();
        let _ = writeln!(text, "{}  {}", space.name(), names.join(", "));
        let member = |member: &muninn_store::Member| {
            let since = (!start(&member.since)).then_some(&member.since);
            json!({"id": member.id, "since": since})
        };
        let members: Vec<_> = members.iter().map(member).collect();
        all.push(json!({"name": space.name(), "members": members}));
    }
    Ok(Told::new(text, json!({"spaces": all})))
}
