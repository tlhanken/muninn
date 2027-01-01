//! A home together with what searches it, if there is anything besides words.

use std::path::PathBuf;
use std::sync::Arc;

use muninn_index::{Engine, Index};
use muninn_meaning::MiniLm;
use muninn_qmd::Qmd;
use muninn_store::{Error, Home, Locked};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Where the model's files are.
    folder: PathBuf,
}

/// A home and its search.
#[derive(Clone, Debug)]
pub struct Memory {
    /// The home.
    pub home: Home,
    meaning: Option<Arc<MiniLm>>,
    qmd: Option<Arc<Qmd>>,
}

impl Memory {
    /// Starts QMD if `registry/qmd.toml` says where it is, or else loads the
    /// model that `registry/meaning.toml` names. Without either, only words
    /// are searched.
    pub fn open(home: Home) -> Result<Self, Error> {
        let path = home.root().join("registry/qmd.toml");
        if path.exists() {
            let folder = home.root().join(muninn_qmd::FOLDER);
            let qmd = Qmd::open(muninn_disk::file::read_toml(&path)?, folder)?;
            return Ok(Self {
                home,
                meaning: None,
                qmd: Some(Arc::new(qmd)),
            });
        }
        let path = home.root().join("registry/meaning.toml");
        let mut meaning = None;
        if path.exists() {
            let settings: Settings = muninn_disk::file::read_toml(&path)?;
            meaning = Some(Arc::new(MiniLm::open(&settings.folder)?));
        }
        Ok(Self {
            home,
            meaning,
            qmd: None,
        })
    }

    /// A home that is only written to. Starts nothing, and searches by words.
    pub fn without_search(home: Home) -> Self {
        Self {
            home,
            meaning: None,
            qmd: None,
        }
    }

    /// The index, brought up to date with the files.
    pub fn index(&self, home: &Locked<'_>) -> Result<Index<'_>, Error> {
        let engine = match (self.qmd.as_deref(), self.meaning.as_deref()) {
            (Some(qmd), _) => Engine::Qmd(qmd),
            (None, Some(meaning)) => Engine::Meaning(meaning),
            (None, None) => Engine::Words,
        };
        Index::open(home, engine)
    }
}
