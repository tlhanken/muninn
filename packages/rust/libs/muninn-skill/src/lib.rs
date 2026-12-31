//! Skills that agents learn or people write, kept as plain pages.
//!
//! Each skill is a folder in the space of the people who may know it:
//!
//! - `skills/NAME/skill.md` is the skill as it is used now.
//! - `skills/NAME/versions/N.md` is every version there ever was.
//! - `skills/NAME/log.md` says when it was used, undone or put away.
//!
//! Nothing about a skill is kept anywhere else.

mod log;
mod outside;
mod page;
mod shelf;
mod tools;
mod write;

pub use outside::is_outside;
pub use page::{LONGEST_DESCRIPTION, LONGEST_TEXT, Page, Quote};
pub use shelf::{ARCHIVED_AFTER, Listed, STALE_AFTER, Shelf, Side, Skill, tidy};
pub use tools::{Caller, call, described};
pub use write::{Draft, Written};
