//! A home together with what searches it, if there is anything besides words.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use muninn_disk::file::read_toml;
use muninn_index::{Engine, Found, Index, Mode, Work};
use muninn_judge::{Case, Jev};
use muninn_meaning::MiniLm;
use muninn_qmd::Qmd;
use muninn_store::{Error, Home, Locked, Visit};
use serde::Deserialize;

use crate::now;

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
    qmd: Option<Arc<Qmd>>,
    /// Leaves out what would not help, if `registry/judge.toml` names one.
    judge: Option<Arc<Jev>>,
}

impl Memory {
    /// Starts QMD if `registry/qmd.toml` says where it is, or else loads the
    /// model that `registry/meaning.toml` names. Without either, only words
    /// are searched.
    pub(crate) fn open(home: Home) -> Result<Self, Error> {
        let registry = home.root().join("registry");
        let mut memory = Self {
            meaning: None,
            qmd: None,
            judge: None,
            home,
        };
        let path = registry.join("judge.toml");
        if path.exists() {
            memory.judge = Some(Arc::new(Jev::new(read_toml(&path)?)?));
        }
        let (qmd, meaning) = (registry.join("qmd.toml"), registry.join("meaning.toml"));
        if qmd.exists() {
            let folder = memory.home.root().join(muninn_qmd::FOLDER);
            memory.qmd = Some(Arc::new(Qmd::open(read_toml(&qmd)?, folder)?));
        } else if meaning.exists() {
            let settings: Settings = read_toml(&meaning)?;
            memory.meaning = Some(Arc::new(MiniLm::open(&settings.folder)?));
        }
        Ok(memory)
    }

    pub(crate) fn judge(&self) -> Option<&Jev> {
        self.judge.as_deref()
    }

    pub(crate) fn index(&self, home: &Locked<'_>) -> Result<Index<'_>, Error> {
        let engine = match (self.qmd.as_deref(), self.meaning.as_deref()) {
            (Some(qmd), _) => Engine::Qmd(qmd),
            (None, Some(meaning)) => Engine::Meaning(meaning),
            (None, None) => Engine::Words,
        };
        Index::open(home, engine)
    }

    /// What Muninn offers by itself at the start of a turn, without what the
    /// judge thinks would not help. Records what is left.
    pub(crate) fn offer(&self, visit: &Visit, work: &Work<'_>) -> Result<Found, Error> {
        let request = (work.question, work.earlier);
        self.sifted(visit, request, |index, home| index.offer(home, visit, work))
    }

    /// The same without recommendations.
    pub(crate) fn recall(
        &self,
        visit: &Visit,
        question: &str,
        limit: usize,
    ) -> Result<Found, Error> {
        self.sifted(visit, (question, &[]), |index, home| {
            index.gather(
                home,
                visit,
                question,
                limit,
                Mode::Automatic,
                &BTreeSet::new(),
            )
        })
    }

    fn sifted(
        &self,
        visit: &Visit,
        request: (&str, &[String]),
        find: impl Fn(&Index<'_>, &Locked<'_>) -> Result<Found, Error>,
    ) -> Result<Found, Error> {
        let home = self.home.lock()?;
        let index = self.index(&home)?;
        let mut found = find(&index, &home)?;
        if let Some(judge) = &self.judge {
            let case = Case::new(&home, &index, visit, request, &found, Mode::Automatic)?;
            // Others may use the memory while the judge thinks.
            drop((index, home));
            // A judge that fails must not cost anyone their memories. `muninn
            // ready` tells whether it works.
            drop(case.sift(judge.as_ref(), &mut found));
            found.log(&self.home.lock()?, visit, Mode::Automatic, now())?;
        } else {
            found.log(&home, visit, Mode::Automatic, now())?;
        }
        Ok(found)
    }
}
