//! Cuts a text into the parts that can be left out one by one.

/// The parts of a text, which make up all of it. A part is a heading, a
/// paragraph, a point of a list with what is indented below it, all of a
/// numbered list, or a block of code.
pub(crate) fn blocks(text: &str) -> Vec<&str> {
    let mut starts = Vec::new();
    let mut at = 0;
    // The mark that ends the code we are in.
    let mut code: Option<&str> = None;
    let mut after_gap = true;
    let mut steps = false;
    for line in text.split_inclusive('\n') {
        let here = at;
        at += line.len();
        let words = line.trim();
        if let Some(mark) = code {
            if words.starts_with(mark) {
                code = None;
                after_gap = true;
            }
            continue;
        }
        if words.is_empty() {
            after_gap = true;
            continue;
        }
        let fence = ["```", "~~~"]
            .into_iter()
            .find(|mark| words.starts_with(mark));
        code = fence;
        if line.starts_with([' ', '\t']) && !starts.is_empty() {
            after_gap = false;
            continue;
        }
        let step = is_step(words);
        let point = ["- ", "* ", "+ "]
            .iter()
            .any(|mark| words.starts_with(mark));
        let begins = after_gap || point || fence.is_some() || is_heading(words);
        // A step alone would leave a hole in the numbers.
        if begins && !(step && steps) || step && !steps {
            starts.push(here);
            steps = step;
        }
        after_gap = is_heading(words);
    }
    if let Some(first) = starts.first_mut() {
        *first = 0;
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().zip(ends).map(|(a, b)| &text[*a..b]).collect()
}

pub(crate) fn is_heading(block: &str) -> bool {
    let rest = block.trim_start().trim_start_matches('#');
    block.trim_start().starts_with('#') && rest.starts_with(' ')
}

fn is_step(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.len() < line.len() && (rest.starts_with(". ") || rest.starts_with(") "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-002"))]
    fn what_belongs_together_stays_together() {
        let text = "\n# Pump\nFirst\nlines.\n- one\n  more\n\n  far\n- two\n\n1. a\n\n2. b\n   c\n\
                    Then:\n\n```sh\n# not a heading\n\nx\n```\nLast";
        let parts = blocks(text);
        assert_eq!(parts.concat(), text);
        let firsts: Vec<_> = parts.iter().map(|p| p.trim().lines().next()).collect();
        let wanted = ["# Pump", "First", "- one", "- two", "1. a", "```sh", "Last"];
        assert_eq!(firsts, wanted.map(Some));
        assert!(parts[4].contains("2. b\n   c\nThen:"));
        assert!(blocks(" \n").is_empty() && blocks("").is_empty());
        assert_eq!(blocks("  x\n  y"), ["  x\n  y"]);
    }
}
