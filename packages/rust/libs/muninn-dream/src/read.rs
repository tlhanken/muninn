//! Shows the log to someone, as far as they may see what it is about.
//!
//! Every ID is looked up again under the one rule for who may see what.
//! Whatever they may not see, or is gone by now, is left out without a hint.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use muninn_disk::file;
use muninn_index::{FactHit, Index, Mode, Table, access, sql};
use muninn_librarian::{State, proposals_in};
use muninn_skill::{Shelf, Side};
use muninn_store::{Error, Home, Locked, Result, Space, Visit};
use muninn_transcript::Timestamp;
use muninn_vocab::Level;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use crate::log::{Asked, Item, Record, parse};
use crate::marks;

/// A proposal, as far as someone may see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposed {
    /// What it asks.
    pub question: String,
    /// What became of it.
    pub state: State,
}

/// One thing that a dream did, with what it is about.
#[derive(Clone, Debug)]
pub enum Seen {
    /// A conversation that was filed. How many facts were known already and
    /// how many were refused is for those who may see all of them.
    Filed(String, Option<(usize, usize)>),
    /// A new fact.
    Fact(Box<FactHit>),
    /// A proposal.
    Proposal(String, Proposed),
    /// Anything else, as it was written down.
    Other(Item),
}

/// What one dream did in one space, as far as someone may see it.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The space.
    pub space: String,
    /// When the dream began.
    pub at: Timestamp,
    /// The model and what it took, for those who may see all that it read.
    pub asked: Option<Asked>,
    /// What was done and left.
    pub items: Vec<Seen>,
}

/// When the last dream began, and how it ended.
pub fn last(home: &Home) -> Result<Option<(Timestamp, String)>> {
    let path = marks(home);
    if !path.exists() {
        return Ok(None);
    }
    let text = file::read(&path)?;
    let line = |line: &str| {
        let (at, word) = line.strip_prefix("- ")?.split_once(' ')?;
        Some((Timestamp::parse(at)?, word.to_owned()))
    };
    Ok(text.lines().rev().find_map(line))
}

/// The latest dreams, newest first.
pub fn read(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    limit: usize,
) -> Result<Vec<Shown>> {
    let mut shown = Vec::new();
    if visit.people.is_empty() {
        return Ok(shown);
    }
    let mut eyes = None;
    for space in home.spaces()? {
        let Some(since) = space.readable_since(&visit.people) else {
            continue;
        };
        let eyes = match &mut eyes {
            Some(eyes) => eyes,
            none => none.insert(Eyes::new(index, home, visit)?),
        };
        let proposals = eyes.proposals(&space)?;
        let mut found = 0;
        for record in records(&space)? {
            if found == limit {
                break;
            }
            // Nobody can tell what a dream read that does not name its model.
            let asked = record.asked.as_ref();
            let strictest = asked.map_or(Level::KeepLocal, |asked| asked.clearance);
            let everything = since == Timestamp::from_unix(0) && strictest <= visit.clearance;
            if let Some(one) = eyes.look(&space, record, &proposals, everything) {
                shown.push(one);
                found += 1;
            }
        }
    }
    shown.sort_by(|a, b| (b.at, &a.space).cmp(&(a.at, &b.space)));
    shown.truncate(limit);
    Ok(shown)
}

/// Every dream in a space, newest first.
fn records(space: &Space) -> Result<Vec<Record>> {
    let folder = space.path().join("dreams");
    let mut records = Vec::new();
    if !folder.is_dir() {
        return Ok(records);
    }
    for entry in fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let path = entry.map_err(Error::io(&folder))?.path();
        if path.extension().is_some_and(|e| e == "md") {
            records.extend(parse(&file::read(&path)?));
        }
    }
    records.sort_by_key(|record| std::cmp::Reverse(record.at));
    Ok(records)
}

/// Everything that someone may see, by space and name.
struct Eyes<'a> {
    facts: BTreeMap<(String, String), FactHit>,
    pages: BTreeSet<(String, String)>,
    episodes: BTreeSet<(String, String)>,
    shelf: Shelf<'a>,
}

impl<'a> Eyes<'a> {
    fn new(index: &Index<'_>, home: &'a Locked<'a>, visit: &'a Visit) -> Result<Self> {
        let all = ("TRUE", Vec::<Value>::new());
        let facts = index.select(home, visit, Mode::Search, "", all, "entry.at", usize::MAX)?;
        let page = |fact: &FactHit| {
            let name = fact.path.rsplit('/').next()?.strip_suffix(".md")?;
            Some((fact.space.clone(), name.to_owned()))
        };
        let pages = facts.iter().filter_map(page).collect();
        let keyed = facts
            .into_iter()
            .map(|f| ((f.space.clone(), f.id.clone()), f));

        let access = access(home, visit, Table::Entries, Mode::Search)?;
        let query = format!(
            "SELECT DISTINCT entry.space, entry.episode FROM entry WHERE {}",
            access.condition
        );
        let mut query = index.connection().prepare(&query).map_err(sql)?;
        let rows = query.query_map(params_from_iter(access.values), |row| {
            Ok((row.get(0)?, row.get(1)?))
        });
        let episodes = rows.map_err(sql)?.collect::<rusqlite::Result<_>>();
        Ok(Self {
            facts: keyed.collect(),
            pages,
            episodes: episodes.map_err(sql)?,
            shelf: Shelf::new(home, visit, Side::Person),
        })
    }

    /// Proposals about pages that may both be seen. An accepted one has only
    /// one page left, and no longer says what the other was called.
    fn proposals(&self, space: &Space) -> Result<BTreeMap<String, Proposed>> {
        let sees = |page: String| self.pages.contains(&(space.name().to_owned(), page));
        let mut found = BTreeMap::new();
        for proposal in proposals_in(space)? {
            let accepted = proposal.state == State::Accepted;
            let question = if accepted {
                format!("Two pages are one now: {}", proposal.keep)
            } else {
                proposal.question
            };
            if sees(proposal.keep) && (accepted || sees(proposal.merge)) {
                let state = proposal.state;
                found.insert(proposal.id, Proposed { question, state });
            }
        }
        Ok(found)
    }

    fn sees_skill(&self, space: &Space, name: &str) -> bool {
        let skill = self.shelf.find(name);
        skill.is_ok_and(|skill| skill.space.name() == space.name())
    }

    /// What may be seen of a dream, or `None` when that is nothing.
    fn look(
        &self,
        space: &Space,
        record: Record,
        proposals: &BTreeMap<String, Proposed>,
        everything: bool,
    ) -> Option<Shown> {
        let key = |name: &str| (space.name().to_owned(), name.to_owned());
        let see = |item: Item| {
            let may = match &item {
                Item::New(id, _) => {
                    let fact = self.facts.get(&key(id))?;
                    return Some(Seen::Fact(Box::new(fact.clone())));
                }
                Item::Proposed(id) => {
                    // That a page was merged says that there was another.
                    let may = |p: &&Proposed| everything || p.state != State::Accepted;
                    let proposed = proposals.get(id).filter(may)?;
                    return Some(Seen::Proposal(id.clone(), proposed.clone()));
                }
                Item::Filed {
                    episode,
                    known,
                    refused,
                } => {
                    let may = self.episodes.contains(&key(episode));
                    let counts = everything.then_some((*known, *refused));
                    return may.then(|| Seen::Filed(episode.clone(), counts));
                }
                Item::Left(episode, _) => self.episodes.contains(&key(episode)),
                Item::SummedUp(period) => self.pages.contains(&key(period)),
                Item::PutAway(name) => self.sees_skill(space, name),
                Item::Merged([one, other], into) => {
                    let mut all = [one, other, into].into_iter();
                    all.all(|name| self.sees_skill(space, name))
                }
                Item::LeftPeriod(..)
                | Item::LeftPairs(_)
                | Item::LeftSkills(_)
                | Item::Asked(_) => everything,
            };
            may.then_some(Seen::Other(item))
        };
        let items: Vec<_> = record.items.into_iter().filter_map(see).collect();
        let asked = record.asked.filter(|_| everything);
        (!items.is_empty() || asked.is_some()).then(|| Shown {
            space: space.name().to_owned(),
            at: record.at,
            asked,
            items,
        })
    }
}
