//! Words of a question, and names.

/// Words that say nothing about the subject of a question.
const COMMON: &[&str] = &[
    "a", "about", "an", "and", "are", "as", "at", "be", "been", "by", "can", "could", "did", "do",
    "does", "for", "from", "had", "has", "have", "he", "her", "him", "his", "how", "i", "if", "in",
    "is", "it", "its", "me", "my", "of", "on", "or", "our", "s", "she", "should", "so", "t",
    "tell", "than", "that", "the", "their", "them", "then", "there", "they", "this", "to", "us",
    "was", "we", "were", "what", "when", "where", "which", "who", "whose", "why", "will", "with",
    "would", "you", "your",
];

/// The question as an FTS5 query for any of its words. Every word is quoted,
/// so a question can never be read as query syntax.
pub fn terms(question: &str) -> Option<String> {
    let words = content_words(question).into_iter();
    let terms: Vec<_> = words.map(|word| format!("\"{word}\"")).collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

/// The words that say something about the subject, each once.
pub fn content_words(question: &str) -> Vec<String> {
    let words = question.split(|c: char| !c.is_alphanumeric());
    let words = words.map(str::to_lowercase).filter(|w| !w.is_empty());
    let mut words: Vec<_> = words.filter(|w| !COMMON.contains(&w.as_str())).collect();
    words.sort();
    words.dedup();
    words
}

/// A name without its spelling: `Garden_Planner` and `garden-planner` are one.
pub fn plain(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric());
    let words: Vec<_> = words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}
