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
        if !is_safe(&settings.address) {
            return refuse("the address should begin with https://");
        }
        Ok(settings)
    }

    pub(crate) fn level(&self) -> Result<Level> {
        level(self.clearance.as_deref())
    }
}

/// Whether an address without encryption stays on this computer.
pub fn is_here(address: &str) -> bool {
    let rest = address.strip_prefix("http://").unwrap_or_default();
    let host = rest.split('/').next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    ["localhost", "127.0.0.1", "[::1]"].contains(&name)
}

/// Whether nobody on the way can read what is sent to an address.
pub fn is_safe(address: &str) -> bool {
    address.starts_with("https://") || is_here(address)
}

/// The strictest words a model may read, as settings write it. Open if left
/// out.
pub fn level(word: Option<&str>) -> Result<Level> {
    match word {
        None => Ok(Level::Open),
        Some(word) => Level::parse(word).map_or_else(|| refuse("unknown clearance"), Ok),
    }
}

/// Reads a key. It is never part of an error or a log.
pub fn key(path: Option<&Path>) -> Result<Option<String>> {
    let Some(path) = path else {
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
