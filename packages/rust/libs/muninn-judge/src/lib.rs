//! Leaves out memories that would not help, before an agent sees them.
//!
//! A small decision model answers one yes-or-no question for each memory. It
//! can only take memories away: what may be shown was settled before it is
//! asked, and nothing it says adds to that.

mod case;
mod jev;

use muninn_disk::Result;
use muninn_vocab::Level;

pub use case::Case;
pub use jev::{Jev, Settings};

/// Something that answers yes-or-no questions about a text.
pub trait Judge {
    /// The strictest words it may read.
    fn clearance(&self) -> Level;

    /// How likely a memory must be to help, from 0 to 1, to be kept.
    fn enough(&self) -> f64;

    /// How likely the answer to each question is yes, from 0 to 1.
    fn judge(&self, text: &str, questions: &[String]) -> Result<Vec<f64>>;
}
