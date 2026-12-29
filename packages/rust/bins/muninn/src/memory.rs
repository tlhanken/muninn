//! A home together with the small model that finds the same meaning in other
//! words, if there is one.

use std::path::PathBuf;
use std::sync::Arc;

use muninn_index::Index;
use muninn_meaning::{Meaning, MiniLm};
use muninn_store::{Error, Home, Locked};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Where the model's files are.
    folder: PathBuf,
}

#[derive(Clone)]
pub(crate) struct Memory {
    pub(crate) home: Home,
    meaning: Option<Arc<MiniLm>>,
}

impl Memory {
    /// Loads the model that `registry/meaning.toml` names. Without that file,
    /// only words are searched.
    pub(crate) fn open(home: Home) -> Result<Self, Error> {
        let path = home.root().join("registry/meaning.toml");
        let mut meaning = None;
        if path.exists() {
            let settings: Settings = muninn_disk::file::read_toml(&path)?;
            meaning = Some(Arc::new(MiniLm::open(&settings.folder)?));
        }
        Ok(Self { home, meaning })
    }

    pub(crate) fn index(&self, home: &Locked<'_>) -> Result<Index<'_>, Error> {
        let meaning = self.meaning.as_deref();
        Index::open(home, meaning.map(|meaning| meaning as &dyn Meaning))
    }
}
