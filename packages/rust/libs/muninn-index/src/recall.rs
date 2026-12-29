//! Joins everything that was found for one question.

use std::collections::BTreeMap;

use muninn_store::{Locked, Recalled, Result, Visit, log_recall};
use muninn_transcript::Timestamp;
use muninn_vocab::Trust;
use rusqlite::types::Value;

use crate::access::access;
use crate::query::recalled;
use crate::{FactHit, Hit, Index, Mode};

/// How strongly the first results count when lists are joined. This is the
/// usual value for the method, reciprocal rank fusion.
const EVEN: usize = 60;

/// Everything found for one question.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// What is known about the people present. Only offered automatically.
    pub profile: Vec<FactHit>,
    /// Facts that match the question.
    pub facts: Vec<FactHit>,
    /// What was said, best first.
    pub entries: Vec<Hit>,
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
        let mut found = Found::default();
        if mode == Mode::Automatic {
            found.profile = self.profile(home, visit)?;
        }
        let many = limit * 4;
        let words = self.search(home, visit, question, many, mode)?;
        let alike = self.alike(home, visit, question, many, mode)?;

        let by_words = self.facts(home, visit, question, many, mode)?;
        let mut facts = BTreeMap::new();
        for fact in &by_words {
            facts.insert(fact.key(), fact.clone());
        }
        let mut by_meaning = Vec::new();
        for id in alike.facts {
            if let Some(fact) = self.fact(home, visit, id, mode)? {
                by_meaning.push(fact.key());
                facts.insert(fact.key(), fact);
            }
        }
        let by_words = by_words.iter().map(FactHit::key).collect();
        let order = join(&[by_words, by_meaning]);
        let mut facts: Vec<_> = order.iter().filter_map(|key| facts.remove(key)).collect();

        let place = |hit: &Hit| format!("{}#m_{}", hit.episode, hit.number);
        let evidence = facts.iter().flat_map(|fact| fact.evidence.clone());
        let lists = [
            words.iter().map(place).collect(),
            alike.entries,
            evidence.collect(),
        ];
        for wanted in join(&lists) {
            if found.entries.len() == limit {
                break;
            }
            match words.iter().find(|hit| place(hit) == wanted) {
                Some(hit) => found.entries.push(hit.clone()),
                None => found
                    .entries
                    .extend(self.entry(home, visit, &wanted, mode)?),
            }
        }
        facts.truncate(limit);
        facts.retain(|fact| found.profile.iter().all(|known| known.id != fact.id));
        found.facts = facts;
        log(home, visit, &found, mode, now)?;
        Ok(found)
    }

    /// One entry, if this conversation may see it.
    fn entry(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        place: &str,
        mode: Mode,
    ) -> Result<Option<Hit>> {
        let Some((episode, number)) = place.split_once("#m_") else {
            return Ok(None);
        };
        let access = access(home, visit)?;
        let mut values = vec![
            Value::Text(episode.to_owned()),
            Value::Integer(number.parse().unwrap_or(-1)),
        ];
        values.extend(access.values);
        let trust = match mode {
            Mode::Automatic => Trust::Trusted,
            Mode::Search => Trust::Untrusted,
        };
        values.push(Value::Integer(trust as i64));
        let query = format!(
            "SELECT entry.space, entry.path, entry.line, entry.episode, entry.number FROM entry
             WHERE entry.episode = ? AND entry.number = ? AND {} AND entry.trust >= ?",
            access.condition
        );
        Ok(self.read(home, &query, values)?.pop())
    }
}

/// Joins lists, best first. What stands high in several lists comes first.
fn join(lists: &[Vec<String>]) -> Vec<String> {
    let mut scores: BTreeMap<&str, usize> = BTreeMap::new();
    for list in lists {
        // A name counts once for each list, at its best rank.
        let mut best = BTreeMap::new();
        for (rank, name) in list.iter().enumerate() {
            best.entry(name.as_str()).or_insert(rank);
        }
        for (name, rank) in best {
            // Whole numbers keep the order the same on every computer.
            *scores.entry(name).or_default() += 1_000_000 / (EVEN + rank);
        }
    }
    let mut order: Vec<_> = scores.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    order.into_iter().map(|(name, _)| name.to_owned()).collect()
}

fn log(home: &Locked<'_>, visit: &Visit, found: &Found, mode: Mode, now: Timestamp) -> Result<()> {
    let mut shown: Vec<_> = found.entries.iter().map(recalled).collect();
    for fact in found.profile.iter().chain(&found.facts) {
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
