//! Which model to use, from a plain file.

use std::fs;
use std::path::{Path, PathBuf};

use muninn_disk::{Error, Result, file};
use muninn_vocab::Level;
use serde::Deserialize;

/// The settings of one model.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where to send chat completions.
    pub address: String,
    /// The model's name at that address.
    pub model: String,
    /// A file that holds only the key. A model at home may need none.
    pub key_file: Option<PathBuf>,
    /// The strictest words the model may read. Open if left out.
    pub clearance: Option<String>,
    /// What may be spent in one day.
    pub daily_limit_usd: f64,
    /// The price of a million tokens read, for when the reply names no cost.
    pub input_usd: f64,
    /// The price of a million tokens written.
    pub output_usd: f64,
    /// Whether full questions and answers are kept for two weeks.
    #[serde(default)]
    pub keep_questions: bool,
    /// Whether a dream merges skills that overlap.
    #[serde(default)]
    pub merge_skills: bool,
    /// More fields for every request, as the address understands them.
    #[serde(default)]
    pub extra: toml::Table,
}

impl Settings {
    /// Reads and checks a settings file.
    pub fn read(path: &Path) -> Result<Self> {
        let settings: Self = file::read_toml(path)?;
        settings.level()?;
        let numbers = [
            settings.daily_limit_usd,
            settings.input_usd,
            settings.output_usd,
        ];
        if numbers.iter().any(|n| !n.is_finite() || *n < 0.0) {
            return refuse("limits and prices cannot be below zero");
        }
        if !settings.address.starts_with("https://") && !settings.is_here() {
            return refuse("the address should begin with https://");
        }
        Ok(settings)
    }

    /// Whether the model runs on this computer.
    pub(crate) fn is_here(&self) -> bool {
        let rest = self.address.strip_prefix("http://").unwrap_or_default();
        let host = rest.split('/').next().unwrap_or_default();
        let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
        ["localhost", "127.0.0.1", "[::1]"].contains(&name)
    }

    pub(crate) fn level(&self) -> Result<Level> {
        match self.clearance.as_deref() {
            None => Ok(Level::Open),
            Some(word) => Level::parse(word).map_or_else(|| refuse("unknown clearance"), Ok),
        }
    }

    /// The key. It is never part of an error or a log.
    pub(crate) fn key(&self) -> Result<Option<String>> {
        let Some(path) = &self.key_file else {
            return Ok(None);
        };
        if !only_owner(path)? {
            let message = format!("{} can be read by others: chmod 600 it", path.display());
            return Err(Error::Refused("KeyNotPrivate", message));
        }
        let key = file::read(path)?.trim().to_owned();
        if key.is_empty() || key.contains(|c: char| c.is_whitespace() || c.is_control()) {
            let message = format!("{} should hold one key", path.display());
            return Err(Error::Refused("NoKey", message));
        }
        Ok(Some(key))
    }
}

fn refuse<T>(message: &str) -> Result<T> {
    Err(Error::Refused("ModelSettings", message.to_owned()))
}

#[cfg(unix)]
fn only_owner(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let data = fs::metadata(path).map_err(Error::io(path))?;
    Ok(data.permissions().mode() & 0o077 == 0)
}

#[cfg(not(unix))]
fn only_owner(path: &Path) -> Result<bool> {
    fs::metadata(path).map_err(Error::io(path)).map(|_| true)
}
