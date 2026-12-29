//! The shape a model must answer in when it extracts facts.

use serde_json::{Value, json};

use crate::{PageType, Relation, Via};

/// The JSON Schema for extraction, built from the vocabulary.
///
/// Every item carries a verbatim quote, so code can check it against the
/// conversation before anything is written.
pub fn extraction_schema() -> Value {
    let page_types: Vec<_> = PageType::ALL.iter().map(|t| t.as_str()).collect();
    let relations: Vec<_> = Relation::ALL.iter().map(|r| r.as_str()).collect();
    let via: Vec<_> = Via::ALL.iter().map(|v| v.as_str()).collect();
    let text = json!({ "type": "string", "minLength": 1 });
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
                "type": { "enum": page_types },
                "quote": text,
            })),
            "facts": list(json!({
                "about": text,
                "statement": text,
                "via": { "enum": via },
                "since": optional,
                "until": optional,
                "quote": text,
            })),
            "relations": list(json!({
                "from": text,
                "relation": { "enum": relations },
                "note": optional,
                "to": text,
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
