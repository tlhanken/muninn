//! Telling words that may be anyone's from those of the conversation.

use muninn_store::{Said, Standing, one_line};
use muninn_vocab::{Origin, Trust};

/// Whether these words came from a tool or a paste that no person confirmed,
/// here or in an earlier conversation that this one was shown.
pub(crate) fn is_outside(standing: &Standing, quote: &str) -> bool {
    let words = one_line(quote);
    let holds = |said: &Said| one_line(&said.entry.text).contains(&words);
    if standing.shown.iter().any(|s| anyones(s) && holds(s)) {
        return true;
    }
    let Some(first) = standing.first(quote) else {
        return false;
    };
    // Two episodes do not say which of two messages in one second came first.
    let tied = |s: &Said| s.entry.at == first.entry.at && episode(s) != episode(first);
    let mut said = standing.said.iter();
    anyones(first) || said.any(|s| tied(s) && anyones(s) && holds(s))
}

/// Whether an import that this conversation was shown holds these words. It
/// may be a page that somebody copied into a note.
pub(crate) fn is_imported(standing: &Standing, quote: &str) -> bool {
    let words = one_line(quote);
    let mut shown = standing.shown.iter();
    shown.any(|s| from(s, &[Origin::Imported]) && one_line(&s.entry.text).contains(&words))
}

fn anyones(said: &Said) -> bool {
    from(said, &[Origin::Tool, Origin::Pasted])
}

fn from(said: &Said, origins: &[Origin]) -> bool {
    origins.contains(&said.entry.origin) && said.entry.trust == Trust::Untrusted
}

fn episode(said: &Said) -> &str {
    said.id.split_once('#').map_or(&said.id, |(id, _)| id)
}
