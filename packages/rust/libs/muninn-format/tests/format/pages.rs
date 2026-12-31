//! Pages keep their bytes.

use crate::common::{LABELS, page, with_body};
use muninn_format::{CURRENT_FORMAT, Fact, Format, Page, PageError, RelationLine};
use muninn_vocab::PageType;

const V1: &str = "---\ntitle: \"Garden notes\"\ntags: [plants, 'late, summer']\nkernel: python3\n---\n\n# Garden notes\n\n```{python}\n#| echo: false\nprint(\"[[not a link]]\")\n```\n\n## Facts\n\n- Tomatoes like sun, see [[Tomatoes]]\n";

fn full_page() -> String {
    with_body(
        "person",
        "Robin",
        &format!(
            "# Robin\n\nSome words.\n\n## Facts\n\n- [f_1] drinks tea {LABELS}\n- a line someone typed by hand\n- [f_2] plays chess {LABELS}\n\n## Relations\n\n- [r_1] child_of → [[Sam]] {LABELS}\n\n## Notes\n\nThe end."
        ),
    )
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-001"))]
#[test]
fn unchanged_pages_stay_identical() {
    let full = full_page();
    let samples = [
        "",
        "\n",
        "no header, no newline",
        "---\nnever: closed\n\ttext  \n",
        "---\r\nid: a\r\nformat: 1\r\n---\r\nmixed\nendings\r\n\r\n",
        "\u{feff}---\nid: a\n---\ntrailing   \n\n\n",
        V1,
        &full,
        &full.replace('\n', "\r\n"),
    ];
    for sample in samples {
        assert_eq!(page(sample).to_string(), sample);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-002"))]
#[test]
fn one_change_touches_one_line() {
    let new = Fact::parse(&format!("- [f_1] drinks coffee {LABELS}")).expect("a fact");
    for newline in ["\n", "\r\n"] {
        let before = full_page().replace('\n', newline);
        let mut page = page(&before);
        assert!(page.replace_fact(&new));
        assert_eq!(
            page.to_string(),
            before.replace("drinks tea", "drinks coffee")
        );
    }
}

#[test]
fn replacing_an_absent_fact_changes_nothing() {
    let new = Fact::parse(&format!("- [f_9] drinks coffee {LABELS}")).expect("a fact");
    let mut page = page(&full_page());
    assert!(!page.replace_fact(&new));
    assert_eq!(page.to_string(), full_page());
}

#[test]
fn additions_go_at_the_end_of_their_section() {
    let fact = Fact::parse(&format!("- [f_3] likes rain {LABELS}")).expect("a fact");
    let mut existing = page(&full_page());
    existing.add_fact(&fact);
    let expected = full_page().replace("\n\n## Relations", &format!("\n{fact}\n\n## Relations"));
    assert_eq!(existing.to_string(), expected);

    let relation = RelationLine::parse(&format!("- [r_2] knows → [[Kim]] {LABELS}")).expect("one");
    let mut bare = page("---\r\nid: a\r\nformat: 1\r\n---\r\nno newline at the end");
    bare.add_relation(&relation);
    bare.add_relation(&relation);
    assert_eq!(
        bare.to_string(),
        format!(
            "---\r\nid: a\r\nformat: 1\r\n---\r\nno newline at the end\r\n\r\n## Relations\r\n\r\n{relation}\r\n{relation}\r\n"
        )
    );

    let mut empty = page("---\nid: a\nformat: 1\n---\n## Facts\n\n## Notes\n");
    empty.add_fact(&fact);
    assert_eq!(
        empty.to_string(),
        format!("---\nid: a\nformat: 1\n---\n## Facts\n\n{fact}\n\n## Notes\n")
    );
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-003"))]
#[test]
fn new_pages_carry_a_format_number() {
    let title = "The \"big\" trip: \\ part [1]\n---";
    let page = Page::create("e_1", PageType::Event, title).expect("a page");
    assert!(page.to_string().contains("\nformat: 1\n"));
    assert_eq!(page.format(), Format::V2(CURRENT_FORMAT));
    assert_eq!(page.problems(), []);
    assert_eq!(page.field("type").as_deref(), Some("event"));
    assert_eq!(
        page.field("title").as_deref(),
        Some("The \"big\" trip: \\ part [1] ---")
    );
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-004"))]
#[test]
fn newer_formats_are_refused() {
    for found in ["2", "0", "10", "1.5"] {
        let error = Page::parse(&format!("---\nformat: {found}\n---\n")).expect_err("too new");
        assert_eq!(
            error,
            PageError::UnsupportedFormat {
                found: found.to_owned(),
                supported: 1
            }
        );
        assert!(error.to_string().contains(&format!("format {found},")));
        assert!(error.to_string().contains("up to 1"));
    }
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-005"))]
#[test]
fn files_without_a_number_are_v1() {
    for quarto in ["format: html", "format:\n  html:\n    toc: true"] {
        let page = page(&format!("---\n{quarto}\n---\n"));
        assert_eq!(page.format(), Format::V1);
    }
    let page = page(V1);
    assert_eq!(page.format(), Format::V1);
    assert_eq!(page.problems(), []);
    assert_eq!(page.facts(), []);
    assert_eq!(page.field("title").as_deref(), Some("Garden notes"));
    let links: Vec<_> = page
        .links()
        .into_iter()
        .map(|l| (l.0, l.1.target))
        .collect();
    assert_eq!(links, [(16, "Tomatoes".to_owned())]);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-006"))]
#[test]
fn missing_header_fields_are_named() {
    let bare = page("---\nformat: 1\ntitle: \"\"\n---\n");
    let missing = ["id", "type", "title"].map(PageError::MissingField);
    assert_eq!(bare.problems(), missing);
    let unclosed = page("---\nid: a\nformat: 1\ntype: person\ntitle: A\n");
    assert_eq!(unclosed.problems(), [PageError::UnclosedHeader]);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-PAGE-007"))]
#[test]
fn unknown_header_fields_survive() {
    let text = format!(
        "---\nid: a\nformat: 1\nmood: {{odd: [yaml, 'here']}}  # why\nnested:\n  deep: |\n    text\ntype: person\ntitle: A\n---\n## Facts\n- [f_1] old {LABELS}\n"
    );
    let mut page = page(&text);
    page.replace_fact(&Fact::parse(&format!("- [f_1] new {LABELS}")).expect("a fact"));
    assert_eq!(page.to_string(), text.replace("old", "new"));
}

#[test]
fn aliases_are_read_in_both_yaml_forms() {
    let expected = ["Bobby", "Smith, R."];
    for aliases in [
        "aliases: [Bobby, \"Smith, R.\"]",
        "aliases:\n  - Bobby\n  - 'Smith, R.'",
        "aliases:\n- Bobby\n- Smith, R.",
    ] {
        assert_eq!(page(&format!("---\n{aliases}\n---\n")).aliases(), expected);
    }
}

#[test]
fn other_names_change_and_nothing_else_does() {
    let names = ["The \"old\" pump".to_owned(), "a, b".to_owned()];
    let line = "aliases: [\"The \\\"old\\\" pump\", \"a, b\"]\n";
    for old in ["", "aliases: [x]\n", "aliases:\n  - x\n- y\n"] {
        let text = |aliases: &str| {
            format!("---\nid: n_a\nformat: 1\n{aliases}type: thing\ntitle: A\n---\n\n# A\n")
        };
        let mut page = Page::parse(&text(old)).expect("a page");
        page.set_aliases(&names);
        assert_eq!(page.aliases(), names);
        assert_eq!(page.field("title").as_deref(), Some("A"));
        let same = page.to_string().replace(line, "") == text("");
        assert!(same, "{page}");
        assert_eq!(
            Page::parse(&page.to_string()).expect("a page").aliases(),
            names
        );
    }
}
