//! Dates that keep the precision they were written in.

use std::fmt;

/// A year, month or day, exact or approximate.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FactDate {
    approximate: bool,
    year: u16,
    month: Option<u8>,
    day: Option<u8>,
}

impl FactDate {
    /// Reads `2026`, `2026-10`, `2026-10-18` or any of these after `~`.
    pub fn parse(text: &str) -> Option<Self> {
        let (approximate, text) = match text.strip_prefix('~') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let mut parts = text.split('-');
        let year = number(parts.next()?, 4)?;
        let month = parts
            .next()
            .map(|m| number(m, 2))
            .map_or(Some(None), some)?;
        let day = parts
            .next()
            .map(|d| number(d, 2))
            .map_or(Some(None), some)?;
        if parts.next().is_some() {
            return None;
        }
        let date = Self {
            approximate,
            year,
            month: month.map(u8::try_from).transpose().ok()?,
            day: day.map(u8::try_from).transpose().ok()?,
        };
        date.exists().then_some(date)
    }

    /// Whether the date is marked as approximate.
    pub const fn is_approximate(self) -> bool {
        self.approximate
    }

    /// The year.
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, when it is known.
    pub const fn month(self) -> Option<u8> {
        self.month
    }

    /// The day of the month, when it is known.
    pub const fn day(self) -> Option<u8> {
        self.day
    }

    fn exists(self) -> bool {
        let Some(month) = self.month else {
            return true;
        };
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return false,
        };
        self.day.is_none_or(|day| (1..=days).contains(&day))
    }
}

/// Turns "present but unreadable" into a failure and keeps "present".
fn some(value: Option<u16>) -> Option<Option<u16>> {
    value.map(Some)
}

fn number(text: &str, digits: usize) -> Option<u16> {
    let valid = text.len() == digits && text.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| text.parse().ok()).flatten()
}

impl fmt::Display for FactDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.approximate {
            f.write_str("~")?;
        }
        write!(f, "{:04}", self.year)?;
        if let Some(month) = self.month {
            write!(f, "-{month:02}")?;
        }
        if let Some(day) = self.day {
            write!(f, "-{day:02}")?;
        }
        Ok(())
    }
}
