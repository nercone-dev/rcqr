mod cli;

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut out = io::BufWriter::new(io::stdout().lock());
    ExitCode::from(cli::CLI::run(
        std::env::args_os().skip(1),
        &mut io::stdin().lock(),
        &mut out,
        &mut io::stderr().lock(),
    ))
}
