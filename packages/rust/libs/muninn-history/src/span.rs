//! When something was true, as far as the dates on a page say.
//!
//! Days are numbers such as 20261018, so that they can be compared. A month
//! or a year stands for its first and its last possible day, and whether such
//! a day exists does not matter.

use muninn_format::{FactDate, Labels};

/// The first and the last day that a date may mean.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Days {
    first: u32,
    last: u32,
}

impl Days {
    /// An approximate date also takes in the units next to it, and an
    /// approximate day the whole month.
    fn of(date: FactDate) -> Self {
        let year = u32::from(date.year());
        let months = year * 12;
        let about = u32::from(date.is_approximate());
        let (first, last) = match (date.month(), date.day()) {
            (None, _) => (months.saturating_sub(12 * about), months + 11 + 12 * about),
            (Some(month), day) => {
                let month = months + u32::from(month) - 1;
                if let Some(day) = day.filter(|_| about == 0) {
                    let day = month / 12 * 10_000 + (month % 12 + 1) * 100 + u32::from(day);
                    return Self {
                        first: day,
                        last: day,
                    };
                }
                let about = if day.is_some() { 0 } else { about };
                (month.saturating_sub(about), month + about)
            }
        };
        let day = |month: u32, day: u32| month / 12 * 10_000 + (month % 12 + 1) * 100 + day;
        Self {
            first: day(first, 1),
            last: day(last, 31),
        }
    }
}

/// Whether something was true at a time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Then {
    Yes,
    /// The dates are too rough to tell, or nobody said when it began.
    Maybe,
    No,
}

/// From when until when something was true.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    /// When it began, if anybody said so.
    pub(crate) since: Option<FactDate>,
    pub(crate) until: Option<FactDate>,
    /// When Muninn heard of it. It was true by then.
    pub(crate) learned: FactDate,
}

impl Span {
    pub(crate) const fn of(labels: &Labels) -> Self {
        Self {
            since: labels.since,
            until: labels.until,
            learned: labels.learned,
        }
    }

    /// For sorting: the first day that is known, and the first day that it
    /// may have ended.
    pub(crate) fn days(&self) -> (u32, u32) {
        let end = self.until.map_or(u32::MAX, |until| Days::of(until).first);
        (Days::of(self.since.unwrap_or(self.learned)).first, end)
    }

    /// Whether it was true at some point of a day, month or year. On the day
    /// that it ended it was no longer true.
    pub(crate) fn at(&self, asked: FactDate) -> Then {
        let asked = Days::of(asked);
        let start = self.since.map_or(
            Days {
                first: 0,
                last: Days::of(self.learned).last,
            },
            Days::of,
        );
        let end = self.until.map_or(
            Days {
                first: u32::MAX,
                last: u32::MAX,
            },
            Days::of,
        );
        if start.first > asked.last || end.last <= asked.first {
            Then::No
        } else if start.last <= asked.last && end.first > asked.first {
            Then::Yes
        } else {
            Then::Maybe
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> FactDate {
        FactDate::parse(text).expect("a date")
    }

    fn then(since: Option<&str>, until: Option<&str>, asked: &str) -> Then {
        let span = Span {
            since: since.map(date),
            until: until.map(date),
            learned: date("2026-10-18"),
        };
        span.at(date(asked))
    }

    #[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-002"))]
    #[test]
    fn rough_dates_give_rough_answers() {
        let (yes, maybe, no) = (Then::Yes, Then::Maybe, Then::No);
        let cases = [
            (Some("2024-06"), Some("2026-10-20"), "2025", yes),
            (Some("2024-06"), None, "2024", yes),
            (Some("2024-06"), None, "2024-05-31", no),
            (Some("2024-06"), None, "2024-06-10", maybe),
            (Some("2024"), None, "2024-06", maybe),
            (Some("~2024"), None, "2023", maybe),
            (Some("~2024"), None, "2022", no),
            (Some("~2024-01"), None, "2023-12", maybe),
            (Some("~2024-01-20"), None, "2023-12", no),
            (Some("2024"), Some("2026-10-20"), "2026-10-20", no),
            (Some("2024"), Some("2026-10-20"), "2026-10-19", yes),
            (Some("2024"), Some("2026-10"), "2026-10-05", maybe),
            // Nobody said when it began, but it was true when it was heard.
            (None, None, "2024", maybe),
            (None, None, "2026-10-18", yes),
            (None, None, "2027", yes),
            (None, Some("2026-10-20"), "2027", no),
        ];
        for (since, until, asked, expected) in cases {
            let found = then(since, until, asked);
            assert_eq!(found, expected, "{since:?} {until:?} {asked}");
        }
    }
}
