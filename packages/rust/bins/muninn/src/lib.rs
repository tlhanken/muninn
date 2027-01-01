//! What the `muninn` command does, apart from starting and stopping.

mod args;
mod commands;
mod gate;
mod hook;
mod serve;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use muninn_agent::now;
use muninn_store::Error;

use args::Args;

const USAGE: &str = "\
Usage: muninn COMMAND [--home FOLDER] [--json]

MUNINN_HOME is used without --home. --json prints one JSON document instead of text.
`muninn COMMAND --help` explains one command, and --version prints the version.

Set up
  init                                 Make a new home in an empty folder
  person ID NAME                       Register p_NAME (a person) or a_NAME (an agent)
  space NAME ID...                     Make a lasting space, such as a household
  join SPACE ID                        Let someone read a space from now on
  import FOLDER --source ID --people ID,ID
                                       Bring in old notes as untrusted entries

Read. --people names everyone who will see it, agents included, and --clearance what
they may read: open (as if left out), private or keep-local.
  search QUESTION --people ID,ID [--clearance LEVEL] [--limit N]
                                       Find what is known and what was said
  recall QUESTION --people ID,ID [--clearance LEVEL] [--limit N] [--project NAME]
                                       See what an agent would be offered
  show ID --people ID,ID [--clearance LEVEL]
                                       One fact, message or conversation, or all about a page
  timeline NAME --people ID,ID [--clearance LEVEL] [--on DATE]
                                       How what is known about someone or something changed,
                                       or only what was true in a year, month or day
  conversations --people ID,ID [--clearance LEVEL]
                                       List conversations, newest first
  pages --people ID,ID [--clearance LEVEL]
                                       List what there are facts about
  people                               List everyone who is registered
  spaces                               List the spaces and who can read them

Change. --by is taken at its word.
  remember TEXT --by ID --people ID,ID [--level LEVEL] [--source SOURCE]
                                       Save something that all of these may know. With - as
                                       TEXT it comes from standard input and counts as pasted,
                                       so untrusted, unless --source says typed
  confirm ID... --by ID                Mark entries, facts or reminders as trusted
  correct ID TEXT --by ID              Replace a fact with better words
  forget ID... --by ID                 No longer find or offer these facts
  purge --by ID                        Remove a leaked secret, read from standard input

Kept facts. Every conversation starts with them, as far as 1,200 bytes go.
  keep TEXT --by ID --people ID,ID     Always start with this. `forget` takes it back
  kept --people ID,ID [--clearance LEVEL]
                                       List them, what has no room, and what waits for you
  pin ID... --by ID [--off]            Put facts first in that list, or take them off it

Reminders. They come up in what an agent is offered.
  remind TEXT --by ID --people ID,ID [--due DAY] [--about TOPIC,TOPIC]
                                       Bring this up from a day or a time in UTC, such as
                                       2027-03-01T09:00:00Z, or when a topic comes up. With
                                       both it waits for both
  reminders --people ID,ID [--clearance LEVEL]
                                       List what is not done
  done ID --by ID --people ID,ID [--clearance LEVEL]
                                       Finish a reminder

Skills. --people and --by work as above.
  skills --people ID,ID [--clearance LEVEL]
                                       List what agents can do, and how often they did
  skill show NAME --people ID,ID [--clearance LEVEL]
                                       What a skill says, and where each version came from.
                                       Also: skill undo NAME VERSION, to take a version back,
                                       skill restore NAME, to bring back a skill put away,
                                       skill keep NAME, to keep one that is not used,
                                       skill confirm NAME VERSION, to let agents outside
                                       the sandbox use what one inside it learned, and
                                       skill add NAME.md or NAME/SKILL.md [--level LEVEL], to
                                       add your own. These five need --by ID.
  skill overlaps --people ID,ID [--clearance LEVEL]
                                       List pairs of skills that share many words
  skill merge NAME OTHER --by ID --people ID,ID [--clearance LEVEL] [--model FILE]
                                       Ask a model whether two belong together, and make them
                                       one if so. skill undo takes them apart again
  tidy                                 Put away skills nobody used for 30 days

Librarian. Run `dream` once a day.
  dream [--model FILE]                 File what is waiting, sum up months that are over, look
                                       for pages about the same thing, put away unused skills.
                                       With `merge_skills = true` in registry/model.toml it also
                                       merges skills that overlap.
                                       dream log --people ID,ID [--clearance LEVEL] [--limit N]
                                       shows what the latest dreams did, and how to undo it
  review --by ID                       What only you can decide. Then: review accept ID, review
                                       refuse ID, or review undo ID to take a merge apart.
                                       review notes lists old notes nobody has confirmed
  known-for TOPIC --by ID [--off]      Let others be told to ask you about this
  who-knows TOPIC                      Who said that they can be asked

Agents and models
  catalog [--limit N] [--model FILE] [--again EPISODE]
                                       File facts from closed conversations with a model
  mcp --people ID,ID --as ID [--clearance LEVEL] [--session NAME] [--vouch]
                                       Serve one agent over standard input and output. With
                                       --vouch it is believed about what a person typed
  serve --socket PATH --gate-user USER Serve every agent that comes through Gate
  hook                                 Answer JSON requests from a trusted program, one on
                                       each line, until it has gone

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
                                       Ask the questions in a golden set. One with
                                       `dreams.toml` needs --model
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
    let as_json = args.iter().any(|arg| arg == "--json");
    let result = Args::parse(args, home).and_then(|args| commands::run(&args, streams));
    match result {
        Ok(status) => Ok(status),
        Err(Failure::Output(error)) => Err(error),
        Err(Failure::Usage(message)) if as_json => {
            write!(streams.out, "{}", muninn_by_hand::failed("Usage", &message))?;
            Ok(2)
        }
        Err(Failure::Store(error)) if as_json => {
            write!(
                streams.out,
                "{}",
                muninn_by_hand::failed(error.code(), &error.to_string())
            )?;
            Ok(2)
        }
        Err(Failure::Usage(message)) => {
            writeln!(
                streams.err,
                "{message}\n`muninn --help` lists every command"
            )?;
            Ok(2)
        }
        Err(Failure::Store(error)) => {
            writeln!(streams.err, "{error}")?;
            Ok(2)
        }
    }
}
