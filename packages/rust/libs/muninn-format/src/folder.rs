//! A set of pages and the links between them.

use std::collections::HashMap;

use muninn_vocab::{PageType, Relation};

use crate::Page;

/// Pages with their paths, relative to the folder and written with `/`.
#[derive(Clone, Debug, Default)]
pub struct Folder {
    pages: Vec<(String, Page)>,
    /// Lowercase names, each with the pages that answer to it.
    names: HashMap<String, Vec<usize>>,
}

/// What a link points to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Resolution<'a> {
    /// The path of the one page it matches.
    Page(&'a str),
    /// No page has this name yet.
    Unresolved,
    /// The paths of the pages it matches.
    Ambiguous(Vec<&'a str>),
}

/// A link seen from the page it points to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Backlink<'a> {
    /// The path of the page that holds the link.
    pub from: &'a str,
    /// The line the link is on.
    pub line: usize,
    /// For a relation with an inverse, its name read from the linked page:
    /// Alex's `child_of` is `parent_of` for Sam.
    pub relation: Option<Relation>,
    /// The relation as written, when the link is part of one.
    pub written: Option<String>,
}

impl Folder {
    /// Gathers pages. A page answers to its title, its file name, its path
    /// and its aliases, in any letter case.
    pub fn new(pages: impl IntoIterator<Item = (String, Page)>) -> Self {
        let mut folder = Self::default();
        for (path, page) in pages {
            let index = folder.pages.len();
            for name in names(&path, &page) {
                let matches = folder.names.entry(name).or_default();
                if !matches.contains(&index) {
                    matches.push(index);
                }
            }
            folder.pages.push((path, page));
        }
        folder
    }

    /// Every page with its path.
    pub fn pages(&self) -> impl Iterator<Item = (&str, &Page)> {
        self.pages.iter().map(|(path, page)| (path.as_str(), page))
    }

    /// The page at a path.
    pub fn page(&self, path: &str) -> Option<&Page> {
        self.pages().find(|(p, _)| *p == path).map(|(_, page)| page)
    }

    /// Finds the page a link target names.
    pub fn resolve(&self, target: &str) -> Resolution<'_> {
        let paths: Vec<_> = self
            .names
            .get(&key(target))
            .into_iter()
            .flatten()
            .map(|index| self.pages[*index].0.as_str())
            .collect();
        match paths.as_slice() {
            [] => Resolution::Unresolved,
            [path] => Resolution::Page(path),
            _ => Resolution::Ambiguous(paths),
        }
    }

    /// Every link to a page, worked out from the other pages.
    pub fn backlinks(&self, path: &str) -> Vec<Backlink<'_>> {
        let mut backlinks = Vec::new();
        for (from, page) in self.pages() {
            let relations: HashMap<_, _> = page
                .relations()
                .into_iter()
                .filter_map(|entry| Some((entry.line, entry.value.ok()?)))
                .collect();
            let links = page.links().into_iter();
            backlinks.extend(
                links
                    .filter(|(_, link)| self.resolve(&link.target) == Resolution::Page(path))
                    .map(|(line, _)| {
                        let written = relations.get(&line).map(|r| r.relation().to_owned());
                        Backlink {
                            from,
                            line,
                            relation: written
                                .as_deref()
                                .and_then(Relation::parse)
                                .and_then(Relation::inverse),
                            written,
                        }
                    }),
            );
        }
        backlinks
    }

    /// Links to pages that do not exist yet, as path, line and target.
    pub fn unresolved(&self) -> Vec<(&str, usize, String)> {
        self.pages()
            .flat_map(|(path, page)| {
                let links = page.links().into_iter();
                links.map(move |(line, link)| (path, line, link.target))
            })
            .filter(|(_, _, target)| self.resolve(target) == Resolution::Unresolved)
            .collect()
    }

    /// The type of the page a target names, when there is exactly one.
    pub(crate) fn type_of(&self, target: &str) -> Option<(&str, PageType)> {
        let Resolution::Page(path) = self.resolve(target) else {
            return None;
        };
        let written = self.page(path)?.field("type")?;
        Some((path, PageType::parse(&written)?))
    }
}

fn key(name: &str) -> String {
    let name = name.trim();
    let stem = [".md", ".qmd"].iter().find_map(|e| name.strip_suffix(e));
    stem.unwrap_or(name).to_lowercase()
}

fn names(path: &str, page: &Page) -> Vec<String> {
    let file = path.rsplit('/').next().unwrap_or(path);
    let mut names = vec![key(path), key(file)];
    names.extend(page.field("title").map(|title| key(&title)));
    names.extend(page.aliases().iter().map(|alias| key(alias)));
    names
}
