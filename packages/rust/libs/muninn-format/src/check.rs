//! Finds everything wrong in a folder of pages.

use std::collections::HashMap;

use muninn_vocab::{PageType, Relation};

use crate::{Folder, Page, RelationLine, Resolution};

/// How bad a finding is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    /// The page breaks a rule.
    Error,
    /// The page may not mean what its writer thinks.
    Warning,
    /// Worth knowing, and allowed.
    Note,
}

/// One thing found on one line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    /// The path of the page.
    pub path: String,
    /// The line, counted from 1.
    pub line: usize,
    /// How bad it is.
    pub severity: Severity,
    /// A short, stable name, such as `MissingLabel`.
    pub code: &'static str,
    /// What is wrong, in words.
    pub message: String,
}

/// Checks every page, in the order given, and keeps going after a problem.
pub fn check(folder: &Folder) -> Vec<Finding> {
    let mut ids = HashMap::new();
    let mut findings = Vec::new();
    for (path, page) in folder.pages() {
        let mut report = Report {
            path,
            findings: Vec::new(),
        };
        report.header(page);
        report.lines(page, &mut ids);
        report.relations(folder, page);
        report.links(folder, page);
        report.findings.sort_by_key(|finding| finding.line);
        findings.append(&mut report.findings);
    }
    findings
}

struct Report<'a> {
    path: &'a str,
    findings: Vec<Finding>,
}

impl<'a> Report<'a> {
    fn add(&mut self, line: usize, severity: Severity, code: &'static str, message: String) {
        self.findings.push(Finding {
            path: self.path.to_owned(),
            line,
            severity,
            code,
            message,
        });
    }

    fn error(&mut self, line: usize, code: &'static str, message: String) {
        self.add(line, Severity::Error, code, message);
    }

    fn header(&mut self, page: &Page) {
        for problem in page.problems() {
            self.error(1, problem.code(), problem.to_string());
        }
        if page.format() == crate::Format::V1 {
            return;
        }
        if let Some(name) = page.field("type").filter(|t| PageType::parse(t).is_none()) {
            let line = page.field_line("type").unwrap_or(1);
            self.error(line, "UnknownType", format!("`{name}` is not a page type"));
        }
    }

    /// Unreadable lines, and IDs used twice anywhere in the folder.
    fn lines(&mut self, page: &Page, ids: &mut HashMap<String, (&'a str, usize)>) {
        let facts = page.facts().into_iter();
        let facts = facts.map(|e| (e.line, e.value.map(|f| f.id().to_owned())));
        let relations = page.relations().into_iter();
        let relations = relations.map(|e| (e.line, e.value.map(|r| r.id().to_owned())));
        for (line, value) in facts.chain(relations) {
            match value {
                Err(errors) => {
                    for error in errors {
                        self.error(line, error.code(), error.to_string());
                    }
                }
                Ok(id) => match ids.get(&id) {
                    Some((path, first)) => {
                        let message = format!("`{id}` is already used at {path}:{first}");
                        self.error(line, "DuplicateId", message);
                    }
                    None => {
                        ids.insert(id, (self.path, line));
                    }
                },
            }
        }
    }

    fn relations(&mut self, folder: &Folder, page: &Page) {
        let from = page.field("type").and_then(|t| PageType::parse(&t));
        for entry in page.relations() {
            if let Ok(written) = entry.value {
                self.relation(folder, from, entry.line, &written);
            }
        }
    }

    fn relation(
        &mut self,
        folder: &Folder,
        from: Option<PageType>,
        line: usize,
        written: &RelationLine,
    ) {
        let name = written.relation();
        let Some(relation) = Relation::parse(name) else {
            let message =
                format!("`{name}` is not a relation; use related_to with a note for anything new");
            return self.error(line, "UnknownRelation", message);
        };
        if relation == Relation::RelatedTo && written.note().is_none() {
            let message = "related_to needs a note, as in related_to:\"plays chess with\"";
            self.error(line, "MissingNote", message.to_owned());
        }
        let target = crate::WikiLink::parse(written.target()).map(|link| link.target);
        let to = target.and_then(|target| folder.type_of(&target));
        if let (Some(from), Some((path, to))) = (from, to)
            && !relation.allows(from, to)
        {
            let message = format!(
                "{relation} cannot join {} ({from}) to {path} ({to})",
                self.path
            );
            self.error(line, "WrongPageType", message);
        }
    }

    fn links(&mut self, folder: &Folder, page: &Page) {
        for (line, link) in page.links() {
            let target = link.target;
            match folder.resolve(&target) {
                Resolution::Page(_) => {}
                Resolution::Unresolved => {
                    let message = format!("no page is named `{target}` yet");
                    self.add(line, Severity::Note, "UnresolvedLink", message);
                }
                Resolution::Ambiguous(paths) => {
                    let message = format!("`{target}` could be {}", paths.join(" or "));
                    self.add(line, Severity::Warning, "AmbiguousLink", message);
                }
            }
        }
    }
}
