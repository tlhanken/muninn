//! Where a kept fact goes on its page.

use muninn_format::{Fact, Labels, Page};
use muninn_store::{Error, Result};
use muninn_vocab::{Confidence, Flag, Keep, Trust};

use crate::extract::plain;
use crate::shelf::{facts, is_current};

/// How many facts may wait for a person on one page. An agent that nobody
/// vouches for could otherwise fill it.
const MOST_WAITING: usize = 20;

fn refuse<T>(code: &'static str, message: &str) -> Result<T> {
    Err(Error::Refused(code, message.to_owned()))
}

/// Puts a kept fact on a page, in the place of another if need be. Returns the
/// one that is there now, which is an older one when that says the same.
pub(crate) fn place(page: &mut Page, new: Fact, replaces: Option<&str>) -> Result<Fact> {
    let all = facts(page);
    if all.iter().any(|old| is_undone(old, &new)) {
        let message = "this was taken back or replaced after it was said. It counts again when \
                       the person says it again";
        return refuse("TakenBack", message);
    }
    let same = |old: &&Fact| is_live(old) && plain(old.statement()) == plain(new.statement());
    let same: Vec<_> = all.iter().filter(same).collect();
    let trust = new.labels().trust();
    // Nobody vouches for the new words, so they change nothing about a fact
    // that is trusted already.
    let settled = |old: &&&Fact| old.labels().keep.is_some() && old.labels().trust() > trust;
    if let Some(old) = same.iter().find(settled) {
        return match replaces {
            Some(id) if id != old.id() => not_replaceable(),
            _ => Ok((**old).clone()),
        };
    }
    let equal = same.iter().find(|old| old.labels().trust() == trust);
    let kept = equal.map_or_else(|| Ok(new.clone()), |old| merged(old, new.labels()))?;
    let waits = |old: &&Fact| {
        let labels = old.labels();
        is_live(old) && labels.keep.is_some() && labels.trust() == Trust::Untrusted
    };
    if trust == Trust::Untrusted
        && equal.is_none()
        && all.iter().filter(waits).count() >= MOST_WAITING
    {
        let message = "too many kept facts wait for the person already. `muninn kept` lists them";
        return refuse("TooManyWaiting", message);
    }
    if let Some(id) = replaces.filter(|id| *id != kept.id()) {
        let gives_way = |old: &&Fact| old.id() == id && gives_way(old, trust);
        let Some(old) = all.iter().find(gives_way) else {
            return not_replaceable();
        };
        let mut ended = old.labels().clone();
        ended.until = Some(new.labels().learned);
        ended.replaced_by = Some(kept.id().to_owned());
        let ended = written(old, ended)?;
        page.remove(old.id());
        page.add_history(&ended);
    }
    page.remove(kept.id());
    page.add_fact(&kept);
    Ok(kept)
}

fn not_replaceable<T>() -> Result<T> {
    let message = "only a listed fact that no person wrote, pinned or confirmed can be replaced";
    refuse("NotReplaceable", message)
}

/// Whether a person, or a later fact, has undone what this message said. A
/// part of the words, or more of them, is the same thing.
fn is_undone(old: &Fact, new: &Fact) -> bool {
    let (labels, place) = (old.labels(), &new.labels().ev);
    if !labels.ev.iter().any(|entry| place.contains(entry)) {
        return false;
    }
    let (was, is) = (plain(old.statement()), plain(new.statement()));
    let off_the_list = old.id() == new.id() && labels.keep.is_none();
    let undone = labels.flag == Some(Flag::Suppressed) || !is_current(labels) || off_the_list;
    undone && (was.contains(&is) || is.contains(&was))
}

fn is_live(fact: &Fact) -> bool {
    is_current(fact.labels()) && fact.labels().flag != Some(Flag::Suppressed)
}

/// Whether an agent may put a new kept fact in the place of this one.
fn gives_way(old: &Fact, trust: Trust) -> bool {
    let labels = old.labels();
    is_live(old)
        && labels.keep == Some(Keep::Listed)
        && labels.conf != Confidence::Confirmed
        && labels.trust() <= trust
}

/// The same fact, heard again.
fn merged(old: &Fact, new: &Labels) -> Result<Fact> {
    let mut labels = old.labels().clone();
    for place in &new.ev {
        if !labels.ev.contains(place) {
            labels.ev.push(place.clone());
        }
    }
    labels.seen = Some(new.learned);
    labels.keep = labels.keep.max(new.keep);
    labels.conf = labels.conf.max(new.conf);
    labels.written_level = Some(labels.level().max(new.level()));
    written(old, labels)
}

fn written(fact: &Fact, labels: Labels) -> Result<Fact> {
    let fact = Fact::new(fact.id(), fact.statement(), labels);
    fact.map_err(|error| Error::Refused("Unwritable", error.to_string()))
}
