//! A judge that speaks the format of Jev, which is made by TypeSafe AI. The
//! same format is spoken by local-jev and by `scripts/judge.mjs`, which run
//! on the owner's own computer.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use muninn_disk::{Error, Result};
use muninn_model::{is_here, is_safe, key, level};
use muninn_vocab::Level;
use serde::Deserialize;
use serde_json::json;
use ureq::Agent;

use crate::Judge;

const LARGEST_REPLY: u64 = 1024 * 1024;
/// How long a judge that failed is left alone, so that a broken one does not
/// slow down every answer.
const REST: Duration = Duration::from_secs(60);

/// What `registry/judge.toml` says.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where to send questions, up to and including `/v1/systemone`.
    pub address: String,
    /// The model's name at that address.
    pub model: String,
    /// A file that holds only the key. A judge at home may need none.
    pub key_file: Option<PathBuf>,
    /// The strictest words it may read. Open if left out.
    pub clearance: Option<String>,
    /// How likely a memory must be to help, from 0 to 1. The best value
    /// depends on the model.
    #[serde(default = "enough")]
    pub enough: f64,
    /// How long an answer may take. After that, nothing is left out.
    #[serde(default = "seconds")]
    pub seconds: f64,
}

/// Chosen with the practice questions for Qwen3.5 4B.
const fn enough() -> f64 {
    0.35
}

const fn seconds() -> f64 {
    2.0
}

/// A judge that is reached over HTTP.
#[derive(Debug)]
pub struct Jev {
    settings: Settings,
    clearance: Level,
    key: Option<String>,
    agent: Agent,
    failed: Mutex<Option<Instant>>,
}

#[derive(Deserialize)]
struct Reply {
    answers: BTreeMap<String, Answer>,
}

#[derive(Deserialize)]
struct Answer {
    noul: f64,
}

impl Jev {
    /// Checks the settings. Nothing is sent yet.
    pub fn new(settings: Settings) -> Result<Self> {
        let refuse = |message: &str| Err(Error::Refused("JudgeSettings", message.to_owned()));
        if !is_safe(&settings.address) {
            return refuse("the address should begin with https://");
        }
        if !(0.0..=1.0).contains(&settings.enough) {
            return refuse("`enough` should be between 0 and 1");
        }
        if !(0.1..=60.0).contains(&settings.seconds) {
            return refuse("`seconds` should be between 0.1 and 60");
        }
        let mut config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs_f64(settings.seconds)))
            // The key must not follow a redirect to somewhere else.
            .max_redirects(0);
        if is_here(&settings.address) {
            config = config.proxy(None);
        }
        Ok(Self {
            clearance: level(settings.clearance.as_deref())?,
            key: key(settings.key_file.as_deref())?,
            agent: config.build().into(),
            failed: Mutex::new(None),
            settings,
        })
    }

    fn ask(&self, text: &str, questions: &[String]) -> Result<Vec<f64>> {
        let names = 1..=questions.len();
        let asked: BTreeMap<_, _> = names
            .clone()
            .zip(questions)
            .map(|(name, text)| {
                (
                    name.to_string(),
                    json!({"type": "noul", "instructions": text}),
                )
            })
            .collect();
        let body = json!({"model": self.settings.model, "state": text, "questions": asked});
        let mut request = self
            .agent
            .post(&self.settings.address)
            .header("Content-Type", "application/json");
        if let Some(key) = &self.key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let failed = |error: ureq::Error| Error::Refused("JudgeFailed", error.to_string());
        let mut reply = request.send(body.to_string()).map_err(failed)?;
        let reply = reply.body_mut().with_config().limit(LARGEST_REPLY);
        let reply = reply.read_to_string().map_err(failed)?;
        let unclear = || Error::Refused("JudgeFailed", "the answer cannot be read".to_owned());
        let reply: Reply = serde_json::from_str(&reply).map_err(|_| unclear())?;
        let answers = names.map(|name| {
            let answer = reply.answers.get(&name.to_string())?.noul;
            (0.0..=1.0).contains(&answer).then_some(answer)
        });
        answers.collect::<Option<_>>().ok_or_else(unclear)
    }
}

impl Judge for Jev {
    fn clearance(&self) -> Level {
        self.clearance
    }

    fn enough(&self) -> f64 {
        self.settings.enough
    }

    fn judge(&self, text: &str, questions: &[String]) -> Result<Vec<f64>> {
        let failed = || self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        if failed().is_some_and(|at| at.elapsed() < REST) {
            let message = "it failed a moment ago".to_owned();
            return Err(Error::Refused("JudgeFailed", message));
        }
        let answers = self.ask(text, questions);
        *failed() = answers.is_err().then(Instant::now);
        answers
    }
}
