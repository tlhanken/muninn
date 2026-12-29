//! Keeps QMD running and talks to it.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use muninn_disk::file::private;
use muninn_disk::{Error, Result};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Answer, MEMORIES, Question, Searcher, Settings};

const BRIDGE: &str = include_str!("bridge.mjs");
/// Loading the model from a slow disk can take a while.
const START: Duration = Duration::from_secs(60);
/// One search takes well under a second once the model is loaded.
const SEARCH: Duration = Duration::from_secs(30);
/// Long enough to read a large import on a slow computer.
const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
/// A longer question is cut, because the model reads no more than this well.
const LONGEST: usize = 2000;

/// QMD for one home, running as long as this value lives.
#[derive(Debug)]
pub struct Qmd {
    settings: Settings,
    folder: PathBuf,
    running: Mutex<Option<Running>>,
}

#[derive(Debug)]
struct Running {
    child: Child,
    input: ChildStdin,
    answers: Receiver<String>,
    /// Which index it has open.
    index: Option<u64>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // It keeps nothing that is not on disk or can be made again.
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[derive(Deserialize)]
struct Left {
    left: usize,
}

impl Qmd {
    /// Starts QMD for a folder, so that settings that do not work show at once.
    pub fn open(settings: Settings, folder: PathBuf) -> Result<Self> {
        let qmd = Self {
            settings,
            folder,
            running: Mutex::new(None),
        };
        if !qmd.settings.model.is_file() {
            return broken(format!(
                "there is no model at {}",
                qmd.settings.model.display()
            ));
        }
        let running = qmd.start()?;
        *qmd.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(running);
        Ok(qmd)
    }

    fn start(&self) -> Result<Running> {
        let memories = self.folder.join(MEMORIES);
        fs::create_dir_all(&memories).map_err(Error::io(&memories))?;
        private(&self.folder)?;
        let mut child = Command::new(&self.settings.node)
            .args(["--input-type=module", "-e", BRIDGE])
            .arg(&self.folder)
            .arg(&self.settings.model)
            // QMD is found from the folder that it starts in.
            .current_dir(&self.settings.folder)
            // Its cache would hold questions, outside of the home.
            .env("XDG_CACHE_HOME", &self.folder)
            .env("XDG_CONFIG_HOME", &self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(Error::io(&self.settings.node))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return broken("it has no input or output".to_owned());
        };
        let (send, answers) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(|line| line.ok()) {
                if let Some(answer) = line.strip_prefix("muninn ")
                    && send.send(answer.to_owned()).is_err()
                {
                    break;
                }
            }
        });
        let mut running = Running {
            child,
            input,
            answers,
            index: None,
        };
        running.answer::<Value>(START)?;
        running.index = inode(&self.folder);
        Ok(running)
    }

    /// Asks once more with a new process if the old one is gone.
    fn ask<T: DeserializeOwned>(&self, request: &Value, wait: Duration) -> Result<T> {
        let mut slot = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        // After a purge the old process still has the deleted index open.
        let ready = slot.take_if(|running| {
            running.index == inode(&self.folder) && matches!(running.child.try_wait(), Ok(None))
        });
        drop(slot.take());
        let mut running = match ready {
            Some(running) => running,
            None => self.start()?,
        };
        writeln!(running.input, "{request}").map_err(Error::io(&self.settings.node))?;
        let answer = running.answer(wait)?;
        // A process that failed is not kept, because its next answer could
        // belong to this question.
        *slot = Some(running);
        Ok(answer)
    }
}

impl Running {
    fn answer<T: DeserializeOwned>(&self, wait: Duration) -> Result<T> {
        let Ok(line) = self.answers.recv_timeout(wait) else {
            return broken("it stopped or did not answer in time".to_owned());
        };
        let value: Value = serde_json::from_str(&line).unwrap_or_default();
        if let Some(error) = value.get("error").and_then(Value::as_str) {
            return broken(error.to_owned());
        }
        serde_json::from_value(value).or_else(|error| broken(error.to_string()))
    }
}

impl Searcher for Qmd {
    fn refresh(&self, limit: Option<Duration>) -> Result<usize> {
        let milliseconds = limit.map(|limit| limit.as_millis());
        let request = json!({"refresh": {"milliseconds": milliseconds}});
        let wait = limit.map_or(REFRESH, |limit| limit + START);
        Ok(self.ask::<Left>(&request, wait)?.left)
    }

    fn search(&self, question: &Question<'_>) -> Result<Answer> {
        // QMD would search everything if no folder were named.
        if question.collections.is_empty() {
            return Ok(Answer::default());
        }
        let text: String = question.text.chars().take(LONGEST).collect();
        let request = json!({"search": {
            "text": text, "words": question.words, "collections": question.collections,
            "limit": question.limit, "enough": self.settings.enough,
        }});
        self.ask(&request, SEARCH)
    }
}

fn inode(folder: &Path) -> Option<u64> {
    let data = fs::metadata(folder.join("index.sqlite"));
    data.ok().map(|data| data.ino())
}

fn broken<T>(reason: String) -> Result<T> {
    Err(Error::Refused("Qmd", format!("QMD: {reason}")))
}
