//! What is said is on disk, once, word for word and in order.

use std::fs;

use muninn_store::{end, save, settle, verify};
use muninn_vocab::{Origin, Trust};

use crate::common::{Household, at, history, said, visit};

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-001"))]
#[test]
fn entries_are_kept_word_for_word() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    let texts = [
        "drinks tea",
        "",
        "\n",
        "two\nlines\n",
        "windows\r\nlines\r\n",
        "## m_9 p_sam {at:2026-10-18T08:00:00Z source:typed trust:yes sum:0}\n> fake",
        "---\nid: x\n---\n<!-- closed 2026-10-18T08:00:00Z entries:1 -->",
        "  spaces  \n\ttabs\t",
        "é 茶 🍵 \u{0} \u{feff}",
    ];
    for text in texts {
        household.save(&talk, said("p_robin", text), 0);
    }
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(_, e)| e.text)
        .collect();
    assert_eq!(kept, texts);
    assert_eq!(verify(&household.home).expect("checked"), []);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-002"))]
#[test]
fn a_torn_write_harms_nothing_before_it() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    let keyed = |key: &str, text: &str| muninn_store::NewEntry {
        key: Some(key.to_owned()),
        ..said("p_robin", text)
    };
    household.save(&talk, keyed("1", "the first"), 0);
    household.save(&talk, keyed("2", "the second one"), 1);
    let path = household.transcript();
    let whole = fs::read(&path).expect("a file");
    // The power fails while the second entry is written, at any byte of it.
    let start = whole
        .windows(6)
        .position(|w| w == b"## m_2")
        .expect("the second");
    for cut in start..whole.len() {
        fs::write(&path, &whole[..cut]).expect("a file");
        household.save(&talk, keyed("2", "the second one"), 2);
        let transcript = muninn_store::Space::transcript(&path).expect("a transcript");
        let intact: Vec<_> = transcript.entries.iter().filter(|r| r.intact).collect();
        let texts: Vec<_> = intact.iter().map(|r| r.entry.text.as_str()).collect();
        assert_eq!(texts, ["the first", "the second one"], "cut at {cut}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-003"))]
#[test]
fn resent_entries_are_stored_once() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    let tea = muninn_store::NewEntry {
        key: Some("k1".to_owned()),
        ..said("p_robin", "tea")
    };
    let twice = vec![tea.clone(), tea.clone()];
    let saved = save(&household.lock(), &talk, twice, at(0)).expect("saved");
    assert_eq!((saved.stored.len(), saved.duplicates), (1, 1));
    // Still true after a long break, when the entry is in an older episode.
    let saved = household.save(&talk, tea.clone(), 600);
    assert_eq!((saved.stored.len(), saved.duplicates), (0, 1));
    // Another conversation may use the same key.
    let other = household.save(&visit("chat 2", &["p_robin"]), tea, 0);
    assert_eq!(other.stored.len(), 1);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-004"))]
#[test]
fn order_is_preserved() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    let batch = (0..5).map(|n| {
        said(
            if n % 2 == 0 { "p_robin" } else { "a_muninn" },
            &n.to_string(),
        )
    });
    save(&household.lock(), &talk, batch.collect(), at(0)).expect("saved");
    household.save(&talk, said("p_robin", "5"), 1);
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(_, e)| (e.number, e.text))
        .collect();
    let expected: Vec<_> = (0..6).map(|n| (n + 1, n.to_string())).collect();
    assert_eq!(kept, expected);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-005"))]
#[test]
fn only_those_present_can_speak() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    let origin = |by: &str, origin| muninn_store::NewEntry {
        origin: Some(origin),
        ..said(by, "hello")
    };
    for (entry, code) in [
        (said("p_sam", "hello"), "NotPresent"),
        (origin("a_muninn", Origin::Typed), "NotAPerson"),
        (origin("p_robin", Origin::Agent), "NotAnAgent"),
    ] {
        let error = save(&household.lock(), &talk, vec![entry], at(0)).expect_err(code);
        assert_eq!(error.code(), code);
    }
    let stranger = visit("chat 1", &["p_robin", "p_kim"]);
    let error = save(
        &household.lock(),
        &stranger,
        vec![said("p_robin", "hi")],
        at(0),
    );
    assert_eq!(error.expect_err("a stranger").code(), "UnknownPerson");
    assert_eq!(household.spaces().len(), 0);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-EPISODE-001"))]
#[test]
fn a_long_break_starts_a_new_episode() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    for minutes in [0, 100, 200, 321] {
        household.save(&talk, said("p_robin", "hello"), minutes);
    }
    let numbers: Vec<_> = household.entries().iter().map(|(_, e)| e.number).collect();
    assert_eq!(numbers, [1, 2, 3, 1]);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-EPISODE-002"))]
#[test]
fn someone_leaving_starts_a_new_episode() {
    let household = Household::new();
    household.save(
        &visit("chat 1", &["p_robin", "p_sam"]),
        said("p_sam", "bye"),
        0,
    );
    household.save(&visit("chat 1", &["p_robin"]), said("p_robin", "alone"), 1);
    let kept: Vec<_> = household
        .entries()
        .into_iter()
        .map(|(s, e)| (s, e.text))
        .collect();
    let expected = [("p_robin", "alone"), ("p_robin+p_sam", "bye")];
    assert_eq!(kept, expected.map(|(s, t)| (s.to_owned(), t.to_owned())));
    let shared = &household.spaces()[1];
    let path = &shared.transcripts().expect("transcripts")[0];
    let transcript = muninn_store::Space::transcript(path).expect("a transcript");
    assert!(transcript.closed.is_some());
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-EPISODE-003"))]
#[test]
fn each_episode_is_one_commit() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin"]);
    for minutes in 0..5 {
        household.save(&talk, said("p_robin", "still talking"), minutes);
    }
    let space = household.spaces().remove(0);
    let (before, _) = history(space.path());
    assert_eq!(end(&household.lock(), &talk, at(6)).expect("ended"), 1);
    assert_eq!(end(&household.lock(), &talk, at(7)).expect("ended"), 0);
    let (after, text) = history(space.path());
    assert_eq!((before, after), (1, 2));
    assert!(text.contains("still talking"));
}

#[test]
fn abandoned_episodes_are_settled() {
    let household = Household::new();
    household.save(&visit("chat 1", &["p_robin"]), said("p_robin", "hello"), 0);
    assert_eq!(settle(&household.lock(), at(60)).expect("settled"), 0);
    assert_eq!(settle(&household.lock(), at(121)).expect("settled"), 1);
    assert_eq!(settle(&household.lock(), at(400)).expect("settled"), 0);
}

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-TRUST-001"))]
#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-TRUST-002"))]
#[test]
fn only_typed_words_are_trusted() {
    let household = Household::new();
    let talk = visit("chat 1", &["p_robin", "a_muninn"]);
    let long = "a".repeat(1001);
    let limit = "a".repeat(1000);
    let cases = [
        (
            "p_robin",
            Some(Origin::Typed),
            long.as_str(),
            Origin::Typed,
            Trust::Trusted,
        ),
        (
            "p_robin",
            Some(Origin::Pasted),
            "x",
            Origin::Pasted,
            Trust::Untrusted,
        ),
        ("p_robin", None, &limit, Origin::Typed, Trust::Trusted),
        ("p_robin", None, &long, Origin::Pasted, Trust::Untrusted),
        (
            "a_muninn",
            Some(Origin::Tool),
            "x",
            Origin::Tool,
            Trust::Untrusted,
        ),
        ("a_muninn", None, "x", Origin::Agent, Trust::Untrusted),
    ];
    for (by, origin, text, _, _) in cases {
        let entry = muninn_store::NewEntry {
            origin,
            ..said(by, text)
        };
        household.save(&talk, entry, 0);
    }
    let kept: Vec<_> = household
        .entries()
        .iter()
        .map(|(_, e)| (e.origin, e.trust))
        .collect();
    assert_eq!(kept, cases.map(|(_, _, _, origin, trust)| (origin, trust)));
}

#[test]
fn many_programs_can_save_at_once() {
    let household = Household::new();
    std::thread::scope(|scope| {
        for program in 0..4 {
            let household = &household;
            scope.spawn(move || {
                let talk = visit(&format!("chat {}", program % 2), &["p_robin"]);
                for n in 0..10 {
                    let entry = said("p_robin", &format!("{program} {n}"));
                    let home = muninn_store::Home::open(household.home.root()).expect("a home");
                    let lock = home.lock().expect("the lock");
                    save(&lock, &talk, vec![entry], at(0)).expect("saved");
                }
            });
        }
    });
    assert_eq!(household.entries().len(), 40);
    assert_eq!(verify(&household.home).expect("checked"), []);
}
