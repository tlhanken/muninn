//! Spots passwords and keys in text before it is saved.
//!
//! Only shapes that are almost never anything else are matched. An ordinary
//! password in a sentence is not recognized; `purge` is for those.

/// The start of a key, its name and the fewest characters that follow.
const KEYS: &[(&str, &str, usize)] = &[
    ("github_pat_", "GitHub token", 30),
    ("ghp_", "GitHub token", 30),
    ("gho_", "GitHub token", 30),
    ("ghs_", "GitHub token", 30),
    ("glpat-", "GitLab token", 20),
    ("sk-", "API key", 20),
    ("xoxb-", "Slack token", 20),
    ("xoxp-", "Slack token", 20),
    ("AKIA", "AWS key", 16),
    ("AIza", "Google key", 30),
    ("AGE-SECRET-KEY-", "age key", 40),
];

const BLOCK_START: &str = "-----BEGIN ";
const BLOCK_END: &str = "PRIVATE KEY-----";

/// The text with each secret replaced by a note, and what was found.
pub(crate) fn scrub(text: &str) -> (String, Vec<&'static str>) {
    let mut found = Vec::new();
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let boundary = !clean.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let hit = private_key(rest).or_else(|| boundary.then(|| token(rest)).flatten());
        if let Some((name, length)) = hit {
            found.push(name);
            clean.push_str(&format!("[{name} removed]"));
            rest = &rest[length..];
        } else {
            clean.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (clean, found)
}

fn token(text: &str) -> Option<(&'static str, usize)> {
    KEYS.iter().find_map(|(start, name, least)| {
        let body = text.strip_prefix(start)?;
        let key = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let length = body.find(|c| !key(c)).unwrap_or(body.len());
        (length >= *least).then_some((*name, start.len() + length))
    })
}

/// A private key block. One that is cut short reaches to the end of the text.
fn private_key(text: &str) -> Option<(&'static str, usize)> {
    let first = text.strip_prefix(BLOCK_START)?.lines().next()?;
    if !first.trim_end().ends_with(BLOCK_END) {
        return None;
    }
    let start = BLOCK_START.len() + first.len();
    let length = text[start..]
        .find(BLOCK_END)
        .map_or(text.len(), |end| start + end + BLOCK_END.len());
    Some(("private key", length))
}
