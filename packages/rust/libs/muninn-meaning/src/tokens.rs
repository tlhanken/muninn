//! Splits text the way the model was trained to read it: uncased `WordPiece`.

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Longer words are unknown to the model.
const LONGEST_WORD: usize = 100;

/// The model's word list.
#[derive(Debug)]
pub(crate) struct Tokens {
    known: HashMap<String, i64>,
    pub(crate) start: i64,
    pub(crate) end: i64,
    unknown: i64,
}

impl Tokens {
    /// Reads a list with one piece on each line. Returns `None` when a piece
    /// that every text needs is missing.
    pub(crate) fn new(list: &str) -> Option<Self> {
        let known: HashMap<_, _> = list.lines().map(str::to_owned).zip(0..).collect();
        let special = |name: &str| known.get(name).copied();
        Some(Self {
            start: special("[CLS]")?,
            end: special("[SEP]")?,
            unknown: special("[UNK]")?,
            known,
        })
    }

    /// The pieces of a text, without start and end.
    pub(crate) fn split(&self, text: &str) -> Vec<i64> {
        let mut pieces = Vec::new();
        for word in words(text) {
            self.split_word(&word, &mut pieces);
        }
        pieces
    }

    /// Takes the longest known piece each time.
    fn split_word(&self, word: &str, pieces: &mut Vec<i64>) {
        let before = pieces.len();
        let mut rest = word;
        while !rest.is_empty() && word.chars().count() <= LONGEST_WORD {
            let ends = rest.char_indices().map(|(at, c)| at + c.len_utf8()).rev();
            let found = ends.into_iter().find_map(|end| {
                let (piece, rest) = rest.split_at(end);
                let continued = pieces.len() > before;
                let piece = if continued {
                    format!("##{piece}")
                } else {
                    piece.to_owned()
                };
                self.known.get(&piece).map(|id| (*id, rest))
            });
            let Some((id, after)) = found else { break };
            pieces.push(id);
            rest = after;
        }
        if !rest.is_empty() {
            pieces.truncate(before);
            pieces.push(self.unknown);
        }
    }
}

/// Lowercase words without accents. Punctuation and Chinese characters stand
/// by themselves.
fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let letters = text.nfd().filter(|c| !is_combining_mark(*c));
    for c in letters.flat_map(char::to_lowercase) {
        if c.is_whitespace() {
            words.push(String::new());
        } else if stands_alone(c) {
            words.extend([c.to_string(), String::new()]);
        } else if !c.is_control()
            && c != '\u{fffd}'
            && let Some(word) = words.last_mut()
        {
            word.push(c);
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

const fn stands_alone(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c, '¡' | '§' | '«' | '¶' | '·' | '»' | '¿')
        || matches!(c, '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205e}' | '\u{3001}'..='\u{3003}')
        || matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

#[cfg(test)]
mod tests;
