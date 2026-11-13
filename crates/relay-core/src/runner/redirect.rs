//! Response redirect `>> path` and `>>! path` (concept §11.3, §12.1).
//!
//! Observed with `ijhttp` 2025.2: the path is relative to the `.http` file, missing folders are
//! created, every response is written whatever its status, and `>>` picks the first free name of
//! `out.json`, `out-1.json`, `out-2.json`, … (`out`, `out-1` without an extension).
//! `{{$projectRoot}}` is the file's trust root and `{{$historyFolder}}` is `.idea/httpRequests`
//! below it; `ijhttp` maps both to the file's folder.
//!
//! The target folder must lie inside the trust root unless `--allow-outside-workspace` is given;
//! this is checked before the request is sent. The body is written to a temporary file and
//! renamed into place, so a symlink at the target is replaced, never written through.

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::diagnostic::DiagnosticKind;
use crate::paths::{canonical_or_same, temp_path, write_new};
use crate::report::ResultError;
use crate::resolve::{ResolveContext, resolve_text};
use crate::syntax::{ParsedFile, Request, ResponseRedirect};

/// Kind of a redirect target that could not be written; exit code 3 like other file problems.
pub const UNWRITABLE_FILE: &str = "resolve.unwritable_file";

const PROJECT_ROOT: &str = "$projectRoot";
const HISTORY_FOLDER: &str = "$historyFolder";

/// Where a response body goes, checked against the trust root.
#[derive(Debug)]
pub(super) struct Target {
    dir: PathBuf,
    name: OsString,
    overwrite: bool,
    root: PathBuf,
    allow_outside: bool,
    /// The path as written after substitution, for messages.
    shown: String,
}

/// Resolves the request's redirect path and checks it; also returns the secrets used in it.
pub(super) fn plan(
    parsed: &ParsedFile,
    request: &Request,
    ctx: &ResolveContext,
) -> Result<Option<(Target, Vec<String>)>, ResultError> {
    let Some(redirect) = &request.response_redirect else {
        return Ok(None);
    };
    let root = canonical_or_same(&ctx.trust.workspace_root);
    let (shown, secrets) = substitute(parsed, redirect, ctx, &root)?;
    let file = canonical_or_same(&parsed.path);
    let base = file.parent().unwrap_or(&root);
    let path = base.join(&shown);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(unwritable(&shown, "not a file path"));
    };
    let target = Target {
        dir: dir.to_path_buf(),
        name: name.to_os_string(),
        overwrite: redirect.overwrite,
        root,
        allow_outside: ctx.trust.allow_outside_workspace,
        shown,
    };
    check_inside(&target)?;
    Ok(Some((target, secrets)))
}

/// Writes `body` to the target; returns the path written.
pub(super) fn write(target: &Target, body: &[u8]) -> Result<PathBuf, ResultError> {
    let failed = |error: io::Error| unwritable(&target.shown, &error.to_string());
    std::fs::create_dir_all(&target.dir).map_err(failed)?;
    // Checked again on the real folder, in case a symlink appeared since the plan.
    check_inside(target)?;
    let dir = target.dir.canonicalize().map_err(failed)?;
    // And once more on the folder the file is renamed into: a link swapped in after the check
    // above must not lead into a folder that is refused.
    if let Some(part) = run_from_folder(&dir.join(&target.name), &target.root) {
        return Err(run_from_error(&target.shown, part));
    }
    let temp = temp_path(&dir, &target.name.to_string_lossy());
    write_new(&temp, body)
        .and_then(|()| {
            let path = if target.overwrite {
                dir.join(&target.name)
            } else {
                free_name(&dir, &target.name)
            };
            std::fs::rename(&temp, &path).map(|()| path)
        })
        .map_err(|error| {
            let _ = std::fs::remove_file(&temp);
            failed(error)
        })
}

/// `{{$projectRoot}}` and `{{$historyFolder}}` first, then the usual variables.
fn substitute(
    parsed: &ParsedFile,
    redirect: &ResponseRedirect,
    ctx: &ResolveContext,
    root: &Path,
) -> Result<(String, Vec<String>), ResultError> {
    let text = predefined(&redirect.path.value, root);
    let refs: Vec<_> = redirect
        .variables
        .iter()
        .filter(|r| !is_predefined(r.name.trim()))
        .cloned()
        .collect();
    resolve_text(parsed, ctx, &text, &refs, redirect.path.span).map_err(|diagnostics| {
        let first = &diagnostics[0];
        ResultError {
            kind: first.kind.code().to_owned(),
            message: format!("line {}: {}", first.span.start.line, first.message),
            location: Some(first.span),
            phase: None,
            script_location: None,
        }
    })
}

fn is_predefined(name: &str) -> bool {
    name == PROJECT_ROOT || name == HISTORY_FOLDER
}

fn predefined(text: &str, root: &Path) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close) = rest[open..].find("}}").map(|i| open + i) else {
            break;
        };
        out.push_str(&rest[..open]);
        match rest[open + 2..close].trim() {
            PROJECT_ROOT => out.push_str(&root.display().to_string()),
            HISTORY_FOLDER => {
                out.push_str(
                    &root
                        .join(".idea")
                        .join("httpRequests")
                        .display()
                        .to_string(),
                );
            }
            _ => out.push_str(&rest[open..close + 2]),
        }
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out
}

/// The nearest existing ancestor of the folder must resolve inside the root, and the part that
/// does not exist yet must not climb out with `..`.
fn check_inside(target: &Target) -> Result<(), ResultError> {
    let existing = target
        .dir
        .ancestors()
        .find(|dir| dir.exists())
        .unwrap_or(&target.dir);
    let missing = target.dir.strip_prefix(existing).unwrap_or(Path::new(""));
    let full = canonical_or_same(existing).join(missing).join(&target.name);
    if let Some(folder) = run_from_folder(&full, &target.root) {
        return Err(run_from_error(&target.shown, folder));
    }
    if target.allow_outside {
        return Ok(());
    }
    let climbs = missing
        .components()
        .any(|c| !matches!(c, Component::Normal(_)));
    let inside = canonical_or_same(existing).starts_with(&target.root);
    if inside && !climbs {
        Ok(())
    } else {
        Err(ResultError {
            kind: DiagnosticKind::PathOutsideWorkspace.code().to_owned(),
            message: format!(
                "response redirect {} is outside the workspace; allow it with `--allow-outside-workspace`",
                target.shown
            ),
            location: None,
            phase: None,
            script_location: None,
        })
    }
}

/// What below `root` other tools run: a git client, an editor, a CI runner or a package manager
/// executes what is in a hidden folder or file (`.git/config`, `.husky/*`, `.gitlab-ci.yml`,
/// `.envrc`, `.devcontainer`) or in a build file. A response written there would run the next
/// time anyone opens or builds the project. Only `.idea/httpRequests`, the history folder, is
/// open. Names match without regard to case, because the default macOS and Windows file systems
/// do. Returns the part that is refused.
fn run_from_folder<'a>(path: &'a Path, root: &Path) -> Option<&'a str> {
    const BUILD_FILES: [&str; 4] = ["package.json", "composer.json", "makefile", "justfile"];
    // `..` is resolved here as written: a part of the path that does not exist yet is not
    // canonicalized, so `.idea/httpRequests/../workspace.xml` would pass for the history folder.
    let mut parts: Vec<&str> = Vec::new();
    for part in path.strip_prefix(root).ok()?.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    let last = parts.len().checked_sub(1);
    for (index, part) in parts.iter().enumerate() {
        let history = part.eq_ignore_ascii_case(".idea")
            && parts
                .get(index + 1)
                .is_some_and(|next| next.eq_ignore_ascii_case("httpRequests"));
        let build_file = Some(index) == last
            && BUILD_FILES
                .iter()
                .any(|name| part.eq_ignore_ascii_case(name));
        if (part.starts_with('.') && !history) || build_file {
            return Some(part);
        }
    }
    None
}

/// `name`, else `stem-1.ext`, `stem-2.ext`, …; a symlink counts as taken.
fn free_name(dir: &Path, name: &OsString) -> PathBuf {
    let taken = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    let first = dir.join(name);
    if !taken(&first) {
        return first;
    }
    let as_path = Path::new(name);
    let stem = as_path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let ext = as_path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    (1..=u32::MAX)
        .map(|n| dir.join(format!("{stem}-{n}{}", ext.as_deref().unwrap_or(""))))
        .find(|path| !taken(path))
        .unwrap_or(first)
}

fn run_from_error(shown: &str, part: &str) -> ResultError {
    unwritable(
        shown,
        &format!("`{part}` is read and run by other tools, a response is never written there"),
    )
}

fn unwritable(shown: &str, reason: &str) -> ResultError {
    ResultError {
        kind: UNWRITABLE_FILE.to_owned(),
        message: format!("cannot write response to {shown}: {reason}"),
        location: None,
        phase: None,
        script_location: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predefined_names_are_replaced_with_and_without_spaces() {
        let root = Path::new("/w");
        assert_eq!(
            predefined("{{$projectRoot}}/a/{{ $historyFolder }}/{{x}}", root),
            "/w/a//w/.idea/httpRequests/{{x}}"
        );
    }

    #[test]
    fn free_names_count_up_before_the_extension() {
        let temp = tempfile::tempdir().expect("tempdir");
        std::fs::write(temp.path().join("a.json"), "").expect("a");
        std::fs::write(temp.path().join("a-1.json"), "").expect("a-1");

        assert_eq!(
            free_name(temp.path(), &OsString::from("a.json")),
            temp.path().join("a-2.json")
        );
    }
}
