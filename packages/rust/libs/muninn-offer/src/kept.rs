//! The facts that every conversation starts with.

use muninn_index::{FactHit, Index, Mode};
use muninn_store::{Locked, Result, Visit};
use muninn_vocab::Trust;

/// How many bytes may be offered.
const ROOM: usize = 1200;
/// More than ever fit.
const MOST: usize = 1000;
const ORDER: &str = "entry.keep DESC, entry.confirmed DESC, entry.at DESC";

/// What was kept about the people present.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Kept {
    /// What a conversation starts with. Pinned facts come first, and then
    /// what was confirmed last.
    pub facts: Vec<FactHit>,
    /// What does not fit. It is still found like any other fact.
    pub left_out: Vec<FactHit>,
    /// What waits until a person confirms it.
    pub waiting: Vec<FactHit>,
}

/// Works out the list from the pages, for these people and this model. A fact
/// from the conversation that goes on belongs to it too, because the
/// conversation may have been taken up again.
pub fn kept(index: &Index<'_>, home: &Locked<'_>, visit: &Visit) -> Result<Kept> {
    let people: Vec<_> = visit
        .people
        .iter()
        .filter(|p| p.starts_with("p_"))
        .collect();
    let mut kept = Kept::default();
    if people.is_empty() {
        return Ok(kept);
    }
    let marks = vec!["?"; people.len()].join(", ");
    // Asked for one by one, so that what waits never takes the place of what
    // is trusted.
    let about = format!("entry.keep > 0 AND entry.about IN ({marks}) AND entry.trust = ?");
    let select = |trust: Trust| {
        let mut values: Vec<_> = people.iter().map(|p| (*p).clone().into()).collect();
        values.push((trust as i64).into());
        index.select(home, visit, Mode::Search, "", (&about, values), ORDER, MOST)
    };
    kept.waiting = select(Trust::Untrusted)?;
    let mut room = ROOM;
    for fact in select(Trust::Trusted)? {
        let size = fact.about.len() + fact.text.len();
        if size <= room {
            room -= size;
            kept.facts.push(fact);
        } else {
            kept.left_out.push(fact);
        }
    }
    Ok(kept)
}
