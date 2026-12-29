//! The vocabulary as other crates see it.

use muninn_vocab::{Confidence, Level, PageType, Relation, Trust, extraction_schema};
use serde_json::{Value, json};

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-003"))]
#[test]
fn the_strictest_level_wins() {
    use Level::{KeepLocal, Open, Private};
    assert_eq!(Level::strictest([Open, KeepLocal, Private]), KeepLocal);
    assert_eq!(Level::strictest([Open, Private]), Private);
    assert_eq!(Level::strictest([Open, Open]), Open);
    assert_eq!(Level::strictest([]), Private);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-005"))]
#[test]
fn one_untrusted_source_is_enough() {
    use Trust::{Trusted, Untrusted};
    assert_eq!(Trust::combined([Trusted, Untrusted, Trusted]), Untrusted);
    assert_eq!(Trust::combined([Trusted, Trusted]), Trusted);
    assert_eq!(Trust::combined([]), Untrusted);
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-TYPES-002"))]
#[test]
fn events_are_not_conversations() {
    assert_eq!(PageType::parse("event"), Some(PageType::Event));
    assert_eq!(PageType::parse("episode"), Some(PageType::Episode));
    assert_ne!(PageType::Event, PageType::Episode);
    assert!(Relation::Participant.allows(PageType::Event, PageType::Person));
    assert!(!Relation::Participant.allows(PageType::Episode, PageType::Person));
}

#[test]
fn every_word_reads_back_as_itself() {
    assert!(
        PageType::ALL
            .iter()
            .all(|t| PageType::parse(t.as_str()) == Some(*t))
    );
    assert!(
        Relation::ALL
            .iter()
            .all(|r| Relation::parse(r.as_str()) == Some(*r))
    );
    assert!(
        Confidence::ALL
            .iter()
            .all(|c| Confidence::parse(c.as_str()) == Some(*c))
    );
    assert_eq!(Relation::parse("Parent_of"), None);
}

#[test]
fn inverses_agree_with_each_other() {
    for relation in Relation::ALL {
        let Some(inverse) = relation.inverse() else {
            continue;
        };
        assert_eq!(inverse.inverse(), Some(*relation), "{relation}");
        for from in PageType::ALL {
            for to in PageType::ALL {
                assert_eq!(
                    relation.allows(*from, *to),
                    inverse.allows(*to, *from),
                    "{relation}: {from} to {to}"
                );
            }
        }
    }
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-SCHEMA-001"))]
#[test]
fn the_schema_offers_exactly_the_vocabulary() {
    let schema = extraction_schema();
    let words = |pointer: &str| -> Vec<String> {
        schema
            .pointer(pointer)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let types: Vec<_> = PageType::ALL.iter().map(ToString::to_string).collect();
    let relations: Vec<_> = Relation::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(
        words("/properties/entities/items/properties/type/enum"),
        types
    );
    assert_eq!(
        words("/properties/relations/items/properties/relation/enum"),
        relations
    );
}

/// Where two JSON values first differ, as a JSON pointer.
fn first_difference(committed: &Value, generated: &Value, at: &str) -> Option<String> {
    match (committed, generated) {
        (Value::Object(a), Value::Object(b)) => a.keys().chain(b.keys()).find_map(|key| {
            let at = format!("{at}/{key}");
            match (a.get(key), b.get(key)) {
                (Some(a), Some(b)) => first_difference(a, b, &at),
                _ => Some(at),
            }
        }),
        (Value::Array(a), Value::Array(b)) => (0..a.len().max(b.len())).find_map(|i| {
            let at = format!("{at}/{i}");
            match (a.get(i), b.get(i)) {
                (Some(a), Some(b)) => first_difference(a, b, &at),
                _ => Some(at),
            }
        }),
        _ => (committed != generated).then(|| at.to_owned()),
    }
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-SCHEMA-002"))]
#[test]
fn the_committed_schema_is_current() {
    let committed: Value =
        serde_json::from_str(include_str!("../schema/extraction.json")).expect("valid JSON");
    let difference = first_difference(&committed, &extraction_schema(), "");
    assert_eq!(
        difference, None,
        "schema/extraction.json is out of date; run `muninn schema` to regenerate it"
    );
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-SCHEMA-002"))]
#[test]
fn a_stale_schema_names_its_first_difference() {
    let mut stale = extraction_schema();
    let types = "/properties/entities/items/properties/type/enum";
    *stale.pointer_mut(types).expect("the list of types") = json!(["person", "robot"]);
    assert_eq!(
        first_difference(&stale, &extraction_schema(), ""),
        Some(format!("{types}/1"))
    );
}
