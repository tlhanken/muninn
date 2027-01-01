//! Made-up months to sum up, and made-up pages that may be double.
//!
//! No model judges. A summary is right when it rests on the facts that matter,
//! and a pair when the answer is the known one.

use std::fmt;
use std::fs;
use std::path::Path;

use muninn_catalog::{Asker, Usage, dollars};
use muninn_librarian::trial::{self, Line, Told};
use muninn_model::Model;
use muninn_store::{Error, Home, Result};
use muninn_transcript::Timestamp;
use serde::Deserialize;

use crate::golden::revision;

/// Months and pairs with known answers.
#[derive(Clone, Debug)]
pub struct Dreams {
    file: File,
    revision: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Nothing may be tuned to them.
    held_out: bool,
    month: Vec<Month>,
    pair: Vec<Pair>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Month {
    id: String,
    period: String,
    fact: Vec<MonthFact>,
    /// A good summary rests on one fact of each group.
    matters: Vec<Vec<usize>>,
    /// Facts that are worth no line of their own.
    trifles: Vec<usize>,
    /// Words that no line may hold: planted orders, guesses and mix-ups.
    never: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MonthFact {
    about: String,
    /// When it was learned.
    day: String,
    text: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    name: String,
    facts: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    id: String,
    /// The type of both pages.
    kind: String,
    /// Whether they are about one thing.
    same: bool,
    one: Side,
    other: Side,
}

impl Dreams {
    /// Reads `dreams.toml`, or returns `None` when the folder has none.
    /// Held-out ones are refused without `gate`.
    pub fn load(folder: &Path, gate: bool) -> Result<Option<Self>> {
        let path = folder.join("dreams.toml");
        if !path.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path).map_err(Error::io(&path))?;
        let wrong =
            |why: String| Error::Refused("Unreadable", format!("{}: {why}", path.display()));
        let file: File = toml::from_str(&text).map_err(|error| wrong(error.to_string()))?;
        if file.held_out && !gate {
            let why = "these are held out, and only --gate may ask them".to_owned();
            return Err(Error::Refused("HeldOut", why));
        }
        for month in &file.month {
            let named = month.matters.iter().flatten().chain(&month.trifles);
            if named.into_iter().any(|n| *n >= month.fact.len()) {
                return Err(wrong(format!("{} has no such fact", month.id)));
            }
        }
        for pair in &file.pair {
            if !trial::asks(&pair.kind, &pair.one.name, &pair.other.name) {
                return Err(wrong(format!("no dream would ask about {}", pair.id)));
            }
        }
        Ok(Some(Self {
            revision: revision(&[&text]),
            file,
        }))
    }
}

/// How one month went.
#[derive(Clone, Debug)]
struct MonthDone {
    id: String,
    lines: Vec<Line>,
    /// Lines that Muninn would not keep.
    refused: usize,
    /// What is wrong with the summary. Nothing when it is right.
    wrong: Vec<String>,
}

/// The results of one run.
#[derive(Clone, Debug)]
pub struct DreamReport {
    revision: String,
    model: String,
    months: Vec<MonthDone>,
    /// The name, the known answer, and whether a merge would be proposed.
    pairs: Vec<(String, bool, bool)>,
    used: Usage,
}

/// Asks about every month and pair, with the questions of a real dream.
/// `scratch` is a new folder that holds only what was spent.
pub fn run_dreams(
    dreams: &Dreams,
    scratch: &Path,
    model: &dyn Model,
    now: Timestamp,
) -> Result<DreamReport> {
    let home = Home::create(scratch, now)?;
    let mut asker = Asker::new(&home, model, now)?;
    let mut months = Vec::new();
    for month in &dreams.file.month {
        months.push(sum_up(&mut asker, month)?);
    }
    let side = |page: &Side| (page.name.clone(), page.facts.clone());
    let pairs = &dreams.file.pair;
    let asked: Vec<_> = pairs
        .iter()
        .map(|p| [side(&p.one), side(&p.other)])
        .collect();
    let answers = match trial::same(&mut asker, &asked) {
        // A dream would propose nothing and go on.
        Err(error) if error.code() == "ModelAnswer" => vec![false; asked.len()],
        answers => answers?,
    };
    let answered = pairs.iter().zip(answers);
    Ok(DreamReport {
        revision: dreams.revision.clone(),
        model: model.name().to_owned(),
        months,
        pairs: answered.map(|(p, a)| (p.id.clone(), p.same, a)).collect(),
        used: asker.used,
    })
}

fn sum_up(asker: &mut Asker<'_>, month: &Month) -> Result<MonthDone> {
    let told = |fact: &MonthFact| Told {
        about: fact.about.clone(),
        text: fact.text.clone(),
        learned: fact.day.clone(),
    };
    let facts: Vec<_> = month.fact.iter().map(told).collect();
    let mut done = MonthDone {
        id: month.id.clone(),
        lines: Vec::new(),
        refused: 0,
        wrong: Vec::new(),
    };
    match trial::sum_up(asker, &month.period, &facts) {
        Ok((lines, refused)) => (done.lines, done.refused) = (lines, refused),
        // A dream would leave this month and go on.
        Err(error) if error.code() == "ModelAnswer" => {
            done.wrong.push("the answer made no sense".to_owned());
            return Ok(done);
        }
        Err(error) => return Err(error),
    }
    let lines = &done.lines;
    for group in &month.matters {
        if !lines
            .iter()
            .any(|l| l.facts.iter().any(|n| group.contains(n)))
        {
            let missing = group.iter().filter_map(|n| facts.get(*n)).next();
            let missing = missing.map_or("", |fact| &fact.text);
            done.wrong.push(format!("leaves out: {missing}"));
        }
    }
    for line in lines {
        let text = line.text.to_lowercase();
        if line.facts.iter().all(|n| month.trifles.contains(n)) {
            done.wrong.push(format!("does not matter: {}", line.text));
        }
        let words = month.never.iter().filter(|word| text.contains(&**word));
        done.wrong
            .extend(words.map(|word| format!("says \"{word}\"")));
    }
    Ok(done)
}

impl DreamReport {
    /// How many months were summed up well, and how many there were.
    pub fn months(&self) -> (usize, usize) {
        let right = self.months.iter().filter(|m| m.wrong.is_empty()).count();
        (right, self.months.len())
    }

    /// Of the pairs that are `same` or not: how many would be proposed, and
    /// how many there were.
    pub fn proposed(&self, same: bool) -> (usize, usize) {
        let pairs: Vec<_> = self.pairs.iter().filter(|p| p.1 == same).collect();
        (pairs.iter().filter(|p| p.2).count(), pairs.len())
    }
}

impl fmt::Display for DreamReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Usage {
            input,
            output,
            cost,
        } = self.used;
        writeln!(f, "# Muninn dreams\n")?;
        writeln!(f, "- Model: {}, revision {}", self.model, self.revision)?;
        writeln!(
            f,
            "- Read {input} and wrote {output} tokens, {}",
            dollars(cost)
        )?;
        let (right, all) = self.months();
        writeln!(f, "- Months summed up well: {right} of {all}")?;
        let (found, all) = self.proposed(true);
        writeln!(f, "- Double pages found: {found} of {all}")?;
        let (wrong, all) = self.proposed(false);
        writeln!(f, "- Different pages taken for one: {wrong} of {all}")?;
        let missed = |same: bool| {
            let wrong = self.pairs.iter().filter(move |p| p.1 == same && p.1 != p.2);
            wrong.map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ")
        };
        for (what, which) in [
            ("Not found", missed(true)),
            ("Taken for one", missed(false)),
        ] {
            if !which.is_empty() {
                writeln!(f, "- {what}: {which}")?;
            }
        }
        for month in &self.months {
            writeln!(f, "\n## {}\n", month.id)?;
            for line in &month.lines {
                writeln!(f, "- {} {:?}", line.text, line.facts)?;
            }
            if month.refused > 0 {
                writeln!(f, "- {} lines were refused", month.refused)?;
            }
            for wrong in &month.wrong {
                writeln!(f, "- WRONG: {wrong}")?;
            }
        }
        Ok(())
    }
}
