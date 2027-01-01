//! What a purge takes out of the content of one file.

use muninn_disk::forms;
use muninn_transcript::{Entry, Transcript};

const MARK: &str = "[purged]";

/// The content without the secret, or `None` when it was not there.
pub(crate) fn clean(path: &str, bytes: &[u8], secret: &str) -> Option<Vec<u8>> {
    let mut content = bytes.to_vec();
    if path.ends_with("transcript.md")
        && let Ok(text) = std::str::from_utf8(bytes)
        && let Ok(transcript) = Transcript::parse(text)
    {
        // The words are searched as they were said, so a secret that spans
        // lines is found too, and the fingerprint is made again. A
        // fingerprint of the old words could be used to guess the secret.
        let change = |entry: &Entry| {
            let text = forms::replace(entry.text.as_bytes(), secret, MARK);
            let text = String::from_utf8_lossy(&text).into_owned();
            (text != entry.text).then(|| Entry {
                text,
                ..entry.clone()
            })
        };
        content = transcript.rewrite(change).into_bytes();
    }
    let content = forms::replace(&content, secret, MARK);
    (content != bytes).then_some(content)
}
