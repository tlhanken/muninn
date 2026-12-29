//! Copies what the files say into the index.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use muninn_qmd::file_name;
use muninn_store::{Error, Home, Result, Space};
use rusqlite::{Connection, params};

use crate::meaning::digest;
use crate::{fact, sql};

/// Reads files that are new or changed, and forgets those that are gone.
pub(crate) fn sync(connection: &Connection, home: &Home) -> Result<()> {
    let transaction = connection.unchecked_transaction().map_err(sql)?;
    let mut known = known(connection).map_err(sql)?;
    let mut changed = false;
    let mut pages = Vec::new();
    for space in home.spaces()? {
        let folder = space.pages_folder();
        if folder.is_dir() {
            for file in fs::read_dir(&folder).map_err(Error::io(&folder))? {
                let path = file.map_err(Error::io(&folder))?.path();
                if path.extension().is_some_and(|e| e == "md") {
                    pages.push((space.clone(), path));
                }
            }
        }
        for path in space.transcripts()? {
            let name = path.strip_prefix(home.root()).unwrap_or(&path);
            let name = name.to_string_lossy().into_owned();
            let state = state(&path)?;
            if known.remove(&name).as_ref() != Some(&state) {
                changed = true;
                forget(connection, &name).map_err(sql)?;
                // A damaged file is left out here, and `verify` names it.
                add(connection, &space, &path, &name, &state)?;
            }
        }
    }
    for (space, path) in &pages {
        let name = path.strip_prefix(home.root()).unwrap_or(path);
        let name = name.to_string_lossy().into_owned();
        let state = state(path)?;
        if known.remove(&name).as_ref() != Some(&state) {
            changed = true;
            forget(connection, &name).map_err(sql)?;
            remember(connection, space, &name, &state)?;
        }
    }
    for name in known.keys() {
        changed = true;
        forget(connection, name).map_err(sql)?;
    }
    // A fact depends on the entries it rests on, so all are read again.
    if changed {
        fact::rebuild(connection, home)?;
        connection.execute("DELETE FROM shared", []).map_err(sql)?;
    }
    transaction.commit().map_err(sql)
}

type State = (i64, String);

fn known(connection: &Connection) -> rusqlite::Result<BTreeMap<String, State>> {
    let mut query = connection.prepare("SELECT path, size, changed FROM file")?;
    let rows = query.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
    rows.collect()
}

fn state(path: &Path) -> Result<State> {
    let data = fs::metadata(path).and_then(|data| Ok((data.len(), data.modified()?)));
    let (size, changed) = data.map_err(|error| Error::Io(path.to_owned(), error))?;
    let changed = changed.duration_since(UNIX_EPOCH).unwrap_or_default();
    Ok((
        i64::try_from(size).unwrap_or(i64::MAX),
        format!("{changed:?}"),
    ))
}

fn forget(connection: &Connection, name: &str) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM words WHERE rowid IN (SELECT id FROM entry WHERE path = ?1)",
        [name],
    )?;
    connection.execute("DELETE FROM entry WHERE path = ?1", [name])?;
    connection.execute("DELETE FROM file WHERE path = ?1", [name])?;
    Ok(())
}

fn remember(connection: &Connection, space: &Space, name: &str, state: &State) -> Result<()> {
    let insert = "INSERT INTO file (path, space, size, changed) VALUES (?1, ?2, ?3, ?4)";
    let values = params![name, space.name(), state.0, state.1];
    connection.execute(insert, values).map_err(sql)?;
    Ok(())
}

fn add(
    connection: &Connection,
    space: &Space,
    path: &Path,
    name: &str,
    state: &State,
) -> Result<()> {
    remember(connection, space, name, state)?;
    let Ok(transcript) = Space::transcript(path) else {
        return Ok(());
    };
    let episode = transcript.page.field("id").unwrap_or_default();
    let session = transcript.page.field("session").unwrap_or_default();
    for recorded in transcript.entries.iter().filter(|r| r.intact) {
        let entry = &recorded.entry;
        connection
            .execute(
                "INSERT INTO entry
                 (path, space, episode, session, number, line, by, at, origin, level, trust, digest,
                  doc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    name,
                    space.name(),
                    episode,
                    session,
                    entry.number,
                    i64::try_from(recorded.line).unwrap_or(i64::MAX),
                    entry.by,
                    entry.at.unix(),
                    entry.origin.as_str(),
                    entry.level as i64,
                    entry.trust as i64,
                    digest(&entry.text),
                    file_name(&format!("{episode}#m_{}", entry.number)),
                ],
            )
            .map_err(sql)?;
        connection
            .execute(
                "INSERT INTO words (rowid, text) VALUES (last_insert_rowid(), ?1)",
                [&entry.text],
            )
            .map_err(sql)?;
    }
    Ok(())
}
