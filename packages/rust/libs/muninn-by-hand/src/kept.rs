//! Facts that every conversation starts with, by hand and as programs see them.

use std::fmt::Write as _;

use muninn_index::{FactHit, Index};
use muninn_offer::Kept;
use muninn_store::{Locked, Result, Visit};
use muninn_transcript::Timestamp;
use serde_json::{Value, json};

use crate::told::Told;

/// Keeps what a person writes down.
pub fn keep(
    home: &Locked<'_>,
    visit: &Visit,
    text: &str,
    by: &str,
    now: Timestamp,
) -> Result<Told> {
    let kept = muninn_catalog::write_down(home, visit, text, by, now)?;
    let text = format!(
        "kept {}\n`muninn forget {} --by {by}` takes it back\n",
        kept.id, kept.id
    );
    Ok(Told::new(text, json!({"id": kept.id})))
}

/// Pins facts, or takes them off the list.
pub fn pin(home: &Locked<'_>, ids: &[String], on: bool, by: &str, now: Timestamp) -> Result<Told> {
    let count = muninn_catalog::pin(home, ids, on, by, now)?;
    let what = if on { "pinned" } else { "taken off the list" };
    let missing = count < ids.len();
    let mut text = format!("{what}: {count}\n");
    if missing {
        let _ = writeln!(text, "{} not found", ids.len() - count);
    }
    Ok(Told::new(text, json!({what: count})).unless(missing))
}

/// What conversations with these people start with, and what does not make it.
pub fn kept(index: &Index<'_>, home: &Locked<'_>, visit: &Visit) -> Result<Told> {
    let kept = muninn_offer::kept(index, home, visit)?;
    let mut text = String::new();
    let parts = [
        ("Every conversation starts with", &kept.facts),
        ("No room for", &kept.left_out),
        ("Waits until a person confirms it", &kept.waiting),
    ];
    for (title, facts) in parts.into_iter().filter(|(_, facts)| !facts.is_empty()) {
        let _ = writeln!(text, "{title}:");
        for fact in facts {
            let pinned = if fact.pinned { ", pinned" } else { "" };
            let _ = writeln!(
                text,
                "  {}  {}: {} ({}{pinned})",
                fact.id, fact.about, fact.text, fact.confirmed
            );
        }
    }
    if text.is_empty() {
        text = "nothing is kept\n".to_owned();
    }
    let list = |facts: &[FactHit]| facts.iter().map(fact_json).collect::<Vec<_>>();
    let json = json!({
        "facts": list(&kept.facts),
        "left out": list(&kept.left_out),
        "waiting": list(&kept.waiting),
    });
    Ok(Told::new(text, json))
}

/// What an agent gets at the start.
pub fn standing_json(kept: &Kept) -> Value {
    let facts: Vec<_> = kept.facts.iter().map(fact_json).collect();
    json!({"facts": facts, "left out": kept.left_out.len()})
}

fn fact_json(fact: &FactHit) -> Value {
    json!({
        "id": fact.id,
        "about": fact.about,
        "text": fact.text,
        "since": fact.confirmed,
        "pinned": fact.pinned,
    })
}
