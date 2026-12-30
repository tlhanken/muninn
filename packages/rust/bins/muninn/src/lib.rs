//! What the `muninn` command does, apart from starting and stopping.

mod args;
mod check;
mod commands;
mod gate;
mod hook;
mod mcp;
mod memory;
mod serve;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use muninn_store::Error;
use muninn_transcript::Timestamp;

use args::Args;

const USAGE: &str = "\
Usage: muninn COMMAND [--home FOLDER]     MUNINN_HOME is used without --home

Set up
  init                                 Make a new home in an empty folder
  person ID NAME                       Register p_NAME (a person) or a_NAME (an agent)
  space NAME ID...                     Make a lasting space, such as a household
  join SPACE ID                        Let someone read a space from now on
  import FOLDER --source ID --people ID,ID
                                       Bring in old notes as untrusted entries

Use
  search QUESTION --people ID,ID [--clearance LEVEL] [--limit N]
  confirm ID... --by ID                Mark entries or facts as trusted
  catalog [--limit N] [--model FILE] [--again EPISODE]
                                       File facts from closed conversations with a model
  purge --by ID                        Remove a leaked secret, read from standard input
  mcp --people ID,ID --as ID [--clearance LEVEL] [--session NAME]
                                       Serve one agent over standard input and output
  serve --socket PATH --gate-user USER Serve every agent that comes through Gate
  hook                                 Answer one JSON request from a trusted program

Look after it
  verify                               Name entries that were lost or changed
  learn                                Read what search by meaning has not read yet
  settle                               Close conversations that ended without a goodbye
  backup FOLDER                        Copy the home and compare every entry
  restore BACKUP FOLDER                Turn a backup into a home again
  ready                                Is it safe to put real conversations in?

Check and measure
  check FOLDER                         List what is wrong with pages. Changes nothing.
  schema                               Print the JSON Schema that extraction must follow
  eval FOLDER [--limit N] [--gate] [--model FILE] [--meaning FOLDER]
       [--qmd FILE] [--judge FILE]
                                       Ask the questions in a golden set
";

/// Where a command reads and writes.
pub struct Streams<'a> {
    /// What the caller sends.
    pub input: &'a mut dyn BufRead,
    /// Results.
    pub out: &'a mut dyn Write,
    /// Problems.
    pub err: &'a mut dyn Write,
}

/// Why a command stopped.
enum Failure {
    /// The output is gone.
    Output(io::Error),
    /// The command was not understood.
    Usage(String),
    /// Muninn refused or could not do it.
    Store(Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Store(error)
    }
}

/// Runs one command and returns its exit status: 0 when all is well, 1 when
/// it found or met a problem, and 2 when it could not run.
pub fn run(args: &[String], home: Option<PathBuf>, streams: &mut Streams<'_>) -> io::Result<u8> {
    let result = Args::parse(args, home).and_then(|args| commands::run(&args, streams));
    match result {
        Ok(status) => Ok(status),
        Err(Failure::Output(error)) => Err(error),
        Err(Failure::Usage(message)) => {
            writeln!(streams.err, "{message}\n\n{USAGE}")?;
            Ok(2)
        }
        Err(Failure::Store(error)) => {
            writeln!(streams.err, "{error}")?;
            Ok(2)
        }
    }
}

fn now() -> Timestamp {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = seconds.unwrap_or_default().as_secs();
    Timestamp::from_unix(i64::try_from(seconds).unwrap_or(i64::MAX))
}
