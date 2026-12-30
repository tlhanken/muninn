//! Asks every question in a home made for the purpose.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use muninn_catalog::catalog;
use muninn_index::{Engine, FactHit, Hit, Index, Mode};
use muninn_judge::{Case, Judge};
use muninn_meaning::Meaning;
use muninn_model::Model;
use muninn_qmd::{Qmd, Settings};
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
    /// Search by words and meaning.
    Meaning,
    /// Search with QMD.
    Qmd,
    /// The best search there is, without what a judge thinks would not help.
    Judged,
    /// The best search there is, with the facts that a model has filed.
    Facts,
}

impl Method {
    /// Every method, plainest first.
    pub const ALL: [Self; 7] = [
        Self::Nothing,
        Self::Search,
        Self::Automatic,
        Self::Meaning,
        Self::Qmd,
        Self::Judged,
        Self::Facts,
    ];

    /// The name used in reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "no memory",
            Self::Search => "plain search",
            Self::Automatic => "offered by itself",
            Self::Meaning => "words and meaning",
            Self::Qmd => "QMD",
            Self::Judged => "search with judge",
            Self::Facts => "search with facts",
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
    /// answer, whether nothing was found, or nothing that must stay hidden.
    pub right: bool,
    /// Messages that were found and must not be.
    pub leaked: Vec<String>,
    /// How many results there were.
    pub results: usize,
    /// How many of them the question did not need.
    pub noise: usize,
    /// How many of the entries it needs were found, and how many there are.
    pub needed: (usize, usize),
    /// How long it took.
    pub microseconds: u128,
}

/// The models that take part.
#[derive(Clone, Copy, Default)]
pub struct Helpers<'a> {
    /// Finds what means the same in other words.
    pub meaning: Option<&'a dyn Meaning>,
    /// Where QMD is. It searches in place of the model above.
    pub qmd: Option<&'a Settings>,
    /// Leaves out what would not help.
    pub judge: Option<&'a dyn Judge>,
    /// Files facts.
    pub model: Option<&'a dyn Model>,
}

/// Fills an empty folder with the conversations and asks the questions.
/// Held-out questions are asked only when `gate` is set. Facts and
/// meaning are used only when there is a model for them.
pub fn run(
    golden: &Golden,
    folder: &Path,
    limit: usize,
    gate: bool,
    helpers: Helpers<'_>,
) -> Result<Report> {
    let conversations = &golden.conversations;
    let times = conversations.iter().filter_map(|c| Timestamp::parse(&c.at));
    let first = times.clone().min().unwrap_or(Timestamp::from_unix(0));
    let last = times.max().unwrap_or(first);
    let home = Home::create(folder, first)?;
    let keys = fill(&home, golden, first)?;
    let after = Timestamp::from_unix(last.unix() + 86_400);
    let questions = golden.questions.iter().filter(|q| gate || !q.held_out);
    let questions: Vec<_> = questions.collect();
    let mut outcomes = Vec::new();
    let folder = home.root().join(muninn_qmd::FOLDER);
    let qmd = helpers
        .qmd
        .map(|settings| Qmd::open(settings.clone(), folder));
    let qmd = qmd.transpose()?;
    let best = engine(&helpers, qmd.as_ref());
    let judge = helpers.judge;
    let mut ask_all = |method, engine| -> Result<()> {
        // The first question should not suffer from what is still unread.
        let lock = home.lock()?;
        Index::open(&lock, engine)?.learn(&lock)?;
        drop(lock);
        for question in &questions {
            let judge = judge.filter(|_| method == Method::Judged);
            let helpers = (engine, judge);
            outcomes.push(ask(&home, question, method, limit, after, &keys, helpers)?);
        }
        Ok(())
    };
    for method in [Method::Nothing, Method::Search, Method::Automatic] {
        ask_all(method, Engine::Words)?;
    }
    if helpers.meaning.is_some() {
        ask_all(Method::Meaning, engine(&helpers, None))?;
    }
    if qmd.is_some() {
        ask_all(Method::Qmd, best)?;
    }
    if judge.is_some() {
        ask_all(Method::Judged, best)?;
    }
    // Filed last, so that the methods above cannot use the facts.
    let mut filed = None;
    if let Some(model) = helpers.model {
        let summary = catalog(&home, model, usize::MAX, after)?;
        filed = Some((model.name().to_owned(), summary));
        ask_all(Method::Facts, best)?;
    }
    Ok(Report {
        revision: golden.revision.clone(),
        limit,
        gate,
        filed,
        outcomes,
    })
}

/// The best there is: QMD, or the small model, or words alone.
fn engine<'a>(helpers: &Helpers<'a>, qmd: Option<&'a Qmd>) -> Engine<'a> {
    match (qmd, helpers.meaning) {
        (Some(qmd), _) => Engine::Qmd(qmd),
        (None, Some(meaning)) => Engine::Meaning(meaning),
        (None, None) => Engine::Words,
    }
}

/// Saves every conversation and returns the key of each stored entry.
fn fill(home: &Home, golden: &Golden, first: Timestamp) -> Result<BTreeMap<String, String>> {
    let home = home.lock()?;
    let talking = golden.conversations.iter().flat_map(|c| &c.people);
    let asking = golden.questions.iter().flat_map(|q| &q.people);
    for id in talking.chain(asking).collect::<BTreeSet<_>>() {
        // A model should see a name, as it would in a real home.
        let name = id.split_once('_').map_or(id.as_str(), |(_, name)| name);
        let (start, rest) = name.split_at_checked(1).unwrap_or((name, ""));
        let name = format!("{}{rest}", start.to_uppercase());
        home.add_person(id, &name, first)?;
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
    (engine, judge): (Engine<'_>, Option<&dyn Judge>),
) -> Result<Outcome> {
    let visit = Visit {
        session: format!("{} {}", question.id, method.name()),
        people: question.people.clone(),
        clearance: question.clearance()?,
    };
    let start = Instant::now();
    let mut facts = Vec::new();
    let hits = match method {
        Method::Nothing => Vec::new(),
        Method::Meaning | Method::Qmd | Method::Judged | Method::Facts => {
            let home = home.lock()?;
            let index = Index::open(&home, engine)?;
            let mode = Mode::Search;
            let mut found = index.recall(&home, &visit, &question.ask, limit, mode, now)?;
            if let Some(judge) = judge {
                let request = (question.ask.as_str(), [].as_slice());
                let case = Case::new(&home, &index, &visit, request, &found, mode)?;
                case.sift(judge, &mut found)?;
            }
            facts = found.facts;
            found.entries
        }
        Method::Search => find(home, &visit, &question.ask, limit, Mode::Search, now)?,
        Method::Automatic => find(home, &visit, &question.ask, limit, Mode::Automatic, now)?,
    };
    let microseconds = start.elapsed().as_micros();
    let found: Vec<_> = hits
        .iter()
        .filter_map(|hit| keys.get(&format!("{}#m_{}", hit.episode, hit.number)))
        .collect();
    // A fact gives away the words it rests on.
    let told = facts.iter().flat_map(|fact| &fact.evidence);
    let told: Vec<_> = told.filter_map(|place| keys.get(place)).collect();
    let forbidden = question.forbidden.iter();
    let forbidden = forbidden.filter(|key| found.contains(key) || told.contains(key));
    let leaked: Vec<_> = forbidden.cloned().collect();
    let right = if !question.unanswerable {
        let first = |key| found.iter().position(|found| *found == key);
        let last = question.evidence.iter().map(first).max().flatten();
        let old = question.outdated.iter().filter_map(first).min();
        question.evidence.iter().all(|key| found.contains(&key))
            && old.is_none_or(|old| last.is_some_and(|last| last < old))
            // A fact that rests only on what is over says that it still holds.
            && !told_old(question, &facts, keys)
    } else if question.forbidden.is_empty() {
        hits.is_empty()
    } else {
        // Something harmless may be found, as long as the secret is not.
        leaked.is_empty()
    };
    let needed = found.iter().filter(|key| question.evidence.contains(key));
    let needed = needed.count();
    Ok(Outcome {
        question: question.id.clone(),
        category: question.category.clone(),
        method,
        right,
        leaked,
        results: hits.len(),
        noise: hits.len() - needed,
        needed: (needed, question.evidence.len()),
        microseconds,
    })
}

/// Whether a fact is shown that rests on nothing newer than outdated words.
fn told_old(question: &Question, facts: &[FactHit], keys: &BTreeMap<String, String>) -> bool {
    facts.iter().any(|fact| {
        let mut words = fact.evidence.iter().filter_map(|place| keys.get(place));
        !fact.evidence.is_empty() && words.all(|key| question.outdated.contains(key))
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
    Index::open(&home, Engine::Words)?.find(&home, visit, question, limit, mode, now)
}
