//! Who can be asked about what. Nobody is listed who did not say so.

use muninn_disk::{file, git};
use muninn_rank::content_words;
use muninn_store::{Error, Home, Locked, Result};
use muninn_transcript::Timestamp;

const FILE: &str = "directory.md";

fn read(home: &Home) -> Result<Vec<(String, String)>> {
    let path = home.root().join("registry").join(FILE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = file::read(&path)?;
    let lines = text.lines().filter_map(|line| line.strip_prefix("- "));
    let lines = lines.filter_map(|line| line.split_once(": "));
    Ok(lines
        .map(|(id, topic)| (id.to_owned(), topic.to_owned()))
        .collect())
}

/// Lists a person under a topic, or takes them off the list again. Returns
/// whether that changed anything.
pub fn list_under(
    home: &Locked<'_>,
    topic: &str,
    by: &str,
    listed: bool,
    now: Timestamp,
) -> Result<bool> {
    // Only a registered person can say this about themselves.
    muninn_catalog::own_spaces(home, by)?;
    let topic = topic.split_whitespace().collect::<Vec<_>>().join(" ");
    if content_words(&topic).is_empty() || topic.len() > 100 {
        let message = "a topic is a few words that say what it is about".to_owned();
        return Err(Error::Refused("InvalidTopic", message));
    }
    let mut lines = read(home)?;
    let line = (by.to_owned(), topic);
    if lines.contains(&line) == listed {
        return Ok(false);
    }
    if listed {
        lines.push(line);
    } else {
        lines.retain(|old| *old != line);
    }
    let lines = lines.iter().map(|(id, topic)| format!("- {id}: {topic}\n"));
    let text = format!(
        "# Who can be asked about what\n\n{}",
        lines.collect::<String>()
    );
    let folder = home.root().join("registry");
    file::write(&folder.join(FILE), text.as_bytes())?;
    let message = format!("Change the directory\n\nActor: {by}");
    git::commit(&folder, &message, now.unix())?;
    Ok(true)
}

/// The names of people who can be asked, each with the topic they chose.
pub fn who_knows(home: &Home, question: &str) -> Result<Vec<(String, String)>> {
    let asked = content_words(question);
    let people = home.people()?;
    let lines = read(home)?.into_iter().filter(|(_, topic)| {
        let words = content_words(topic);
        !words.is_empty() && words.iter().all(|word| asked.contains(word))
    });
    let named = lines.filter_map(|(id, topic)| {
        let person = people.iter().find(|p| p.id == id)?;
        Some((person.name.clone(), topic))
    });
    Ok(named.collect())
}
