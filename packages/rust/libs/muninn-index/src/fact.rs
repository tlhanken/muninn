//! Finds facts, and what was said that they rest on.

use muninn_format::{Folder, Labels, Statement};
use muninn_qmd::file_name;
use muninn_rank::terms;
use muninn_store::{Home, Locked, Result, Visit};
use muninn_vocab::{Confidence, Flag, Level, Trust};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};

use crate::access::{Access, Table, access};
use crate::meaning::digest;
use crate::{Index, Mode, sql};

/// How many letters may be offered about the people present.
const PROFILE: usize = 1600;

/// How the index writes that a fact is pinned. Every other kept one is 1.
const PINNED: u8 = 2;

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
    /// Whether every conversation starts with it, room or not.
    pub pinned: bool,
    /// The day it was last heard or confirmed.
    pub confirmed: String,
    /// The entries it rests on, as `EPISODE#m_NUMBER`.
    pub evidence: Vec<String>,
}

impl FactHit {
    /// What tells it apart from every other fact.
    pub(crate) fn key(&self) -> String {
        format!("{}:{}", self.path, self.id)
    }
}

impl Index<'_> {
    /// Facts that share words with the question.
    pub(crate) fn facts(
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
    pub(crate) fn profile(&self, home: &Locked<'_>, visit: &Visit) -> Result<Vec<FactHit>> {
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

    /// One fact, if this conversation may see it.
    pub(crate) fn fact(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        id: i64,
        mode: Mode,
    ) -> Result<Option<FactHit>> {
        let one = ("entry.id = ?", vec![Value::Integer(id)]);
        Ok(self
            .select(home, visit, mode, "", one, "entry.at", 1)?
            .pop())
    }

    /// Where the facts come from that replaced what an entry says, as far as
    /// this conversation may see them.
    pub(crate) fn newer(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        place: &str,
        mode: Mode,
    ) -> Result<Vec<String>> {
        let by = "entry.name IN (
            WITH RECURSIVE newer (name) AS (
              SELECT by FROM replaced WHERE entry = ?
              UNION SELECT by FROM replaced JOIN newer USING (name))
            SELECT name FROM newer)";
        let by = (by, vec![Value::Text(place.to_owned())]);
        let facts = self.select(home, visit, mode, "", by, "entry.at DESC", 5)?;
        Ok(facts.into_iter().flat_map(|fact| fact.evidence).collect())
    }

    /// Selects facts that this conversation may see. The table is called
    /// `entry` here, so that the one access rule fits facts too.
    #[expect(clippy::too_many_arguments, reason = "the parts of one query")]
    pub fn select(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        mode: Mode,
        join: &str,
        (condition, mut values): (&str, Vec<Value>),
        order: &str,
        limit: usize,
    ) -> Result<Vec<FactHit>> {
        let access = access(home, visit, Table::Facts, mode)?;
        values.extend(access.values);
        values.push(Value::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
        let query = format!(
            "SELECT entry.id, entry.name, entry.space, entry.path, entry.line, entry.title,
                    entry.text, entry.since, entry.until, entry.conf, entry.level, entry.trust,
                    entry.keep, entry.confirmed
             FROM fact AS entry {join}
             WHERE {condition} AND {} ORDER BY {order}, entry.id LIMIT ?",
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
        confidence: Confidence::numbered(conf, Confidence::Low),
        level: Level::numbered(level, Level::KeepLocal),
        trust: Trust::numbered(trust, Trust::Untrusted),
        pinned: row.get::<_, u8>(12)? == PINNED,
        confirmed: row.get(13)?,
        evidence: Vec::new(),
    };
    Ok((row.get(0)?, hit))
}

/// Reads every page again.
pub(crate) fn rebuild(connection: &Connection, home: &Home) -> Result<()> {
    connection
        .execute_batch(
            "DELETE FROM fact; DELETE FROM evidence; DELETE FROM fact_words;
             DELETE FROM replaced;",
        )
        .map_err(sql)?;
    for space in home.spaces()? {
        // A page that cannot be read must not stop the search.
        let Ok(pages) = space.pages() else { continue };
        let folder = Folder::new(pages.into_iter().map(|(n, p)| (format!("{n}.md"), p)));
        for statement in folder.statements() {
            add(connection, space.name(), &statement)?;
        }
    }
    Ok(())
}

/// The entries that something rests on.
struct Ground {
    /// Their rows and places.
    entries: Vec<(i64, String)>,
    /// When the first of their conversations began.
    at: i64,
    /// The strictest level.
    level: Level,
}

impl Ground {
    fn find(connection: &Connection, space: &str, labels: &Labels) -> Result<Self> {
        let mut ground = Self {
            entries: Vec::new(),
            at: 0,
            level: labels.level(),
        };
        for place in &labels.ev {
            let found = place.split_once("#m_").map(|(episode, number)| {
                connection
                    .query_row(
                        "SELECT id, level, (SELECT min(at) FROM entry WHERE episode = ?1)
                         FROM entry WHERE episode = ?1 AND number = ?2 AND space = ?3",
                        params![episode, number, space],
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
            ground.at = if ground.entries.is_empty() {
                start
            } else {
                start.min(ground.at)
            };
            let said = Level::numbered(said, Level::KeepLocal);
            ground.level = ground.level.max(said);
            ground.entries.push((entry, place.clone()));
        }
        Ok(ground)
    }
}

impl Index<'_> {
    /// Where something was said that stands on a page, and how strict it is.
    /// `None` when the condition from [`access`] does not allow it. This is for
    /// what was replaced, which no search finds.
    pub fn sources(
        &self,
        access: &Access,
        space: &str,
        labels: &Labels,
    ) -> Result<Option<(Vec<String>, Level)>> {
        let ground = Ground::find(&self.connection, space, labels)?;
        if ground.entries.is_empty() {
            return Ok(None);
        }
        let mut values = vec![
            Value::Text(space.to_owned()),
            Value::Integer(ground.level as i64),
            Value::Integer(ground.at),
        ];
        values.extend(access.values.iter().cloned());
        let query = format!(
            "SELECT EXISTS (SELECT 1 FROM (SELECT ? AS space, ? AS level, ? AS at) AS entry
             WHERE {})",
            access.condition
        );
        let allowed = self
            .connection
            .query_row(&query, params_from_iter(values), |row| {
                row.get::<_, bool>(0)
            });
        let places = ground.entries.into_iter().map(|(_, place)| place).collect();
        Ok(allowed.map_err(sql)?.then_some((places, ground.level)))
    }
}

fn add(connection: &Connection, space: &str, statement: &Statement) -> Result<()> {
    let (id, labels) = (&statement.id, &statement.labels);
    if labels.flag == Some(Flag::Suppressed) {
        return Ok(());
    }
    if let Some(by) = &labels.replaced_by {
        for entry in &labels.ev {
            let insert = "INSERT INTO replaced (entry, name, by) VALUES (?1, ?2, ?3)";
            let values = params![entry, id, by];
            connection.execute(insert, values).map_err(sql)?;
        }
        return Ok(());
    }
    let ground = Ground::find(connection, space, labels)?;
    if ground.entries.is_empty() {
        return Ok(());
    }
    let (title, text) = (&statement.names[0], &statement.text);
    let path = format!("spaces/{space}/pages/{}", statement.page);
    let insert = "INSERT INTO fact
        (path, space, line, name, about, title, text, since, until, conf, at, level, trust, digest,
         doc, names, target, keep, confirmed)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19)";
    let values = params![
        path,
        space,
        i64::try_from(statement.line).unwrap_or(i64::MAX),
        id,
        statement.about,
        title,
        text,
        labels.since.map(|d| d.to_string()),
        labels.until.map(|d| d.to_string()),
        labels.conf as i64,
        ground.at,
        ground.level as i64,
        labels.trust() as i64,
        digest(&format!("{title}: {text}")),
        file_name(&format!("{path}:{id}")),
        statement.names.join("\n").to_lowercase(),
        statement.target,
        labels.keep.map_or(0, |keep| 1 + keep as i64),
        labels.seen.unwrap_or(labels.learned).to_string(),
    ];
    connection.execute(insert, values).map_err(sql)?;
    let fact = connection.last_insert_rowid();
    let words = format!("{title} {} {text}", statement.names[1..].join(" "));
    let insert = "INSERT INTO fact_words (rowid, text) VALUES (?1, ?2)";
    connection
        .execute(insert, params![fact, words])
        .map_err(sql)?;
    for (entry, _) in ground.entries {
        let insert = "INSERT INTO evidence (fact, entry) VALUES (?1, ?2)";
        connection.execute(insert, [fact, entry]).map_err(sql)?;
    }
    Ok(())
}
