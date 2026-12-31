//! The `{...}` block at the end of a fact or relation.

use std::fmt;

use muninn_vocab::{Confidence, Flag, Keep, Level, Trust, Via};

use crate::{FactDate, LineError};

/// Where a statement came from, who may see it and how sure it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Labels {
    /// When it became true.
    pub since: Option<FactDate>,
    /// When it stopped being true.
    pub until: Option<FactDate>,
    /// When Muninn learned it.
    pub learned: FactDate,
    /// The ID of whoever said it.
    pub by: String,
    /// How it arrived.
    pub via: Via,
    /// How likely it is to be right.
    pub conf: Confidence,
    /// Which models may read it, as written. See [`Labels::level`].
    pub written_level: Option<Level>,
    /// Whether it is trusted, as written. See [`Labels::trust`].
    pub written_trust: Option<Trust>,
    /// The archive lines it rests on.
    pub ev: Vec<String>,
    /// When it last came up again.
    pub seen: Option<FactDate>,
    /// The ID of the fact that replaced it.
    pub replaced_by: Option<String>,
    /// Whether every conversation starts with it.
    pub keep: Option<Keep>,
    /// A special state.
    pub flag: Option<Flag>,
}

/// Every label, in the order it is written.
const ORDER: [&str; 13] = [
    "since",
    "until",
    "learned",
    "by",
    "via",
    "conf",
    "level",
    "trust",
    "ev",
    "seen",
    "replaced_by",
    "keep",
    "flag",
];

impl Labels {
    /// Which models may read it. A missing label means private.
    pub fn level(&self) -> Level {
        self.written_level.unwrap_or(Level::Private)
    }

    /// Whether it is trusted. A missing label means untrusted.
    pub fn trust(&self) -> Trust {
        self.written_trust.unwrap_or(Trust::Untrusted)
    }

    /// Reads the text between the braces, reporting every problem in it.
    pub(crate) fn parse(text: &str) -> Result<Self, Vec<LineError>> {
        let mut raw = Raw::read(text);
        let since = raw.date("since");
        let until = raw.date("until");
        let learned = raw.date("learned");
        let by = raw.id("by");
        let via = raw.word("via", Via::parse, |value| invalid("via", value));
        let conf = raw.word("conf", Confidence::parse, LineError::InvalidConfidence);
        let written_level = raw.word("level", Level::parse, LineError::InvalidLevel);
        let written_trust = raw.word("trust", Trust::parse, LineError::InvalidTrust);
        let ev = raw.evidence();
        let seen = raw.date("seen");
        let replaced_by = raw.id("replaced_by");
        let keep = raw.word("keep", Keep::parse, |value| invalid("keep", value));
        let flag = raw.word("flag", Flag::parse, |value| invalid("flag", value));

        match (learned, by, via, conf, ev) {
            (Some(learned), Some(by), Some(via), Some(conf), Some(ev)) => {
                let labels = Self {
                    since,
                    until,
                    learned,
                    by,
                    via,
                    conf,
                    written_level,
                    written_trust,
                    ev,
                    seen,
                    replaced_by,
                    keep,
                    flag,
                };
                // An unreadable trust label has been reported already.
                if raw.errors.is_empty() {
                    raw.errors.extend(labels.validate().err());
                }
                raw.finish(labels)
            }
            _ => Err(raw.errors),
        }
    }

    /// Checks labels built in code rather than read from a file.
    pub(crate) fn validate(&self) -> Result<(), LineError> {
        let too_sure = self.trust() == Trust::Untrusted && self.conf > Confidence::Medium;
        if too_sure {
            return Err(LineError::ConfidenceTooHigh);
        }
        if !is_id(&self.by) {
            return Err(invalid("by", self.by.clone()));
        }
        if let Some(id) = self.replaced_by.as_ref().filter(|id| !is_id(id)) {
            return Err(invalid("replaced_by", id.clone()));
        }
        if self.ev.is_empty() {
            return Err(LineError::MissingLabel("ev"));
        }
        match self.ev.iter().find(|span| !is_span(span)) {
            Some(span) => Err(invalid("ev", span.clone())),
            None => Ok(()),
        }
    }

    fn value(&self, label: &str) -> Option<String> {
        match label {
            "since" => self.since.map(|d| d.to_string()),
            "until" => self.until.map(|d| d.to_string()),
            "learned" => Some(self.learned.to_string()),
            "by" => Some(self.by.clone()),
            "via" => Some(self.via.to_string()),
            "conf" => Some(self.conf.to_string()),
            // A missing level or trust is written out as what it means.
            "level" => Some(self.level().to_string()),
            "trust" => Some(self.trust().to_string()),
            "ev" => Some(self.ev.join(",")),
            "seen" => self.seen.map(|d| d.to_string()),
            "replaced_by" => self.replaced_by.clone(),
            "keep" => self.keep.map(|k| k.to_string()),
            "flag" => self.flag.map(|f| f.to_string()),
            _ => None,
        }
    }
}

impl fmt::Display for Labels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let written: Vec<_> = ORDER
            .iter()
            .filter_map(|label| Some(format!("{label}:{}", self.value(label)?)))
            .collect();
        write!(f, "{{{}}}", written.join(" "))
    }
}

/// An ID is one word that can stand inside the braces and brackets.
pub fn is_id(text: &str) -> bool {
    !text.is_empty()
        && !text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "{}[]".contains(c))
}

fn is_span(text: &str) -> bool {
    is_id(text) && !text.contains(',')
}

fn invalid(label: &'static str, value: String) -> LineError {
    LineError::InvalidValue { label, value }
}

/// Labels as written, with the problems found so far.
struct Raw<'a> {
    pairs: Vec<(&'a str, &'a str)>,
    errors: Vec<LineError>,
}

impl<'a> Raw<'a> {
    fn read(text: &'a str) -> Self {
        let mut raw = Self {
            pairs: Vec::new(),
            errors: Vec::new(),
        };
        for word in text.split_whitespace() {
            match word.split_once(':') {
                Some((label, value)) if ORDER.contains(&label) => {
                    if raw.pairs.iter().any(|(seen, _)| *seen == label) {
                        raw.errors.push(LineError::DuplicateLabel(label.to_owned()));
                    } else {
                        raw.pairs.push((label, value));
                    }
                }
                _ => raw.errors.push(LineError::UnknownLabel(word.to_owned())),
            }
        }
        raw
    }

    /// The value of a label. A missing required label is reported.
    fn get(&mut self, label: &'static str) -> Option<&'a str> {
        let value = self.pairs.iter().find(|(l, _)| *l == label).map(|p| p.1);
        let required = ["learned", "by", "via", "conf", "ev"].contains(&label);
        if value.is_none() && required {
            self.errors.push(LineError::MissingLabel(label));
        }
        value
    }

    fn word<T>(
        &mut self,
        label: &'static str,
        parse: fn(&str) -> Option<T>,
        error: fn(String) -> LineError,
    ) -> Option<T> {
        let value = self.get(label)?;
        let parsed = parse(value);
        if parsed.is_none() {
            self.errors.push(error(value.to_owned()));
        }
        parsed
    }

    fn date(&mut self, label: &'static str) -> Option<FactDate> {
        let value = self.get(label)?;
        self.keep(label, value, FactDate::parse(value))
    }

    fn id(&mut self, label: &'static str) -> Option<String> {
        let value = self.get(label)?;
        self.keep(label, value, is_id(value).then(|| value.to_owned()))
    }

    fn evidence(&mut self) -> Option<Vec<String>> {
        let value = self.get("ev")?;
        let spans: Vec<_> = value.split(',').map(str::to_owned).collect();
        let valid = spans.iter().all(|span| is_span(span));
        self.keep("ev", value, valid.then_some(spans))
    }

    fn keep<T>(&mut self, label: &'static str, value: &str, parsed: Option<T>) -> Option<T> {
        if parsed.is_none() {
            self.errors.push(invalid(label, value.to_owned()));
        }
        parsed
    }

    fn finish(self, labels: Labels) -> Result<Labels, Vec<LineError>> {
        if self.errors.is_empty() {
            Ok(labels)
        } else {
            Err(self.errors)
        }
    }
}
