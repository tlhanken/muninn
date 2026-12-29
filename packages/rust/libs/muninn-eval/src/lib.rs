//! Measures how well Muninn remembers, and whether it leaks.
//!
//! No model takes part yet. A question counts as found when the entry that
//! answers it is among the results, which is the most that an answering model
//! could work with.

mod golden;
mod report;
mod run;

pub use golden::{Conversation, Golden, Message, Question};
pub use report::Report;
pub use run::{Method, Outcome, run};
