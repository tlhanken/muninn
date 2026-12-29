//! Labels on entries, imports and confirmation.

use std::fs;

use muninn_store::{confirm, import};
use muninn_vocab::{Level, Origin, Trust};

use crate::common::{Household, at, people, said, visit};

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-RECORD-001"))]
#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-RECORD-002"))]
#[test]
fn entries_say_who_was_there_and_private_is_the_default() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    household.save(&talk, said("p_robin", "hello"), 0);
    let text = fs::read_to_string(household.transcript()).expect("a file");
    assert!(text.contains("\npeople: [a_muninn, p_robin]\n"), "{text}");
    let heading = "\n## m_1 p_robin {at:2026-10-18T08:00:00Z source:typed level:private trust:yes ";
    assert!(text.contains(heading), "{text}");
}

const NOTES: &str =
    "---\ntitle: Garden\n---\n\nIntro\n\n## Beds\n\n```\n# not a heading\n```\n\n## Tools\nA rake";

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-IMPORT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-IMPORT-002"))]
#[test]
fn imports_start_untrusted_and_leave_the_originals_alone() {
    let household = Household::new();
    let notes = household.folder.path().join("notes");
    fs::create_dir_all(notes.join("deep")).expect("a folder");
    fs::write(notes.join("deep/garden.qmd"), NOTES).expect("a file");
    fs::write(notes.join("photo.md"), [0xff]).expect("a file");
    let robin = people(&["p_robin"]);
    let first = import(&household.lock(), &notes, "s_v1", &robin, at(0)).expect("imported");
    assert_eq!((first.files, first.stored, first.skipped.len()), (1, 3, 1));
    let again = import(&household.lock(), &notes, "s_v1", &robin, at(1)).expect("imported");
    assert_eq!((again.stored, again.duplicates), (0, 3));

    let entries = household.entries();
    let text: String = entries.iter().map(|(_, e)| e.text.as_str()).collect();
    assert_eq!(text, NOTES);
    for (_, entry) in &entries {
        assert_eq!(
            (entry.origin, entry.trust),
            (Origin::Imported, Trust::Untrusted)
        );
        assert_eq!((entry.by.as_str(), entry.level), ("s_v1", Level::Private));
    }
    assert_eq!(
        fs::read_to_string(notes.join("deep/garden.qmd")).expect("a file"),
        NOTES
    );
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-TRUST-003"))]
#[test]
fn a_person_can_confirm_entries() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    let first = household.save(&talk, said("a_muninn", "one"), 0).stored;
    household.save(&talk, said("a_muninn", "two"), 0);
    let confirmed = |ids: &[String], by: &str| confirm(&household.lock(), ids, by, at(1));

    let error = confirmed(&first, "a_muninn").expect_err("an agent");
    assert_eq!(error.code(), "NotAPerson");
    // Sam may not read this space, and is not told that the entry exists.
    assert_eq!(confirmed(&first, "p_sam").expect("nothing"), 0);
    assert_eq!(confirmed(&first, "p_robin").expect("confirmed"), 1);
    let trust = || {
        household
            .entries()
            .iter()
            .map(|(_, e)| e.trust)
            .collect::<Vec<_>>()
    };
    assert_eq!(trust(), [Trust::Trusted, Trust::Untrusted]);
    assert_eq!(
        household.entries()[0].1.confirmed.as_deref(),
        Some("p_robin")
    );

    let episode = first[0].split('#').next().expect("an episode").to_owned();
    assert_eq!(confirmed(&[episode], "p_robin").expect("confirmed"), 1);
    assert_eq!(trust(), [Trust::Trusted, Trust::Trusted]);
    assert_eq!(muninn_store::verify(&household.home).expect("checked"), []);
}
