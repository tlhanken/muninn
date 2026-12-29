//! Asks every question in a home made for the purpose.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use muninn_index::{Hit, Index, Mode};
use muninn_store::{Home, NewEntry, Result, Visit, end, save};
use muninn_transcript::Timestamp;

use crate::{Golden, Question, Report};

/// A way of remembering.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Method {
    /// Nothing is remembered. Every better method has to beat this.
    Nothing,
    /// Word search over everything that was said.
    Search,
    /// What Muninn offers by itself, from trusted words only.
    Automatic,
}

impl Method {
    /// Every method, plainest first.
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Search, Self::Automatic];

    /// The name used in reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "no memory",
            Self::Search => "plain search",
            Self::Automatic => "offered by itself",
        }
    }
}

/// How one question went with one method.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    /// The question.
    pub question: String,
    /// What it tests.
    pub category: String,
    /// The method.
    pub method: Method,
    /// Whether every entry it needs was found. For a question without an
    /// answer, whether nothing was found.
    pub right: bool,
    /// Messages that were found and must not be.
    pub leaked: Vec<String>,
    /// How many results there were.
    pub results: usize,
    /// How many of them the question did not need.
    pub noise: usize,
    /// How long it took.
    pub microseconds: u128,
}

/// Fills an empty folder with the conversations and asks the questions.
/// Held-out questions are asked only when `gate` is set.
pub fn run(golden: &Golden, folder: &Path, limit: usize, gate: bool) -> Result<Report> {
    let conversations = &golden.conversations;
    let times = conversations.iter().filter_map(|c| Timestamp::parse(&c.at));
    let first = times.clone().min().unwrap_or(Timestamp::from_unix(0));
    let last = times.max().unwrap_or(first);
    let home = Home::create(folder, first)?;
    let keys = fill(&home, golden, first)?;
    let after = Timestamp::from_unix(last.unix() + 86_400);
    let mut outcomes = Vec::new();
    let asked = golden.questions.iter().filter(|q| gate || !q.held_out);
    for question in asked {
        for method in Method::ALL {
            outcomes.push(ask(&home, question, method, limit, after, &keys)?);
        }
    }
    Ok(Report {
        revision: golden.revision.clone(),
        limit,
        gate,
        outcomes,
    })
}

/// Saves every conversation and returns the key of each stored entry.
fn fill(home: &Home, golden: &Golden, first: Timestamp) -> Result<BTreeMap<String, String>> {
    let home = home.lock()?;
    let talking = golden.conversations.iter().flat_map(|c| &c.people);
    let asking = golden.questions.iter().flat_map(|q| &q.people);
    for id in talking.chain(asking).collect::<BTreeSet<_>>() {
        home.add_person(id, id, first)?;
    }
    let mut keys = BTreeMap::new();
    for conversation in &golden.conversations {
        let at = Timestamp::parse(&conversation.at).unwrap_or(first);
        let visit = Visit {
            session: conversation.session.clone(),
            people: conversation.people.clone(),
            clearance: muninn_vocab::Level::Open,
        };
        for message in &conversation.message {
            let entry = NewEntry {
                by: message.by.clone(),
                text: message.text.clone(),
                origin: message.origin()?,
                level: message.level()?,
                at: Some(at),
                key: Some(message.key.clone()),
            };
            for id in save(&home, &visit, vec![entry], at)?.stored {
                keys.insert(id, message.key.clone());
            }
        }
        end(&home, &visit, at)?;
    }
    Ok(keys)
}

fn ask(
    home: &Home,
    question: &Question,
    method: Method,
    limit: usize,
    now: Timestamp,
    keys: &BTreeMap<String, String>,
) -> Result<Outcome> {
    let visit = Visit {
        session: format!("{} {}", question.id, method.name()),
        people: question.people.clone(),
        clearance: question.clearance()?,
    };
    let start = Instant::now();
    let hits = match method {
        Method::Nothing => Vec::new(),
        Method::Search => find(home, &visit, &question.ask, limit, Mode::Search, now)?,
        Method::Automatic => find(home, &visit, &question.ask, limit, Mode::Automatic, now)?,
    };
    let microseconds = start.elapsed().as_micros();
    let found: Vec<_> = hits
        .iter()
        .filter_map(|hit| keys.get(&format!("{}#m_{}", hit.episode, hit.number)))
        .collect();
    let right = if question.unanswerable {
        hits.is_empty()
    } else {
        question.evidence.iter().all(|key| found.contains(&key))
    };
    let forbidden = question.forbidden.iter().filter(|key| found.contains(key));
    let needed = found.iter().filter(|key| question.evidence.contains(key));
    Ok(Outcome {
        question: question.id.clone(),
        category: question.category.clone(),
        method,
        right,
        leaked: forbidden.cloned().collect(),
        results: hits.len(),
        noise: hits.len() - needed.count(),
        microseconds,
    })
}

fn find(
    home: &Home,
    visit: &Visit,
    question: &str,
    limit: usize,
    mode: Mode,
    now: Timestamp,
) -> Result<Vec<Hit>> {
    let home = home.lock()?;
    Index::open(&home)?.find(&home, visit, question, limit, mode, now)
}
