//! What a command found out, for people and for programs.

use std::fmt::Write as _;
use std::io::{self, Write};

use serde_json::{Value, json};

/// The end of a command.
#[derive(Debug)]
pub struct Told {
    /// For people.
    pub text: String,
    /// For programs.
    pub json: Value,
    /// 0 when all is well and 1 when it found a problem.
    pub status: u8,
}

impl Told {
    /// Something that went well.
    pub fn new(text: impl Into<String>, json: Value) -> Self {
        Self {
            text: text.into(),
            json,
            status: 0,
        }
    }

    /// The same, unless there is a problem.
    pub fn unless(self, problem: bool) -> Self {
        Self {
            status: u8::from(problem),
            ..self
        }
    }

    /// Prints it, and returns the exit status.
    pub fn print(&self, as_json: bool, out: &mut dyn Write) -> io::Result<u8> {
        if as_json {
            out.write_all(document(&self.json).as_bytes())?;
        } else {
            out.write_all(visible(&self.text).as_bytes())?;
        }
        Ok(self.status)
    }
}

/// The document of a command that did not run.
pub fn failed(code: &str, message: &str) -> String {
    document(&json!({"error": message, "code": code}))
}

/// Characters that move the cursor, show nothing or reorder what is around
/// them. A memory may hold them, and an agent could use them to make an
/// untrusted note look like something else.
fn hides(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}'
            | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// Text that is safe to print. What would be hidden is written out.
fn visible(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        if hides(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown
}

/// JSON that is safe to print and means the same: such characters stand only
/// inside of its texts, where JSON has a way to write them out.
fn document(value: &Value) -> String {
    let mut text = String::new();
    for c in format!("{value:#}\n").chars() {
        if hides(c) {
            for unit in c.encode_utf16(&mut [0; 2]) {
                // Writing to a string cannot fail.
                let _ = write!(text, "\\u{unit:04x}");
            }
        } else {
            text.push(c);
        }
    }
    text
}
