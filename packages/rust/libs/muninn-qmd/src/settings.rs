//! Where QMD is.

use std::path::PathBuf;

use serde::Deserialize;

/// What `registry/qmd.toml` says.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The folder that QMD was installed in, with `node_modules` inside.
    pub folder: PathBuf,
    /// The model file for search by meaning.
    pub model: PathBuf,
    /// The program that runs JavaScript.
    #[serde(default = "node")]
    pub node: PathBuf,
    /// How alike a question and a memory are at least, from 0 to 1. The best
    /// value depends on the model.
    #[serde(default = "enough")]
    pub enough: f32,
}

fn node() -> PathBuf {
    PathBuf::from("node")
}

/// Chosen with `golden-practice` for `embeddinggemma-300M`.
const fn enough() -> f32 {
    0.4
}
