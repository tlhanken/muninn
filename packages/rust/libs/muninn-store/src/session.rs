//! Who is in a conversation, and what its agent has already seen.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use muninn_transcript::{Entry, Transcript};
use muninn_vocab::Level;
use sha2::{Digest, Sha256};

use crate::recall::{self, Recalled};
use crate::{Error, Home, Result, Space};

/// One conversation as a client describes it.
#[derive(Clone, Debug)]
pub struct Visit {
    /// The client's name for the conversation.
    pub session: String,
    /// Everyone present, agents included.
    pub people: BTreeSet<String>,
    /// The strictest entries the client's model may read.
    pub clearance: Level,
}

impl Visit {
    pub(crate) fn validate(&self, home: &crate::Locked<'_>) -> Result<()> {
        if self.session.trim().is_empty() {
            let message = "a conversation needs a name".to_owned();
            return Err(Error::Refused("NoSession", message));
        }
        if self.people.is_empty() {
            let message = "a conversation needs someone in it".to_owned();
            return Err(Error::Refused("NobodyPresent", message));
        }
        home.require_known(&self.people)
    }

    /// A folder name for the conversation. The hash keeps two names apart
    /// that look alike once unusual characters are gone.
    pub fn slug(&self) -> String {
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let start: String = self.session.chars().take(24).map(plain).collect();
        let start = start.trim_matches('-').to_lowercase();
        format!("{start}-{}", short_hash(&self.session))
    }
}

pub(crate) fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// Something that was said in the conversation.
#[derive(Clone, Debug)]
pub struct Said {
    /// Where it is, as `EPISODE#m_NUMBER`.
    pub id: String,
    /// What was said, by whom.
    pub entry: Entry,
}

/// What an agent knows by now in a conversation.
#[derive(Clone, Debug)]
pub struct Standing {
    /// Those present who may know everything it was shown.
    pub audience: BTreeSet<String>,
    /// The strictest level it was shown.
    pub level: Option<Level>,
    /// What was said, oldest first. Damaged entries are left out.
    pub said: Vec<Said>,
    /// What was said in other conversations and shown in this one.
    pub shown: Vec<Said>,
}

/// A shorter quote shows too little, unless it is the whole message.
const SHORTEST_QUOTE: usize = 8;

impl Standing {
    /// Where these words were said first, whatever the spacing. Repeating
    /// them later does not make them anyone else's.
    pub fn first(&self, quote: &str) -> Option<&Said> {
        let words = one_line(quote);
        self.said.iter().find(|said| {
            let text = one_line(&said.entry.text);
            let long = words.len() >= SHORTEST_QUOTE || words == text;
            !words.is_empty() && long && text.contains(&words)
        })
    }
}

/// Text on one line, with single spaces.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads what was said and shown in a conversation so far.
pub fn standing(home: &crate::Locked<'_>, visit: &Visit) -> Result<Standing> {
    visit.validate(home)?;
    let past = Past::read(home, visit)?;
    let mut said = Vec::new();
    for episode in &past.episodes {
        let id = episode.transcript.page.field("id").unwrap_or_default();
        for read in episode.transcript.entries.iter().filter(|r| r.intact) {
            said.push(Said {
                id: format!("{id}#m_{}", read.entry.number),
                entry: read.entry.clone(),
            });
        }
    }
    said.sort_by_key(|said| (said.entry.at, said.entry.number));
    Ok(Standing {
        audience: past.audience(home, &visit.people)?,
        level: past.level(),
        said,
        shown: past.shown(home)?,
    })
}

/// An episode of the conversation, in whichever space it was written.
pub(crate) struct Episode {
    pub(crate) space: Space,
    pub(crate) path: PathBuf,
    pub(crate) transcript: Transcript,
}

/// Everything the conversation has written or been shown so far. It is read
/// from the files each time, so a restart forgets nothing.
pub(crate) struct Past {
    pub(crate) episodes: Vec<Episode>,
    recalled: Vec<Recalled>,
}

impl Past {
    pub(crate) fn read(home: &Home, visit: &Visit) -> Result<Self> {
        let slug = visit.slug();
        let mut past = Self {
            episodes: Vec::new(),
            recalled: Vec::new(),
        };
        for space in home.spaces()? {
            past.recalled.extend(recall::read(&space, &slug)?);
            for path in space.transcripts()? {
                if belongs(&path, &slug) {
                    let transcript = Space::transcript(&path)?;
                    past.episodes.push(Episode {
                        space: space.clone(),
                        path,
                        transcript,
                    });
                }
            }
        }
        Ok(past)
    }

    /// The entries of other conversations that this one was shown.
    fn shown(&self, home: &Home) -> Result<Vec<Said>> {
        let mut found = Vec::new();
        for space in home.spaces()? {
            let here = self.recalled.iter().filter(|r| r.space == space.name());
            let wanted: BTreeSet<_> = here.map(|r| (r.episode.as_str(), r.number)).collect();
            if wanted.is_empty() {
                continue;
            }
            for path in space.transcripts()? {
                let transcript = Space::transcript(&path)?;
                let id = transcript.page.field("id").unwrap_or_default();
                let entries = transcript.entries.into_iter().filter(|r| r.intact);
                let entries = entries.filter(|r| wanted.contains(&(id.as_str(), r.entry.number)));
                found.extend(entries.map(|r| Said {
                    id: format!("{id}#m_{}", r.entry.number),
                    entry: r.entry,
                }));
            }
        }
        Ok(found)
    }

    /// Whether an intact entry with this key is already stored.
    pub(crate) fn has(&self, key: &str) -> bool {
        let mut entries = self.episodes.iter().flat_map(|e| &e.transcript.entries);
        entries.any(|r| r.intact && r.entry.key.as_deref() == Some(key))
    }

    /// The strictest level the agent has been shown.
    pub(crate) fn level(&self) -> Option<Level> {
        let entries = self.episodes.iter().flat_map(|e| &e.transcript.entries);
        let said = entries.map(|r| r.entry.level);
        said.chain(self.recalled.iter().map(|r| r.level)).max()
    }

    /// Those present who may know everything the agent has been shown.
    pub(crate) fn audience(
        &self,
        home: &Home,
        people: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>> {
        let spaces = home.spaces()?;
        let mut audience = people.clone();
        for episode in &self.episodes {
            // The people who were there, not those who joined the space later.
            let there = episode.transcript.people();
            audience.retain(|id| there.contains(id));
        }
        for recalled in &self.recalled {
            // A space that is gone counts as one that nobody may read.
            let space = spaces.iter().find(|s| s.name() == recalled.space);
            audience.retain(|id| space.is_some_and(|s| s.ids().contains(id)));
        }
        Ok(audience)
    }
}

/// Whether a transcript's folder is named after the conversation. The folder
/// is the date and the slug, and then a count.
fn belongs(path: &std::path::Path, slug: &str) -> bool {
    let folder = path.parent().and_then(|p| p.file_name());
    let folder = folder.unwrap_or_default().to_string_lossy();
    let name = folder.get(11..).unwrap_or_default();
    name.rsplit_once('.').is_some_and(|(name, _)| name == slug)
}

/// Makes the folder for a new episode and returns the transcript's path.
pub(crate) fn new_episode(
    space: &Space,
    visit: &Visit,
    date: &str,
    count: usize,
) -> Result<PathBuf> {
    let (year, month) = (&date[..4], &date[5..7]);
    let folder = space.path().join("episodes").join(year).join(month);
    let folder = folder.join(format!("{date}-{}.{count}", visit.slug()));
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    Ok(folder.join("transcript.md"))
}
