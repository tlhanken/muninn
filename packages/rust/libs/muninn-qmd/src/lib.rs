//! Searches with QMD, a search engine for Markdown files by Tobi Lütke.
//!
//! QMD runs in a process of its own on this computer. It is given one small
//! file for each memory, and says which ones fit. It never decides who may see
//! what: Muninn names the folders to look in and checks every result.

mod files;
mod process;
mod settings;

use std::fmt::Debug;
use std::time::Duration;

pub use files::{file_name, lay_out};
use muninn_disk::Result;
pub use process::Qmd;
use serde::{Deserialize, Serialize};
pub use settings::Settings;

/// The folder in a home that holds everything QMD needs. It can be deleted.
pub const FOLDER: &str = "index.qmd";
/// The folder in [`FOLDER`] with one folder for each group of memories.
pub const MEMORIES: &str = "memories";

/// A question for QMD.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Question<'a> {
    /// The whole question, to be compared by meaning.
    pub text: &'a str,
    /// Words that have to be in a memory, all of them. Empty for none.
    pub words: &'a str,
    /// The folders to look in, and no others.
    pub collections: &'a [String],
    /// How many results to return at most, for each way of searching.
    pub limit: usize,
}

/// The names of the files that fit, without `.md`, best first.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct Answer {
    /// Those that mean something alike.
    pub meaning: Vec<String>,
    /// Those that have all the words.
    pub words: Vec<String>,
}

/// Something that searches the way QMD does.
pub trait Searcher: Debug {
    /// Reads what has changed in the folder. Stops reading by meaning after a
    /// while if there is a limit, and returns how many files are left.
    fn refresh(&self, limit: Option<Duration>) -> Result<usize>;

    /// Finds the files that fit a question.
    fn search(&self, question: &Question<'_>) -> Result<Answer>;
}
