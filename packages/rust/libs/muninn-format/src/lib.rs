//! Reads, checks and writes Muninn pages.
//!
//! The file is the only copy of what it says, so a [`Page`] keeps every
//! original line and changes only the line it is asked to change. This crate
//! works on text and never touches the file system.

mod check;
mod date;
mod error;
mod fact;
mod folder;
mod header;
mod labels;
mod link;
mod page;
mod relation;
mod time;
mod transcript;

pub use check::{Finding, Severity, check};
pub use date::FactDate;
pub use error::{LineError, PageError};
pub use fact::Fact;
pub use folder::{Backlink, Folder, Resolution};
pub use labels::Labels;
pub use labels::is_id;
pub use link::{WikiLink, wiki_links};
pub use page::{CURRENT_FORMAT, Format, Page, PageLine};
pub use relation::RelationLine;
pub use time::Timestamp;
pub use transcript::{Entry, Recorded, Transcript};
