//! Finds facts, and what was said that they rest on.

use std::collections::BTreeMap;

use muninn_format::{Folder, Labels, Page, Resolution};
use muninn_store::{Home, Locked, Recalled, Result, Visit, log_recall};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Flag, Level, Trust};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};

use crate::access::access;
use crate::query::{recalled, terms};
use crate::{Hit, Index, Mode, sql};

/// How many letters may be offered about the people present.
const PROFILE: usize = 1600;
/// How strongly the first results count when two lists are joined. This is the
/// usual value for the method, reciprocal rank fusion.
const EVEN: usize = 60;

/// A fact or relation that was found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactHit {
    /// Its ID.
    pub id: String,
    /// The space it is in.
    pub space: String,
    /// The file, relative to the home.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// The title of its page.
    pub about: String,
    /// What it says.
    pub text: String,
    /// When it became true, as written.
    pub since: Option<String>,
    /// When it stops being true, as written.
    pub until: Option<String>,
    /// How sure it is.
    pub confidence: Confidence,
    /// Which models may read it.
    pub level: Level,
    /// Whether it is trusted.
    pub trust: Trust,
    /// The entries it rests on, as `EPISODE#m_NUMBER`.
    pub evidence: Vec<String>,
}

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

impl Index {
    /// Finds facts and entries together, and records what was shown. An entry
    /// that a matching fact rests on is found even when it uses other words.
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
        let words = self.search(home, visit, question, limit * 4, mode)?;
        let mut facts = self.facts(home, visit, question, limit * 4, mode)?;
        found.entries = self.join(home, visit, &words, &facts, limit, mode)?;
        facts.truncate(limit);
        facts.retain(|fact| found.profile.iter().all(|known| known.id != fact.id));
        found.facts = facts;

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
        log_recall(home, visit, &shown, mode == Mode::Automatic, now)?;
        Ok(found)
    }

    fn facts(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
    ) -> Result<Vec<FactHit>> {
        let Some(terms) = terms(question) else {
            return Ok(Vec::new());
        };
        self.select(
            home,
            visit,
            mode,
            "JOIN fact_words ON fact_words.rowid = entry.id",
            ("fact_words MATCH ?", vec![Value::Text(terms)]),
            "bm25(fact_words), entry.conf DESC, entry.at DESC",
            limit,
        )
    }

    /// The surest and newest facts about each person present.
    fn profile(&self, home: &Locked<'_>, visit: &Visit) -> Result<Vec<FactHit>> {
        let ids: Vec<_> = visit
            .people
            .iter()
            .filter(|id| id.starts_with("p_"))
            .collect();
        let mut profile = Vec::new();
        for id in &ids {
            let about = ("entry.about = ?", vec![Value::Text((*id).clone())]);
            let order = "entry.conf DESC, entry.at DESC";
            let known = self.select(home, visit, Mode::Automatic, "", about, order, 40)?;
            let mut room = PROFILE / ids.len();
            for fact in known {
                let length = fact.text.chars().count();
                if length > room {
                    break;
                }
                room -= length;
                profile.push(fact);
            }
        }
        Ok(profile)
    }

    /// Selects facts that this conversation may see. The table is called
    /// `entry` here, so that the one access rule fits facts too.
    #[expect(clippy::too_many_arguments, reason = "the parts of one query")]
    fn select(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        mode: Mode,
        join: &str,
        (condition, mut values): (&str, Vec<Value>),
        order: &str,
        limit: usize,
    ) -> Result<Vec<FactHit>> {
        let access = access(home, visit)?;
        values.extend(access.values);
        let extra = if mode == Mode::Automatic {
            values.push(Value::Integer(Trust::Trusted as i64));
            values.push(Value::Text(visit.slug()));
            "AND entry.trust = ? AND NOT EXISTS (
               SELECT 1 FROM evidence JOIN entry AS said ON said.id = evidence.entry
               WHERE evidence.fact = entry.id AND said.session = ?)"
        } else {
            ""
        };
        values.push(Value::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
        let query = format!(
            "SELECT entry.id, entry.name, entry.space, entry.path, entry.line, entry.title,
                    entry.text, entry.since, entry.until, entry.conf, entry.level, entry.trust
             FROM fact AS entry {join}
             WHERE {condition} AND {} {extra} ORDER BY {order}, entry.id LIMIT ?",
            access.condition
        );
        let mut query = self.connection.prepare(&query).map_err(sql)?;
        let rows = query.query_map(params_from_iter(values), fact);
        let rows: rusqlite::Result<Vec<_>> = rows.map_err(sql)?.collect();
        let mut facts = Vec::new();
        for (id, mut fact) in rows.map_err(sql)? {
            let mut query = self
                .connection
                .prepare(
                    "SELECT episode || '#m_' || number FROM entry
                     JOIN evidence ON evidence.entry = entry.id WHERE evidence.fact = ?1
                     ORDER BY entry.at DESC, entry.id",
                )
                .map_err(sql)?;
            let evidence = query.query_map([id], |row| row.get(0)).map_err(sql)?;
            fact.evidence = evidence.collect::<rusqlite::Result<_>>().map_err(sql)?;
            facts.push(fact);
        }
        Ok(facts)
    }

    /// Joins entries found by their own words with those found through facts.
    fn join(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        words: &[Hit],
        facts: &[FactHit],
        limit: usize,
        mode: Mode,
    ) -> Result<Vec<Hit>> {
        let place = |hit: &Hit| format!("{}#m_{}", hit.episode, hit.number);
        // A place counts once for each list, at its best rank.
        let by_fact = facts.iter().enumerate();
        let by_fact =
            by_fact.flat_map(|(rank, f)| f.evidence.iter().map(move |e| (e.clone(), rank)));
        let mut best = BTreeMap::new();
        for (place, rank) in by_fact {
            best.entry(place).or_insert(rank);
        }
        // Whole numbers keep the order the same on every computer.
        let worth = |rank: usize| 1_000_000 / (EVEN + rank);
        let mut scores: BTreeMap<String, usize> = BTreeMap::new();
        for (rank, hit) in words.iter().enumerate() {
            *scores.entry(place(hit)).or_default() += worth(rank);
        }
        for (place, rank) in best {
            *scores.entry(place).or_default() += worth(rank);
        }
        let mut order: Vec<_> = scores.into_iter().collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut hits = Vec::new();
        for (wanted, _) in order {
            if hits.len() == limit {
                break;
            }
            let known = words.iter().find(|hit| place(hit) == wanted);
            match known {
                Some(hit) => hits.push(hit.clone()),
                None => hits.extend(self.entry(home, visit, &wanted, mode)?),
            }
        }
        Ok(hits)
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
        let trust = if mode == Mode::Automatic {
            Trust::Trusted
        } else {
            Trust::Untrusted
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

fn fact(row: &Row<'_>) -> rusqlite::Result<(i64, FactHit)> {
    let line: i64 = row.get(4)?;
    let (conf, level, trust): (u8, u8, u8) = (row.get(9)?, row.get(10)?, row.get(11)?);
    let hit = FactHit {
        id: row.get(1)?,
        space: row.get(2)?,
        path: row.get(3)?,
        line: usize::try_from(line).unwrap_or_default(),
        about: row.get(5)?,
        text: row.get(6)?,
        since: row.get(7)?,
        until: row.get(8)?,
        confidence: *Confidence::ALL
            .get(usize::from(conf))
            .unwrap_or(&Confidence::Low),
        level: *Level::ALL
            .get(usize::from(level))
            .unwrap_or(&Level::KeepLocal),
        trust: *Trust::ALL
            .get(usize::from(trust))
            .unwrap_or(&Trust::Untrusted),
        evidence: Vec::new(),
    };
    Ok((row.get(0)?, hit))
}

/// Reads every page again.
pub(crate) fn rebuild(connection: &Connection, home: &Home) -> Result<()> {
    connection
        .execute_batch("DELETE FROM fact; DELETE FROM evidence; DELETE FROM fact_words;")
        .map_err(sql)?;
    for space in home.spaces()? {
        // A page that cannot be read must not stop the search.
        let Ok(pages) = space.pages() else { continue };
        let folder = Folder::new(pages.into_iter().map(|(n, p)| (format!("{n}.md"), p)));
        for (file, page) in folder.pages() {
            let place = Place {
                path: format!("spaces/{}/pages/{file}", space.name()),
                space: space.name(),
                page,
            };
            for line in page.facts() {
                if let Ok(fact) = line.value {
                    let text = fact.statement();
                    place.add(connection, line.line, fact.id(), text, text, fact.labels())?;
                }
            }
            for line in page.relations() {
                if let Ok(relation) = line.value {
                    let target = match folder.resolve(relation.target()) {
                        Resolution::Page(found) => {
                            folder.page(found).and_then(|p| p.field("title"))
                        }
                        _ => None,
                    };
                    let target = target.unwrap_or_else(|| relation.target().to_owned());
                    let verb = relation.note().unwrap_or(relation.relation());
                    let verb = verb.replace('_', " ");
                    let title = page.field("title").unwrap_or_default();
                    let text = format!("{title} {verb} {target}");
                    let (id, labels) = (relation.id(), relation.labels());
                    place.add(connection, line.line, id, &text, &text, labels)?;
                }
            }
        }
    }
    Ok(())
}

struct Place<'a> {
    path: String,
    space: &'a str,
    page: &'a Page,
}

impl Place<'_> {
    fn add(
        &self,
        connection: &Connection,
        line: usize,
        id: &str,
        text: &str,
        words: &str,
        labels: &Labels,
    ) -> Result<()> {
        if labels.replaced_by.is_some() || labels.flag == Some(Flag::Suppressed) {
            return Ok(());
        }
        let mut evidence: Vec<i64> = Vec::new();
        let (mut at, mut level) = (0, labels.level());
        for place in &labels.ev {
            let found = place.split_once("#m_").map(|(episode, number)| {
                connection
                    .query_row(
                        "SELECT id, level, (SELECT min(at) FROM entry WHERE episode = ?1)
                         FROM entry WHERE episode = ?1 AND number = ?2 AND space = ?3",
                        params![episode, number, self.space],
                        |row| Ok((row.get(0)?, row.get::<_, u8>(1)?, row.get::<_, i64>(2)?)),
                    )
                    .optional()
            });
            let Some((entry, said, start)) = found.transpose().map_err(sql)?.flatten() else {
                // What cannot be traced back is not shown.
                continue;
            };
            // The model saw more of the conversation than the quote, so the
            // whole of it counts for someone who joined later.
            at = if evidence.is_empty() {
                start
            } else {
                start.min(at)
            };
            level = level.max(
                *Level::ALL
                    .get(usize::from(said))
                    .unwrap_or(&Level::KeepLocal),
            );
            evidence.push(entry);
        }
        if evidence.is_empty() {
            return Ok(());
        }
        let title = self.page.field("title").unwrap_or_default();
        let about = self.page.field("id").unwrap_or_default();
        let insert = "INSERT INTO fact
            (path, space, line, name, about, title, text, since, until, conf, at, level, trust)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)";
        let values = params![
            self.path,
            self.space,
            i64::try_from(line).unwrap_or(i64::MAX),
            id,
            about,
            title,
            text,
            labels.since.map(|d| d.to_string()),
            labels.until.map(|d| d.to_string()),
            labels.conf as i64,
            at,
            level as i64,
            labels.trust() as i64,
        ];
        connection.execute(insert, values).map_err(sql)?;
        let fact = connection.last_insert_rowid();
        let words = format!("{title} {} {words}", self.page.aliases().join(" "));
        let insert = "INSERT INTO fact_words (rowid, text) VALUES (?1, ?2)";
        connection
            .execute(insert, params![fact, words])
            .map_err(sql)?;
        for entry in evidence {
            let insert = "INSERT INTO evidence (fact, entry) VALUES (?1, ?2)";
            connection.execute(insert, [fact, entry]).map_err(sql)?;
        }
        Ok(())
    }
}
