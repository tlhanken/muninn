//! Finds whole sentences in what a person typed.
//!
//! What is cut out of a message can mean the opposite of the message. So when
//! it is not clear where a sentence ends, it goes on.

/// Words whose full stop ends no sentence.
const SHORT: &str = " mr mrs ms mx dr st prof jr sr vs etc eg ie cf no nos nr approx inc ltd co corp \
                     dept est fig vol pp ca al min max misc jan feb mar apr jun jul aug sep sept \
                     oct nov dec mon tue tues wed thu thur thurs fri sat sun ";

/// One sentence, as typed and without case and end marks.
struct Sentence {
    typed: String,
    bare: String,
}

/// The part of a message that consists of these sentences, one after the
/// other, in the words of the message.
pub(crate) fn find(message: &str, wanted: &str) -> Option<String> {
    let (said, wanted) = (split(message), split(wanted));
    if wanted.is_empty() {
        return None;
    }
    let same = |here: &[Sentence]| {
        here.iter()
            .map(|s| &s.bare)
            .eq(wanted.iter().map(|s| &s.bare))
    };
    let part = if has_quotes(message) {
        // Somebody else's words cannot be told apart, so it is all or nothing.
        Some(said.as_slice()).filter(|all| same(all))
    } else {
        said.windows(wanted.len()).find(|here| same(here))
    };
    let typed = part?.iter().map(|s| s.typed.as_str());
    Some(typed.collect::<Vec<_>>().join(" "))
}

/// A new line ends no sentence, because it may go on with a list.
fn split(text: &str) -> Vec<Sentence> {
    let words: Vec<_> = text.split_whitespace().collect();
    let mut found = Vec::new();
    let mut typed: Vec<&str> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        typed.push(word);
        if words.get(index + 1).is_none_or(|next| ends(word, next)) {
            let typed = std::mem::take(&mut typed).join(" ");
            let bare = typed
                .trim_end_matches(['.', '!', '?'])
                .trim()
                .to_lowercase();
            if bare.contains(char::is_alphanumeric) {
                found.push(Sentence { typed, bare });
            }
        }
    }
    found
}

/// Whether a sentence ends between two words. The next one has to begin with
/// a capital, or a letter of a script that has none.
fn ends(word: &str, next: &str) -> bool {
    let begins = |c: char| c.is_alphabetic() && !c.is_lowercase();
    let stem = word.trim_end_matches(['.', '!', '?']);
    let marks = &word[stem.len()..];
    let letters = stem.trim_matches(|c: char| !c.is_alphanumeric());
    // The number of an item in a list.
    let is_number = letters.chars().all(char::is_numeric)
        || letters.to_lowercase().chars().all(|c| "ivx".contains(c));
    let is_short = letters.chars().count() < 2
        || is_number
        || letters.contains('.')
        || SHORT.contains(&format!(" {} ", letters.to_lowercase()));
    let clear = match marks {
        "." => !is_short,
        _ => !marks.is_empty() && !marks.contains('.'),
    };
    clear && next.starts_with(begins)
}

/// Whether anything in a message may be a quotation. An apostrophe inside a
/// word is none.
fn has_quotes(message: &str) -> bool {
    const MARKS: &str = "\"`>\u{201c}\u{201d}\u{201e}\u{201f}\u{ab}\u{bb}\u{2039}\u{203a}\u{2018}\u{201a}\u{201b}\
                         \u{300a}\u{300b}\u{300c}\u{300d}\u{300e}\u{300f}\u{ff02}";
    let letters: Vec<_> = message.chars().collect();
    let is_letter = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    letters.iter().enumerate().any(|(index, c)| match c {
        '\'' | '\u{2019}' | '\u{ff07}' => {
            let before = index.checked_sub(1).and_then(|i| letters.get(i));
            !(is_letter(before) && is_letter(letters.get(index + 1)))
        }
        c => MARKS.contains(*c),
    })
}
