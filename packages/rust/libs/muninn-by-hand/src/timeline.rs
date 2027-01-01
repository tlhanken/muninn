//! How something changed, and what was true at some time.

use std::fmt::Write as _;

use muninn_format::FactDate;
use muninn_history::Past;
use muninn_index::{FactHit, Index};
use muninn_store::{Error, Locked, Result, Visit};
use serde_json::{Value, json};

use crate::describe::describe_fact;
use crate::look;
use crate::told::Told;

/// The most that is told. The latest count most.
const MOST: usize = 50;

/// Tells how what is known about a page changed, or what was true at a time.
/// Returns also the facts that were told, for the record.
pub fn timeline(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    about: &str,
    on: Option<&str>,
) -> Result<(Told, Vec<FactHit>)> {
    let wrong = || {
        let message = "the date should look like 2024, 2024-06 or 2024-06-30".to_owned();
        Error::Refused("InvalidDate", message)
    };
    let on = on.map(|on| FactDate::parse(on).ok_or_else(wrong));
    let mut all = muninn_history::timeline(index, home, visit, about, on.transpose()?)?;
    let left = all.len().saturating_sub(MOST);
    all.drain(..left);

    let mut text = String::new();
    if left > 0 {
        let _ = writeln!(text, "{left} older ones are left out");
    }
    for past in &all {
        let _ = write!(text, "{}  {}", when(past), look::fact(&past.fact));
    }
    if all.is_empty() {
        text = format!("These people may see nothing about {about} here\n");
    }
    let facts: Vec<_> = all.iter().map(describe).collect();
    let told = Told::new(text, json!({"facts": facts, "left out": left})).unless(all.is_empty());
    Ok((told, all.into_iter().map(|past| past.fact).collect()))
}

fn when(past: &Past) -> String {
    let since = past.fact.since.as_ref();
    let from = since.map_or_else(|| format!("known since {}", past.learned), Clone::clone);
    let until = past.fact.until.as_deref().unwrap_or("now");
    let doubt = if past.sure { "" } else { " (perhaps)" };
    format!("{from} to {until}{doubt}")
}

fn describe(past: &Past) -> Value {
    let mut fact = describe_fact(&past.fact);
    fact["learned"] = json!(past.learned);
    fact["sure"] = json!(past.sure);
    fact["replaced by"] = json!(past.replaced_by);
    fact
}
