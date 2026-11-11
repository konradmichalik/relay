//! What the app checks on a plan before it sends anything: which requests opt out of history
//! and which variables a request cannot resolve with the session it would run in.

use std::collections::BTreeSet;

use super::{Plan, RunSession, Step};
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::resolve::resolve;
use crate::syntax::{DirectiveKind, RequestStatus};

impl Plan {
    /// Result ids of the planned requests marked `# @no-log`; the app keeps them out of history.
    #[must_use]
    pub fn no_log_ids(&self) -> BTreeSet<String> {
        self.files
            .iter()
            .flat_map(|file| {
                file.steps().into_iter().filter_map(|step| match step {
                    Step::Request(request)
                        if request
                            .directives
                            .iter()
                            .any(|d| d.kind == DirectiveKind::NoLog) =>
                    {
                        Some(super::execute::planned_request(&file.display, request).id)
                    }
                    _ => None,
                })
            })
            .collect()
    }

    /// Names of the variables the planned requests cannot resolve with the globals of
    /// `session`, in order of first use. Meant for a single request: in a run, an earlier
    /// request may still set a global a later one needs.
    #[must_use]
    pub fn missing_variables(&self, session: &RunSession) -> Vec<String> {
        let mut names = Vec::new();
        for file in &self.files {
            let mut ctx = file.ctx.clone();
            ctx.globals.clone_from(&session.globals);
            for step in file.steps() {
                let Step::Request(request) = step else {
                    continue;
                };
                if request.status != RequestStatus::Ready {
                    continue;
                }
                let Err(diagnostics) = resolve(&file.parsed, request, &ctx) else {
                    continue;
                };
                for name in diagnostics.iter().filter_map(missing_name) {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
        names
    }
}

/// The variable a `resolve.missing_variable` diagnostic is about. Every message of that kind
/// quotes the name in backticks; `$env` names are reported without their prefix.
fn missing_name(diagnostic: &Diagnostic) -> Option<String> {
    if diagnostic.kind != DiagnosticKind::MissingVariable {
        return None;
    }
    let message = &diagnostic.message;
    let start = message.find('`')? + 1;
    let end = start + message[start..].find('`')?;
    let name = &message[start..end];
    Some(if message.starts_with("environment variable") {
        format!("$env.{name}")
    } else {
        name.to_owned()
    })
}
