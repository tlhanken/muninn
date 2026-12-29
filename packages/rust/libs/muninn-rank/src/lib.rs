//! Puts what was found in order, and picks the words that matter.
//!
//! Nothing here reads a file or knows who asks.

mod order;
mod words;

pub use order::{join, nearest};
pub use words::{content_words, plain, terms};
