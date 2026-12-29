//! Reading files, and writing them so that a crash cannot leave half of one.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde::Serialize;

use crate::{Error, Result};

/// Reads a text file.
pub fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(Error::io(path))
}

/// Replaces a file in one step, so a crash leaves either the old or the new.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let new = path.with_extension("muninn-new");
    let result = File::create(&new).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&new, path)
    });
    result.map_err(Error::io(path))?;
    path.parent().map_or(Ok(()), sync_folder)
}

/// Makes sure that a new or renamed file is still there after a power cut.
pub fn sync_folder(folder: &Path) -> Result<()> {
    let sync = File::open(folder).and_then(|folder| folder.sync_all());
    sync.map_err(Error::io(folder))
}

/// Reads a TOML file.
pub fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    toml::from_str(&read(path)?).map_err(|error| {
        let message = format!("{}: {}", path.display(), error.message());
        Error::Refused("Unreadable", message)
    })
}

/// Replaces a TOML file in one step.
pub fn write_toml(path: &Path, value: &impl Serialize) -> Result<()> {
    let text =
        toml::to_string(value).map_err(|error| Error::Refused("Unwritable", error.to_string()))?;
    write(path, text.as_bytes())
}

/// Lets only the owner's account open a folder.
#[cfg(unix)]
pub fn private(folder: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let owner_only = fs::Permissions::from_mode(0o700);
    fs::set_permissions(folder, owner_only).map_err(Error::io(folder))
}

/// Lets only the owner's account open a folder, where that is possible.
#[cfg(not(unix))]
pub fn private(_: &Path) -> Result<()> {
    Ok(())
}

/// Reads a file.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(Error::io(path))
}
