//! What the librarian did, and what waits for a person.

use std::fmt::Write as _;

use muninn_librarian::{Night, Proposal, State, accept, proposals, refuse, undo};
use muninn_store::{Home, Locked, Result, Space};
use muninn_transcript::{Entry, Timestamp};
use muninn_vocab::{Flag, Origin, Trust};
use serde_json::{Value, json};

use crate::told::Told;

/// What one night did.
pub fn night(night: &Night) -> Told {
    let filed = &night.filed;
    let mut text = format!(
        "{} conversations filed, {} new facts\n",
        filed.episodes, filed.kept
    );
    for period in &night.summed_up {
        let _ = writeln!(text, "summed up {period}");
    }
    let count = night.proposed.len();
    if count > 0 {
        let _ = writeln!(text, "{count} new proposals, see `muninn review`");
    }
    let failed = filed
        .failed
        .iter()
        .map(|(file, why)| format!("{file}: {why}"));
    let left: Vec<_> = failed.chain(night.left.iter().cloned()).collect();
    for problem in &left {
        let _ = writeln!(text, "left for another night: {problem}");
    }
    let _ = writeln!(text, "{}", muninn_catalog::dollars(night.cost));
    let json = json!({
        "episodes": filed.episodes, "new": filed.kept, "summed up": night.summed_up,
        "proposed": night.proposed, "left": left, "cost_micros": night.cost,
    });
    Told::new(text, json).unless(!left.is_empty())
}

/// Everything that only this person can decide.
pub fn review(home: &Locked<'_>, by: &str) -> Result<Told> {
    let mut text = String::new();
    let mut merges = Vec::new();
    for proposal in proposals(home, by)? {
        if proposal.state == State::Open {
            let _ = writeln!(text, "{}  {}", proposal.id, proposal.question);
            merges.push(merge(&proposal));
        }
    }
    let mut contested = Vec::new();
    for space in muninn_catalog::own_spaces(home, by)? {
        for (_, page) in space.pages()? {
            let title = page.field("title").unwrap_or_default();
            let facts = page.facts().into_iter().filter_map(|f| f.value.ok());
            let doubted = facts.filter(|f| {
                let labels = f.labels();
                labels.flag == Some(Flag::Contested) && labels.replaced_by.is_none()
            });
            for fact in doubted {
                let (id, says) = (fact.id(), fact.statement());
                let _ = writeln!(
                    text,
                    "{id}  {title}: {says}, but something else speaks against it"
                );
                contested.push(json!({"id": id, "about": title, "text": says}));
            }
        }
    }
    let _ = writeln!(text, "{} to decide", merges.len() + contested.len());
    if !merges.is_empty() {
        text += "`muninn review accept ID` or `refuse ID` answers a question.\n";
    }
    if !contested.is_empty() {
        text += "`muninn confirm ID` or `forget ID` settles a doubt.\n";
    }
    Ok(Told::new(
        text,
        json!({"merges": merges, "contested": contested}),
    ))
}

/// Old notes that nobody has confirmed yet, one line for each file.
pub fn review_notes(home: &Locked<'_>, by: &str) -> Result<Told> {
    let mut notes = Vec::new();
    let mut text = String::new();
    for space in muninn_catalog::own_spaces(home, by)? {
        for path in space.transcripts()? {
            let transcript = Space::transcript(&path)?;
            let entries = transcript.entries.iter().map(|r| &r.entry);
            let waiting = |e: &&Entry| e.origin == Origin::Imported && e.trust == Trust::Untrusted;
            let count = entries.clone().filter(waiting).count();
            if count == 0 {
                continue;
            }
            let id = transcript.page.field("id").unwrap_or_default();
            let mut lines = entries.flat_map(|e| e.text.lines());
            let title = lines.find_map(|line| line.strip_prefix("# "));
            let title: String = title.unwrap_or("no title").chars().take(80).collect();
            let _ = writeln!(text, "{id}  {title}, {count} parts");
            notes.push(json!({"id": id, "title": title, "parts": count}));
        }
    }
    let _ = writeln!(text, "{} notes to confirm", notes.len());
    if !notes.is_empty() {
        text += "`muninn show ID` reads one, and `muninn confirm ID...` trusts all of it.\n";
    }
    Ok(Told::new(text, json!({"notes": notes})))
}

fn merge(proposal: &Proposal) -> Value {
    json!({
        "id": proposal.id, "question": proposal.question,
        "keep": proposal.keep, "merge": proposal.merge, "space": proposal.space,
    })
}

/// Answers a proposal, or takes a merge apart again.
pub fn decide(home: &Locked<'_>, what: &str, id: &str, by: &str, now: Timestamp) -> Result<Told> {
    let (proposal, said) = match what {
        "accept" => (accept(home, id, by, now)?, "one page now"),
        "undo" => (undo(home, id, by, now)?, "two pages again"),
        _ => (
            refuse(home, id, by, now)?,
            "two pages, and nobody asks again",
        ),
    };
    let (keep, merge) = (&proposal.keep, &proposal.merge);
    let text = format!("{keep} and {merge}: {said}\n");
    Ok(Told::new(
        text,
        json!({"id": id, "keep": keep, "merge": merge, "now": said}),
    ))
}

/// Lists a person as someone to ask, or no longer.
pub fn known_for(
    home: &Locked<'_>,
    topic: &str,
    by: &str,
    listed: bool,
    now: Timestamp,
) -> Result<Told> {
    let changed = muninn_librarian::list_under(home, topic, by, listed, now)?;
    let text = match (listed, changed) {
        (true, _) => format!("anyone who asks about {topic} is told to ask {by}\n"),
        (false, true) => format!("{by} is no longer named for {topic}\n"),
        (false, false) => format!("{by} was not named for {topic}\n"),
    };
    Ok(Told::new(
        text,
        json!({"topic": topic, "listed": listed, "changed": changed}),
    ))
}

/// Who said that they can be asked about this.
pub fn who_knows(home: &Home, question: &str) -> Result<Told> {
    let found = muninn_librarian::who_knows(home, question)?;
    let lines = found
        .iter()
        .map(|(name, topic)| format!("{name}: {topic}\n"));
    let mut text: String = lines.collect();
    if found.is_empty() {
        text += "nobody said that they can be asked about this\n";
    }
    let people = found
        .iter()
        .map(|(name, topic)| json!({"ask": name, "about": topic}));
    let people: Vec<_> = people.collect();
    Ok(Told::new(text, json!({"people": people})))
}
