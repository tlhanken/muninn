//! What happened to memories in each conversation, as the files say.

use muninn_disk::file;
use muninn_store::{Error, Locked, Result, Space, Visit, append};
use muninn_transcript::Timestamp;

fn read(space: &Space, slug: &str) -> Result<String> {
    let path = space.path().join("recall").join(format!("{slug}.md"));
    if path.is_file() {
        file::read(&path)
    } else {
        Ok(String::new())
    }
}

/// Records which of the memories it was shown a conversation used, and that
/// it did not use the others. IDs it was never shown are passed over. Returns
/// how many were recorded.
pub(crate) fn log_used(
    store: &Locked<'_>,
    visit: &Visit,
    places: &[String],
    now: Timestamp,
) -> Result<usize> {
    let space = store.space_for(&visit.people, now)?;
    let text = read(&space, &visit.slug())?;
    let known: Vec<_> = text.lines().filter_map(step).collect();
    let was_shown = |place: &&String| known.iter().any(|s| s.place == **place);
    let mut used: Vec<_> = places.iter().filter(was_shown).collect();
    used.sort();
    used.dedup();
    let mut lines: String = used.iter().map(|p| format!("- {now} used {p}\n")).collect();
    lines += &format!("- {now} reported\n");
    append(&space, &visit.slug(), &lines)?;
    Ok(used.len())
}

/// Something that happened to a memory in a conversation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Shown {
    /// When.
    pub(crate) at: Timestamp,
    /// What.
    pub(crate) step: Step,
    /// The memory, as `EPISODE#m_NUMBER`. Empty for a report.
    pub(crate) place: String,
}

/// What can happen to a memory in a conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    /// Muninn offered it by itself.
    Offered,
    /// The agent looked it up.
    Found,
    /// The agent used it.
    Used,
    /// The agent said what it used, so it did not use the rest.
    Reported,
}

/// What happened in each conversation of a space, oldest first.
pub(crate) fn shown(space: &Space) -> Result<Vec<Vec<Shown>>> {
    let folder = space.path().join("recall");
    let mut all = Vec::new();
    if !folder.is_dir() {
        return Ok(all);
    }
    for entry in std::fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let path = entry.map_err(Error::io(&folder))?.path();
        if path.extension().is_some_and(|e| e == "md") {
            all.push(file::read(&path)?.lines().filter_map(step).collect());
        }
    }
    Ok(all)
}

fn step(line: &str) -> Option<Shown> {
    let mut words = line.strip_prefix("- ")?.split(' ');
    let at = Timestamp::parse(words.next()?)?;
    let step = match words.next()? {
        "automatic" => Step::Offered,
        "search" => Step::Found,
        "used" => Step::Used,
        "reported" => Step::Reported,
        _ => return None,
    };
    let place = words.next().unwrap_or_default().to_owned();
    Some(Shown { at, step, place })
}
