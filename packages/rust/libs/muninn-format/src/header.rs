//! The few header fields Muninn needs, read without a YAML library.
//!
//! The header's own lines stay in the page untouched. This only looks values
//! up, so a field written in YAML that Muninn does not understand is never
//! damaged.

/// Header fields, as `name` and the lines that belong to it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Header {
    fields: Vec<Field>,
}

#[derive(Clone, Debug)]
struct Field {
    name: String,
    value: String,
    /// Indented or listed lines under the field.
    items: Vec<String>,
    line: usize,
}

impl Header {
    /// Reads the lines between the `---` markers. `first` is the number of
    /// the first of them.
    pub(crate) fn read<'a>(lines: impl Iterator<Item = &'a str>, first: usize) -> Self {
        let mut header = Self::default();
        for (offset, line) in lines.enumerate() {
            let nested = line.starts_with([' ', '\t', '-']);
            if nested || line.trim().is_empty() || line.starts_with('#') {
                if let Some(field) = header.fields.last_mut().filter(|_| nested) {
                    field.items.push(line.trim().to_owned());
                }
            } else if let Some((name, value)) = line.split_once(':') {
                header.fields.push(Field {
                    name: name.trim().to_owned(),
                    value: value.trim().to_owned(),
                    items: Vec::new(),
                    line: first + offset,
                });
            }
        }
        header
    }

    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// A field's value, without quotes. An empty value counts as missing.
    pub(crate) fn get(&self, name: &str) -> Option<String> {
        let value = unquote(&self.field(name)?.value);
        (!value.is_empty()).then_some(value)
    }

    /// The line a field is on.
    pub(crate) fn line(&self, name: &str) -> Option<usize> {
        self.field(name).map(|field| field.line)
    }

    /// A list, written either as `[a, b]` or with one `- item` a line.
    pub(crate) fn list(&self, name: &str) -> Vec<String> {
        let Some(field) = self.field(name) else {
            return Vec::new();
        };
        let inline = field
            .value
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'));
        let items = match inline {
            Some(inside) => split_items(inside),
            None if field.value.is_empty() => field
                .items
                .iter()
                .filter_map(|item| item.strip_prefix("- "))
                .map(unquote)
                .collect(),
            None => vec![unquote(&field.value)],
        };
        items.into_iter().filter(|item| !item.is_empty()).collect()
    }
}

/// Splits on commas that are not inside quotes.
fn split_items(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut quote = None;
    let mut start = 0;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') if text[start..at].trim().is_empty() => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            (None, ',') => {
                items.push(unquote(&text[start..at]));
                start = at + 1;
            }
            _ => {}
        }
    }
    items.push(unquote(&text[start..]));
    items
}

fn unquote(text: impl AsRef<str>) -> String {
    let text = text.as_ref().trim();
    let inside = |quote: char| {
        text.strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
    };
    if let Some(double) = inside('"') {
        double.replace("\\\"", "\"").replace("\\\\", "\\")
    } else if let Some(single) = inside('\'') {
        single.replace("''", "'")
    } else {
        text.to_owned()
    }
}
