//! A page that keeps every line it was read from.

use std::fmt::{self, Display};

use crate::header::Header;
use crate::{Fact, LineError, PageError, RelationLine, WikiLink, wiki_links};

/// The format written by this version, and the newest it can read.
pub const CURRENT_FORMAT: u32 = 1;

const FACTS: &str = "Facts";
const HISTORY: &str = "History";
const RELATIONS: &str = "Relations";

/// Which generation of Muninn a page belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// A page with no format number, as Muninn v1 wrote them.
    V1,
    /// A v2 page with this format number.
    V2(u32),
}

/// Something read from one line of a page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PageLine<T> {
    /// The line number, counted from 1.
    pub line: usize,
    /// What the line says, or everything wrong with it.
    pub value: Result<T, Vec<LineError>>,
}

/// A page, kept as the exact lines of its file.
#[derive(Clone, Debug)]
pub struct Page {
    /// Every line with its own ending.
    lines: Vec<String>,
    header: Header,
    format: Format,
    /// The header was opened and never closed.
    unclosed: bool,
    /// Lines before this one belong to the header.
    body: usize,
}

impl Page {
    /// Reads a page. Only a format newer than this version is refused; every
    /// other problem is reported by [`Page::problems`] and the entries.
    pub fn parse(text: &str) -> Result<Self, PageError> {
        let lines: Vec<_> = text.split_inclusive('\n').map(str::to_owned).collect();
        let opened = lines
            .first()
            .is_some_and(|l| content(l).trim_start_matches('\u{feff}') == "---");
        let end = (1..lines.len()).find(|i| content(&lines[*i]).trim_end() == "---");
        let closed = end.filter(|_| opened);
        // A page whose header is never closed still shows its format, so a
        // damaged v2 page is not mistaken for a v1 page.
        let last = closed.unwrap_or(if opened { lines.len() } else { 0 });
        let header = Header::read(lines.iter().take(last).skip(1).map(|l| content(l)), 2);
        let format = read_format(&header)?;
        Ok(Self {
            header,
            format,
            unclosed: opened && closed.is_none(),
            body: closed.map_or(0, |end| end + 1),
            lines,
        })
    }

    /// Starts an empty page in the current format.
    pub fn create(
        id: &str,
        page_type: muninn_vocab::PageType,
        title: &str,
    ) -> Result<Self, PageError> {
        let quoted = title.replace('\\', "\\\\").replace('"', "\\\"");
        let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let quoted: String = quoted.split_whitespace().collect::<Vec<_>>().join(" ");
        Self::parse(&format!(
            "---\nid: {id}\nformat: {CURRENT_FORMAT}\ntype: {page_type}\ntitle: \"{quoted}\"\n---\n\n# {title}\n"
        ))
    }

    /// Which generation of Muninn the page belongs to.
    pub const fn format(&self) -> Format {
        self.format
    }

    /// A header field, without quotes.
    pub fn field(&self, name: &str) -> Option<String> {
        self.header.get(name)
    }

    /// The line a header field is on.
    pub fn field_line(&self, name: &str) -> Option<usize> {
        self.header.line(name)
    }

    /// A header field that holds a list.
    pub fn list(&self, name: &str) -> Vec<String> {
        self.header.list(name)
    }

    /// Other names for this page.
    pub fn aliases(&self) -> Vec<String> {
        self.list("aliases")
    }

    /// Problems with the page as a whole.
    pub fn problems(&self) -> Vec<PageError> {
        let mut problems = Vec::new();
        if self.unclosed {
            problems.push(PageError::UnclosedHeader);
        }
        if self.format != Format::V1 {
            let missing = ["id", "type", "title"]
                .into_iter()
                .filter(|name| self.field(name).is_none());
            problems.extend(missing.map(PageError::MissingField));
        }
        problems
    }

    /// Every line under Facts and History. A v1 page has none.
    pub fn facts(&self) -> Vec<PageLine<Fact>> {
        self.entries(&[FACTS, HISTORY], Fact::parse)
    }

    /// Every line under Relations. A v1 page has none.
    pub fn relations(&self) -> Vec<PageLine<RelationLine>> {
        self.entries(&[RELATIONS], RelationLine::parse)
    }

    /// Every link in the body, with its line. Fenced code does not count.
    pub fn links(&self) -> Vec<(usize, WikiLink)> {
        let mut fence: Option<&str> = None;
        let mut links = Vec::new();
        for (index, line) in self.body_lines() {
            let start = line.trim_start();
            let marker = ["```", "~~~"].into_iter().find(|m| start.starts_with(m));
            match (fence, marker) {
                (Some(open), Some(close)) if open == close => fence = None,
                (Some(_), _) => {}
                (None, Some(open)) => fence = Some(open),
                (None, None) => links.extend(wiki_links(line).into_iter().map(|l| (index + 1, l))),
            }
        }
        links
    }

    /// Replaces the fact with the same ID. Every other line stays as it is.
    /// Returns whether there was such a fact.
    pub fn replace_fact(&mut self, fact: &Fact) -> bool {
        let found = self
            .facts()
            .into_iter()
            .find(|entry| entry.value.as_ref().is_ok_and(|f| f.id() == fact.id()));
        let Some(line) = found.and_then(|entry| self.lines.get_mut(entry.line - 1)) else {
            return false;
        };
        *line = format!("{fact}{}", ending(line));
        true
    }

    /// Sets the other names for this page. Only that field changes.
    pub fn set_aliases(&mut self, names: &[String]) {
        let quote = |name: &String| name.replace('\\', "\\\\").replace('"', "\\\"");
        let names: Vec<_> = names.iter().map(|n| format!("\"{}\"", quote(n))).collect();
        let newline = self.lines.first().map_or("\n", |l| ending(l)).to_owned();
        let line = format!("aliases: [{}]{newline}", names.join(", "));
        let end = self.body.saturating_sub(1);
        let from = self.field_line("aliases").map_or(end, |line| line - 1);
        // A list with one name a line takes more lines.
        let more = self.lines.iter().take(end).skip(from + 1);
        let more = more.take_while(|l| l.starts_with([' ', '\t', '-'])).count();
        let old = if from < end { more + 1 } else { 0 };
        self.lines.splice(from..from + old, [line]);
        self.body = self.body + 1 - old;
        let inside = self.lines.iter().take(self.body - 1).skip(1);
        self.header = Header::read(inside.map(|l| content(l)), 2);
    }

    /// Adds a fact at the end of Facts.
    pub fn add_fact(&mut self, fact: &Fact) {
        self.add(FACTS, fact);
    }

    /// Adds a relation at the end of Relations. The page it points to is not
    /// touched; it finds this one as a backlink.
    pub fn add_relation(&mut self, relation: &RelationLine) {
        self.add(RELATIONS, relation);
    }

    /// Replaces the relation with the same ID, as [`Page::replace_fact`] does.
    pub fn replace_relation(&mut self, relation: &RelationLine) -> bool {
        let found = self.relations().into_iter().find(|entry| {
            let value = entry.value.as_ref();
            value.is_ok_and(|r| r.id() == relation.id())
        });
        let Some(line) = found.and_then(|entry| self.lines.get_mut(entry.line - 1)) else {
            return false;
        };
        *line = format!("{relation}{}", ending(line));
        true
    }

    /// Takes out the fact or relation with this ID. Returns whether there was
    /// one.
    pub fn remove(&mut self, id: &str) -> bool {
        let is_it = |found: Option<&str>| found == Some(id);
        let facts = self.facts().into_iter();
        let fact = facts
            .filter(|f| is_it(f.value.as_ref().ok().map(Fact::id)))
            .map(|f| f.line);
        let relations = self.relations().into_iter();
        let relation = relations
            .filter(|r| is_it(r.value.as_ref().ok().map(RelationLine::id)))
            .map(|r| r.line);
        let line = fact.chain(relation).next();
        if let Some(line) = line {
            self.lines.remove(line - 1);
        }
        line.is_some()
    }

    /// Adds a fact that is no longer true at the end of History.
    pub fn add_history(&mut self, fact: &Fact) {
        self.add(HISTORY, fact);
    }

    fn body_lines(&self) -> impl Iterator<Item = (usize, &str)> {
        let lines = self.lines.iter().map(|line| content(line));
        lines.enumerate().skip(self.body)
    }

    /// The non-empty lines of a section, without its heading.
    fn section(&self, names: &[&str]) -> Vec<(usize, &str)> {
        let mut inside = false;
        let mut found = Vec::new();
        for (index, line) in self.body_lines() {
            match heading(line) {
                Some(name) => inside = names.contains(&name),
                None if inside && !line.trim().is_empty() => found.push((index, line)),
                None => {}
            }
        }
        found
    }

    fn entries<T>(
        &self,
        names: &[&str],
        parse: fn(&str) -> Result<T, Vec<LineError>>,
    ) -> Vec<PageLine<T>> {
        if self.format == Format::V1 {
            return Vec::new();
        }
        let lines = self.section(names).into_iter();
        lines
            .map(|(index, line)| PageLine {
                line: index + 1,
                value: parse(line),
            })
            .collect()
    }

    fn add(&mut self, section: &str, line: &dyn Display) {
        let newline = self.lines.first().map_or("\n", |l| ending(l)).to_owned();
        let newline = if newline.is_empty() {
            "\n".to_owned()
        } else {
            newline
        };
        let last = self.section(&[section]).last().map(|(index, _)| *index);
        let title = self
            .body_lines()
            .find(|(_, line)| heading(line) == Some(section))
            .map(|(index, _)| index);
        let mut new = Vec::new();
        let at = match (last, title) {
            (Some(last), _) => last + 1,
            (None, Some(title)) => {
                new.push(newline.clone());
                title + 1
            }
            (None, None) => {
                new.extend([
                    newline.clone(),
                    format!("## {section}{newline}"),
                    newline.clone(),
                ]);
                self.lines.len()
            }
        };
        new.push(format!("{line}{newline}"));
        // Only a file without a final newline has a line without an ending.
        if let Some(before) = self.lines.get_mut(at - 1).filter(|l| ending(l).is_empty()) {
            before.push_str(&newline);
        }
        self.lines.splice(at..at, new);
    }
}

impl Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.lines.iter().try_for_each(|line| f.write_str(line))
    }
}

fn read_format(header: &Header) -> Result<Format, PageError> {
    // Quarto pages may say `format: html`, which is not a format number.
    let number = |value: &String| value.starts_with(|c: char| c.is_ascii_digit());
    let Some(found) = header.get("format").filter(number) else {
        return Ok(Format::V1);
    };
    match found.parse() {
        Ok(number @ 1..=CURRENT_FORMAT) => Ok(Format::V2(number)),
        _ => Err(PageError::UnsupportedFormat {
            found,
            supported: CURRENT_FORMAT,
        }),
    }
}

/// The name of a first or second level heading.
fn heading(line: &str) -> Option<&str> {
    line.strip_prefix("## ")
        .or_else(|| line.strip_prefix("# "))
        .map(str::trim)
}

fn content(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn ending(line: &str) -> &str {
    &line[content(line).len()..]
}
