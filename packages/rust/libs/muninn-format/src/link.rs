//! Links between pages, in the forms Obsidian uses.

/// `[[Page]]`, `[[Page#Heading]]` or `[[Page|shown text]]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WikiLink {
    /// The page it points to, as written.
    pub target: String,
    /// A heading on that page.
    pub heading: Option<String>,
    /// Text shown in place of the target.
    pub text: Option<String>,
}

impl WikiLink {
    /// Reads the text between the double brackets. A link with no page, such
    /// as `[[#Heading]]`, points into its own page and gives `None`.
    pub fn parse(inside: &str) -> Option<Self> {
        let (place, text) = match inside.split_once('|') {
            // Inside a table, Obsidian writes the bar as `\|`.
            Some((place, text)) => (place.strip_suffix('\\').unwrap_or(place), Some(text)),
            None => (inside, None),
        };
        let (target, heading) = match place.split_once('#') {
            Some((target, heading)) => (target, Some(heading)),
            None => (place, None),
        };
        let owned = |text: &str| text.trim().to_owned();
        let target = owned(target);
        (!target.is_empty()).then(|| Self {
            target,
            heading: heading.map(owned),
            text: text.map(owned),
        })
    }
}

/// Every link on one line of text. Links inside `code` do not count.
pub fn wiki_links(line: &str) -> Vec<WikiLink> {
    let mut links = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(['`', '[']) {
        let (skip, link) = match &rest[start..] {
            code if code.starts_with('`') => (code_span(code), None),
            open => match open.strip_prefix("[[").and_then(|o| o.split_once("]]")) {
                Some((inside, _)) if !inside.contains("[[") => {
                    (inside.len() + 4, WikiLink::parse(inside))
                }
                _ => (1, None),
            },
        };
        links.extend(link);
        rest = &rest[start + skip..];
    }
    links
}

/// The length of the code span at the start of `text`, or of its backticks
/// when the span is never closed.
fn code_span(text: &str) -> usize {
    let ticks = text.len() - text.trim_start_matches('`').len();
    let (fence, body) = text.split_at(ticks);
    body.find(fence).map_or(ticks, |end| ticks + end + ticks)
}
