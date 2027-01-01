//! A model behind the chat completions format that most providers and local
//! servers speak.

use std::thread::sleep;
use std::time::Duration;

use muninn_disk::{Error, Result};
use muninn_vocab::Level;
use serde_json::{Value, json};
use ureq::Agent;

use crate::{Ask, Model, Reply, Settings};

const PATIENCE: Duration = Duration::from_secs(180);
const LARGEST_REPLY: u64 = 4 * 1024 * 1024;
/// How often a busy provider is asked.
const TRIES: u32 = 4;
const LONGEST_WAIT: u64 = 30;

/// A model that is reached over HTTP.
pub struct Cloud {
    settings: Settings,
    clearance: Level,
    key: Option<String>,
    agent: Agent,
}

impl Cloud {
    /// Gets ready to ask. Nothing is sent yet.
    pub fn new(settings: Settings) -> Result<Self> {
        let mut config = Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .http_status_as_error(false)
            // The key must not follow a redirect to somewhere else.
            .max_redirects(0);
        if settings.is_here() {
            config = config.proxy(None);
        }
        Ok(Self {
            clearance: settings.level()?,
            key: settings.key()?,
            agent: config.build().into(),
            settings,
        })
    }

    fn body(&self, ask: &Ask<'_>) -> Result<Value> {
        let mut body = json!({
            "model": self.settings.model,
            "temperature": 0,
            "messages": [
                {"role": "system", "content": ask.task},
                {"role": "user", "content": ask.text},
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": ask.name, "strict": true, "schema": ask.schema},
            },
        });
        for (name, value) in &self.settings.extra {
            let value = serde_json::to_value(value)
                .map_err(|error| Error::Refused("ModelSettings", error.to_string()))?;
            body[name.as_str()] = value;
        }
        Ok(body)
    }

    /// Sends once. `Err(Some(seconds))` means that asking again may help.
    fn send(&self, body: &str) -> std::result::Result<Value, (Option<u64>, Error)> {
        let mut request = self
            .agent
            .post(&self.settings.address)
            .header("Content-Type", "application/json");
        if let Some(key) = &self.key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let fail = |code, text: String| Error::Refused(code, text);
        // A request that broke off may have been paid for, so it is not sent
        // again by itself.
        let mut response = request
            .send(body)
            .map_err(|error| (None, fail("ModelUnreachable", error.to_string())))?;
        let status = response.status().as_u16();
        let wait = response.headers().get("retry-after");
        let wait = wait.and_then(|v| v.to_str().ok()?.parse().ok());
        let text = response
            .body_mut()
            .with_config()
            .limit(LARGEST_REPLY)
            .read_to_string()
            .map_err(|error| (None, fail("ModelUnreachable", error.to_string())))?;
        let told: String = text.chars().take(300).collect();
        match status {
            200 => serde_json::from_str(&text)
                .map_err(|_| (None, fail("ModelAnswer", format!("not JSON: {told}")))),
            429 | 502 | 503 => Err((
                Some(wait.unwrap_or(1)),
                fail("ModelBusy", format!("{status}: {told}")),
            )),
            _ => Err((None, fail("ModelRefused", format!("{status}: {told}")))),
        }
    }

    fn read(&self, reply: &Value) -> Reply {
        let count = |name| {
            let place = format!("/usage/{name}");
            reply.pointer(&place).and_then(Value::as_u64).unwrap_or(0)
        };
        let (input, output) = (count("prompt_tokens"), count("completion_tokens"));
        let told = reply.pointer("/usage/cost").and_then(Value::as_f64);
        // Dollars for a million tokens are millionths of a dollar for one.
        let worked_out =
            whole(input) * self.settings.input_usd + whole(output) * self.settings.output_usd;
        Reply {
            answer: answer(reply),
            input,
            output,
            cost: millionths(told.map_or(worked_out, |dollars| dollars * 1e6)),
        }
    }
}

impl Model for Cloud {
    fn name(&self) -> &str {
        &self.settings.model
    }

    fn clearance(&self) -> Level {
        self.clearance
    }

    fn daily_limit(&self) -> u64 {
        millionths(self.settings.daily_limit_usd * 1e6)
    }

    fn keeps_questions(&self) -> bool {
        self.settings.keep_questions
    }

    fn merges_skills(&self) -> bool {
        self.settings.merge_skills
    }

    fn ask(&self, ask: &Ask<'_>) -> Result<Reply> {
        let body = self.body(ask)?.to_string();
        let mut tries = 1;
        loop {
            match self.send(&body) {
                Ok(reply) => return Ok(self.read(&reply)),
                Err((Some(wait), _)) if tries < TRIES => {
                    sleep(Duration::from_secs(wait.min(LONGEST_WAIT) << (tries - 1)));
                    tries += 1;
                }
                Err((_, error)) => return Err(error),
            }
        }
    }
}

fn answer(reply: &Value) -> std::result::Result<Value, String> {
    let choice = reply.pointer("/choices/0").ok_or("there is no answer")?;
    if choice.get("finish_reason").and_then(Value::as_str) == Some("length") {
        return Err("the answer was cut off".to_owned());
    }
    let text = choice.pointer("/message/content").and_then(Value::as_str);
    let text = text.ok_or("the answer is empty")?.trim();
    // Some models wrap their answer as if it were for a chat.
    let bare = text.strip_prefix("```json").or(text.strip_prefix("```"));
    let bare = bare.and_then(|t| t.strip_suffix("```")).unwrap_or(text);
    serde_json::from_str(bare).map_err(|error| format!("the answer is not JSON: {error}"))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "token counts are far below 2^52"
)]
const fn whole(count: u64) -> f64 {
    count as f64
}

/// Rounds up, so that a cost is never written down as less than it was.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast from a float stays within the range of the integer"
)]
fn millionths(amount: f64) -> u64 {
    amount.ceil() as u64
}
