//! Links are written once and found from both sides.

use crate::common::{LABELS, folder, page, with_body};
use muninn_format::{Folder, RelationLine, Resolution, wiki_links};
use muninn_vocab::Relation;

fn relation(line: &str) -> RelationLine {
    RelationLine::parse(&format!("{line} {LABELS}")).expect(line)
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-001"))]
#[test]
fn links_are_written_once() {
    let alex = with_body("person", "Alex", "# Alex\n");
    let sam = with_body("person", "Sam", "# Sam\n");
    let mut alex_page = page(&alex);
    let child_of = relation("- [r_1] child_of → [[Sam]]");
    alex_page.add_relation(&child_of);
    assert_eq!(
        alex_page.to_string(),
        format!("{alex}\n## Relations\n\n{child_of}\n")
    );

    let pages = [
        ("alex.md".to_owned(), alex_page),
        ("sam.md".to_owned(), page(&sam)),
    ];
    let folder = Folder::new(pages);
    assert_eq!(folder.backlinks("sam.md").len(), 1);
    assert_eq!(folder.page("sam.md").expect("Sam").to_string(), sam);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-002"))]
#[test]
fn pages_find_their_backlinks() {
    let sam = "---\nid: s\nformat: 1\ntype: person\ntitle: Sam Reed\naliases: [Sammy]\n---\n";
    let pages = [
        ("people/sam.md", sam),
        ("a.md", "by title [[Sam Reed]]\n"),
        ("b.md", "\nby alias [[sammy|a friend]]\n"),
        (
            "c.qmd",
            "by file name [[sam#Work]] and path [[people/Sam.md]]\n",
        ),
        ("d.md", "someone else [[Samuel]] and `[[Sam]]`\n"),
    ];
    let folder = folder(&pages);
    let found: Vec<_> = folder
        .backlinks("people/sam.md")
        .iter()
        .map(|b| (b.from, b.line, b.relation))
        .collect();
    assert_eq!(
        found,
        [
            ("a.md", 1, None),
            ("b.md", 2, None),
            ("c.qmd", 1, None),
            ("c.qmd", 1, None)
        ]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-003"))]
#[test]
fn backlinks_read_the_right_way_round() {
    let body = format!(
        "## Relations\n\n- [r_1] child_of → [[Sam]] {LABELS}\n- [r_2] likes → [[Sam]] {LABELS}\n"
    );
    let alex = with_body("person", "Alex", &body);
    let sam = with_body("person", "Sam", "");
    let folder = folder(&[("alex.md", &alex), ("sam.md", &sam)]);
    let backlinks = folder.backlinks("sam.md");
    let read: Vec<_> = backlinks
        .iter()
        .map(|b| (b.relation, b.written.as_deref()))
        .collect();
    assert_eq!(
        read,
        [
            (Some(Relation::ParentOf), Some("child_of")),
            (None, Some("likes"))
        ]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-004"))]
#[test]
fn obsidian_link_forms_work() {
    let line = "[[A]] [[B#Part two]] [[C|see this]] [[D#E|F]] [[G\\|table]] ![[H]] [[#Here]] [[]] [x](y) `[[no]]` ``a ` [[no]]`` ` [[I]] [[J";
    let read: Vec<_> = wiki_links(line)
        .into_iter()
        .map(|l| (l.target, l.heading, l.text))
        .collect();
    let link = |target: &str, heading: Option<&str>, text: Option<&str>| {
        (
            target.to_owned(),
            heading.map(str::to_owned),
            text.map(str::to_owned),
        )
    };
    assert_eq!(
        read,
        [
            link("A", None, None),
            link("B", Some("Part two"), None),
            link("C", None, Some("see this")),
            link("D", Some("E"), Some("F")),
            link("G", None, Some("table")),
            link("H", None, None),
            link("I", None, None),
        ]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LINK-005"))]
#[test]
fn links_may_point_ahead() {
    let folder = folder(&[("a.md", "one\n[[Later]] and [[a]]\n")]);
    assert_eq!(folder.resolve("Later"), Resolution::Unresolved);
    assert_eq!(folder.unresolved(), [("a.md", 2, "Later".to_owned())]);
}

#[test]
fn relation_lines_read_back_as_written() {
    for line in [
        "- [r_1] child_of → [[Sam]]",
        "- [r_1] works_for → [[Sam Reed#Work|the boss]]",
        "- [r_1] related_to:\"trades [[stamps]] → with\" → [[Sam]]",
    ] {
        assert_eq!(relation(line).to_string(), format!("{line} {LABELS}"));
    }
    let typed = relation("- [r_1] related_to: \"trades with\" -> [[Sam]]");
    assert_eq!(typed.note(), Some("trades with"));
    assert_eq!(
        typed.to_string(),
        format!("- [r_1] related_to:\"trades with\" → [[Sam]] {LABELS}")
    );
    for line in [
        "- [r_1] child_of [[Sam]]",
        "- [r_1] child_of → Sam",
        "- [r_1] → [[Sam]]",
    ] {
        assert!(
            RelationLine::parse(&format!("{line} {LABELS}")).is_err(),
            "{line}"
        );
    }
}
