//! Made-up pages shared by the tests.

use muninn_format::{Folder, Page};

/// The labels of an ordinary fact.
pub const LABELS: &str = "{since:2026-10 learned:2026-10-18 by:p_robin via:stated conf:high level:open trust:yes ev:ep_0518#L42-43}";

/// Reads a page that is expected to be readable.
pub fn page(text: &str) -> Page {
    Page::parse(text).expect("a readable page")
}

/// A page with a header and the given body.
pub fn with_body(page_type: &str, title: &str, body: &str) -> String {
    format!("---\nid: x_{title}\nformat: 1\ntype: {page_type}\ntitle: {title}\n---\n\n{body}")
}

/// Gathers pages given as path and text.
pub fn folder(pages: &[(&str, &str)]) -> Folder {
    Folder::new(
        pages
            .iter()
            .map(|(path, text)| ((*path).to_owned(), page(text))),
    )
}
