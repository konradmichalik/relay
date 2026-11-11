//! `relay completions <shell>`: print a completion script for subcommands and flags.

use std::io::Write as _;

use clap::{Args, CommandFactory as _, ValueEnum};

use crate::Cli;

#[derive(Args)]
pub struct CompletionsArgs {
    /// The shell to print the script for.
    #[arg(value_enum)]
    shell: Shell,
}

#[derive(Clone, Copy, ValueEnum)]
enum Shell {
    Zsh,
    Bash,
    Fish,
}

impl From<Shell> for clap_complete::Shell {
    fn from(shell: Shell) -> Self {
        match shell {
            Shell::Zsh => Self::Zsh,
            Shell::Bash => Self::Bash,
            Shell::Fish => Self::Fish,
        }
    }
}

pub fn execute(args: &CompletionsArgs) -> u8 {
    let mut command = Cli::command();
    let name = command.get_name().to_owned();
    let mut script = Vec::new();
    clap_complete::generate(
        clap_complete::Shell::from(args.shell),
        &mut command,
        name,
        &mut script,
    );
    let _ = std::io::stdout().lock().write_all(&script);
    0
}
