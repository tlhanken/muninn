//! What models have cost, in a plain file.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use muninn_disk::file;
use muninn_model::{Model, Reply};
use muninn_store::{Error, Home, Locked, Result};
use muninn_transcript::Timestamp;

fn path(home: &Home) -> PathBuf {
    home.root().join("registry/spending.md")
}

/// What was spent on the day of `now`, in millionths of a dollar.
pub fn spent(home: &Home, now: Timestamp) -> Result<u64> {
    let path = path(home);
    if !path.exists() {
        return Ok(0);
    }
    let day = format!("- {}T", now.date());
    let text = file::read(&path)?;
    let mut total: u64 = 0;
    for line in text.lines().filter(|line| line.starts_with(&day)) {
        let cost = line.rsplit_once(" cost:").and_then(|(_, c)| c.parse().ok());
        let unreadable = || Error::Refused("Unreadable", format!("{}: {line}", path.display()));
        // A line that cannot be read must not make room for more spending.
        total = total.saturating_add(cost.ok_or_else(unreadable)?);
    }
    Ok(total)
}

/// Refuses when the daily limit has been reached.
pub(crate) fn allow(home: &Locked<'_>, model: &dyn Model, now: Timestamp) -> Result<()> {
    let (spent, limit) = (spent(home, now)?, model.daily_limit());
    if spent >= limit {
        let (spent, limit) = (dollars(spent), dollars(limit));
        let message = format!("{spent} of {limit} has been spent today");
        return Err(Error::Refused("DailyLimit", message));
    }
    Ok(())
}

pub(crate) fn record(
    home: &Locked<'_>,
    model: &dyn Model,
    reply: &Reply,
    now: Timestamp,
) -> Result<()> {
    let path = path(home);
    let line = format!(
        "- {now} {} read:{} written:{} cost:{}\n",
        model.name(),
        reply.input,
        reply.output,
        reply.cost
    );
    let start = if path.exists() {
        ""
    } else {
        "# What models have cost\n\nThe cost is in millionths of a dollar.\n\n"
    };
    let append = OpenOptions::new().create(true).append(true).open(&path);
    let done = append.and_then(|mut file| {
        file.write_all(format!("{start}{line}").as_bytes())?;
        file.sync_all()
    });
    done.map_err(Error::io(&path))
}

/// An amount as people write it.
pub fn dollars(millionths: u64) -> String {
    format!("${}.{:06}", millionths / 1_000_000, millionths % 1_000_000)
}
