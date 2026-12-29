//! Lost and changed entries are noticed, and backups work.

use std::fs;

use muninn_store::{backup, compare, end, restore, verify};

use crate::common::{Household, at, entries, said, visit};

fn talked() -> Household {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    for text in ["one", "two", "three"] {
        household.save(&talk, said("p_robin", text), 0);
    }
    end(&household.lock(), &talk, at(1)).expect("ended");
    household
}

fn codes(household: &Household) -> Vec<(&'static str, Option<u32>)> {
    let problems = verify(&household.home).expect("checked");
    problems.iter().map(|p| (p.code, p.entry)).collect()
}

#[cfg_attr(any(), bloomery("MUNINN-CARE-INTEGRITY-001"))]
#[test]
fn missing_entries_are_named() {
    let household = talked();
    let path = household.transcript();
    let text = fs::read_to_string(&path).expect("a file");
    let place = |n: u32| text.find(&format!("## m_{n}")).expect("an entry");
    let middle = text[..place(2)].to_owned() + &text[place(3)..];
    fs::write(&path, middle).expect("a file");
    assert_eq!(codes(&household), [("MissingEntry", Some(2))]);
    fs::write(&path, &text[..place(3)]).expect("a file");
    assert_eq!(codes(&household), [("MissingEntry", Some(3))]);
    fs::remove_file(&path).expect("removed");
    assert_eq!(codes(&household), [("MissingEpisode", None)]);
    // It is still named after more commits.
    let talk = visit("chat 2", &["p_robin"]);
    household.save(&talk, said("p_robin", "later"), 10);
    end(&household.lock(), &talk, at(11)).expect("ended");
    assert_eq!(codes(&household), [("MissingEpisode", None)]);
}

#[cfg_attr(any(), bloomery("MUNINN-CARE-INTEGRITY-002"))]
#[test]
fn changed_entries_are_named() {
    let household = talked();
    let path = household.transcript();
    let text = fs::read_to_string(&path).expect("a file");
    for (from, to) in [
        ("> two", "> too"),
        ("m_2 p_robin", "m_2 p_sam"),
        ("> two\n", ""),
    ] {
        fs::write(&path, text.replacen(from, to, 1)).expect("a file");
        assert_eq!(codes(&household), [("ChangedEntry", Some(2))], "{from}");
    }
    // Someone who also makes a new fingerprint is caught by the last commit.
    let transcript = muninn_transcript::Transcript::parse(&text).expect("a transcript");
    let forged = transcript.rewrite(|entry| {
        (entry.number == 2).then(|| muninn_transcript::Entry {
            text: "too".to_owned(),
            ..entry.clone()
        })
    });
    fs::write(&path, forged).expect("a file");
    assert_eq!(codes(&household), [("ChangedEntry", Some(2))]);
}

#[cfg_attr(any(), bloomery("MUNINN-CARE-INTEGRITY-003"))]
#[test]
fn a_backup_can_be_restored() {
    let household = talked();
    let folder = household.folder.path();
    let drill = backup(&household.lock(), &folder.join("copy"), at(5)).expect("a backup");
    assert_eq!(drill.missing, Vec::<String>::new());
    let restored = restore(&folder.join("copy"), &folder.join("new host")).expect("restored");
    assert_eq!(entries(&restored), household.entries());
    assert_eq!(
        compare(&household.home, &restored)
            .expect("compared")
            .missing
            .len(),
        0
    );
    assert_eq!(verify(&restored).expect("checked"), []);
}

#[cfg_attr(any(), bloomery("MUNINN-CARE-INTEGRITY-004"))]
#[test]
fn a_backup_never_replaces_anything_else() {
    let household = talked();
    let folder = household.folder.path();
    let photos = folder.join("photos");
    fs::create_dir(&photos).expect("a folder");
    fs::write(photos.join("cat.png"), "cat").expect("a file");
    let refused = |target: &std::path::Path| {
        backup(&household.lock(), target, at(5))
            .expect_err("refused")
            .code()
    };
    assert_eq!(refused(&photos), "NotABackup");
    assert_eq!(refused(&household.home.root().join("copy")), "InsideHome");
    assert_eq!(refused(folder), "InsideHome");
    assert!(photos.join("cat.png").is_file());
}
