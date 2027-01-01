//! Skills that agents learn or people write, kept as plain pages.
//!
//! Each skill is a folder in the space of the people who may know it:
//!
//! - `skills/NAME/skill.md` is the skill as it is used now.
//! - `skills/NAME/versions/N.md` is every version there ever was.
//! - `skills/NAME/log.md` says when it was used, undone, merged or put away.
//! - `skills/compared.md` names the pairs that a model has looked at.
//!
//! Nothing about a skill is kept anywhere else.

mod blocks;
mod log;
mod merge;
mod outside;
mod page;
mod shelf;
mod tools;
mod write;

pub use merge::{Overlap, Union, overlaps};
pub use page::{LONGEST_DESCRIPTION, LONGEST_TEXT, Page, Quote};
pub use shelf::{ARCHIVED_AFTER, Listed, STALE_AFTER, Shelf, Side, Skill, tidy};
pub use tools::{Caller, call, described};
pub use write::{Draft, Written};
