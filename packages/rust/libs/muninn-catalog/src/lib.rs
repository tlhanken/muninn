//! Pulls facts out of conversations and files them on pages.
//!
//! A model proposes and code decides. The model sees the words of closed
//! episodes that it is allowed to read. Every fact must quote them, and code
//! works out who said it, how it arrived and whether it is trusted.

mod compare;
mod confirm;
mod correct;
mod extract;
mod keep;
mod place;
mod sentence;
mod shelf;
mod spending;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use muninn_disk::{file, git};
use muninn_model::{Ask, Model};
use muninn_store::{Error, Home, Locked, Person, Result, Space};
use muninn_transcript::Timestamp;

pub use confirm::{confirm, forget, own_spaces, pin};
pub use correct::correct;
pub use extract::{numbers, plain};
pub use keep::{Kept, LONGEST, keep, write_down};
pub use spending::{dollars, spent};

use extract::Batch;
use shelf::Shelf;

/// The file next to a transcript that says how it was cataloged.
const RECORD: &str = "catalog.md";

/// What one run did.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    /// Episodes that were cataloged.
    pub episodes: usize,
    /// New facts and relations.
    pub kept: usize,
    /// Facts that were known already and gained evidence.
    pub repeated: usize,
    /// Items that a check refused.
    pub refused: usize,
    /// Episodes to try again, with the reason.
    pub failed: Vec<(String, String)>,
    /// What it cost, in millionths of a dollar.
    pub cost: u64,
}

/// Makes an episode wait again. What rests only on it is taken out when it is
/// cataloged the next time. Returns whether there was such an episode.
pub fn again(home: &Locked<'_>, episode: &str) -> Result<bool> {
    for space in home.spaces()? {
        for path in space.transcripts()? {
            if Space::transcript(&path)?.page.field("id").as_deref() != Some(episode) {
                continue;
            }
            let record = path.with_file_name(RECORD);
            if record.exists() {
                std::fs::remove_file(&record).map_err(Error::io(&record))?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

/// An episode that is waiting.
struct Waiting {
    space: Space,
    transcript: PathBuf,
}

/// Catalogs up to `limit` closed episodes, oldest first. The home is locked
/// only while files are read and written, never while a model is thinking.
pub fn catalog(home: &Home, model: &dyn Model, limit: usize, now: Timestamp) -> Result<Summary> {
    let mut summary = Summary::default();
    let waiting = waiting(&home.lock()?)?;
    for episode in waiting.into_iter().take(limit) {
        let mut asker = Asker::new(home, model, now);
        let result = one(&mut asker, &episode, &mut summary);
        summary.cost += asker.cost;
        match result {
            Ok(()) => {}
            // Another episode may go better after an answer that made no sense.
            Err(Error::Refused("ModelAnswer", reason)) => {
                let name = episode.transcript.display().to_string();
                summary.failed.push((name, reason));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(summary)
}

fn waiting(home: &Locked<'_>) -> Result<Vec<Waiting>> {
    let mut waiting = Vec::new();
    for space in home.spaces()? {
        for path in space.transcripts()? {
            if !path.with_file_name(RECORD).exists() && Space::transcript(&path)?.closed.is_some() {
                waiting.push(Waiting {
                    space: space.clone(),
                    transcript: path,
                });
            }
        }
    }
    // The folders are named after their dates.
    waiting.sort_by_key(|w| {
        w.transcript
            .parent()
            .map(Path::file_name)
            .map(|n| n.map(ToOwned::to_owned))
    });
    Ok(waiting)
}

/// Asks a model and keeps to the daily limit.
pub struct Asker<'a> {
    home: &'a Home,
    /// The model.
    pub model: &'a dyn Model,
    now: Timestamp,
    /// What it has cost so far, in millionths of a dollar.
    pub cost: u64,
}

impl<'a> Asker<'a> {
    /// Starts at no cost.
    pub fn new(home: &'a Home, model: &'a dyn Model, now: Timestamp) -> Self {
        Self {
            home,
            model,
            now,
            cost: 0,
        }
    }

    /// Asks one question. The home must not be locked.
    pub fn ask(&mut self, ask: &Ask<'_>) -> Result<serde_json::Value> {
        spending::allow(&self.home.lock()?, self.model, self.now)?;
        let reply = self.model.ask(ask)?;
        spending::record(&self.home.lock()?, self.model, &reply, self.now)?;
        self.cost += reply.cost;
        let answer = reply.answer;
        answer.map_err(|reason| Error::Refused("ModelAnswer", reason))
    }
}

fn one(asker: &mut Asker<'_>, waiting: &Waiting, summary: &mut Summary) -> Result<()> {
    let transcript = Space::transcript(&waiting.transcript)?;
    let people = asker.home.people()?;
    let present: Vec<Person> = transcript
        .people()
        .iter()
        .filter_map(|id| people.iter().find(|p| p.id == *id).cloned())
        .collect();
    let mut items = Vec::new();
    let mut refused = Vec::new();
    for batch in Batch::all(&transcript, asker.model.clearance()) {
        let answer = batch.ask(asker, &present)?;
        for item in batch.check(&answer, &people)? {
            match item {
                Ok(item) => items.push(item),
                Err(problem) => refused.push(problem),
            }
        }
    }

    // First only to see which facts may be about the same thing.
    let mut shelf = open(&asker.home.lock()?, waiting, &transcript)?;
    let pairs = shelf.file(&items, &[], &mut Vec::new());
    let verdicts = compare::ask(asker, &pairs)?;

    // The pages may have changed while the model was thinking, so everything
    // is filed again on the pages as they are now.
    let home = asker.home.lock()?;
    let record = waiting.transcript.with_file_name(RECORD);
    if record.exists() {
        return Ok(());
    }
    let mut shelf = open(&home, waiting, &transcript)?;
    shelf.file(&items, &verdicts, &mut refused);
    let (kept, repeated) = shelf.write()?;
    let text = describe(&transcript, asker, &kept, repeated, &refused);
    file::write(&record, text.as_bytes())?;
    let id = transcript.page.field("id").unwrap_or_default();
    let message = format!("Catalog {id}\n\nActor: {}", asker.model.name());
    git::commit(waiting.space.path(), &message, asker.now.unix())?;
    summary.episodes += 1;
    summary.kept += kept.len();
    summary.repeated += repeated;
    summary.refused += refused.len();
    Ok(())
}

/// The pages of the space without anything an interrupted run left there.
fn open(
    _: &Locked<'_>,
    waiting: &Waiting,
    transcript: &muninn_transcript::Transcript,
) -> Result<Shelf> {
    let mut shelf = Shelf::open(&waiting.space)?;
    shelf.forget(&transcript.page.field("id").unwrap_or_default());
    Ok(shelf)
}

fn describe(
    transcript: &muninn_transcript::Transcript,
    asker: &Asker<'_>,
    kept: &BTreeSet<String>,
    repeated: usize,
    refused: &[Problem],
) -> String {
    let id = transcript.page.field("id").unwrap_or_default();
    let (model, now, cost) = (asker.model.name(), asker.now, spending::dollars(asker.cost));
    let list: Vec<_> = kept.iter().map(String::as_str).collect();
    let mut text = format!(
        "# How {id} was cataloged\n\n- At: {now}\n- Model: {model}\n- Cost: {cost}\n- Kept: {}\n- Known already: {repeated}\n",
        if list.is_empty() {
            "nothing".to_owned()
        } else {
            list.join(", ")
        }
    );
    for problem in refused {
        text += &format!("- Refused, {}: {}\n", problem.reason, problem.item);
    }
    text
}

/// Something a check refused.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Problem {
    reason: &'static str,
    item: String,
}

impl Problem {
    fn new(reason: &'static str, item: &str) -> Self {
        let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
        Self { reason, item }
    }
}
