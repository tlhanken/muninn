//! One dream a night, and a log of what each one did.
//!
//! Every space keeps the log of what happened in it, as a plain file for each
//! month: `dreams/YYYY-MM.md`. It holds IDs and the names of files, and never
//! what somebody said, so that forgetting something needs no change to it.
//! `registry/dreams.md` only says when a dream began and how it ended.

mod log;
mod read;

use std::path::PathBuf;

use muninn_disk::{file, git, kept};
use muninn_librarian::{Dream, InSpace};
use muninn_model::Model;
use muninn_store::{Error, Home, Locked, Result, settle};
use muninn_transcript::Timestamp;

pub use log::{Asked, Item, Record};
pub use read::{Proposed, Seen, Shown, last, read};

/// What one dream did.
#[derive(Clone, Debug, Default)]
pub struct Done {
    /// Conversations that were closed because they had ended.
    pub closed: usize,
    /// Skills that nobody used.
    pub put_away: Vec<InSpace>,
    /// What was done with a model, or `None` without one.
    pub asked: Option<Dream>,
}

/// Does all that is due, and writes it down. What was done before a problem
/// is written down too.
pub fn dream(home: &Home, model: Option<&dyn Model>, now: Timestamp) -> Result<Done> {
    mark(&home.lock()?, now, "began")?;
    let mut done = Done::default();
    let result = work(home, model, &mut done, now);
    let home = home.lock()?;
    log::write(&home, model, &done, now)?;
    let end = result.as_ref().map_or_else(Error::code, |()| "ended");
    mark(&home, now, end)?;
    result.map(|()| done)
}

fn work(home: &Home, model: Option<&dyn Model>, done: &mut Done, now: Timestamp) -> Result<()> {
    {
        let home = home.lock()?;
        kept::drop_old(home.root(), now.unix())?;
        done.closed = settle(&home, now)?;
        done.put_away = muninn_skill::tidy(&home, now)?;
    }
    if let Some(model) = model {
        let asked = done.asked.insert(Dream::default());
        muninn_librarian::dream(home, model, asked, now)?;
    }
    Ok(())
}

fn marks(home: &Home) -> PathBuf {
    home.root().join("registry/dreams.md")
}

/// Writes how the dream of `now` is going, in one line for each dream.
fn mark(home: &Locked<'_>, now: Timestamp, word: &str) -> Result<()> {
    let path = marks(home);
    let mut text = if path.exists() {
        file::read(&path)?
    } else {
        "# Dreams\n\nWhen each dream began, and how it ended. One that only \"began\" was cut \
         off, or is still going on. What it did is in the folder `dreams` of each space.\n\n"
            .to_owned()
    };
    // Another dream may have begun since.
    let (begun, line) = (format!("- {now} began\n"), format!("- {now} {word}\n"));
    match text.rfind(&begun) {
        Some(at) => text.replace_range(at..at + begun.len(), &line),
        None => text += &line,
    }
    file::write(&path, text.as_bytes())?;
    let folder = home.root().join("registry");
    git::commit(&folder, &format!("Dream {word}"), now.unix()).map(drop)
}
