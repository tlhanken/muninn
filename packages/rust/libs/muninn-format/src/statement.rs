//! Everything that pages state, as sentences.

use crate::{Folder, Labels, Page, RelationLine, Resolution};

/// A fact or relation, with the page it stands on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Statement {
    /// The path of its page in the folder.
    pub page: String,
    /// Its line.
    pub line: usize,
    /// Its ID.
    pub id: String,
    /// The ID of the page.
    pub about: String,
    /// The title and the other names of the page.
    pub names: Vec<String>,
    /// What it says.
    pub text: String,
    /// For a relation, the ID of the page that it points to.
    pub target: Option<String>,
    /// Its labels.
    pub labels: Labels,
}

impl Folder {
    /// Every fact and relation that can be read, old ones included.
    pub fn statements(&self) -> Vec<Statement> {
        let mut all = Vec::new();
        for (path, page) in self.pages() {
            let mut names = vec![page.field("title").unwrap_or_default()];
            names.extend(page.aliases());
            let about = page.field("id").unwrap_or_default();
            let state = |line, id: &str, text, target, labels: &Labels| Statement {
                page: path.to_owned(),
                line,
                id: id.to_owned(),
                about: about.clone(),
                names: names.clone(),
                text,
                target,
                labels: labels.clone(),
            };
            for line in page.facts() {
                if let Ok(fact) = line.value {
                    let text = fact.statement().to_owned();
                    all.push(state(line.line, fact.id(), text, None, fact.labels()));
                }
            }
            for line in page.relations() {
                if let Ok(relation) = line.value {
                    let (text, target) = self.sentence(&names[0], &relation);
                    all.push(state(
                        line.line,
                        relation.id(),
                        text,
                        target,
                        relation.labels(),
                    ));
                }
            }
        }
        all
    }

    /// A relation as a sentence, and the ID of the page that it points to.
    fn sentence(&self, title: &str, relation: &RelationLine) -> (String, Option<String>) {
        let found = match self.resolve(relation.target()) {
            Resolution::Page(found) => self.page(found),
            _ => None,
        };
        let field = |name| found.and_then(|page: &Page| page.field(name));
        let target = field("title").unwrap_or_else(|| relation.target().to_owned());
        let verb = relation.note().unwrap_or(relation.relation());
        let text = format!("{title} {} {target}", verb.replace('_', " "));
        (text, field("id"))
    }
}
