//! The forms in which a secret can stand in a file.

/// Puts the mark in place of every form in which the secret may be written.
/// A header writes `"` and `\\` with a `\\` before them.
pub fn replace(content: &[u8], secret: &str, mark: &str) -> Vec<u8> {
    let secret = secret.trim();
    let escaped = secret.replace('\\', "\\\\").replace('"', "\\\"");
    let forms = [escaped.as_bytes(), secret.as_bytes()];
    let mut result = Vec::with_capacity(content.len());
    let mut at = 0;
    while at < content.len() {
        let lengths = forms.iter().filter_map(|form| length(&content[at..], form));
        if let Some(length) = lengths.max() {
            result.extend(mark.as_bytes());
            at += length;
        } else {
            result.push(content[at]);
            at += 1;
        }
    }
    result
}

/// How many bytes the secret takes at the start of `text`, if it is there.
/// Any space fits any other, because some places put everything on one line,
/// and others start each line with `> `.
fn length(text: &[u8], secret: &[u8]) -> Option<usize> {
    let mut at = 0;
    let words = secret.split(u8::is_ascii_whitespace);
    for (index, word) in words.filter(|word| !word.is_empty()).enumerate() {
        if index > 0 {
            let start = at;
            while let Some(c) = text.get(at) {
                let quoted = *c == b'>' && text[at - 1] == b'\n';
                if !c.is_ascii_whitespace() && !quoted {
                    break;
                }
                at += 1;
            }
            if at == start {
                return None;
            }
        }
        if !text[at..].starts_with(word) {
            return None;
        }
        at += word.len();
    }
    (at > 0).then_some(at)
}

/// Whether a file links to a page whose name holds the secret.
pub fn links(content: &[u8], secret: &str) -> bool {
    let text = String::from_utf8_lossy(content);
    let mut targets = text.split("[[").skip(1);
    targets.any(|rest| {
        let target = rest.split("]]").next();
        target.is_some_and(|target| names(target, secret))
    })
}

/// Whether a file's name holds the secret, also in the short form that names
/// of pages have. A name is not changed, because other files point to it.
pub fn names(path: &str, secret: &str) -> bool {
    let short = |text: &str| {
        let lower = text.to_lowercase();
        let words = lower.split(|c: char| !c.is_alphanumeric());
        words
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };
    let secret = short(secret);
    !secret.is_empty() && short(path).contains(&secret)
}
