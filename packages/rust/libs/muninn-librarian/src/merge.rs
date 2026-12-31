//! Makes one page of two, and two of one again.

use std::fs;
use std::path::{Path, PathBuf};

use muninn_disk::{file, git};
use muninn_format::{Fact, Page, RelationLine};
use muninn_store::{Error, Locked, Result, Space};
use muninn_transcript::Timestamp;

use crate::proposal::{Proposal, State, proposals};
use crate::source::{facts, relations};
use crate::twins::{registered, related};

type Pages = Vec<(String, Page)>;

/// Moves everything on one page to the other. The old page is kept as it was
/// under `merged/`.
pub fn accept(home: &Locked<'_>, id: &str, by: &str, now: Timestamp) -> Result<Proposal> {
    let (space, proposal) = find(home, id, by, State::Open)?;
    let mut pages = space.pages()?;
    let old = take(&mut pages, &proposal.merge)?;
    let mut keep = take(&mut pages, &proposal.keep)?;
    let two = registered(&old.1) && registered(&keep.1);
    if two || related(&old, &keep) {
        let message = "these two are not the same any more".to_owned();
        return Err(Error::Refused("NotTheSame", message));
    }
    let mut names = keep.1.aliases();
    let title = old.1.field("title").into_iter();
    for name in title.chain(old.1.aliases()).chain([old.0.clone()]) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    keep.1.set_aliases(&names);
    move_lines(&old.1, &mut keep.1);

    let folder = space.path().join("merged");
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    file::write(&kept(&space, &old.0), old.1.to_string().as_bytes())?;
    write(&space, &keep)?;
    let mut links = "# Links that led here\n\n".to_owned();
    let mut linked = Vec::new();
    for mut page in pages {
        let changed = relink(&mut page.1, &old.0, &keep.0, |_| true)?;
        links.extend(changed.iter().map(|id| format!("- {id}\n")));
        if !changed.is_empty() {
            linked.push(page);
        }
    }
    file::write(&links_path(&space, &old.0), links.as_bytes())?;
    for page in &linked {
        write(&space, page)?;
    }
    // Last, so that nothing is lost when this is cut short.
    remove(&page_path(&space, &old.0))?;
    settle(&space, proposal, by, "accepted", now)
}

/// Keeps the pages apart and never asks again.
pub fn refuse(home: &Locked<'_>, id: &str, by: &str, now: Timestamp) -> Result<Proposal> {
    let (space, proposal) = find(home, id, by, State::Open)?;
    settle(&space, proposal, by, "refused", now)
}

/// Takes a merge apart again. What was learned since stays on the page that
/// was kept, and what came from the other page goes back as it is now.
pub fn undo(home: &Locked<'_>, id: &str, by: &str, now: Timestamp) -> Result<Proposal> {
    let (space, proposal) = find(home, id, by, State::Accepted)?;
    let mut pages = space.pages()?;
    let mut keep = take(&mut pages, &proposal.keep)?;
    let path = kept(&space, &proposal.merge);
    let page = Page::parse(&file::read(&path)?);
    let mut old = page.map_err(|e| Error::Refused("Unreadable", e.to_string()))?;
    if page_path(&space, &proposal.merge).exists() {
        let message = format!("there is a new page `{}`", proposal.merge);
        return Err(Error::Refused("AlreadyExists", message));
    }
    for fact in facts(&old) {
        let now = facts(&keep.1).into_iter().find(|f| f.id() == fact.id());
        if let Some(now) = now {
            // It may have become history, which stands elsewhere on the page.
            if now.labels().replaced_by == fact.labels().replaced_by {
                old.replace_fact(&now);
            } else {
                old.remove(fact.id());
                add_fact(&mut old, &now);
            }
            keep.1.remove(fact.id());
        }
    }
    for relation in relations(&old) {
        let now = relations(&keep.1)
            .into_iter()
            .find(|r| r.id() == relation.id());
        if let Some(now) = now {
            old.replace_relation(&now);
            keep.1.remove(relation.id());
        }
    }
    let title = old.field("title").into_iter();
    let names: Vec<_> = title
        .chain(old.aliases())
        .chain([proposal.merge.clone()])
        .collect();
    let mut left = keep.1.aliases();
    left.retain(|name| !names.contains(name));
    keep.1.set_aliases(&left);
    write(&space, &(proposal.merge.clone(), old))?;
    write(&space, &keep)?;
    let links = file::read(&links_path(&space, &proposal.merge))?;
    let led_here = |id: &str| {
        links
            .lines()
            .any(|line| line.strip_prefix("- ") == Some(id))
    };
    for page in &mut pages {
        if !relink(&mut page.1, &proposal.keep, &proposal.merge, led_here)?.is_empty() {
            write(&space, page)?;
        }
    }
    remove(&path)?;
    remove(&links_path(&space, &proposal.merge))?;
    // Refused is what it is from now on, so nobody is asked again.
    settle(&space, proposal, by, "undid it, so refused", now)
}

fn find(home: &Locked<'_>, id: &str, by: &str, state: State) -> Result<(Space, Proposal)> {
    let found = proposals(home, by)?.into_iter().find(|p| p.id == id);
    let found = found.filter(|p| p.state == state).ok_or_else(|| {
        let what = if state == State::Open {
            "open"
        } else {
            "accepted"
        };
        Error::Refused(
            "UnknownProposal",
            format!("`{by}` has no {what} proposal `{id}`"),
        )
    })?;
    let mut spaces = home.spaces()?.into_iter();
    let space = spaces.find(|space| space.name() == found.space);
    let gone = || Error::Refused("UnknownSpace", found.space.clone());
    Ok((space.ok_or_else(gone)?, found))
}

fn settle(
    space: &Space,
    mut proposal: Proposal,
    by: &str,
    word: &str,
    now: Timestamp,
) -> Result<Proposal> {
    proposal.add(by, word, now)?;
    let id = &proposal.id;
    let message = format!("Proposal {id}: {word}\n\nActor: {by}");
    git::commit(space.path(), &message, now.unix())?;
    proposal.state = if word == "accepted" {
        State::Accepted
    } else {
        State::Refused
    };
    Ok(proposal)
}

fn take(pages: &mut Pages, name: &str) -> Result<(String, Page)> {
    let at = pages.iter().position(|(file, _)| file == name);
    let gone = || Error::Refused("UnknownPage", format!("the page `{name}` is gone"));
    Ok(pages.swap_remove(at.ok_or_else(gone)?))
}

fn add_fact(page: &mut Page, fact: &Fact) {
    if fact.labels().replaced_by.is_some() {
        page.add_history(fact);
    } else {
        page.add_fact(fact);
    }
}

fn move_lines(from: &Page, to: &mut Page) {
    for fact in facts(from) {
        add_fact(to, &fact);
    }
    for relation in relations(from) {
        to.add_relation(&relation);
    }
}

/// Lets links lead to another page. Returns the IDs of those it changed.
fn relink(
    page: &mut Page,
    from: &str,
    to: &str,
    which: impl Fn(&str) -> bool,
) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for old in relations(page) {
        if old.target() != from || !which(old.id()) {
            continue;
        }
        let note = old.note().map(str::to_owned);
        let new = RelationLine::new(old.id(), old.relation(), note, to, old.labels().clone());
        let new = new.map_err(|e| Error::Refused("Unwritable", e.to_string()))?;
        page.replace_relation(&new);
        changed.push(old.id().to_owned());
    }
    Ok(changed)
}

fn write(space: &Space, (name, page): &(String, Page)) -> Result<()> {
    file::write(&page_path(space, name), page.to_string().as_bytes())
}

fn remove(path: &Path) -> Result<()> {
    fs::remove_file(path).map_err(Error::io(path))
}

fn page_path(space: &Space, name: &str) -> PathBuf {
    space.pages_folder().join(format!("{name}.md"))
}

fn kept(space: &Space, name: &str) -> PathBuf {
    space.path().join("merged").join(format!("{name}.md"))
}

fn links_path(space: &Space, name: &str) -> PathBuf {
    space.path().join("merged").join(format!("{name}.links.md"))
}
