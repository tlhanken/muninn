//! What was found, as programs see it.

use muninn_index::{FactHit, Found, Hit, Item, Recommended};
use muninn_vocab::Trust;
use serde_json::{Value, json};

/// Facts and entries as clients see them.
pub fn found_json(found: &Found) -> Value {
    let facts: Vec<_> = found.facts.iter().map(describe_fact).collect();
    let entries: Vec<_> = found.entries.iter().map(describe).collect();
    json!({"facts": facts, "entries": entries})
}

/// The same, with what is known about the people present and what else may
/// help.
pub fn offered_json(found: &Found) -> Value {
    let mut answer = found_json(found);
    answer["profile"] = found.profile.iter().map(describe_fact).collect();
    answer["recommended"] = found.recommended.iter().map(describe_recommended).collect();
    answer
}

fn describe_recommended(recommended: &Recommended) -> Value {
    let (kind, mut value) = match &recommended.item {
        Item::Fact(fact) => ("fact", describe_fact(fact)),
        Item::Entry(hit) => ("entry", describe(hit)),
    };
    value["kind"] = json!(kind);
    value["why"] = json!(recommended.why);
    value
}

pub(crate) fn describe_fact(fact: &FactHit) -> Value {
    json!({
        "id": fact.id,
        "file": fact.path,
        "line": fact.line,
        "about": fact.about,
        "text": fact.text,
        "since": fact.since,
        "until": fact.until,
        "confidence": fact.confidence.as_str(),
        "trusted": fact.trust == Trust::Trusted,
        "from": fact.evidence,
    })
}

fn describe(hit: &Hit) -> Value {
    json!({
        "id": format!("{}#m_{}", hit.episode, hit.number),
        "file": hit.path,
        "line": hit.line,
        "by": hit.by,
        "at": hit.at.to_string(),
        "source": hit.origin.as_str(),
        "trusted": hit.trust == Trust::Trusted,
        "text": hit.text,
    })
}
