//! Turns words into numbers that are close when their meaning is.
//!
//! A small open model does this on this computer. Nothing is sent anywhere.

mod model;
mod tokens;

use std::fmt::Debug;

pub use model::MiniLm;
use muninn_disk::Result;

/// Something that can tell how alike two texts are.
pub trait Meaning: Debug {
    /// Changes whenever the same words would get other numbers.
    fn name(&self) -> &str;

    /// How alike a question and what answers it are at least. Below this,
    /// nothing is found.
    fn enough(&self) -> f32;

    /// One vector of length one for each part of the text. Texts are alike
    /// when the product of their vectors is high.
    fn vectors(&self, text: &str) -> Result<Vec<Vec<f32>>>;
}
