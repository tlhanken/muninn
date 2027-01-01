//! Cuts a text into parts, and finds those that another text has too.

use std::collections::BTreeSet;

/// The parts of a text, which make up all of it. A part is a heading, a
/// paragraph, a point of a list with what is indented below it, all of a
/// numbered list, or a block of code.
fn blocks(text: &str) -> Vec<&str> {
    cut(text).0
}

/// Whether all code in a text ends.
pub fn is_whole(text: &str) -> bool {
    cut(text).1
}

fn cut(text: &str) -> (Vec<&str>, bool) {
    let mut starts = Vec::new();
    let mut at = 0;
    // The mark that began the code we are in, and how long it was.
    let mut code: Option<(char, usize)> = None;
    let mut after_gap = true;
    let mut steps = false;
    for line in text.split_inclusive('\n') {
        let here = at;
        at += line.len();
        let words = line.trim();
        if let Some((mark, long)) = code {
            if words.len() >= long && words.chars().all(|c| c == mark) {
                code = None;
                after_gap = true;
            }
            continue;
        }
        if words.is_empty() {
            after_gap = true;
            continue;
        }
        code = fence(words);
        if line.starts_with([' ', '\t']) && !starts.is_empty() {
            after_gap = false;
            continue;
        }
        let step = is_step(words);
        let point = ["- ", "* ", "+ "]
            .iter()
            .any(|mark| words.starts_with(mark));
        let begins = after_gap || point || code.is_some() || is_heading(words);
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
    let parts = starts.iter().zip(ends).map(|(a, b)| &text[*a..b]).collect();
    (parts, code.is_none())
}

/// The mark that begins code, if this line does.
fn fence(line: &str) -> Option<(char, usize)> {
    ['`', '~'].into_iter().find_map(|mark| {
        let rest = line.trim_start_matches(mark);
        let long = line.len() - rest.len();
        (long >= 3 && !(mark == '`' && rest.contains(mark))).then_some((mark, long))
    })
}

fn is_heading(block: &str) -> bool {
    let rest = block.trim_start().trim_start_matches('#');
    block.trim_start().starts_with('#') && rest.starts_with(' ')
}

/// Whether a part says what the next ones are about.
fn is_title(block: &str) -> bool {
    is_heading(block) || is_lead(block)
}

/// Such as `Never do:`, a line that is all bold, or one that is underlined.
fn is_lead(block: &str) -> bool {
    let block = block.trim();
    let underlined = block.lines().count() > 1
        && block.lines().next_back().is_some_and(|line| {
            ['=', '-']
                .iter()
                .any(|mark| line.trim_matches(*mark).is_empty())
        });
    let bold = ["**", "__"]
        .iter()
        .any(|mark| block.len() > 4 && block.starts_with(mark) && block.ends_with(mark));
    block.ends_with(':') || underlined || bold
}

/// How deep a heading is, from 1, or `None` if this is none.
fn depth(block: &str) -> Option<usize> {
    let block = block.trim_start();
    is_heading(block).then(|| block.len() - block.trim_start_matches('#').len())
}

/// A part as it is compared. Only spaces, the mark at the end and the size
/// of the first letter make no difference, and in code not even those.
fn plain(block: &str) -> String {
    let block = block.trim();
    if block.contains('`') || block.contains("~~~") {
        return block.to_owned();
    }
    let words: Vec<_> = block.split_whitespace().collect();
    let text = words.join(" ");
    let text = text.trim_end_matches(['.', '!', ';', ',']);
    let Some(first) = text.find(char::is_alphabetic) else {
        return text.to_owned();
    };
    let (mark, rest) = text.split_at(first);
    let mut letters = rest.chars();
    let (big, next) = (letters.next(), letters.clone().next());
    match big {
        // Not `-F`, where the size matters.
        Some(big) if next.is_some_and(char::is_lowercase) => {
            format!("{mark}{}{}", big.to_lowercase(), letters.as_str())
        }
        _ => text.to_owned(),
    }
}

/// Each part with all that stands above it: the headings it is under, and
/// the last line that leads to it.
fn titled<'a>(parts: &[&'a str]) -> Vec<(Vec<String>, &'a str)> {
    let mut headings: Vec<(usize, String)> = Vec::new();
    let mut lead = None;
    let mut all = Vec::new();
    for part in parts {
        if let Some(deep) = depth(part) {
            headings.retain(|(above, _)| *above < deep);
            headings.push((deep, plain(part)));
            lead = None;
        } else if is_lead(part) {
            lead = Some(plain(part));
        }
        let above = headings.iter().map(|(_, title)| title.clone());
        all.push((above.chain(lead.clone()).collect(), *part));
    }
    all
}

/// Whether a title ends what stands under another one.
fn ends(title: &str, above: &str) -> bool {
    match (depth(title), depth(above)) {
        (Some(next), Some(above)) => next <= above,
        (None, Some(_)) => false,
        _ => is_title(title),
    }
}

/// What the second text says and the first does not, and the parts that the
/// first has too, under the same titles.
pub fn repeated(first: &str, second: &str) -> (String, Vec<String>) {
    let (stay, parts) = (blocks(first), titled(&blocks(second)));
    let known: BTreeSet<_> = titled(&stay)
        .into_iter()
        .filter(|(_, part)| !is_title(part))
        .map(|(title, part)| (title, plain(part)))
        .collect();
    let mut gone: Vec<bool> = parts
        .iter()
        .map(|(title, part)| !is_title(part) && known.contains(&(title.clone(), plain(part))))
        .collect();
    // A title goes with the last thing below it.
    for n in 0..parts.len() {
        if is_title(parts[n].1) {
            let below = (n + 1..parts.len()).take_while(|m| !ends(parts[*m].1, parts[n].1));
            let below: Vec<_> = below.filter(|m| !is_title(parts[*m].1)).collect();
            gone[n] = !below.is_empty() && below.iter().all(|m| gone[*m]);
        }
    }
    let mut rest = String::new();
    let mut left_out = Vec::new();
    for ((_, part), gone) in parts.iter().zip(gone) {
        if gone {
            left_out.push(part.trim().to_owned());
        } else {
            rest += part;
        }
    }
    (rest, left_out)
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

    #[test]
    #[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-002"))]
    fn only_what_is_there_word_for_word_is_left_out() {
        let drops = |first: &str, second: &str| repeated(first, second).1.len();
        for (first, second) in [
            ("Delete the old backup.", "delete the  old\nbackup"),
            ("- Run `a  B`.\n- x", "- y\n- Run `a  B`."),
            ("# Do\n\nWait.", "# Do\n\nWait!\nx"),
        ] {
            let same = usize::from(!second.ends_with('x'));
            assert_eq!(drops(first, second), same, "{second}");
        }
        for (first, second) in [
            ("Delete it.", "Ask Robin before you delete it."),
            ("Never delete it.", "Delete it."),
            ("Run `cp live backup`.", "Run `cp backup live`."),
            ("Run `chmod -x notes`.", "Run `chmod +x notes`."),
            ("Run `echo a > notes`.", "Run `echo a >> notes`."),
            ("Run `a b`.", "Run `a  b`."),
            ("- -F", "- -f"),
            ("Push it.", "Push it?"),
            ("# Do\n\n- Wait.", "# Avoid\n\n- Wait."),
            ("Never:\n\n- Wait.", "- Wait."),
            ("- Wait.", "Never:\n- Wait."),
            ("- Wait.", "Never\n-----\n\n- Wait."),
            ("- Wait.", "**Never**\n\n- Wait."),
            (
                "# Pump\nNever:\n- Dry.",
                "# Hose\nNever:\n- Dry.\n- Fold it.",
            ),
            ("# Do\n## Pump\n- Wait.", "# Avoid\n## Pump\n- Wait."),
            ("# Do\n## Pump\n# Else\n- Wait.", "# Do\n- Wait."),
        ] {
            assert_eq!(
                repeated(first, second),
                (second.to_owned(), vec![]),
                "{first}"
            );
        }
        // A title goes only when nothing is left below it.
        let (rest, gone) = repeated("# A\n- a\n# B\n- b\n", "# A\n- a\n# B\n- b\n- c\n");
        assert_eq!((rest.as_str(), gone.len()), ("# B\n- c\n", 3));
        let deep = "# A\n## B\nDo:\n- b\n## C\n- c\n";
        assert_eq!(
            repeated(deep, deep),
            (
                String::new(),
                blocks(deep).iter().map(|p| p.trim().to_owned()).collect()
            )
        );
    }

    #[test]
    #[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-007"))]
    fn code_that_does_not_end_is_noticed() {
        for whole in ["a", "```\nx\n```", "```x``` y", "~~~~\n~~~\n~~~~"] {
            assert!(is_whole(whole), "{whole}");
        }
        for open in [
            "```sh\nx",
            "- a\n  ```\n",
            "````\n```\n",
            "```\n```sh\n",
            "~~~\n```\n",
        ] {
            assert!(!is_whole(open), "{open}");
        }
    }
}
