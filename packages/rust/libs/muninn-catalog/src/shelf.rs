//! The pages of one space, and the rules for changing them.

use std::collections::{BTreeMap, BTreeSet};

use muninn_disk::file;
use muninn_format::{Fact, FactDate, Labels, Page, RelationLine};
use muninn_store::{Error, Result, Space};
use muninn_vocab::{Confidence, Flag, Keep, PageType, Trust, Via};

use crate::Problem;
use crate::compare::{Likeness, Pair, Verdict};
use crate::extract::{Item, Name, What, confidence, plain};

/// The most known facts that one new fact is compared with.
const MOST_COMPARED: usize = 12;

/// The pages of one space, changed in memory until they are written.
pub(crate) struct Shelf {
    space: Space,
    /// By file name without `.md`.
    pages: BTreeMap<String, Page>,
    changed: BTreeSet<String>,
    kept: BTreeSet<String>,
    repeated: usize,
}

impl Shelf {
    pub(crate) fn open(space: &Space) -> Result<Self> {
        Ok(Self {
            space: space.clone(),
            pages: space.pages()?.into_iter().collect(),
            changed: BTreeSet::new(),
            kept: BTreeSet::new(),
            repeated: 0,
        })
    }

    /// Takes out what rests only on this episode, except what a person has
    /// confirmed or wants forgotten. This makes cataloging it again safe.
    pub(crate) fn forget(&mut self, episode: &str) {
        let start = format!("{episode}#");
        let only_here = |labels: &Labels| {
            labels.conf != Confidence::Confirmed
                && labels.flag != Some(Flag::Suppressed)
                && labels.keep.is_none()
                && labels.ev.iter().all(|e| e.starts_with(&start))
        };
        for (name, page) in &mut self.pages {
            let facts = facts(page).into_iter();
            let facts = facts.filter(|f| only_here(f.labels()));
            let mut gone: Vec<_> = facts.map(|f| f.id().to_owned()).collect();
            let relations = relations(page).into_iter();
            let relations = relations.filter(|r| only_here(r.labels()));
            gone.extend(relations.map(|r| r.id().to_owned()));
            for id in &gone {
                page.remove(id);
                self.changed.insert(name.clone());
            }
            // What such a fact had replaced is true again.
            bring_back(page, &gone);
        }
    }

    /// Files every item. Returns the pairs that a model should compare, which
    /// is what `verdicts` answers the next time.
    pub(crate) fn file(
        &mut self,
        items: &[Item],
        verdicts: &[Verdict],
        refused: &mut Vec<Problem>,
    ) -> Vec<Pair> {
        let mut pairs = Vec::new();
        for item in items {
            let filed = match &item.what {
                What::Fact(statement) => self.fact(item, statement, verdicts, &mut pairs),
                What::Relation(..) => self.relation(item),
            };
            if let Err(reason) = filed {
                let text = match &item.what {
                    What::Fact(statement) => statement.clone(),
                    What::Relation(relation, _, to) => {
                        format!("{} {relation} {}", item.about.text, to.text)
                    }
                };
                refused.push(Problem::new(reason, &text));
            }
        }
        pairs
    }

    fn fact(
        &mut self,
        item: &Item,
        statement: &str,
        verdicts: &[Verdict],
        pairs: &mut Vec<Pair>,
    ) -> std::result::Result<(), &'static str> {
        let name = self.page_for(&item.about)?;
        let page = self.pages.get_mut(&name).ok_or("a page that is gone")?;
        // An untrusted fact is never set against a trusted one, so it can
        // neither replace it nor cast doubt on it.
        let known: Vec<_> = facts(page)
            .into_iter()
            .filter(|f| is_current(f.labels()) && f.labels().trust() == item.trust)
            .collect();
        self.changed.insert(name);
        if let Some(old) = known
            .iter()
            .find(|f| plain(f.statement()) == plain(statement))
        {
            self.repeated += 1;
            return repeat(page, old, item);
        }
        let mut labels = labels(item);
        let recent = known.iter().rev().take(MOST_COMPARED);
        for old in recent {
            let verdict = verdicts
                .iter()
                .find(|v| v.new == item.id && v.old == old.id());
            match verdict.map(|v| v.relation) {
                None => pairs.push(Pair {
                    old: (old.id().to_owned(), old.statement().to_owned()),
                    new: (item.id.clone(), statement.to_owned()),
                    trust: item.trust,
                    level: item.level.max(old.labels().level()),
                }),
                Some(Likeness::Different) => {}
                Some(Likeness::Same) => {
                    self.repeated += 1;
                    return repeat(page, old, item);
                }
                Some(Likeness::Replaces) if may_replace(item, old.labels()) => {
                    let mut ended = old.labels().clone();
                    ended.until = Some(item.since.unwrap_or(item.learned));
                    ended.replaced_by = Some(item.id.clone());
                    let fact = Fact::new(old.id(), old.statement(), ended);
                    page.remove(old.id());
                    page.add_history(&fact.map_err(|_| "a fact that cannot be written")?);
                }
                Some(Likeness::Replaces | Likeness::Conflicts) => {
                    labels.flag = Some(Flag::Contested);
                }
            }
        }
        let fact = Fact::new(&item.id, statement, labels);
        page.add_fact(&fact.map_err(|_| "a fact that cannot be written")?);
        self.kept.insert(item.id.clone());
        Ok(())
    }

    fn relation(&mut self, item: &Item) -> std::result::Result<(), &'static str> {
        let What::Relation(relation, note, to) = &item.what else {
            return Ok(());
        };
        let (from, to) = (self.page_for(&item.about)?, self.page_for(to)?);
        // The same thing may stand on the other page, seen from there.
        let written = [
            (&from, Some(*relation), &to),
            (&to, relation.inverse(), &from),
        ];
        for (page, relation, target) in written {
            let Some(relation) = relation else { continue };
            let Some(page_text) = self.pages.get_mut(page) else {
                continue;
            };
            let known = relations(page_text).into_iter().find(|r| {
                let same = r.relation() == relation.as_str() && r.note() == note.as_deref();
                same && r.target() == target && r.labels().trust() == item.trust
            });
            if let Some(old) = known {
                let labels = strengthened(old.labels(), item);
                let line = RelationLine::new(
                    old.id(),
                    old.relation(),
                    old.note().map(str::to_owned),
                    old.target(),
                    labels,
                );
                page_text.replace_relation(&line.map_err(|_| "a relation that cannot be written")?);
                self.changed.insert(page.clone());
                self.repeated += 1;
                return Ok(());
            }
        }
        let line = RelationLine::new(&item.id, relation.as_str(), note.clone(), &to, labels(item));
        let line = line.map_err(|_| "a relation that cannot be written")?;
        let page = self.pages.get_mut(&from).ok_or("a page that is gone")?;
        page.add_relation(&line);
        self.changed.extend([from, to]);
        self.kept.insert(item.id.clone());
        Ok(())
    }

    /// The page for a name. A new one is made when none fits.
    fn page_for(&mut self, name: &Name) -> std::result::Result<String, &'static str> {
        let wanted = plain(&name.text);
        let fits = |page: &Page| match &name.id {
            Some(id) => page.field("id").as_ref() == Some(id),
            None => {
                let named = page.field("title").into_iter().chain(page.aliases());
                let same_name = named.into_iter().any(|n| plain(&n) == wanted);
                let kind = page.field("type").and_then(|t| PageType::parse(&t));
                same_name && kind == Some(name.kind)
            }
        };
        let mut found = self.pages.iter().filter(|(_, page)| fits(page));
        if let Some((file, _)) = found.next() {
            let two = found.next().is_some();
            return if two {
                Err("a name that fits two pages")
            } else {
                Ok(file.clone())
            };
        }
        let file = self.free_name(&name.text);
        let id = name.id.clone().unwrap_or_else(|| format!("n_{file}"));
        let page = Page::create(&id, name.kind, &name.text);
        let page = page.map_err(|_| "a page that cannot be written")?;
        self.pages.insert(file.clone(), page);
        Ok(file)
    }

    fn free_name(&self, title: &str) -> String {
        let letters = title
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' });
        let slug: String = letters.flat_map(char::to_lowercase).take(50).collect();
        let parts: Vec<_> = slug.split('-').filter(|part| !part.is_empty()).collect();
        let slug = parts.join("-");
        // Such names belong to the pages about months and years.
        let digits = |c: char| c.is_ascii_digit() || c == '-';
        let slug = if slug.chars().all(digits) {
            format!("about-{slug}")
        } else {
            slug
        };
        let mut names = (2..).map(|n| format!("{slug}-{n}"));
        let mut name = slug.clone();
        while self.pages.contains_key(&name) {
            name = names.next().unwrap_or_default();
        }
        name
    }

    /// Writes every changed page. Returns the new IDs and how many facts were
    /// known already.
    pub(crate) fn write(self) -> Result<(BTreeSet<String>, usize)> {
        let folder = self.space.pages_folder();
        std::fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
        for name in &self.changed {
            if let Some(page) = self.pages.get(name) {
                let path = folder.join(format!("{name}.md"));
                file::write(&path, page.to_string().as_bytes())?;
            }
        }
        Ok((self.kept, self.repeated))
    }

    /// The fact with this ID, wherever it is.
    pub(crate) fn find(&self, id: &str) -> Option<Fact> {
        let mut facts = self.pages.values().flat_map(facts);
        facts.find(|fact| fact.id() == id)
    }

    /// Files a kept fact on the page of the person who said it, in the place of
    /// another if need be, and returns its ID. One that says the same gains
    /// evidence instead.
    pub(crate) fn keep(&mut self, who: &Name, new: Fact, replaces: Option<&str>) -> Result<String> {
        let refuse = |why: &str| Error::Refused("Unwritable", why.to_owned());
        let name = self.page_for(who).map_err(refuse)?;
        let page = self.pages.get_mut(&name);
        let page = page.ok_or_else(|| refuse("the page is gone"))?;
        let (labels, words) = (new.labels(), plain(new.statement()));
        let mut same = facts(page).into_iter();
        let same = same.find(|old| {
            let of_this = |place| old.labels().ev.contains(place);
            let undone = old.labels().flag == Some(Flag::Suppressed);
            is_current(old.labels())
                && plain(old.statement()) == words
                && old.labels().trust() == labels.trust()
                && (!undone || labels.ev.iter().any(of_this))
        });
        let kept = match same {
            Some(old) if old.labels().flag == Some(Flag::Suppressed) => {
                let message = "a person took this back after it was said".to_owned();
                return Err(Error::Refused("TakenBack", message));
            }
            Some(old) => {
                let mut merged = old.labels().clone();
                let more = labels.ev.iter().filter(|p| !merged.ev.contains(p));
                let more: Vec<_> = more.cloned().collect();
                merged.ev.extend(more);
                merged.seen = Some(labels.learned);
                merged.keep = merged.keep.max(labels.keep);
                merged.conf = merged.conf.max(labels.conf);
                merged.written_level = Some(merged.level().max(labels.level()));
                let merged = Fact::new(old.id(), old.statement(), merged);
                merged.map_err(|e| refuse(&e.to_string()))?
            }
            None => new,
        };
        if let Some(id) = replaces.filter(|id| *id != kept.id()) {
            let mut known = facts(page).into_iter();
            let old = known.find(|old| old.id() == id && gives_way(old.labels(), kept.labels()));
            let old = old.ok_or_else(|| {
                let message = "only a listed fact that no person wrote, pinned or confirmed can \
                               be replaced"
                    .to_owned();
                Error::Refused("NotReplaceable", message)
            })?;
            let mut ended = old.labels().clone();
            ended.until = Some(kept.labels().seen.unwrap_or(kept.labels().learned));
            ended.replaced_by = Some(kept.id().to_owned());
            let ended = Fact::new(old.id(), old.statement(), ended);
            page.remove(old.id());
            page.add_history(&ended.map_err(|e| refuse(&e.to_string()))?);
        }
        page.remove(kept.id());
        page.add_fact(&kept);
        self.changed.insert(name);
        Ok(kept.id().to_owned())
    }

    /// Puts back what a kept fact had replaced, because it is taken back.
    pub(crate) fn restore_replaced(&mut self, id: &str) {
        for (name, page) in &mut self.pages {
            let is_it = |fact: &Fact| {
                let undone = fact.labels().flag == Some(Flag::Suppressed);
                fact.id() == id && fact.labels().keep.is_some() && !undone
            };
            if facts(page).iter().any(is_it) {
                bring_back(page, &[id.to_owned()]);
                self.changed.insert(name.clone());
            }
        }
    }

    /// Puts a fact in the place of another, which goes to History.
    pub(crate) fn replace(&mut self, old: &Fact, new: &Fact) -> Result<()> {
        for (name, page) in &mut self.pages {
            if !facts(page).iter().any(|fact| fact.id() == old.id()) {
                continue;
            }
            let mut ended = old.labels().clone();
            ended.until = Some(new.labels().learned);
            ended.replaced_by = Some(new.id().to_owned());
            let ended = Fact::new(old.id(), old.statement(), ended);
            let ended = ended.map_err(|e| Error::Refused("Unwritable", e.to_string()))?;
            page.remove(old.id());
            page.add_history(&ended);
            page.add_fact(new);
            self.changed.insert(name.clone());
            return Ok(());
        }
        Ok(())
    }

    /// Takes out the summaries that share evidence with a fact, because they
    /// may repeat it. The librarian writes new ones.
    pub(crate) fn drop_summaries(&mut self, id: &str) {
        let Some(fact) = self.find(id) else { return };
        let ev = &fact.labels().ev;
        for (name, page) in &mut self.pages {
            for summary in facts(page) {
                let (labels, is_it) = (summary.labels(), summary.id() == id);
                let shares = labels.ev.iter().any(|place| ev.contains(place));
                let settled = labels.conf == Confidence::Confirmed || labels.flag.is_some();
                if summary.id().starts_with("g_") && shares && !settled && !is_it {
                    page.remove(summary.id());
                    self.changed.insert(name.clone());
                }
            }
        }
    }

    /// Changes the labels of a fact or relation, wherever it is.
    pub(crate) fn relabel(&mut self, id: &str, change: impl Fn(&mut Labels)) -> Result<bool> {
        for (name, page) in &mut self.pages {
            let unwritable = |error| Error::Refused("Unwritable", format!("{id}: {error}"));
            if let Some(fact) = facts(page).into_iter().find(|f| f.id() == id) {
                let mut labels = fact.labels().clone();
                change(&mut labels);
                page.replace_fact(&Fact::new(id, fact.statement(), labels).map_err(unwritable)?);
            } else if let Some(old) = relations(page).into_iter().find(|r| r.id() == id) {
                let mut labels = old.labels().clone();
                change(&mut labels);
                let note = old.note().map(str::to_owned);
                let line = RelationLine::new(id, old.relation(), note, old.target(), labels);
                page.replace_relation(&line.map_err(unwritable)?);
            } else {
                continue;
            }
            self.changed.insert(name.clone());
            return Ok(true);
        }
        Ok(false)
    }
}

fn facts(page: &Page) -> Vec<Fact> {
    let facts = page.facts().into_iter();
    facts.filter_map(|f| f.value.ok()).collect()
}

fn relations(page: &Page) -> Vec<RelationLine> {
    let relations = page.relations().into_iter();
    relations.filter_map(|r| r.value.ok()).collect()
}

fn facts_replaced_by(page: &Page, ids: &[String]) -> Vec<Fact> {
    let mut facts = facts(page);
    facts.retain(|f| {
        f.labels()
            .replaced_by
            .as_ref()
            .is_some_and(|id| ids.contains(id))
    });
    facts
}

/// Makes the facts true again that these had replaced.
fn bring_back(page: &mut Page, ids: &[String]) {
    for fact in facts_replaced_by(page, ids) {
        let mut labels = fact.labels().clone();
        (labels.until, labels.replaced_by) = (None, None);
        page.remove(fact.id());
        if let Ok(fact) = Fact::new(fact.id(), fact.statement(), labels) {
            page.add_fact(&fact);
        }
    }
}

/// Whether an agent may put a new kept fact in the place of this one.
fn gives_way(old: &Labels, new: &Labels) -> bool {
    is_current(old)
        && old.flag != Some(Flag::Suppressed)
        && old.keep == Some(Keep::Listed)
        && old.conf != Confidence::Confirmed
        && old.trust() <= new.trust()
}

fn is_current(labels: &Labels) -> bool {
    labels.replaced_by.is_none()
}

/// A weaker source cannot replace a stronger one, and nothing replaces what a
/// person has confirmed or asked to keep.
fn may_replace(new: &Item, old: &Labels) -> bool {
    const fn rank(via: Via) -> u8 {
        match via {
            Via::Stated => 4,
            Via::Reported => 3,
            Via::Read | Via::Observed => 2,
            Via::Inferred => 1,
        }
    }
    old.conf != Confidence::Confirmed
        && old.keep.is_none()
        && rank(new.via) >= rank(old.via)
        && !is_later(old.learned, new.learned)
}

/// Adds evidence to a fact that was said again.
fn repeat(page: &mut Page, old: &Fact, item: &Item) -> std::result::Result<(), &'static str> {
    let fact = Fact::new(old.id(), old.statement(), strengthened(old.labels(), item));
    page.replace_fact(&fact.map_err(|_| "a fact that cannot be written")?);
    Ok(())
}

/// Compares days. They are written so that they sort as text.
fn is_later(a: FactDate, b: FactDate) -> bool {
    a.to_string() > b.to_string()
}

fn strengthened(old: &Labels, item: &Item) -> Labels {
    let mut labels = old.clone();
    if !labels.ev.contains(&item.evidence) {
        labels.ev.push(item.evidence.clone());
    }
    if labels.seen.is_none_or(|seen| is_later(item.learned, seen)) {
        labels.seen = Some(item.learned);
    }
    labels.conf = labels.conf.max(confidence(item.via, item.trust));
    // The words are still the old ones, but they now also say that the new
    // conversation touched on them.
    labels.written_level = Some(labels.level().max(item.level));
    labels
}

fn labels(item: &Item) -> Labels {
    let is_claim = item.trust == Trust::Untrusted && item.via == Via::Read;
    Labels {
        since: item.since,
        until: item.until,
        learned: item.learned,
        by: item.by.clone(),
        via: item.via,
        conf: confidence(item.via, item.trust),
        written_level: Some(item.level),
        written_trust: Some(item.trust),
        ev: vec![item.evidence.clone()],
        seen: None,
        replaced_by: None,
        keep: None,
        flag: is_claim.then_some(Flag::Claim),
    }
}
