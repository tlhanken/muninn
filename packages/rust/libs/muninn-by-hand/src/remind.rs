//! Reminders, by hand and as programs see them.

use std::fmt::Write as _;

use muninn_remind::{Due, Note, Reminder, Wish};
use muninn_store::{Locked, Result, Visit};
use muninn_transcript::Timestamp;
use muninn_vocab::Trust;
use serde_json::{Value, json};

use crate::told::Told;

/// Saves a reminder that a person typed.
pub fn remind(
    home: &Locked<'_>,
    visit: &Visit,
    wish: Wish,
    by: &str,
    now: Timestamp,
) -> Result<Told> {
    let note = muninn_remind::remind(home, visit, wish, by, now)?;
    Ok(Told::new(line(&note), note_json(&note)))
}

/// Every reminder that is not done.
pub fn reminders(home: &Locked<'_>, visit: &Visit) -> Result<Told> {
    let all = muninn_remind::list(home, visit)?;
    let open: Vec<&Reminder> = all.iter().filter(|r| !r.note.over()).collect();
    let mut text: String = open.iter().map(|r| line(&r.note)).collect();
    let _ = writeln!(text, "{} reminders", open.len());
    let json: Vec<_> = open.iter().map(|r| note_json(&r.note)).collect();
    Ok(Told::new(text, json!({"reminders": json})))
}

/// Marks a reminder as done.
pub fn finish(
    home: &Locked<'_>,
    visit: &Visit,
    id: &str,
    by: &str,
    now: Timestamp,
) -> Result<Told> {
    let note = muninn_remind::finish(home, visit, id, by, now)?;
    let text = format!("done: {}\n", note.text);
    Ok(Told::new(text, json!({"finished": note.id})))
}

/// A reminder that came up.
pub fn due_json(due: &Due) -> Value {
    let mut value = note_json(&due.reminder.note);
    value["why"] = json!(due.why);
    value
}

fn note_json(note: &Note) -> Value {
    json!({
        "id": note.id,
        "text": note.text,
        "by": note.by,
        "due": note.due.map(|due| due.to_string()),
        "about": note.about,
        "trusted": note.trust == Trust::Trusted,
        "from": note.from,
    })
}

fn line(note: &Note) -> String {
    let mut text = format!("{}  {}\n   ", note.id, note.text);
    if let Some(due) = note.due {
        let _ = write!(text, " from {due}");
    }
    if !note.about.is_empty() {
        let _ = write!(text, " when {} comes up", note.about.join(" or "));
    }
    if note.trust == Trust::Untrusted {
        text += " (waits until a person confirms it)";
    }
    text + "\n"
}
