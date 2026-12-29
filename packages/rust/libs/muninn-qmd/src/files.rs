//! The files that QMD reads.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use muninn_disk::file::private;
use muninn_disk::{Error, Result};
use sha2::{Digest, Sha256};

/// A name that QMD leaves as it is, and that says nothing.
pub fn file_name(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    digest
        .iter()
        .take(10)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Makes the folder hold these files and nothing else.
pub fn lay_out(folder: &Path, memories: &BTreeMap<String, String>) -> Result<()> {
    fs::create_dir_all(folder).map_err(Error::io(folder))?;
    private(folder)?;
    for group in fs::read_dir(folder).map_err(Error::io(folder))? {
        let group = group.map_err(Error::io(folder))?;
        let path = group.path();
        let mut empty = true;
        for file in fs::read_dir(&path).map_err(Error::io(&path))? {
            let file = file.map_err(Error::io(&path))?;
            let place = Path::new(&group.file_name()).join(file.file_name());
            if memories.contains_key(&*place.to_string_lossy()) {
                empty = false;
            } else {
                fs::remove_file(file.path()).map_err(Error::io(&file.path()))?;
            }
        }
        if empty {
            fs::remove_dir(&path).map_err(Error::io(&path))?;
        }
    }
    for (place, text) in memories {
        let path = folder.join(place);
        if fs::read_to_string(&path).is_ok_and(|old| old == *text) {
            continue;
        }
        if let Some(group) = path.parent() {
            fs::create_dir_all(group).map_err(Error::io(group))?;
        }
        // It can be made again, so it need not survive a crash.
        fs::write(&path, text).map_err(Error::io(&path))?;
    }
    Ok(())
}
