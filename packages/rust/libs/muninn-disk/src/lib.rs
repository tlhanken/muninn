//! Files and history that survive a crash.
//!
//! Files are replaced in one step, and [`git`] keeps their history without
//! needing Git to be installed.

mod error;
pub mod file;
pub mod forms;
pub mod git;
pub mod kept;
pub mod secret;

pub use error::{Error, Result};
