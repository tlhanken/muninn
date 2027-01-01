//! Secrets are kept out, and removed for good when one gets in.

use std::fs;
use std::path::Path;

use muninn_store::{backup, confirm, end, purge, verify};

use crate::common::{Household, at, history, said, visit};

#[cfg_attr(any(), bloomery("MUNINN-SECRET-SCAN-001"))]
#[test]
fn known_secrets_are_never_written() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    // Built from parts, so that this file does not look like a leak itself.
    let github = ["gh", "p_", &"a1B2".repeat(9)].concat();
    let block = [
        "-----BEGIN OPENSSH PRIVATE ",
        "KEY-----\nb3Blb\nAAAA\n-----END OPENSSH PRIVATE KEY-----",
    ]
    .concat();
    let text = format!("use {github}, then\n{block}\nand task-based planning with sk-ill");
    let saved = household.save(&talk, said("p_robin", &text), 0);
    assert_eq!(saved.secrets, ["GitHub token", "private key"]);
    let kept = &household.entries()[0].1.text;
    assert_eq!(
        kept,
        "use [GitHub token removed], then\n[private key removed]\nand task-based planning with sk-ill"
    );
}

/// Every file under a folder that contains the words, Git's objects included.
fn holds(folder: &Path, words: &str) -> Vec<String> {
    let mut found = Vec::new();
    for file in fs::read_dir(folder).expect("a folder") {
        let path = file.expect("a file").path();
        if path.is_dir() {
            if path.ends_with(".git") && history(folder).1.contains(words) {
                found.push(path.display().to_string());
            }
            found.extend(holds(&path, words));
        } else if String::from_utf8_lossy(&fs::read(&path).expect("a file")).contains(words) {
            found.push(path.display().to_string());
        }
    }
    found
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-001"))]
#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-002"))]
#[test]
fn a_purge_leaves_no_copy() {
    let household = Household::new();
    let copy = household.folder.path().join("copy");
    let secret = "hunter two\nspans lines";
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    household.save(&talk, said("p_robin", &format!("the code is {secret}!")), 0);
    let reply = household
        .save(&talk, said("a_muninn", "noted: hunter two"), 0)
        .stored;
    end(&household.lock(), &talk, at(1)).expect("ended");
    // A later change means that the history holds two versions.
    confirm(&household.lock(), &reply, "p_robin", at(2)).expect("confirmed");
    backup(&household.lock(), &copy, at(3)).expect("a backup");
    let space = household.spaces().remove(0);
    let (commits, before) = history(space.path());
    let sum = household.entries()[0].1.sum();
    assert!(before.contains(&sum));

    let purged = purge(&household.lock(), secret, "p_robin", at(4)).expect("purged");
    assert_eq!(
        (purged.files, purged.backups, purged.unreachable.len()),
        (1, 1, 0)
    );
    // The fingerprint would let someone test a guess.
    for words in ["spans lines", sum.as_str()] {
        assert_eq!(holds(household.folder.path(), words), Vec::<String>::new());
    }
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(_, e)| e.text)
        .collect();
    assert_eq!(kept, ["the code is [purged]!", "noted: hunter two"]);
    let (after, _) = history(space.path());
    assert_eq!(after, commits + 1);
    let note = fs::read_to_string(space.path().join("purges.md")).expect("a note");
    assert_eq!(
        note,
        "- 2026-10-18T08:04:00Z p_robin purged a secret from 1 files\n"
    );
    assert_eq!(verify(&household.home).expect("checked"), []);
}

#[test]
fn a_purge_reaches_old_versions_and_names_what_it_cannot_reach() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    household.save(&talk, said("p_robin", "hello"), 0);
    let space = household.spaces().remove(0);
    let page = space.path().join("notes.md");
    fs::write(&page, "the word is swordfish").expect("a file");
    end(&household.lock(), &talk, at(1)).expect("ended");
    fs::write(&page, "gone").expect("a file");
    household.save(&talk, said("p_robin", "hello again"), 2);
    end(&household.lock(), &talk, at(3)).expect("ended");
    let config = space.path().join(".git/config");
    let remote = fs::read_to_string(&config).expect("a file") + "[remote \"nas\"]\n\turl = /nas\n";
    fs::write(&config, remote).expect("a file");

    let purged = purge(&household.lock(), "swordfish", "p_robin", at(4)).expect("purged");
    assert_eq!(purged.files, 0);
    assert_eq!(purged.unreachable.len(), 1, "{purged:?}");
    assert!(!history(space.path()).1.contains("swordfish"));
    let error = purge(&household.lock(), "tea", "p_robin", at(5)).expect_err("too short");
    assert_eq!(error.code(), "TooShort");
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-004"))]
#[test]
fn a_purge_finds_every_way_of_writing_it() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    household.save(&talk, said("p_robin", "hello"), 0);
    let space = household.spaces().remove(0);
    let secret = "blue \"kestrel\" \\42\nmoss  fern";
    let page = space.path().join("notes.md");
    let forms = [
        "title: \"blue \\\"kestrel\\\" \\\\42 moss fern\"",
        "because: blue \"kestrel\" \\42 moss fern.",
        "> blue \"kestrel\" \\42\n> moss  fern",
        "blue kestrel stays",
    ];
    fs::write(&page, forms.join("\n")).expect("a file");
    let named = space.path().join("blue-kestrel-42-moss-fern.md");
    fs::write(&named, "a page").expect("a file");
    let linking = space.path().join("other.md");
    fs::write(&linking, "- knows [[blue-kestrel-42-moss-fern]]").expect("a file");
    end(&household.lock(), &talk, at(1)).expect("ended");
    let purged = purge(&household.lock(), secret, "p_robin", at(4)).expect("purged");
    let text = fs::read_to_string(&page).expect("a file");
    let kept = "title: \"[purged]\"\nbecause: [purged].\n> [purged]\nblue kestrel stays";
    assert_eq!(text, kept);
    assert_eq!(
        purged.unreachable,
        [
            format!("a link in {}", linking.display()),
            format!("the name of {}", named.display()),
        ]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-007"))]
#[test]
fn a_purge_that_was_cut_off_can_be_run_again() {
    let household = Household::new();
    let copy = household.folder.path().join("copy");
    let talk = visit("chat 1", &["p_robin"]);
    household.save(&talk, said("p_robin", "the word is swordfish"), 0);
    end(&household.lock(), &talk, at(1)).expect("ended");
    let space = household.spaces().remove(0);
    let registry = household.home.root().join("registry");
    // As after a cut while the old history was being deleted.
    let cut = |folder: &Path| {
        for name in [".git-muninn-old", ".git-muninn-new"] {
            let rest = folder.join(name);
            fs::create_dir_all(&rest).expect("a folder");
            fs::write(rest.join("part"), "swordfish").expect("a file");
        }
    };
    cut(space.path());
    cut(&registry);
    purge(&household.lock(), "swordfish", "p_robin", at(2)).expect("purged");
    assert_eq!(
        holds(household.folder.path(), "swordfish"),
        Vec::<String>::new()
    );

    // No backup takes the rest along, and the next commit clears it too.
    cut(space.path());
    backup(&household.lock(), &copy, at(3)).expect("a backup");
    assert_eq!(
        holds(household.folder.path(), "swordfish"),
        Vec::<String>::new()
    );
    cut(space.path());
    household.save(&talk, said("p_robin", "hello"), 4);
    end(&household.lock(), &talk, at(5)).expect("ended");
    assert_eq!(
        holds(household.folder.path(), "swordfish"),
        Vec::<String>::new()
    );

    // Cut between the two renames, the old history is the one that counts.
    let (commits, _) = history(space.path());
    fs::rename(
        space.path().join(".git"),
        space.path().join(".git-muninn-old"),
    )
    .expect("moved");
    purge(&household.lock(), "nothing like it", "p_robin", at(6)).expect("purged");
    assert_eq!(history(space.path()).0, commits);
}
