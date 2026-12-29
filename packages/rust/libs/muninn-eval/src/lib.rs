//! Measures how well Muninn remembers, and whether it leaks.
//!
//! No model answers or judges. A question counts as found when the entry that
//! answers it is among the results, which is the most that an answering model
//! could work with. A model may file facts first, to see if that helps.

mod golden;
mod report;
mod run;

pub use golden::{Conversation, Golden, Message, Question};
pub use report::Report;
pub use run::{Helpers, Method, Outcome, run};
