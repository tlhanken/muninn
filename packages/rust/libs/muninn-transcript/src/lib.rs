//! Conversations, kept word for word in plain text.
//!
//! This crate works on text and never touches the file system.

mod entry;
mod time;

pub use entry::{Entry, Recorded, Transcript};
pub use time::Timestamp;
