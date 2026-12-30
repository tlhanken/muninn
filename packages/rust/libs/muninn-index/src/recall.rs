//! Joins everything that was found for one question.

use std::collections::{BTreeMap, BTreeSet};

use muninn_rank::join;
use muninn_store::{Locked, Recalled, Result, Visit, log_recall};
use muninn_transcript::Timestamp;
use rusqlite::types::Value;

use crate::access::{Table, access};
use crate::query::recalled;
use crate::recommend::{Item, Recommended};
use crate::{Engine, FactHit, Hit, Index, Mode};

/// Everything found for one question.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// What is known about the people present. Only offered automatically.
    pub profile: Vec<FactHit>,
    /// Facts that match the question.
    pub facts: Vec<FactHit>,
    /// What was said, best first.
    pub entries: Vec<Hit>,
    /// What else may help with the work, best first. Only offered
    /// automatically, and only to someone who says what the work is.
    pub recommended: Vec<Recommended>,
    /// Which entry replaced which, as places: the newer one first.
    pub replaced: Vec<(String, String)>,
}

impl Index<'_> {
    /// Finds facts and entries by their words and, when the index has a model
    /// for it, by their meaning. Records what was shown. An entry that a
    /// matching fact rests on is found even when it uses other words.
    pub fn recall(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
        now: Timestamp,
    ) -> Result<Found> {
        let found = self.gather(home, visit, question, limit, mode, &BTreeSet::new())?;
        found.log(home, visit, mode, now)?;
        Ok(found)
    }

    /// What was said right before an entry, as far as this conversation may see.
    pub fn lead_up(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        hit: &Hit,
        many: u32,
        mode: Mode,
    ) -> Result<Vec<Hit>> {
        let places = (hit.number.saturating_sub(many)..hit.number)
            .map(|number| format!("{}#m_{number}", hit.episode));
        places
            .filter_map(|place| self.entry(home, visit, &place, mode).transpose())
            .collect()
    }

    /// Finds what fits and was not seen yet. [`Found::log`] is up to the caller.
    pub fn gather(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
        seen: &BTreeSet<String>,
    ) -> Result<Found> {
        let mut found = Found::default();
        if mode == Mode::Automatic {
            found.profile = self.profile(home, visit)?;
        }
        let many = limit * 4 + seen.len();
        // QMD searches words too, so the index's own search would only add
        // what shares a word by chance.
        let (words, by_words) = if matches!(self.engine, Engine::Qmd(_)) {
            (Vec::new(), Vec::new())
        } else {
            (
                self.search(home, visit, question, many, mode)?,
                self.facts(home, visit, question, many, mode)?,
            )
        };
        let alike = self.alike(home, visit, question, many, mode)?;
        let mut facts = self.rank_facts(home, visit, by_words, alike.facts, mode)?;
        let evidence = facts.iter().flat_map(|fact| fact.evidence.clone());
        let mut lists = vec![words.iter().map(Hit::place).collect(), evidence.collect()];
        lists.extend(alike.entries);
        // What replaced something comes right before it.
        let mut wanted = Vec::new();
        for place in join(&lists).into_iter().take(many) {
            for newer in self.newer(home, visit, &place, mode)? {
                found.replaced.push((newer.clone(), place.clone()));
                wanted.push(newer);
            }
            wanted.push(place);
        }
        let mut done = seen.clone();
        for place in wanted {
            if !done.insert(place.clone()) {
                continue;
            }
            if found.entries.len() == limit {
                break;
            }
            let hit = match words.iter().find(|hit| hit.place() == place) {
                Some(hit) => Some(hit.clone()),
                None => self.entry(home, visit, &place, mode)?,
            };
            found.entries.extend(hit);
        }
        facts.retain(|fact| found.profile.iter().all(|known| known.id != fact.id));
        facts.retain(|fact| !seen.contains(&fact.id));
        facts.truncate(limit);
        found.profile.retain(|fact| !seen.contains(&fact.id));
        found.facts = facts;
        Ok(found)
    }

    /// Joins facts found by their words with those found in other ways.
    fn rank_facts(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        by_words: Vec<FactHit>,
        others: Vec<Vec<i64>>,
        mode: Mode,
    ) -> Result<Vec<FactHit>> {
        let mut lists = vec![by_words.iter().map(FactHit::key).collect()];
        let keyed = by_words.into_iter().map(|fact| (fact.key(), fact));
        let mut facts: BTreeMap<_, _> = keyed.collect();
        for ids in others {
            let mut list = Vec::new();
            for id in ids {
                if let Some(fact) = self.fact(home, visit, id, mode)? {
                    list.push(fact.key());
                    facts.insert(fact.key(), fact);
                }
            }
            lists.push(list);
        }
        let order = join(&lists);
        Ok(order.iter().filter_map(|key| facts.remove(key)).collect())
    }

    /// One entry, if this conversation may see it.
    pub(crate) fn entry(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        place: &str,
        mode: Mode,
    ) -> Result<Option<Hit>> {
        let Some((episode, number)) = place.split_once("#m_") else {
            return Ok(None);
        };
        let access = access(home, visit, Table::Entries, mode)?;
        let mut values = vec![
            Value::Text(episode.to_owned()),
            Value::Integer(number.parse().unwrap_or(-1)),
        ];
        values.extend(access.values);
        let query = format!(
            "SELECT entry.space, entry.path, entry.line, entry.episode, entry.number FROM entry
             WHERE entry.episode = ? AND entry.number = ? AND {}",
            access.condition
        );
        Ok(self.read(home, &query, values)?.pop())
    }
}

impl Found {
    /// Records what was shown.
    pub fn log(&self, home: &Locked<'_>, visit: &Visit, mode: Mode, now: Timestamp) -> Result<()> {
        let mut shown: Vec<_> = self.entries.iter().map(recalled).collect();
        let mut facts: Vec<_> = self.profile.iter().chain(&self.facts).collect();
        for recommended in &self.recommended {
            match &recommended.item {
                Item::Entry(hit) => shown.push(recalled(hit)),
                Item::Fact(fact) => facts.push(fact),
            }
        }
        for fact in facts {
            shown.extend(fact.evidence.iter().filter_map(|place| {
                let (episode, number) = place.split_once("#m_")?;
                Some(Recalled {
                    space: fact.space.clone(),
                    episode: episode.to_owned(),
                    number: number.parse().ok()?,
                    level: fact.level,
                    trust: fact.trust,
                })
            }));
        }
        log_recall(home, visit, &shown, mode == Mode::Automatic, now)
    }
}
