//! What is noted about each question to a model, so that it can be asked
//! again.

use std::fs;

use muninn_disk::file;
use muninn_model::{Ask, Model, Reply};
use muninn_store::{Error, Locked, Result};
use serde_json::{Value, json, to_string_pretty};
use sha2::{Digest, Sha256};

/// A question that was asked, without anyone's words.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Question {
    /// The prompt, as the name of its file in `registry/prompts`.
    pub prompt: String,
    /// Tells whether a question that was put together again is the same one.
    /// Gone after a purge, because it could be used to test guesses.
    pub fingerprint: Option<String>,
    /// The IDs of the messages and facts that the model was shown.
    pub shown: Vec<String>,
}

impl Question {
    pub(crate) fn new(ask: &Ask<'_>, shown: Vec<String>) -> Self {
        let prompt = short(&[ask.name, ask.task, &ask.schema.to_string()]);
        Self {
            prompt: format!("{}-{}", ask.name, &prompt[..8]),
            fingerprint: Some(short(&[&prompt, ask.text])),
            shown,
        }
    }

    /// All of the question, and the answer once there is one.
    pub(crate) fn in_full(
        &self,
        ask: &Ask<'_>,
        model: &dyn Model,
        reply: Option<&Reply>,
    ) -> String {
        let text = serde_json::from_str(ask.text).unwrap_or_else(|_| Value::from(ask.text));
        let (answer, problem) = match reply.map(|reply| &reply.answer) {
            Some(Ok(answer)) => (Some(answer), None),
            Some(Err(problem)) => (None, Some(problem)),
            None => (None, None),
        };
        let full = json!({
            "model": model.name(), "prompt": self.prompt, "fingerprint": self.fingerprint,
            "shown": self.shown, "question": text, "answer": answer, "problem": problem,
        });
        format!("{full:#}\n")
    }
}

/// The start of a hash. The length of each part counts, so that no two lists
/// of parts look the same.
fn short(parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update(format!("{}:{part}", part.len()));
    }
    let digest = digest.finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Keeps every version of a prompt once. Prompts are part of Muninn and hold
/// nobody's words.
pub(crate) fn keep_prompt(home: &Locked<'_>, ask: &Ask<'_>, name: &str) -> Result<()> {
    let folder = home.root().join("registry/prompts");
    let path = folder.join(format!("{name}.md"));
    if path.exists() {
        return Ok(());
    }
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let schema = to_string_pretty(ask.schema)
        .map_err(|error| Error::Refused("Unwritable", error.to_string()))?;
    let text = format!(
        "# {name}\n\n{}\n\nThe shape of the answer:\n\n```json\n{schema}\n```\n",
        ask.task
    );
    file::write(&path, text.as_bytes())
}
