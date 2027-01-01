//! Asks the two questions of a dream about made-up facts, to measure a model.
//!
//! The questions, the checks and the limits are those of a real dream. Only
//! the pages are missing.

use muninn_catalog::Asker;
use muninn_format::{Fact, FactDate, Labels, Page};
use muninn_store::{Error, Result};
use muninn_vocab::{Confidence, Trust, Via};
use serde_json::json;

use crate::source::Group;
use crate::summary::{self, Source};
use crate::twins::{self, MOST};

/// A made-up fact.
#[derive(Clone, Debug)]
pub struct Told {
    /// What it is about.
    pub about: String,
    /// What it says.
    pub text: String,
    /// The day it was learned.
    pub learned: String,
}

/// A line of a summary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    /// What it says.
    pub text: String,
    /// The numbers of the facts that it rests on, counted from 0.
    pub facts: Vec<usize>,
}

/// Sums up a month. Returns the lines that a dream would keep, and how many it
/// would refuse.
pub fn sum_up(asker: &mut Asker<'_>, period: &str, facts: &[Told]) -> Result<(Vec<Line>, usize)> {
    let sources: Result<Vec<_>> = facts.iter().enumerate().map(source).collect();
    let (lines, refused) = summary::ask(&sources?, period, asker)?;
    let number = |place: &String| place.rsplit_once("#m_")?.1.parse().ok();
    let line = |fact: &Fact| Line {
        text: fact.statement().to_owned(),
        facts: fact.labels().ev.iter().filter_map(number).collect(),
    };
    Ok((lines.iter().map(line).collect(), refused))
}

/// The fact, which rests on a message with its own number.
fn source((number, told): (usize, &Told)) -> Result<Source> {
    let wrong = || Error::Refused("Unreadable", format!("cannot use fact {number}"));
    let labels = Labels {
        since: None,
        until: None,
        learned: FactDate::parse(&told.learned).ok_or_else(wrong)?,
        by: "p_robin".to_owned(),
        via: Via::Stated,
        conf: Confidence::High,
        written_level: None,
        written_trust: Some(Trust::Trusted),
        ev: vec![format!("ep_trial#m_{number}")],
        seen: None,
        replaced_by: None,
        keep: None,
        flag: None,
    };
    let fact = Fact::new(format!("f_{number}"), &told.text, labels).map_err(|_| wrong())?;
    Ok(Source {
        about: told.about.clone(),
        fact,
        group: Group::MADE_UP,
    })
}

/// A page, as its name and its facts.
pub type Side = (String, Vec<String>);

/// Asks about pairs of pages, as many at once as a dream does. Returns for
/// each whether a dream would propose to make them one.
pub fn same(asker: &mut Asker<'_>, pairs: &[[Side; 2]]) -> Result<Vec<bool>> {
    let mut answers = Vec::new();
    for part in pairs.chunks(MOST) {
        let page = |(name, facts): &Side| json!({"name": name, "facts": facts});
        let shown: Vec<_> = part
            .iter()
            .map(|[a, b]| json!([page(a), page(b)]))
            .collect();
        let same = twins::ask(&shown.iter().collect::<Vec<_>>(), Vec::new(), asker)?;
        answers.extend((0..part.len()).map(|n| same.contains(&n)));
    }
    Ok(answers)
}

/// Whether a dream would ask about two pages of this type with these names.
pub fn asks(kind: &str, one: &str, other: &str) -> bool {
    let page = |name: &str| {
        let text = format!("---\nid: n_1\nformat: 1\ntype: {kind}\ntitle: \"{name}\"\n---\n");
        Page::parse(&text).ok()
    };
    match (page(one), page(other)) {
        (Some(one), Some(other)) => twins::alike(&one, &other),
        _ => false,
    }
}
