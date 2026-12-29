//! The shape a model must answer in when it extracts facts.

use serde_json::{Value, json};

use crate::{PageType, Relation};

/// The JSON Schema for extraction, built from the vocabulary.
///
/// Every item names an entry and quotes it word for word, so code can check it
/// against the conversation before anything is written. Who said it, how it
/// arrived and whether it is trusted are never asked: code reads them from the
/// entry.
pub fn extraction_schema() -> Value {
    let page_types: Vec<_> = PageType::ALL.iter().map(|t| t.as_str()).collect();
    let relations: Vec<_> = Relation::ALL.iter().map(|r| r.as_str()).collect();
    let text = json!({ "type": "string" });
    let entry = json!({ "type": "integer" });
    let optional = json!({ "type": ["string", "null"] });

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Muninn extraction",
        "type": "object",
        "additionalProperties": false,
        "required": ["entities", "facts", "relations"],
        "properties": {
            "entities": list(json!({
                "name": text,
                "type": { "type": "string", "enum": page_types },
            })),
            "facts": list(json!({
                "about": text,
                "statement": text,
                "since": optional,
                "until": optional,
                "entry": entry,
                "quote": text,
            })),
            "relations": list(json!({
                "from": text,
                "relation": { "type": "string", "enum": relations },
                "note": optional,
                "to": text,
                "entry": entry,
                "quote": text,
            })),
        },
    })
}

/// A list of objects in which every property is required.
fn list(properties: Value) -> Value {
    let required: Vec<_> = properties
        .as_object()
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default();
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": required,
            "properties": properties,
        },
    })
}
