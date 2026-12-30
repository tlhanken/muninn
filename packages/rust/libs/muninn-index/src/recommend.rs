//! Offers what may help with the work, beyond what fits the question's words.
//!
//! No model judges here. Each rule is simple enough to say in a few words why
//! something was offered, and all of them look only at what the conversation
//! may see anyway.

use std::collections::{BTreeMap, BTreeSet};

use muninn_rank::{content_words, plain};
use muninn_store::{Locked, Result, Visit};
use muninn_transcript::Timestamp;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use crate::access::{Table, access};
use crate::recall::log;
use crate::{FactHit, Found, Hit, Index, Mode, sql};

/// The most that is recommended at once.
const MOST: usize = 5;
/// Folder names that say nothing about the project.
const VAGUE: &[&str] = &[
    "app",
    "build",
    "code",
    "dev",
    "home",
    "main",
    "project",
    "repo",
    "src",
    "test",
    "tmp",
    "work",
    "workspace",
];

/// What somebody is working on.
#[derive(Clone, Debug, Default)]
pub struct Work<'a> {
    /// What the person asks for now.
    pub question: &'a str,
    /// How many facts and entries may fit the question.
    pub limit: usize,
    /// What the person asked for before, newest last.
    pub earlier: &'a [String],
    /// The name of the project.
    pub project: Option<&'a str>,
    /// The IDs of what was offered already.
    pub seen: &'a [String],
}

impl Work<'_> {
    /// How many to look at, so that enough are left without those that were
    /// seen or that fit the question itself.
    fn many(&self) -> usize {
        MOST + 3 * self.limit + self.seen.len()
    }
}

/// Something that may help, and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recommended {
    /// The rule that found it, in a few words.
    pub why: String,
    /// What was found.
    pub item: Item,
}

/// A fact or an entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    /// Something that is known.
    Fact(FactHit),
    /// Something that was said.
    Entry(Hit),
}

impl Item {
    /// Its ID, as clients see it.
    pub fn id(&self) -> String {
        match self {
            Self::Fact(fact) => fact.id.clone(),
            Self::Entry(hit) => hit.place(),
        }
    }
}

/// A page that something visible is known about.
struct Known {
    title: String,
    names: String,
    /// The pages that its visible relations point to.
    targets: BTreeSet<String>,
}

impl Index<'_> {
    /// What Muninn offers by itself at the start of a turn: what fits the
    /// question, and what else may help with the work. Records what was shown.
    pub fn offer(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        work: &Work<'_>,
        now: Timestamp,
    ) -> Result<Found> {
        let found = self.preview(home, visit, work)?;
        log(home, visit, &found, Mode::Automatic, now)?;
        Ok(found)
    }

    /// The same without a record, for a person who wants to see what an agent
    /// would be offered.
    pub fn preview(&self, home: &Locked<'_>, visit: &Visit, work: &Work<'_>) -> Result<Found> {
        let mode = Mode::Automatic;
        let seen: BTreeSet<_> = work.seen.iter().cloned().collect();
        let mut found = self.gather(home, visit, work.question, work.limit, mode, &seen)?;

        let known = self.pages(home, visit)?;
        let project = work.project.map(plain).unwrap_or_default();
        let subjects = subjects(&known, visit, work, &project);
        let many = work.many();
        let mut about = Vec::new();
        for id in &subjects {
            if let Some(page) = known.get(*id) {
                let why = format!("about {}", page.title);
                about.extend(self.about(home, visit, id, why, many)?);
            }
        }
        let rules = vec![
            self.before(home, visit, work)?,
            about,
            self.linked(home, visit, &known, &subjects, many)?,
            self.mentions(home, visit, &project, many)?,
        ];

        let mut shown = seen;
        let facts = found.profile.iter().chain(&found.facts);
        shown.extend(facts.map(|fact| fact.id.clone()));
        shown.extend(found.entries.iter().map(Hit::place));
        found.recommended = in_turn(rules, shown);
        Ok(found)
    }

    /// What fits the question together with the ones before it. "Now do the
    /// other one" says nothing by itself.
    fn before(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        work: &Work<'_>,
    ) -> Result<Vec<Recommended>> {
        if work.earlier.is_empty() {
            return Ok(Vec::new());
        }
        let text = format!("{} {}", work.earlier.join(" "), work.question);
        let seen = work.seen.iter().cloned().collect();
        // Some of it fits the question alone too.
        let many = MOST + work.limit;
        let found = self.gather(home, visit, &text, many, Mode::Automatic, &seen)?;
        let facts = found.facts.into_iter().map(Item::Fact);
        let items = facts.chain(found.entries.into_iter().map(Item::Entry));
        let why = "fits what was asked before";
        Ok(items.map(|item| because(why, item)).collect())
    }

    /// The surest and newest facts on one page.
    fn about(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        id: &str,
        why: String,
        many: usize,
    ) -> Result<Vec<Recommended>> {
        let page = ("entry.about = ?", vec![Value::Text(id.to_owned())]);
        let order = "entry.conf DESC, entry.at DESC";
        let facts = self.select(home, visit, Mode::Automatic, "", page, order, many)?;
        let facts = facts.into_iter().map(Item::Fact);
        Ok(facts.map(|fact| because(&why, fact)).collect())
    }

    /// What is known about pages one link away, in either direction.
    fn linked(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        known: &BTreeMap<String, Known>,
        subjects: &BTreeSet<&String>,
        many: usize,
    ) -> Result<Vec<Recommended>> {
        let mut found = Vec::new();
        for (id, page) in known {
            if visit.people.contains(id) || subjects.contains(id) {
                continue;
            }
            let near = subjects.iter().find(|subject| {
                let back = known.get(**subject);
                page.targets.contains(**subject)
                    || back.is_some_and(|subject| subject.targets.contains(id))
            });
            if let Some(subject) = near.and_then(|subject| known.get(*subject)) {
                let why = format!("linked to {}", subject.title);
                let about = self.about(home, visit, id, why, many)?;
                found.extend(about.into_iter().enumerate());
            }
        }
        // The first fact of every page comes before the second of any.
        found.sort_by_key(|(rank, _)| *rank);
        Ok(found.into_iter().map(|(_, one)| one).collect())
    }

    /// The newest entries that name the project.
    fn mentions(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        project: &str,
        many: usize,
    ) -> Result<Vec<Recommended>> {
        let words = content_words(project);
        if project.len() < 3 || words.iter().all(|word| VAGUE.contains(&word.as_str())) {
            return Ok(Vec::new());
        }
        // The words one after another, as a name is written.
        let phrase = format!("\"{project}\"");
        let hits = self.matching(home, visit, phrase, many, Mode::Automatic)?;
        let why = format!("mentions {project}");
        let hits = hits.into_iter().map(Item::Entry);
        Ok(hits.map(|hit| because(&why, hit)).collect())
    }

    /// Every page with a fact that may be offered.
    fn pages(&self, home: &Locked<'_>, visit: &Visit) -> Result<BTreeMap<String, Known>> {
        let access = access(home, visit, Table::Facts, Mode::Automatic)?;
        let query = format!(
            "SELECT DISTINCT about, title, names, target FROM fact AS entry
             WHERE {}",
            access.condition
        );
        let mut query = self.connection.prepare(&query).map_err(sql)?;
        let rows = query.query_map(params_from_iter(access.values), |row| {
            let page: (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
            Ok((page, row.get::<_, Option<String>>(3)?))
        });
        let mut pages = BTreeMap::new();
        for row in rows.map_err(sql)? {
            let ((id, title, names), target) = row.map_err(sql)?;
            let page = pages.entry(id).or_insert_with(|| Known {
                title,
                names,
                targets: BTreeSet::new(),
            });
            page.targets.extend(target);
        }
        Ok(pages)
    }
}

/// The pages that the work is about: the project's own, and those that a
/// request names.
fn subjects<'a>(
    known: &'a BTreeMap<String, Known>,
    visit: &Visit,
    work: &Work<'_>,
    project: &str,
) -> BTreeSet<&'a String> {
    let said = format!("{} {}", work.earlier.join(" "), work.question);
    let said = format!(" {} ", plain(&said));
    let is_meant = |name: &str| {
        let name = plain(name);
        !name.is_empty()
            && (name == project || name.len() > 2 && said.contains(&format!(" {name} ")))
    };
    let pages = known.iter();
    // The people present have a profile, and are linked to everything.
    pages
        .filter(|(id, _)| !visit.people.contains(*id))
        .filter(|(_, page)| page.names.lines().any(is_meant))
        .map(|(id, _)| id)
        .collect()
}

/// Takes one from each rule in turn, so that no rule crowds out the others.
fn in_turn(rules: Vec<Vec<Recommended>>, mut shown: BTreeSet<String>) -> Vec<Recommended> {
    let mut rules: Vec<_> = rules.into_iter().map(Vec::into_iter).collect();
    let mut taken = Vec::new();
    while taken.len() < MOST && rules.iter().any(|rule| rule.len() > 0) {
        for rule in &mut rules {
            taken.extend(rule.find(|one| shown.insert(one.item.id())));
        }
    }
    taken.truncate(MOST);
    taken
}

fn because(why: &str, item: Item) -> Recommended {
    let why = why.to_owned();
    Recommended { why, item }
}
