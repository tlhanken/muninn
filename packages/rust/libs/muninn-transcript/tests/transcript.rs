//! Moments and conversations survive being written and read.

use muninn_transcript::{Entry, Timestamp, Transcript};
use muninn_vocab::{Level, Origin};

fn at(text: &str) -> Timestamp {
    Timestamp::parse(text).expect("a valid moment")
}

fn episode(texts: &[&str]) -> String {
    let start = at("2026-10-18T08:00:00Z");
    let mut text = Transcript::header("ep_1", "s", &["p_robin".to_owned()], start);
    for (number, words) in (1..).zip(texts) {
        let entry = Entry {
            number,
            by: "p_robin".to_owned(),
            at: start,
            origin: Origin::Typed,
            level: Level::Private,
            trust: Origin::Typed.trust(),
            key: None,
            confirmed: None,
            text: (*words).to_owned(),
        };
        text.push_str(&entry.to_string());
    }
    text
}

#[test]
fn moments_are_read_back() {
    for text in [
        "1969-12-31T23:59:59Z",
        "2000-02-29T00:00:00Z",
        "2026-10-18T14:02:05Z",
        "2100-03-01T00:00:00Z",
    ] {
        assert_eq!(at(text).to_string(), text);
    }
    assert_eq!(at("1970-01-02T00:00:01Z").unix(), 86_401);
}

#[test]
fn moments_that_do_not_exist_are_refused() {
    for text in [
        "2026-10-18",
        "2026-02-30T00:00:00Z",
        "2026-10-18T24:00:00Z",
        "2026-10-18T1:00:00Z",
        "2026-10-18T10:00:00",
    ] {
        assert_eq!(Timestamp::parse(text), None, "{text}");
    }
}

#[test]
#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-INTAKE-001"))]
fn words_that_look_like_markup_are_read_back() {
    let texts = [
        "## m_9 p_robin {at:now}",
        "",
        "a\n\n> b\n<!-- closed -->",
        " c ",
    ];
    let transcript = Transcript::parse(&episode(&texts)).expect("an episode");
    let read: Vec<_> = transcript.entries.iter().map(|r| &r.entry.text).collect();
    assert_eq!(read, texts);
    assert!(transcript.entries.iter().all(|r| r.intact));
    assert!(transcript.broken.is_empty() && transcript.closed.is_none());
}

#[test]
fn rewriting_changes_only_the_chosen_entry() {
    let before = episode(&["one", "two", "three"]);
    let transcript = Transcript::parse(&before).expect("an episode");
    let after = transcript.rewrite(|entry| {
        let text = "2".to_owned();
        (entry.number == 2).then(|| Entry {
            text,
            ..entry.clone()
        })
    });
    assert_eq!(after, episode(&["one", "2", "three"]));
}
