//! Looking at skills, and changing them by hand.

use std::fmt::Write as _;
use std::path::Path;

use muninn_skill::{Draft, Page, Shelf, Side, Skill};
use muninn_store::{Error, Locked, Result, Visit};
use muninn_transcript::Timestamp;
use muninn_vocab::Level;
use serde_json::{Value, json};

use crate::told::Told;

/// What a person does with skills.
#[derive(Debug)]
pub struct Skills<'a> {
    shelf: Shelf<'a>,
    now: Timestamp,
}

impl<'a> Skills<'a> {
    /// The skills that these people may see.
    pub fn new(home: &'a Locked<'a>, visit: &'a Visit, now: Timestamp) -> Self {
        let shelf = Shelf::new(home, visit, Side::Person);
        Self { shelf, now }
    }

    /// One line for each skill in use.
    pub fn list(&self) -> Result<Told> {
        let (skills, problems) = self.shelf.list("", self.now)?;
        let mut text = String::new();
        for (skill, _) in &skills {
            let stale = if skill.stale(self.now) { ", stale" } else { "" };
            let trust = if skill.trusted() {
                ""
            } else {
                ", only in the sandbox"
            };
            let page = &skill.page;
            let _ = writeln!(
                text,
                "{}  {}\n    version {} by {}, used {} times, failed {}{stale}{trust}",
                page.name,
                page.description,
                page.version,
                writer(skill),
                skill.uses(),
                skill.failures()
            );
        }
        if skills.is_empty() {
            text += "no skills\n";
        }
        for problem in &problems {
            let _ = writeln!(text, "cannot be read: {problem}");
        }
        let listed: Vec<_> = skills.iter().map(|(skill, _)| self.json(skill)).collect();
        let json = json!({"skills": listed, "problems": problems});
        Ok(Told::new(text, json).unless(!problems.is_empty()))
    }

    /// What a skill says, and what every version of it came from.
    pub fn show(&self, name: &str) -> Result<Told> {
        let skill = self.shelf.find(name)?;
        let page = &skill.page;
        let mut text = format!("{}: {}\n", page.name, page.description);
        if skill.put_away() {
            text += "Out of use. `muninn skill restore` brings it back.\n";
        }
        let _ = writeln!(text, "\n{}\n", page.text.trim_end());
        let versions = skill.versions()?;
        for version in &versions {
            text += &history(version, page.version);
        }
        let mut json = self.json(&skill);
        json["text"] = json!(page.text);
        json["versions"] = versions.iter().map(version).collect();
        Ok(Told::new(text, json))
    }

    /// Adds a skill from a file with a name and a description on top.
    pub fn add(&self, file: &Path, level: Option<Level>, by: &str) -> Result<Told> {
        let text = std::fs::read_to_string(file).map_err(Error::io(file))?;
        // Other programs keep a skill in a folder of its name.
        let own = file.file_stem().unwrap_or_default();
        let folder = file.parent().and_then(Path::file_name).unwrap_or_default();
        let is_general = own.eq_ignore_ascii_case("skill");
        let name = if is_general { folder } else { own };
        let page = Page::parse(&name.to_string_lossy(), &text)?;
        let draft = Draft {
            name: page.name,
            description: page.description,
            text: page.text,
            ..Draft::default()
        };
        let level = level.unwrap_or(Level::Private);
        let written = self.shelf.teach(&draft, level, by, self.now)?;
        let mut text = format!("version {} of {} is in use\n", written.version, draft.name);
        if !written.secrets.is_empty() {
            let _ = writeln!(text, "left out: {}", written.secrets.join(", "));
        }
        let json = json!({
            "name": draft.name,
            "version": written.version,
            "secrets removed": written.secrets,
        });
        Ok(Told::new(text, json))
    }

    /// Takes back the version in use.
    pub fn undo(&self, name: &str, version: u32, by: &str) -> Result<Told> {
        let before = self.shelf.undo(name, version, by, self.now)?;
        let text = match before {
            Some(before) => format!("version {before} of {name} is in use again\n"),
            None => format!("{name} is out of use. `muninn skill restore` brings it back\n"),
        };
        Ok(Told::new(text, json!({"name": name, "version": before})))
    }

    /// Lets agents outside the sandbox use this version.
    pub fn confirm(&self, name: &str, version: u32, by: &str) -> Result<Told> {
        self.shelf.confirm(name, version, by, self.now)?;
        let text = format!("agents outside the sandbox use version {version} of {name} too\n");
        Ok(Told::new(text, json!({"name": name, "version": version})))
    }

    /// Never puts a skill away.
    pub fn keep(&self, name: &str, by: &str) -> Result<Told> {
        self.shelf.keep(name, by, self.now)?;
        let text = format!("{name} stays, whether it is used or not\n");
        Ok(Told::new(text, json!({"kept": name})))
    }

    /// Brings a skill back.
    pub fn restore(&self, name: &str, by: &str) -> Result<Told> {
        let skill = self.shelf.restore(name, by, self.now)?;
        let version = skill.page.version;
        let text = format!("version {version} of {name} is in use again\n");
        Ok(Told::new(text, json!({"name": name, "version": version})))
    }

    fn json(&self, skill: &Skill) -> Value {
        json!({
            "name": skill.page.name,
            "description": skill.page.description,
            "version": skill.page.version,
            "by": writer(skill),
            "level": skill.page.level.as_str(),
            "used outside the sandbox": skill.trusted(),
            "space": skill.space.name(),
            "uses": skill.uses(),
            "failures": skill.failures(),
            "stale": skill.stale(self.now),
            "in use": !skill.put_away(),
        })
    }
}

/// Puts away what nobody used.
pub fn tidy(home: &Locked<'_>, now: Timestamp) -> Result<Told> {
    let away = muninn_skill::tidy(home, now)?.into_iter();
    let names: Vec<_> = away.map(|(_, name)| name).collect();
    let mut text = format!("put away {} skills\n", names.len());
    for name in &names {
        let _ = writeln!(text, "  {name}");
    }
    Ok(Told::new(text, json!({"put away": names})))
}

fn writer(skill: &Skill) -> String {
    let by = skill.page.by.clone();
    let by = by.unwrap_or_else(|| "hand".to_owned());
    if skill.by_person() && by.starts_with("a_") {
        format!("{by}, then changed by hand")
    } else {
        by
    }
}

fn history(page: &Page, current: u32) -> String {
    let mark = if page.version == current { "*" } else { " " };
    let at = page.at.map(|at| at.to_string()).unwrap_or_default();
    let by = page.by.as_deref().unwrap_or("hand");
    let from = page.replaces.map(|v| format!(", made from {v}"));
    let mut text = format!(
        "{mark} version {} by {by} {at}{}\n",
        page.version,
        from.unwrap_or_default()
    );
    for quote in &page.because {
        let _ = writeln!(text, "      \"{}\" ({})", quote.words, quote.entry);
    }
    if !page.merged.is_empty() {
        let (from, name, version) = (page.merged.join(" and "), &page.name, page.version);
        let _ = writeln!(text, "      merged from {from}");
        for part in &page.left_out {
            let _ = writeln!(text, "      left out, because it is there twice: {part}");
        }
        let _ = writeln!(
            text,
            "      `muninn skill undo {name} {version} --by YOU` takes them apart"
        );
    }
    text
}

fn version(page: &Page) -> Value {
    let quote = |q: &muninn_skill::Quote| json!({"entry": q.entry, "words": q.words});
    json!({
        "version": page.version,
        "replaces": page.replaces,
        "by": page.by,
        "at": page.at.map(|at| at.to_string()),
        "text": page.text,
        "because": page.because.iter().map(quote).collect::<Vec<_>>(),
        "merged from": page.merged,
        "left out": page.left_out,
    })
}
