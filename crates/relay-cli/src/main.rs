mod commands;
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
    /// Send one request and print the response; response handlers are not run.
    Send(commands::send::SendArgs),
    /// Parse and resolve requests without sending them (lint).
    Check(commands::check::CheckArgs),
    /// Turn a request from another tool into `.http` text.
    Import(commands::import::ImportArgs),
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
        Some(Command::Send(args)) => ExitCode::from(commands::send::execute(&args)),
        Some(Command::Check(args)) => ExitCode::from(commands::check::execute(&args)),
        Some(Command::Import(args)) => ExitCode::from(commands::import::execute(&args)),
        None => ExitCode::SUCCESS,
    }
}
