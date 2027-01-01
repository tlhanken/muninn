//! Reads the command line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use muninn_agent::Memory;
use muninn_model::{Cloud, Settings};
use muninn_store::{Home, Visit};
use muninn_vocab::Level;

use crate::Failure;

/// Options that take a value.
const VALUES: &[&str] = &[
    "home",
    "source",
    "people",
    "clearance",
    "limit",
    "by",
    "as",
    "session",
    "socket",
    "gate-user",
    "model",
    "meaning",
    "qmd",
    "again",
    "project",
    "level",
    "due",
    "about",
    "on",
];
/// Options that stand alone.
const SWITCHES: &[&str] = &["gate", "json", "help", "version", "vouch", "off"];

/// A command line, split into words and options.
#[derive(Debug, Default)]
pub(crate) struct Args {
    pub(crate) words: Vec<String>,
    options: BTreeMap<String, String>,
}

impl Args {
    pub(crate) fn parse(args: &[String], home: Option<PathBuf>) -> Result<Self, Failure> {
        let mut parsed = Self::default();
        if let Some(home) = home {
            let home = home.to_string_lossy().into_owned();
            parsed.options.insert("home".to_owned(), home);
        }
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--").filter(|name| !name.is_empty()) else {
                parsed.words.push(arg.clone());
                continue;
            };
            let value = if SWITCHES.contains(&name) {
                String::new()
            } else if VALUES.contains(&name) {
                let value = args.next().cloned();
                value.ok_or_else(|| Failure::Usage(format!("--{name} needs a value")))?
            } else {
                return Err(Failure::Usage(format!("--{name} is not an option")));
            };
            parsed.options.insert(name.to_owned(), value);
        }
        Ok(parsed)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.options.contains_key(name)
    }

    pub(crate) fn option(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    pub(crate) fn require(&self, name: &str) -> Result<&str, Failure> {
        let missing = || Failure::Usage(format!("--{name} is missing"));
        self.option(name).ok_or_else(missing)
    }

    /// An option whose value is one of a few words.
    pub(crate) fn word<T>(
        &self,
        name: &str,
        parse: fn(&str) -> Option<T>,
        words: &str,
    ) -> Result<Option<T>, Failure> {
        let Some(word) = self.option(name) else {
            return Ok(None);
        };
        let wrong = || Failure::Usage(format!("--{name} is {words}"));
        parse(word).map(Some).ok_or_else(wrong)
    }

    pub(crate) fn limit(&self) -> Result<usize, Failure> {
        let invalid = |_| Failure::Usage("--limit should be a number".to_owned());
        self.option("limit")
            .map_or(Ok(5), |n| n.parse().map_err(invalid))
    }

    /// The model in this settings file.
    pub(crate) fn model(&self, usual: &Path) -> Result<Cloud, Failure> {
        let path = self.option("model").map_or(usual, Path::new);
        Ok(Cloud::new(Settings::read(path)?)?)
    }

    pub(crate) fn home_folder(&self) -> Result<PathBuf, Failure> {
        self.require("home").map(PathBuf::from)
    }

    pub(crate) fn home(&self) -> Result<Home, Failure> {
        Ok(Home::open(&self.home_folder()?)?)
    }

    pub(crate) fn memory(&self) -> Result<Memory, Failure> {
        Ok(Memory::open(self.home()?)?)
    }

    pub(crate) fn people(&self) -> Result<BTreeSet<String>, Failure> {
        let people = self.require("people")?.split(',').map(str::trim);
        Ok(people
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// The conversation that the options describe. Without a clearance the
    /// model may read only what anyone may read.
    pub(crate) fn visit(&self, session: String) -> Result<Visit, Failure> {
        let clearance = self.word("clearance", Level::parse, "open, private or keep-local")?;
        let clearance = clearance.unwrap_or(Level::Open);
        Ok(Visit {
            session: self.option("session").map_or(session, str::to_owned),
            people: self.people()?,
            clearance,
        })
    }
}
