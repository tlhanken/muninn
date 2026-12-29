//! The `muninn` command.

use std::process::ExitCode;
use std::{env, io};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let home = env::var_os("MUNINN_HOME").map(Into::into);
    let mut streams = muninn::Streams {
        input: &mut io::stdin().lock(),
        out: &mut io::stdout().lock(),
        err: &mut io::stderr().lock(),
    };
    // A failed write means whoever was reading the output has gone.
    let status = muninn::run(&args, home, &mut streams);
    ExitCode::from(status.unwrap_or(2))
}
