//! What the checker reports across a folder.

use crate::common::{LABELS, folder, with_body};
use muninn_format::{Finding, Severity, check};

fn found(pages: &[(&str, &str)]) -> Vec<Finding> {
    check(&folder(pages))
}

fn related(line: &str) -> Vec<Finding> {
    let alex = with_body(
        "person",
        "Alex",
        &format!("## Relations\n\n- [r_1] {line} {LABELS}\n"),
    );
    let oslo = with_body("place", "Oslo", "");
    found(&[("alex.md", &alex), ("oslo.md", &oslo)])
}

#[test]
fn a_good_folder_has_no_findings() {
    assert_eq!(related("lives_at → [[Oslo]]"), []);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-007"))]
#[test]
fn fact_ids_are_unique() {
    let fact = format!("## Facts\n\n- [f_1] drinks tea {LABELS}\n");
    let (a, b) = (
        with_body("person", "A", &fact),
        with_body("person", "B", &fact),
    );
    let findings = found(&[("a.md", &a), ("b.md", &b)]);
    let [finding] = findings.as_slice() else {
        panic!("expected one finding: {findings:?}");
    };
    assert_eq!(
        (finding.code, finding.severity),
        ("DuplicateId", Severity::Error)
    );
    assert_eq!((finding.path.as_str(), finding.line), ("b.md", 10));
    assert!(finding.message.contains("a.md:10"), "{}", finding.message);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-006"))]
#[test]
fn ambiguous_links_are_reported() {
    let pages = [
        ("x/sam.md", ""),
        ("y/sam.md", ""),
        ("z.md", "[[Sam]] [[x/sam]]\n"),
    ];
    let findings = found(&pages);
    let [finding] = findings.as_slice() else {
        panic!("expected one finding: {findings:?}");
    };
    assert_eq!(
        (finding.code, finding.severity),
        ("AmbiguousLink", Severity::Warning)
    );
    assert!(finding.message.contains("x/sam.md or y/sam.md"));
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-TYPES-001"))]
#[test]
fn only_known_page_types() {
    let findings = found(&[("a.md", &with_body("robot", "A", ""))]);
    let [finding] = findings.as_slice() else {
        panic!("expected one finding: {findings:?}");
    };
    assert_eq!((finding.code, finding.line), ("UnknownType", 4));
    assert!(finding.message.contains("robot"));
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-TYPES-003"))]
#[test]
fn only_known_relations() {
    let findings = related("teleports_to → [[Oslo]]");
    let [finding] = findings.as_slice() else {
        panic!("expected one finding: {findings:?}");
    };
    assert_eq!((finding.code, finding.line), ("UnknownRelation", 10));
    assert!(finding.message.contains("teleports_to"));
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-TYPES-004"))]
#[test]
fn free_text_goes_in_related_to() {
    assert_eq!(related("related_to:\"dreams about\" → [[Oslo]]"), []);
    let codes: Vec<_> = related("related_to → [[Oslo]]")
        .iter()
        .map(|f| f.code)
        .collect();
    assert_eq!(codes, ["MissingNote"]);
}

#[cfg_attr(any(), bloomery("MUNINN-VOCAB-TYPES-005"))]
#[test]
fn relations_fit_their_page_types() {
    let findings = related("child_of → [[Oslo]]");
    let [finding] = findings.as_slice() else {
        panic!("expected one finding: {findings:?}");
    };
    assert_eq!(finding.code, "WrongPageType");
    for part in ["child_of", "alex.md", "oslo.md"] {
        assert!(finding.message.contains(part), "{}", finding.message);
    }
}
