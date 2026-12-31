//! Facts and their labels.

use crate::common::{LABELS, page, with_body};
use muninn_format::{Fact, FactDate, Labels, LineError};
use muninn_vocab::{Confidence, Flag, Level, Trust, Via};

const REQUIRED: &str = "learned:2026-10-18 by:p_robin via:stated conf:medium ev:ep_1";

fn labels() -> Labels {
    Labels {
        since: FactDate::parse("~2026-10"),
        until: FactDate::parse("2027"),
        learned: FactDate::parse("2026-10-18").expect("a date"),
        by: "p_robin".to_owned(),
        via: Via::parse("stated").expect("a word"),
        conf: Confidence::High,
        written_level: Some(Level::KeepLocal),
        written_trust: Some(Trust::Trusted),
        ev: vec!["ep_1#L2-3".to_owned(), "ep_2".to_owned()],
        seen: FactDate::parse("2026-11-02"),
        replaced_by: Some("f_2".to_owned()),
        keep: None,
        flag: Flag::ALL.first().copied(),
    }
}

fn parse(labels: &str) -> Result<Fact, Vec<LineError>> {
    Fact::parse(&format!("- [f_1] drinks tea {{{labels}}}"))
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-002"))]
#[test]
fn a_fact_is_one_line_with_labels_in_order() {
    let fact = Fact::new("f_1", "drinks tea", labels()).expect("a fact");
    let line = fact.to_string();
    assert_eq!(line.lines().count(), 1);
    let flag = Flag::ALL.first().expect("a flag");
    assert_eq!(
        line,
        format!(
            "- [f_1] drinks tea {{since:~2026-10 until:2027 learned:2026-10-18 by:p_robin via:stated conf:high level:keep-local trust:yes ev:ep_1#L2-3,ep_2 seen:2026-11-02 replaced_by:f_2 flag:{flag}}}"
        )
    );
    assert_eq!(Fact::parse(&line), Ok(fact));
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-001"))]
#[test]
fn text_that_needs_a_second_line_is_refused() {
    for statement in ["", " ", "two\nlines", "two\rlines", " padded", "padded "] {
        let error = Fact::new("f_1", statement, labels()).expect_err("refused");
        assert_eq!(error, LineError::InvalidText("statement"));
    }
    assert!(Fact::new("f 1", "drinks tea", labels()).is_err());
    let spaced = Labels {
        by: "a b".to_owned(),
        ..labels()
    };
    assert!(Fact::new("f_1", "drinks tea", spaced).is_err());
    let unproven = Labels {
        ev: Vec::new(),
        ..labels()
    };
    assert!(Fact::new("f_1", "drinks tea", unproven).is_err());
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-003"))]
#[test]
fn any_punctuation_is_allowed() {
    // A small fixed-seed generator, so a failure can be repeated.
    let mut seed = 7_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let pieces = [
        "{", "}", ":", "[", "]", "[[", "]]", "\"", "~", "→", "->", "#", "|", ",", " ", " {", "} ",
        "] ", "- [", "conf:low", "é", "tea",
    ];
    for _ in 0..5_000 {
        let length = 1 + next(12);
        let text: String = (0..length).map(|_| pieces[next(pieces.len())]).collect();
        let statement = text.trim();
        if statement.is_empty() {
            continue;
        }
        let line = Fact::new("f_1", statement, labels())
            .expect(statement)
            .to_string();
        let read = Fact::parse(&line).expect(&line);
        assert_eq!(read.statement(), statement);
        assert_eq!(read.to_string(), line);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-004"))]
#[test]
fn missing_labels_are_named() {
    for label in ["learned", "by", "via", "conf", "ev"] {
        let rest: Vec<_> = REQUIRED
            .split(' ')
            .filter(|l| !l.starts_with(&format!("{label}:")))
            .collect();
        let errors = parse(&rest.join(" ")).expect_err("incomplete");
        assert_eq!(errors, [LineError::MissingLabel(label)]);
    }
    assert_eq!(parse("").expect_err("empty").len(), 5);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-005"))]
#[test]
fn broken_lines_are_reported_and_kept() {
    let body = format!(
        "## Facts\n\n- drinks tea\nloose text\n- [f_1] drinks tea {{conf:sure}}\n- [f_2] plays chess {LABELS}\n"
    );
    let text = with_body("person", "Robin", &body);
    let mut page = page(&text);
    let readable: Vec<_> = page.facts().iter().map(|e| e.value.is_ok()).collect();
    assert_eq!(readable, [false, false, false, true]);
    let changed = Fact::parse(&format!("- [f_2] plays go {LABELS}")).expect("a fact");
    assert!(page.replace_fact(&changed));
    assert_eq!(page.to_string(), text.replace("plays chess", "plays go"));
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-FACT-006"))]
#[test]
fn date_precision_is_kept() {
    for (text, month, day) in [
        ("2026", None, None),
        ("2026-10", Some(10), None),
        ("2024-02-29", Some(2), Some(29)),
        ("0987", None, None),
    ] {
        for (written, approximate) in [(text.to_owned(), false), (format!("~{text}"), true)] {
            let date = FactDate::parse(&written).expect(text);
            assert_eq!((date.month(), date.day()), (month, day));
            assert_eq!(date.is_approximate(), approximate);
            assert_eq!(date.to_string(), written);
        }
    }
    for text in [
        "",
        "~",
        "26",
        "2026-1",
        "2026-13",
        "2026-00",
        "2026-02-29",
        "2026-04-31",
        "2026-10-00",
        "2026-10-18-1",
        "2026-",
        "+026",
        "~~2026",
    ] {
        assert_eq!(FactDate::parse(text), None, "{text}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-001"))]
#[test]
fn there_are_three_privacy_levels() {
    for level in ["open", "private", "keep-local"] {
        let fact = parse(&format!("{REQUIRED} level:{level}")).expect(level);
        assert_eq!(fact.labels().level().to_string(), level);
    }
    let errors = parse(&format!("{REQUIRED} level:secret")).expect_err("no such level");
    assert_eq!(errors, [LineError::InvalidLevel("secret".to_owned())]);
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-002"))]
#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-004"))]
#[test]
fn missing_labels_mean_private_and_untrusted() {
    let fact = parse(REQUIRED).expect("a fact");
    assert_eq!(fact.labels().level(), Level::Private);
    assert_eq!(fact.labels().trust(), Trust::Untrusted);
    assert!(fact.to_string().contains(" level:private trust:no "));
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-006"))]
#[test]
fn confidence_is_one_of_four_words() {
    for word in ["confirmed", "high", "medium", "low"] {
        let labels = REQUIRED.replace("medium", word) + " trust:yes";
        assert_eq!(parse(&labels).expect(word).labels().conf.to_string(), word);
    }
    for word in ["0.8", "High", "certain", ""] {
        let errors = parse(&REQUIRED.replace("medium", word)).expect_err("not a word");
        assert_eq!(errors, [LineError::InvalidConfidence(word.to_owned())]);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-FORMAT-LABEL-007"))]
#[test]
fn untrusted_facts_stop_at_medium() {
    for word in ["high", "confirmed"] {
        for trust in ["", " trust:no"] {
            let labels = REQUIRED.replace("medium", word) + trust;
            assert_eq!(parse(&labels), Err(vec![LineError::ConfidenceTooHigh]));
        }
    }
    let unsure = Labels {
        written_trust: None,
        ..labels()
    };
    let refused = Fact::new("f_1", "drinks tea", unsure);
    assert_eq!(refused, Err(LineError::ConfidenceTooHigh));
}

#[test]
fn every_problem_on_a_line_is_reported() {
    let errors = parse("learned:soon by:p via:telepathy conf:low ev:a,,b mood:good conf:high odd")
        .expect_err("a broken line");
    let codes: Vec<_> = errors.iter().map(LineError::code).collect();
    assert_eq!(
        codes,
        [
            "UnknownLabel",
            "DuplicateLabel",
            "UnknownLabel",
            "InvalidValue",
            "InvalidValue",
            "InvalidValue"
        ]
    );
}
