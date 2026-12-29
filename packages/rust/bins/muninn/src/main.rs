//! The `muninn` command.

use std::process::ExitCode;
use std::{env, io};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // A failed write means whoever was reading the output has gone.
    let status = muninn::run(&args, &mut io::stdout().lock(), &mut io::stderr().lock());
    ExitCode::from(status.unwrap_or(2))
}
