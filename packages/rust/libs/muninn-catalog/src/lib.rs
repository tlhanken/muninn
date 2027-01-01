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
mod question;
mod sentence;
mod shelf;
mod spending;

use std::collections::BTreeSet;
use std::ops::AddAssign;
use std::path::{Path, PathBuf};

use muninn_disk::{file, git, kept};
use muninn_model::{Ask, Model};
use muninn_store::{Error, Home, Locked, Person, Result, Space};
use muninn_transcript::Timestamp;

pub use confirm::{confirm, forget, own_spaces, pin};
pub use correct::correct;
pub use extract::{numbers, plain};
pub use keep::{Kept, LONGEST, keep, write_down};
pub use question::Question;
pub use spending::{dollars, spent};

use extract::Batch;
use shelf::Shelf;

/// The file next to a transcript that says how it was cataloged.
const RECORD: &str = "catalog.md";

/// The problem that words which were read before may be gone by now.
const CHANGED: &str = "Changed";

/// What questions to a model took.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Usage {
    /// Tokens read.
    pub input: u64,
    /// Tokens written.
    pub output: u64,
    /// Millionths of a dollar.
    pub cost: u64,
}

impl AddAssign for Usage {
    fn add_assign(&mut self, more: Self) {
        self.input += more.input;
        self.output += more.output;
        self.cost += more.cost;
    }
}

/// What became of one episode.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Filed {
    /// The space it is in.
    pub space: String,
    /// Its ID.
    pub episode: String,
    /// The IDs of new facts and relations.
    pub new: Vec<String>,
    /// How many were known already.
    pub repeated: usize,
    /// How many items a check refused.
    pub refused: usize,
    /// What it took.
    pub used: Usage,
    /// What a model was asked.
    pub asked: Vec<Question>,
    /// Why it has to wait for another time: the name of the problem.
    pub left: Option<&'static str>,
}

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
    /// The same for each episode.
    pub each: Vec<Filed>,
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
        if let Err(error) = next(home, model, &episode, &mut summary, now)
            // Another episode may go better.
            && !matches!(error.code(), "ModelAnswer" | CHANGED)
        {
            return Err(error);
        }
    }
    Ok(summary)
}

/// The same with everything that waits. What the daily limit leaves is noted
/// too, and what was done is known even when this fails.
pub fn catalog_all(
    home: &Home,
    model: &dyn Model,
    summary: &mut Summary,
    now: Timestamp,
) -> Result<()> {
    let waiting = waiting(&home.lock()?)?;
    for episode in waiting {
        match next(home, model, &episode, summary, now) {
            Err(error) if !is_passing(&error) => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// Whether something else may still work now, and this at another time.
pub fn is_passing(error: &Error) -> bool {
    matches!(error.code(), "ModelAnswer" | "DailyLimit" | CHANGED)
}

fn next(
    home: &Home,
    model: &dyn Model,
    episode: &Waiting,
    summary: &mut Summary,
    now: Timestamp,
) -> Result<()> {
    let mut asker = Asker::new(home, model, now)?;
    let mut filed = Filed {
        space: episode.space.name().to_owned(),
        ..Filed::default()
    };
    let result = one(&mut asker, episode, &mut filed);
    filed.used = asker.used;
    filed.asked = std::mem::take(&mut asker.asked);
    summary.cost += filed.used.cost;
    match &result {
        Ok(true) => {
            summary.episodes += 1;
            summary.kept += filed.new.len();
            summary.repeated += filed.repeated;
            summary.refused += filed.refused;
            summary.each.push(filed);
        }
        Ok(false) => {}
        Err(error) => {
            filed.left = Some(error.code());
            let why = match error {
                Error::Refused(_, why) => why.clone(),
                error => error.to_string(),
            };
            summary
                .failed
                .push((episode.transcript.display().to_string(), why));
            summary.each.push(filed);
        }
    }
    result.map(drop)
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
    /// How often something had been forgotten when the words were read.
    drops: u64,
    /// What it took so far.
    pub used: Usage,
    /// What was asked so far.
    pub asked: Vec<Question>,
}

impl<'a> Asker<'a> {
    /// Starts with nothing used.
    pub fn new(home: &'a Home, model: &'a dyn Model, now: Timestamp) -> Result<Self> {
        Ok(Self {
            home,
            model,
            now,
            drops: kept::drops(home.root())?,
            used: Usage::default(),
            asked: Vec::new(),
        })
    }

    /// Call this before reading the words for a question, under the same lock.
    pub fn begin(&mut self, home: &Locked<'_>) -> Result<()> {
        self.drops = kept::drops(home.root())?;
        Ok(())
    }

    /// Refuses when something was forgotten or purged since then. It may be
    /// in the words that were read, so they must not be sent or written.
    pub fn check(&self, home: &Locked<'_>) -> Result<()> {
        if kept::drops(home.root())? == self.drops {
            return Ok(());
        }
        // Who reads this may not know what was forgotten, or where.
        let message = "something changed while the model was answering".to_owned();
        Err(Error::Refused(CHANGED, message))
    }

    /// Asks one question about the messages and facts with the IDs in
    /// `shown`. The home must not be locked.
    pub fn ask(&mut self, ask: &Ask<'_>, shown: Vec<String>) -> Result<serde_json::Value> {
        let question = Question::new(ask, shown);
        let written = {
            let home = self.home.lock()?;
            self.check(&home)?;
            spending::allow(&home, self.model, self.now)?;
            question::keep_prompt(&home, ask, &question.prompt)?;
            let text = question.in_full(ask, self.model, None);
            let keep = self.model.keeps_questions();
            keep.then(|| kept::start(home.root(), ask.name, &text, self.now.unix()))
                .transpose()?
        };
        let reply = self.model.ask(ask)?;
        {
            let home = self.home.lock()?;
            spending::record(&home, self.model, &reply, self.now)?;
            // Gone when somebody forgot or purged something meanwhile.
            if let Some(path) = written.filter(|path| path.exists()) {
                let text = question.in_full(ask, self.model, Some(&reply));
                file::write(&path, text.as_bytes())?;
            }
        }
        self.asked.push(question);
        self.used += Usage {
            input: reply.input,
            output: reply.output,
            cost: reply.cost,
        };
        let answer = reply.answer;
        answer.map_err(|reason| Error::Refused("ModelAnswer", reason))
    }
}

/// Returns whether it was cataloged here and not by somebody else meanwhile.
fn one(asker: &mut Asker<'_>, waiting: &Waiting, filed: &mut Filed) -> Result<bool> {
    let transcript = {
        let home = asker.home.lock()?;
        asker.begin(&home)?;
        Space::transcript(&waiting.transcript)?
    };
    filed.episode = transcript.page.field("id").unwrap_or_default();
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
        return Ok(false);
    }
    asker.check(&home)?;
    let mut shelf = open(&home, waiting, &transcript)?;
    shelf.file(&items, &verdicts, &mut refused);
    let (kept, repeated) = shelf.write()?;
    let text = describe(&transcript, asker, &kept, repeated, &refused);
    file::write(&record, text.as_bytes())?;
    let message = format!("Catalog {}\n\nActor: {}", filed.episode, asker.model.name());
    git::commit(waiting.space.path(), &message, asker.now.unix())?;
    filed.new = kept.into_iter().collect();
    (filed.repeated, filed.refused) = (repeated, refused.len());
    Ok(true)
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
    let (model, now, cost) = (
        asker.model.name(),
        asker.now,
        spending::dollars(asker.used.cost),
    );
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
