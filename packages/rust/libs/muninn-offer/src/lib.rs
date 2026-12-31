//! Learns from use which memories are worth offering.
//!
//! An agent can say which of the memories it was offered it used. What was
//! used comes up sooner, and what was offered again and again without being
//! used comes up later. Both are worked out from the record in the files.

mod kept;
mod record;

use std::collections::{BTreeMap, BTreeSet};

use muninn_index::{FactHit, Found, Index, Item, Mode, Work, log};
use muninn_store::{Locked, Result, Visit};
use muninn_transcript::Timestamp;

pub use kept::{Kept, kept};

use record::{Shown, Step, log_used, shown};

const DAY: f64 = 86_400.0;
/// What is left of a memory's weight each time it is not used.
const HABIT: f64 = 0.8;
/// Below this weight a recommendation is left out. It takes five times.
const LEAST: f64 = 0.35;

/// How often a memory was used, and passed over since.
#[derive(Clone, Debug, Default, PartialEq)]
struct Habit {
    uses: Vec<Timestamp>,
    ignored: u8,
}

impl Habit {
    /// 1 for a memory that nothing is known about. Recent and frequent use
    /// counts most, as in the base-level equation of ACT-R.
    fn weight(&self, now: Timestamp) -> f64 {
        let activation = self.uses.iter().map(|at| {
            let seconds = u32::try_from(now.unix() - at.unix()).unwrap_or(0);
            (f64::from(seconds) / DAY).max(1.0).powf(-0.5)
        });
        let boost = 1.0 + 0.25 * activation.sum::<f64>().ln_1p();
        HABIT.powi(i32::from(self.ignored)) * boost
    }
}

/// What these people's conversations did with the memories they were offered.
#[derive(Debug, Default)]
struct Habits(BTreeMap<String, Habit>);

impl Habits {
    fn read(home: &Locked<'_>, visit: &Visit) -> Result<Self> {
        let mut habits = Self::default();
        let mut talks = Vec::new();
        for space in home.spaces()? {
            if !visit.people.is_empty() && space.readable_since(&visit.people).is_some() {
                talks.extend(shown(&space)?);
            }
        }
        // Each conversation counts at the time it ended.
        talks.sort_by_key(|talk| talk.last().map(|shown| shown.at));
        for talk in &talks {
            habits.add(talk);
        }
        Ok(habits)
    }

    /// Only a conversation that reports what it used says anything about the
    /// rest. Most programs never do.
    fn add(&mut self, talk: &[Shown]) {
        let mut offered = BTreeSet::new();
        for shown in talk {
            match shown.step {
                Step::Offered => {
                    offered.insert(&shown.place);
                }
                Step::Found => {}
                Step::Used => {
                    offered.remove(&shown.place);
                    let habit = self.0.entry(shown.place.clone()).or_default();
                    habit.uses.push(shown.at);
                    habit.ignored = 0;
                }
                Step::Reported => {
                    for place in std::mem::take(&mut offered) {
                        let habit = self.0.entry(place.clone()).or_default();
                        habit.ignored = habit.ignored.saturating_add(1);
                    }
                }
            }
        }
    }

    /// The best weight of the entries that something rests on.
    fn weight<'p>(&self, places: impl IntoIterator<Item = &'p String>, now: Timestamp) -> f64 {
        let known = places.into_iter().map(|place| {
            let habit = self.0.get(place);
            habit.map_or(1.0, |habit| habit.weight(now))
        });
        known.reduce(f64::max).unwrap_or(1.0)
    }

    fn fact(&self, fact: &FactHit, now: Timestamp) -> f64 {
        self.weight(&fact.evidence, now)
    }

    fn item(&self, item: &Item, now: Timestamp) -> f64 {
        match item {
            Item::Fact(fact) => self.fact(fact, now),
            Item::Entry(_) => self.weight([&item.id()], now),
        }
    }
}

/// What to offer for some work. Nothing is recorded.
pub fn preview(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    work: &Work<'_>,
    now: Timestamp,
) -> Result<Found> {
    let habits = Habits::read(home, visit)?;
    if habits.0.is_empty() {
        return index.preview(home, visit, work);
    }
    // Something else may take the place of what nobody uses.
    let more = Work {
        limit: work.limit * 2,
        ..work.clone()
    };
    let mut found = index.preview(home, visit, &more)?;
    found.facts = reorder(found.facts, |fact| habits.fact(fact, now));
    found.facts.truncate(work.limit);
    let place = |hit: &muninn_index::Hit| Item::Entry(hit.clone());
    found.entries = reorder(found.entries, |hit| habits.item(&place(hit), now));
    found.entries.truncate(work.limit);
    let weight = |item: &Item| habits.item(item, now);
    found.recommended = reorder(found.recommended, |one| weight(&one.item));
    found.recommended.retain(|one| weight(&one.item) >= LEAST);
    Ok(found)
}

/// The same, and records what the agent is about to see.
pub fn offer(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    work: &Work<'_>,
    now: Timestamp,
) -> Result<Found> {
    let found = preview(index, home, visit, work, now)?;
    log(home, visit, &found, Mode::Automatic, now)?;
    Ok(found)
}

/// Records which memories an agent used, by the IDs it was shown. Returns how
/// many entries that were.
pub fn used(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    ids: &[String],
    now: Timestamp,
) -> Result<usize> {
    let mut places = Vec::new();
    for id in ids {
        if id.contains("#m_") {
            places.push(id.clone());
            continue;
        }
        let named = ("entry.name = ?", vec![id.clone().into()]);
        let facts = index.select(home, visit, Mode::Search, "", named, "entry.path", 5)?;
        places.extend(facts.into_iter().flat_map(|fact| fact.evidence));
    }
    log_used(home, visit, &places, now)
}

/// Weighs a list that is in order already. Being first counts for less than
/// being used, and equal weights change nothing.
fn reorder<T>(list: Vec<T>, weight: impl Fn(&T) -> f64) -> Vec<T> {
    let mut rank = 4.0;
    let mut scored: Vec<_> = list
        .into_iter()
        .map(|one| {
            let score = weight(&one) / rank;
            rank += 1.0;
            (score, one)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, one)| one).collect()
}
