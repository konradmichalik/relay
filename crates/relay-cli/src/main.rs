mod output;
mod report_file;
mod run;

use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};

/// Exit code for usage errors, as in `sysexits.h` (`EX_USAGE`).
pub const EXIT_USAGE: u8 = 64;

/// A calm, fast client for `.http` files.
#[derive(Parser)]
#[command(name = "relay", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run `.http` files or folders and report the results.
    Run(run::RunArgs),
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let _ = err.print();
            return match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => ExitCode::SUCCESS,
                _ => ExitCode::from(EXIT_USAGE),
            };
        }
    };
    match cli.command {
        Some(Command::Run(args)) => ExitCode::from(run::execute(&args)),
        None => ExitCode::SUCCESS,
    }
}
