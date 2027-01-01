//! Merging skills that overlap by hand.

use std::fmt::Write as _;

use muninn_catalog::{Asker, dollars};
use muninn_librarian::{Judged, judge};
use muninn_model::Model;
use muninn_skill::{Overlap, Shelf, Side};
use muninn_store::{Home, Result, Visit};
use muninn_transcript::Timestamp;
use serde_json::json;

use crate::told::Told;

/// Pairs of skills that a dream would ask a model about.
pub fn overlaps(home: &Home, visit: &Visit) -> Result<Told> {
    let home = home.lock()?;
    let shelf = Shelf::new(&home, visit, Side::Person);
    let mut pairs = Vec::new();
    for pair in muninn_skill::overlaps(&home, visit.clearance)? {
        let sees = |skill: &muninn_skill::Skill| {
            let found = shelf.find(&skill.page.name);
            found.is_ok_and(|found| found.space.name() == skill.space.name())
        };
        if sees(&pair.first) && sees(&pair.second) {
            pairs.push([pair.first.page.name, pair.second.page.name]);
        }
    }
    let mut text = String::new();
    for [one, other] in &pairs {
        let _ = writeln!(text, "{one} and {other}");
    }
    text += match pairs.len() {
        0 => "no skills look alike\n",
        _ => "`muninn skill merge NAME OTHER --by YOU` asks a model about two of them\n",
    };
    Ok(Told::new(text, json!({"pairs": pairs})))
}

/// Asks a model whether two skills belong together, and makes them one if so.
pub fn merge_skills(
    home: &Home,
    visit: &Visit,
    names: [&str; 2],
    (model, by): (&dyn Model, &str),
    now: Timestamp,
) -> Result<Told> {
    let mut asker = Asker::new(home, model, now)?;
    let pair = {
        let lock = home.lock()?;
        asker.begin(&lock)?;
        Overlap::named(&Shelf::new(&lock, visit, Side::Person), names, by)?
    };
    let judged = judge(home, &mut asker, &pair, now)?;
    let cost = asker.used.cost;
    let [one, other] = names;
    let (mut text, into, why) = match judged {
        Judged::Merged(into) => (
            format!(
                "{one} and {other} are {into} now\n`muninn skill show {into}` says what was left \
                 out, and how to take them apart\n"
            ),
            Some(into),
            None,
        ),
        Judged::Apart(why) => (
            format!("{one} and {other} stay two: {why}\n"),
            None,
            Some(why),
        ),
    };
    let _ = writeln!(text, "{}", dollars(cost));
    let json = json!({"into": into, "why not": why, "cost_micros": cost});
    Ok(Told::new(text, json))
}
