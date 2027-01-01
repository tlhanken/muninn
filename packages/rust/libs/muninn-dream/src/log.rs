//! What the log of a space says, and how it is written and read.

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::fs;

use muninn_catalog::{Filed, Question, Usage, dollars};
use muninn_disk::{file, git};
use muninn_format::Folder;
use muninn_librarian::Waits;
use muninn_model::Model;
use muninn_store::{Error, Locked, Result, Space, purged_since};
use muninn_transcript::Timestamp;
use muninn_vocab::Level;

use crate::Done;

const LIMIT: &str = "the daily limit was reached";
const CHANGED: &str = "something changed meanwhile";
const ANSWER: &str = "the answer of the model made no sense";

/// What one dream did in one space.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    /// When it began.
    pub at: Timestamp,
    /// The model, if there was one.
    pub asked: Option<Asked>,
    /// What was done and left.
    pub items: Vec<Item>,
}

/// What was asked of a model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asked {
    /// Its name.
    pub model: String,
    /// What it may read.
    pub clearance: Level,
    /// What it took.
    pub used: Usage,
}

/// One thing that a dream did, or could not do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    /// A conversation was filed.
    Filed {
        /// Its ID.
        episode: String,
        /// How many facts were known already.
        known: usize,
        /// How many a check refused.
        refused: usize,
    },
    /// A new fact from the conversation above, and the file it is in.
    New(String, String),
    /// A month or year was summed up.
    SummedUp(String),
    /// Two pages may be one.
    Proposed(String),
    /// A skill was put away.
    PutAway(String),
    /// Two skills are one now: their names, and the new one's.
    Merged([String; 2], String),
    /// A conversation has to wait, and why.
    Left(String, String),
    /// A month or year has to wait, and why.
    LeftPeriod(String, String),
    /// The search for double pages has to wait, and why.
    LeftPairs(String),
    /// The search for skills that overlap has to wait, and why.
    LeftSkills(String),
    /// The model was asked something.
    Asked(Question),
}

impl Display for Item {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Filed {
                episode,
                known,
                refused,
            } => write!(
                f,
                "- Filed {episode}: {known} known already, {refused} refused"
            ),
            Self::New(id, page) => write!(f, "  - {id} on [[{page}]]"),
            Self::SummedUp(period) => write!(f, "- Summed up [[{period}]]"),
            Self::Proposed(id) => write!(f, "- Proposed {id}"),
            Self::PutAway(name) => write!(f, "- Put away skill {name}"),
            Self::Merged([one, other], into) => {
                write!(f, "- Merged skills {one} and {other} into {into}")
            }
            Self::LeftSkills(why) => write!(f, "- Left skills that overlap: {why}"),
            Self::Left(episode, why) => write!(f, "- Left {episode}: {why}"),
            Self::LeftPeriod(period, why) => write!(f, "- Left month or year {period}: {why}"),
            Self::LeftPairs(why) => write!(f, "- Left double pages: {why}"),
            Self::Asked(question) => {
                write!(f, "- Asked {}", question.prompt)?;
                if let Some(fingerprint) = &question.fingerprint {
                    write!(f, ", fingerprint {fingerprint}")?;
                }
                write!(f, ": {}", question.shown.join(" "))
            }
        }
    }
}

impl Item {
    fn parse(line: &str) -> Option<Self> {
        if let Some(line) = line.strip_prefix("  - ") {
            let (id, page) = line.strip_suffix("]]")?.split_once(" on [[")?;
            return Some(Self::New(id.to_owned(), page.to_owned()));
        }
        let line = line.strip_prefix("- ")?;
        let after = |start| line.strip_prefix(start);
        let pair = |text: &str| {
            let (what, why) = text.split_once(": ")?;
            Some((what.to_owned(), why.to_owned()))
        };
        if let Some((asked, shown)) = after("Asked ").and_then(pair) {
            let (prompt, fingerprint) = asked
                .split_once(", fingerprint ")
                .map_or((&*asked, None), |(prompt, print)| (prompt, Some(print)));
            return Some(Self::Asked(Question {
                prompt: prompt.to_owned(),
                fingerprint: fingerprint.map(str::to_owned),
                shown: shown.split_whitespace().map(str::to_owned).collect(),
            }));
        }
        if let Some((episode, counts)) = after("Filed ").and_then(pair) {
            let (known, refused) = counts.split_once(" known already, ")?;
            return Some(Self::Filed {
                episode,
                known: known.parse().ok()?,
                refused: refused.strip_suffix(" refused")?.parse().ok()?,
            });
        }
        if let Some(period) = after("Summed up [[") {
            return Some(Self::SummedUp(period.strip_suffix("]]")?.to_owned()));
        }
        if let Some(why) = after("Left double pages: ") {
            return Some(Self::LeftPairs(why.to_owned()));
        }
        if let Some(why) = after("Left skills that overlap: ") {
            return Some(Self::LeftSkills(why.to_owned()));
        }
        if let Some(merged) = after("Merged skills ") {
            let (both, into) = merged.split_once(" into ")?;
            let (one, other) = both.split_once(" and ")?;
            let both = [one.to_owned(), other.to_owned()];
            return Some(Self::Merged(both, into.to_owned()));
        }
        if let Some((period, why)) = after("Left month or year ").and_then(pair) {
            return Some(Self::LeftPeriod(period, why));
        }
        if let Some((episode, why)) = after("Left ").and_then(pair) {
            return Some(Self::Left(episode, why));
        }
        let proposed = after("Proposed ").map(|id| Self::Proposed(id.to_owned()));
        proposed.or_else(|| after("Put away skill ").map(|name| Self::PutAway(name.to_owned())))
    }
}

impl Display for Asked {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (model, level) = (&self.model, self.clearance);
        let Usage {
            input,
            output,
            cost,
        } = self.used;
        let cost = dollars(cost);
        write!(
            f,
            "- Model {model}, may read {level}: read {input} and wrote {output} tokens for {cost}"
        )
    }
}

impl Asked {
    fn parse(line: &str) -> Option<Self> {
        let (model, rest) = line.strip_prefix("- Model ")?.rsplit_once(", may read ")?;
        let (level, rest) = rest.split_once(": read ")?;
        let (input, rest) = rest.split_once(" and wrote ")?;
        let (output, cost) = rest.split_once(" tokens for $")?;
        Some(Self {
            model: model.to_owned(),
            clearance: Level::parse(level)?,
            used: Usage {
                input: input.parse().ok()?,
                output: output.parse().ok()?,
                // Always written with six digits after the point.
                cost: cost.replace('.', "").parse().ok()?,
            },
        })
    }
}

impl Display for Record {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "## {}\n\n", self.at)?;
        if let Some(asked) = &self.asked {
            writeln!(f, "{asked}")?;
        }
        self.items.iter().try_for_each(|item| writeln!(f, "{item}"))
    }
}

/// Every dream in a file. What a person added is passed over.
pub(crate) fn parse(text: &str) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    for line in text.lines() {
        if let Some(at) = line.strip_prefix("## ").and_then(Timestamp::parse) {
            records.push(Record {
                at,
                asked: None,
                items: Vec::new(),
            });
        } else if let Some(record) = records.last_mut() {
            record.asked = record.asked.take().or_else(|| Asked::parse(line));
            record.items.extend(Item::parse(line));
        }
    }
    records
}

/// Adds the dream to the log of each space where it did something.
pub(crate) fn write(
    home: &Locked<'_>,
    model: Option<&dyn Model>,
    done: &Done,
    now: Timestamp,
) -> Result<()> {
    for space in home.spaces()? {
        let (mut items, used) = items(&space, done);
        if purged_since(&space, now)? {
            // The model may have been shown what is gone by now.
            for item in &mut items {
                if let Item::Asked(question) = item {
                    question.fingerprint = None;
                }
            }
        }
        if items.is_empty() && used == Usage::default() {
            continue;
        }
        let record = Record {
            at: now,
            // Also when nothing was asked, because it tells who may read
            // about what is left.
            asked: model.map(|model| Asked {
                model: model.name().to_owned(),
                clearance: model.clearance(),
                used,
            }),
            items,
        };
        let month = now.date()[..7].to_owned();
        let folder = space.path().join("dreams");
        fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
        let path = folder.join(format!("{month}.md"));
        let text = if path.exists() {
            file::read(&path)?
        } else {
            header(&month)
        };
        file::write(&path, format!("{text}\n{record}").as_bytes())?;
        let message = "Write down a dream\n\nActor: a_muninn";
        git::commit(space.path(), message, now.unix())?;
    }
    Ok(())
}

fn header(month: &str) -> String {
    format!(
        "# Dreams of {month}\n\n\
         What Muninn did here by itself. `muninn show ID` reads a fact or a conversation.\n\n\
         To undo something:\n\n\
         - a fact: `muninn forget ID --by YOU`\n\
         - a skill that was put away: `muninn skill restore NAME --by YOU`\n\
         - skills that were merged: `muninn skill undo NAME VERSION --by YOU`\n\
         - a proposal: nothing happens until `muninn review accept ID --by YOU`\n"
    )
}

/// What was done in this space, and what it took.
fn items(space: &Space, done: &Done) -> (Vec<Item>, Usage) {
    let here = |(name, _): &&(String, String)| name == space.name();
    let mut items = Vec::new();
    let mut used = Usage::default();
    if let Some(dream) = &done.asked {
        let pages = places(space);
        for filed in dream.filed.each.iter().filter(|f| f.space == space.name()) {
            used += filed.used;
            items.extend(filed_items(filed, &pages));
        }
        let summed = dream.summed_up.iter().filter(here);
        items.extend(summed.map(|(_, period)| Item::SummedUp(period.clone())));
        let proposed = dream.proposed.iter().filter(here);
        items.extend(proposed.map(|(_, id)| Item::Proposed(id.clone())));
        let merged = dream
            .merged
            .iter()
            .filter(|(name, ..)| name == space.name());
        items.extend(merged.map(|(_, both, into)| Item::Merged(both.clone(), into.clone())));
        for left in dream.left.iter().filter(|l| l.space == space.name()) {
            let why = reason(left.code);
            items.push(match &left.what {
                Waits::Period(period) => Item::LeftPeriod(period.clone(), why),
                Waits::Pages => Item::LeftPairs(why),
                Waits::Skills => Item::LeftSkills(why),
            });
        }
        used += dream.used.get(space.name()).copied().unwrap_or_default();
    }
    let away = done.put_away.iter().filter(here);
    items.extend(away.map(|(_, name)| Item::PutAway(name.clone())));
    if let Some(dream) = &done.asked {
        let filed = dream.filed.each.iter().filter(|f| f.space == space.name());
        let other = dream.asked.get(space.name()).into_iter().flatten();
        let asked = filed.flat_map(|f| &f.asked).chain(other);
        items.extend(asked.cloned().map(Item::Asked));
    }
    (items, used)
}

fn filed_items(filed: &Filed, pages: &BTreeMap<String, String>) -> Vec<Item> {
    let episode = filed.episode.clone();
    if let Some(code) = filed.left {
        return vec![Item::Left(episode, reason(code))];
    }
    let mut items = vec![Item::Filed {
        episode,
        known: filed.repeated,
        refused: filed.refused,
    }];
    let new = filed.new.iter().filter_map(|id| {
        let page = pages.get(id)?;
        Some(Item::New(id.clone(), page.clone()))
    });
    items.extend(new);
    items
}

/// The file, without `.md`, of every fact and relation.
fn places(space: &Space) -> BTreeMap<String, String> {
    // Pages that cannot be read must not stop the rest of the log.
    let pages = space.pages().unwrap_or_default();
    let folder = Folder::new(pages);
    let all = folder.statements().into_iter();
    all.map(|s| (s.id.clone(), s.page.clone())).collect()
}

/// A problem in words. The words of a model or a provider stay out, because
/// they may repeat what somebody said.
fn reason(code: &str) -> String {
    match code {
        "DailyLimit" => LIMIT,
        "ModelAnswer" => ANSWER,
        "Changed" => CHANGED,
        code => code,
    }
    .to_owned()
}
