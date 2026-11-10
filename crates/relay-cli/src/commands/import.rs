//! `relay import curl '<command>'`: turn a curl command into a `.http` request block.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use relay_core::curl::{CurlError, parse_curl, to_http};

use super::fail;

#[derive(Args)]
pub struct ImportArgs {
    #[command(subcommand)]
    source: ImportSource,
}

#[derive(Subcommand)]
enum ImportSource {
    /// Import a curl command (as copied from a browser or API docs).
    Curl(CurlArgs),
}

#[derive(Args)]
struct CurlArgs {
    /// The whole command, quoted; read from stdin when omitted.
    command: Option<String>,
    /// Append the request to this `.http` file (created if missing) instead of printing it.
    #[arg(long)]
    to: Option<PathBuf>,
}

pub fn execute(args: &ImportArgs) -> u8 {
    let ImportSource::Curl(args) = &args.source;
    let command = if let Some(command) = &args.command {
        command.clone()
    } else {
        let mut buffer = String::new();
        if let Err(error) = std::io::stdin().read_to_string(&mut buffer) {
            return fail("usage.invalid_curl", &format!("cannot read stdin: {error}"));
        }
        buffer
    };
    let request = match parse_curl(command.trim()) {
        Ok(request) => request,
        Err(error) => return fail(CurlError::kind(&error), &error.to_string()),
    };
    for note in &request.notes {
        eprintln!("relay: note: {note}");
    }
    let block = to_http(&request);
    match &args.to {
        None => {
            let _ = std::io::stdout().lock().write_all(block.as_bytes());
            0
        }
        Some(path) => match append(path, &block) {
            Ok(()) => 0,
            Err(error) => fail(
                "usage.unwritable_file",
                &format!("cannot write {}: {error}", path.display()),
            ),
        },
    }
}

/// Appends `block`, separated from existing content by one blank line.
fn append(path: &Path, block: &str) -> std::io::Result<()> {
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let separator = match existing.as_str() {
        "" => "",
        text if text.ends_with("\n\n") => "",
        text if text.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(format!("{separator}{block}").as_bytes())
}
