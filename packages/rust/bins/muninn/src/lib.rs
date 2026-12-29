//! What the `muninn` command does, apart from starting and stopping.

mod check;

use std::io::{self, Write};
use std::path::Path;

const USAGE: &str = "\
Usage:
  muninn check FOLDER   List what is wrong with the pages in a folder. Changes nothing.
  muninn schema         Print the JSON Schema that extraction must follow.
";

/// Runs one command and returns its exit status: 0 when all is well, 1 when a
/// check found an error, and 2 when the command could not run.
pub fn run(args: &[&str], out: &mut dyn Write, err: &mut dyn Write) -> io::Result<u8> {
    match args {
        ["check", folder] => check::run(Path::new(folder), out, err),
        ["schema"] => {
            writeln!(out, "{:#}", muninn_vocab::extraction_schema())?;
            Ok(0)
        }
        ["help" | "--help" | "-h"] => {
            out.write_all(USAGE.as_bytes())?;
            Ok(0)
        }
        _ => {
            err.write_all(USAGE.as_bytes())?;
            Ok(2)
        }
    }
}
