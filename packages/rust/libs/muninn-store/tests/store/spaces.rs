//! Who may know what.

use muninn_store::{Home, Recalled, end, log_recall};
use muninn_vocab::{Level, Trust};

use crate::common::{Household, at, people, said, visit};

#[cfg_attr(any(), bloomery("MUNINN-SPACE-AUDIENCE-001"))]
#[test]
fn words_go_to_the_space_of_those_present() {
    let household = Household::new();
    household.save(
        &visit("1", &["p_robin", "a_muninn"]),
        said("p_robin", "a secret"),
        0,
    );
    household.save(
        &visit("2", &["p_robin", "p_sam"]),
        said("p_sam", "dinner"),
        0,
    );
    household.save(
        &visit("3", &["p_sam", "p_robin"]),
        said("p_sam", "lunch"),
        0,
    );
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(s, e)| (s, e.text))
        .collect();
    let expected = [
        ("a_muninn+p_robin", "a secret"),
        ("p_robin+p_sam", "dinner"),
        ("p_robin+p_sam", "lunch"),
    ];
    assert_eq!(kept, expected.map(|(s, t)| (s.to_owned(), t.to_owned())));
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-AUDIENCE-002"))]
#[test]
fn each_space_is_its_own_repository() {
    let household = Household::new();
    for ids in [&["p_robin"][..], &["p_robin", "p_sam"]] {
        let talk = visit("1", ids);
        household.save(&talk, said("p_robin", "hello"), 0);
        end(&household.lock(), &talk, at(1)).expect("ended");
    }
    let spaces = household.spaces();
    assert_eq!(spaces.len(), 2);
    for space in &spaces {
        let repository = gix::open(space.path()).expect("a repository");
        let folder = repository
            .workdir()
            .expect("files")
            .canonicalize()
            .expect("a path");
        assert_eq!(folder, space.path().canonicalize().expect("a path"));
    }
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-AUDIENCE-003"))]
#[test]
fn a_space_is_readable_only_when_everyone_present_is_a_member() {
    let household = Household::new();
    let lock = household.lock();
    let space = lock
        .add_space("home", &people(&["p_robin", "p_sam"]), at(0))
        .expect("a space");
    assert!(space.readable_since(&people(&["p_robin"])).is_some());
    assert!(
        space
            .readable_since(&people(&["p_robin", "p_sam"]))
            .is_some()
    );
    assert_eq!(
        space.readable_since(&people(&["p_robin", "a_muninn"])),
        None
    );
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-AUDIENCE-004"))]
#[test]
fn a_new_member_reads_only_from_then_on() {
    let household = Household::new();
    let lock = household.lock();
    lock.add_space("home", &people(&["p_robin"]), at(0))
        .expect("a space");
    let space = lock.join("home", "p_sam", at(30)).expect("joined");
    assert_eq!(
        space.readable_since(&people(&["p_robin", "p_sam"])),
        Some(at(30))
    );
    assert!(space.readable_since(&people(&["p_robin"])) < Some(at(0)));
}

fn recalled(space: &str, level: Level) -> Recalled {
    Recalled {
        space: space.to_owned(),
        episode: "ep_1".to_owned(),
        number: 1,
        level,
        trust: Trust::Trusted,
    }
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-CARRY-001"))]
#[test]
fn agents_carry_nothing_to_someone_who_joins() {
    let household = Household::new();
    let alone = visit("1", &["p_robin", "a_muninn"]);
    household.save(&alone, said("p_robin", "Sam's gift is a kite"), 0);
    // Sam walks in, and the same agent goes on talking.
    let together = visit("1", &["p_robin", "p_sam", "a_muninn"]);
    household.save(&together, said("p_sam", "hello"), 1);
    household.save(&together, said("a_muninn", "I ordered the kite"), 2);
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(s, e)| (s, e.text))
        .collect();
    let expected = [
        ("a_muninn+p_robin", "Sam's gift is a kite"),
        ("a_muninn+p_robin", "I ordered the kite"),
        ("a_muninn+p_robin+p_sam", "hello"),
    ];
    assert_eq!(kept, expected.map(|(s, t)| (s.to_owned(), t.to_owned())));
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-CARRY-001"))]
#[test]
fn what_an_agent_was_shown_limits_who_reads_its_words() {
    let household = Household::new();
    household
        .lock()
        .add_space("pair", &people(&["p_robin", "a_muninn"]), at(0))
        .expect("a space");
    let alone = visit("1", &["p_robin", "a_muninn"]);
    let shown = [recalled("pair", Level::Private)];
    log_recall(&household.lock(), &alone, &shown, true, at(0)).expect("logged");
    // Another program continues after a restart. Only the files remain.
    let home = Home::open(household.home.root()).expect("a home");
    let together = visit("1", &["p_robin", "p_sam", "a_muninn"]);
    let entry = said("a_muninn", "about that");
    muninn_store::save(
        &home.lock().expect("the lock"),
        &together,
        vec![entry],
        at(1),
    )
    .expect("saved");
    assert_eq!(household.entries()[0].0, "pair");
}

#[cfg_attr(any(), bloomery("MUNINN-SPACE-CARRY-002"))]
#[test]
fn an_agents_words_are_as_private_as_what_it_read() {
    let household = Household::new();
    let talk = visit("1", &["p_robin", "a_muninn"]);
    let open = |by: &str| muninn_store::NewEntry {
        level: Some(Level::Open),
        ..said(by, "words")
    };
    household.save(&talk, open("p_robin"), 0);
    household.save(&talk, open("a_muninn"), 0);
    let shown = [recalled("a_muninn+p_robin", Level::KeepLocal)];
    log_recall(&household.lock(), &talk, &shown, false, at(1)).expect("logged");
    household.save(&talk, open("a_muninn"), 2);
    household.save(&talk, open("p_robin"), 2);
    let levels: Vec<_> = household.entries().iter().map(|(_, e)| e.level).collect();
    assert_eq!(
        levels,
        [Level::Open, Level::Open, Level::KeepLocal, Level::Open]
    );
}

#[test]
fn a_home_without_its_empty_folder_still_works() {
    let household = Household::new();
    let folder = household.home.root().join("spaces");
    std::fs::remove_dir(&folder).expect("an empty folder");
    assert!(household.home.spaces().expect("spaces").is_empty());
    let home = household.home.lock().expect("the lock");
    let robin = ["p_robin".to_owned()].into();
    let now = muninn_transcript::Timestamp::from_unix(0);
    home.add_space("robin", &robin, now).expect("a space");
}

#[test]
fn people_can_go_on_alone_after_someone_joined_their_space() {
    let household = Household::new();
    let alone = |session| visit(session, &["p_robin", "a_muninn"]);
    household.save(&alone("1"), said("p_robin", "a kite"), 0);
    let home = household.home.lock().expect("the lock");
    home.join("a_muninn+p_robin", "p_sam", at(1))
        .expect("joined");
    drop(home);
    household.save(&alone("2"), said("p_robin", "a secret"), 2);
    let kept = household.entries();
    let secret = kept.iter().find(|(_, e)| e.text == "a secret");
    assert_eq!(secret.expect("saved").0, "a_muninn+p_robin-2");
}
