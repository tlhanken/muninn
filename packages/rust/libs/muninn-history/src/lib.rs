//! What was true at some time, and how it changed.
//!
//! Search leaves out what was replaced. This reads it from the pages, under
//! the same rule about who may see what.

mod span;

use std::collections::{BTreeMap, BTreeSet};

use muninn_format::{FactDate, Folder, Page, Statement, correction_id};
use muninn_index::{Access, FactHit, Index, Mode, Table, access};
use muninn_store::{Locked, Result, Space, Visit};
use muninn_vocab::{Flag, Keep, Level};

use span::{Span, Then};

/// Something that is or was true.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Past {
    /// What it says. `since` and `until` are as written.
    pub fact: FactHit,
    /// The day Muninn heard of it.
    pub learned: String,
    /// Whether the dates leave no doubt that it was true at the time asked
    /// for. Always so without such a time.
    pub sure: bool,
    /// The ID of what took its place.
    pub replaced_by: Option<String>,
    /// The first day it may have been true, and the first day it may not.
    days: (u32, u32),
}

/// What is and was known about the page with this ID or name, oldest first.
/// With a date, only what was true then or may have been.
///
/// What a person corrected was never true, so it is left out, and the
/// correction counts from the time of what it corrects. What was replaced is
/// left out too if the people present may not see what replaced it.
pub fn timeline(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    about: &str,
    on: Option<FactDate>,
) -> Result<Vec<Past>> {
    let access = access(home, visit, Table::Facts, Mode::Search)?;
    let mut all = Vec::new();
    for space in home.spaces()? {
        // A page that cannot be read must not hide the others.
        let Ok(pages) = space.pages() else { continue };
        let folder = Folder::new(pages.into_iter().map(|(n, p)| (format!("{n}.md"), p)));
        let pages = named(&folder, about);
        let shelf = Shelf {
            index,
            access: &access,
            space: &space,
            statements: folder.statements(),
        };
        all.extend(shelf.about(&pages, on)?);
    }
    all.sort_by(|a, b| {
        let key = |past: &Past| (past.days, past.learned.clone(), past.fact.path.clone());
        (key(a), a.fact.line).cmp(&(key(b), b.fact.line))
    });
    Ok(all)
}

/// The IDs of the pages with this ID or name, in any letter case.
fn named(folder: &Folder, name: &str) -> BTreeSet<String> {
    let wanted = name.trim().to_lowercase();
    let is_it = |page: &&Page| {
        let mut names = page.aliases();
        names.extend(page.field("title"));
        names.extend(page.field("id"));
        names.iter().any(|name| name.to_lowercase() == wanted)
    };
    let pages = folder.pages().map(|(_, page)| page).filter(is_it);
    pages.filter_map(|page| page.field("id")).collect()
}

/// What the pages of one space state.
struct Shelf<'a> {
    index: &'a Index<'a>,
    access: &'a Access,
    space: &'a Space,
    statements: Vec<Statement>,
}

impl Shelf<'_> {
    /// What stands on these pages, or points to one of them.
    fn about(&self, pages: &BTreeSet<String>, on: Option<FactDate>) -> Result<Vec<Past>> {
        let by_id: BTreeMap<_, _> = self.statements.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut found = Vec::new();
        for statement in &self.statements {
            let points = statement.target.as_ref().is_some_and(|t| pages.contains(t));
            if points || pages.contains(&statement.about) {
                found.extend(self.past(statement, &by_id, on)?);
            }
        }
        Ok(found)
    }

    fn past(
        &self,
        statement: &Statement,
        by_id: &BTreeMap<&str, &Statement>,
        on: Option<FactDate>,
    ) -> Result<Option<Past>> {
        let Some((evidence, level)) = self.visible(statement)? else {
            return Ok(None);
        };
        let labels = &statement.labels;
        let mut later = labels;
        let mut passed = BTreeSet::new();
        while let Some(id) = later.replaced_by.as_deref() {
            let Some(next) = by_id.get(id).filter(|_| passed.insert(id)) else {
                return Ok(None);
            };
            let corrected = later == labels && corrects(next, statement);
            if corrected || self.visible(next)?.is_none() {
                return Ok(None);
            }
            later = &next.labels;
        }
        let mut span = Span::of(labels);
        self.take_over(statement, &mut span)?;
        let sure = match on.map_or(Then::Yes, |day| span.at(day)) {
            Then::Yes => true,
            Then::Maybe => false,
            Then::No => return Ok(None),
        };
        let space = self.space.name();
        Ok(Some(Past {
            fact: FactHit {
                id: statement.id.clone(),
                space: space.to_owned(),
                path: format!("spaces/{space}/pages/{}", statement.page),
                line: statement.line,
                about: statement.names[0].clone(),
                text: statement.text.clone(),
                since: span.since.map(|d| d.to_string()),
                until: span.until.map(|d| d.to_string()),
                confidence: labels.conf,
                level,
                trust: labels.trust(),
                pinned: labels.keep == Some(Keep::Pinned),
                confirmed: labels.seen.unwrap_or(labels.learned).to_string(),
                evidence,
            },
            learned: span.learned.to_string(),
            sure,
            replaced_by: labels.replaced_by.clone(),
            days: span.days(),
        }))
    }

    fn visible(&self, statement: &Statement) -> Result<Option<(Vec<String>, Level)>> {
        if statement.labels.flag == Some(Flag::Suppressed) {
            return Ok(None);
        }
        let space = self.space.name();
        self.index.sources(self.access, space, &statement.labels)
    }

    /// Gives a correction the time of what it corrects, unless that is hidden
    /// or forgotten.
    fn take_over(&self, statement: &Statement, span: &mut Span) -> Result<()> {
        let mut new = statement;
        let mut passed = BTreeSet::new();
        while span.since.is_none() && passed.insert(&new.id) {
            let old = self
                .statements
                .iter()
                .find(|old| old.labels.replaced_by.as_ref() == Some(&new.id) && corrects(new, old));
            let Some(old) = old else { break };
            if self.visible(old)?.is_none() {
                break;
            }
            span.since = old.labels.since;
            span.learned = old.labels.learned;
            new = old;
        }
        Ok(())
    }
}

/// Whether a person wrote the new words as a correction. Their own entry comes
/// first in what such a fact rests on.
fn corrects(new: &Statement, old: &Statement) -> bool {
    let place = new.labels.ev.first();
    place.is_some_and(|place| correction_id(place, &old.id, &new.text) == new.id)
}
