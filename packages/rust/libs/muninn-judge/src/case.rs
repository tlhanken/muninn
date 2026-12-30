//! What a judge gets to read about one request, and what is done with its
//! answers.

use std::collections::BTreeSet;

use muninn_index::{FactHit, Found, Hit, Index, Item, Mode};
use muninn_store::{Locked, Result, Visit};
use muninn_vocab::Level;

use crate::Judge;

/// How many messages before an entry show what it is about.
const BEFORE: u32 = 2;
/// How much of one message is read.
const LONGEST: usize = 600;
const RULE: &str = "A note helps if it holds part of the answer, or a fact, wish or warning that \
matters for doing what is asked. A note about someone or something else does not help.";

/// One request with the memories that were found for it.
#[derive(Clone, Debug)]
pub struct Case {
    clearance: Level,
    request: String,
    notes: Vec<Note>,
}

#[derive(Clone, Debug)]
struct Note {
    id: String,
    level: Level,
    text: String,
    /// What was said right before it, with levels of its own.
    before: Vec<(Level, String)>,
}

impl Case {
    /// Collects what a judge needs, so that the home need not stay locked
    /// while it thinks. `earlier` holds what was asked for before, newest last.
    pub fn new(
        home: &Locked<'_>,
        index: &Index<'_>,
        visit: &Visit,
        (question, earlier): (&str, &[String]),
        found: &Found,
        mode: Mode,
    ) -> Result<Self> {
        let known = home.people()?;
        let name = |id: &str| {
            let person = known.iter().find(|person| person.id == id);
            person.map_or_else(|| id.to_owned(), |person| person.name.clone())
        };
        let said = |hit: &Hit| format!("{}: {}", name(&hit.by), line(&hit.text));
        let entry = |hit: &Hit| -> Result<Note> {
            let before = index.lead_up(home, visit, hit, BEFORE, mode)?;
            Ok(Note {
                id: hit.place(),
                level: hit.level,
                text: said(hit),
                before: before.iter().map(|hit| (hit.level, said(hit))).collect(),
            })
        };
        let mut notes: Vec<_> = found.facts.iter().map(fact).collect();
        for hit in &found.entries {
            notes.push(entry(hit)?);
        }
        for recommended in &found.recommended {
            notes.push(match &recommended.item {
                Item::Fact(one) => fact(one),
                Item::Entry(hit) => entry(hit)?,
            });
        }
        let people = visit.people.iter().filter(|id| id.starts_with("p_"));
        let people: Vec<_> = people.map(|id| name(id)).collect();
        let people = people.join(" and ");
        let mut request = String::new();
        for text in earlier {
            request += &format!("{people} asked before: {}\n", line(text));
        }
        request += &format!("{people} asks: {}", line(question));
        Ok(Self {
            clearance: visit.clearance,
            request,
            notes,
        })
    }

    /// Takes away what the judge thinks would not help, and says how much
    /// that was. When the judge fails, everything stays.
    pub fn sift(&self, judge: &dyn Judge, found: &mut Found) -> Result<usize> {
        // The request itself may be as strict as what the asking model may
        // read, and nobody marked it.
        if judge.clearance() < self.clearance {
            return Ok(0);
        }
        let may_read = |level: Level| level <= judge.clearance();
        let notes = self.notes.iter().filter(|note| may_read(note.level));
        let notes: Vec<_> = notes.collect();
        if notes.is_empty() {
            return Ok(0);
        }
        let mut text = "Notes:\n".to_owned();
        let mut questions = Vec::new();
        for (number, note) in (1..).zip(&notes) {
            let before = note.before.iter().filter(|(level, _)| may_read(*level));
            let before: Vec<_> = before.map(|(_, text)| text.as_str()).collect();
            text += &format!("{number}. ");
            if !before.is_empty() {
                text += &format!("(just before: {}) ", before.join(" "));
            }
            text += &format!("{}\n", note.text);
            questions.push(format!("Does note {number} help?"));
        }
        text += &format!("\n{}\n\n{RULE}", self.request);
        let answers = judge.judge(&text, &questions)?;
        let useless = notes.iter().zip(answers);
        let useless = useless.filter(|(_, helps)| *helps < judge.enough());
        let mut useless: BTreeSet<_> = useless.map(|(note, _)| note.id.clone()).collect();
        // Something outdated never stays without what replaced it.
        for (newer, older) in found.replaced.iter().rev() {
            if !useless.contains(older) {
                useless.remove(newer);
            }
        }
        Ok(leave_out(found, &useless))
    }
}

fn leave_out(found: &mut Found, useless: &BTreeSet<String>) -> usize {
    let count = |found: &Found| found.facts.len() + found.entries.len() + found.recommended.len();
    let all = count(found);
    found.facts.retain(|fact| !useless.contains(&fact.id));
    found.entries.retain(|hit| !useless.contains(&hit.place()));
    let recommended = &mut found.recommended;
    recommended.retain(|one| !useless.contains(&one.item.id()));
    all - count(found)
}

fn fact(fact: &FactHit) -> Note {
    Note {
        id: fact.id.clone(),
        level: fact.level,
        text: format!("{}: {}", line(&fact.about), line(&fact.text)),
        before: Vec::new(),
    }
}

/// One line, so that no memory can pass itself off as several.
fn line(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(LONGEST).collect()
}
