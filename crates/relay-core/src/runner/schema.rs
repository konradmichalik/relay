//! The spec check after each response (concept §7.4): advisory by default, a failed check
//! with `--spec-strict`, so exit codes and report counts keep their meaning.

use crate::exchange::{ResolvedRequest, Response};
use crate::report::{Check, CheckStatus};
use crate::resolve::Masker;
use crate::spec::{Deviation, SchemaCheck, Spec, check_response};

/// Name of the check a strict run adds for a finding.
pub const STRICT_CHECK: &str = "Response matches the spec";

pub(super) fn check(spec: &Spec, sent: &ResolvedRequest, response: &Response) -> SchemaCheck {
    let content_type = response
        .headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.as_str());
    check_response(
        spec,
        &sent.method,
        &sent.url,
        response.status,
        content_type,
        &response.body,
    )
}

/// The failed check of a strict run, when the response has a finding.
pub(super) fn strict_failure(check: &SchemaCheck, strict: bool) -> Option<Check> {
    let message = check.finding().filter(|_| strict)?;
    Some(Check {
        name: STRICT_CHECK.to_owned(),
        status: CheckStatus::Failed,
        message: Some(message),
        line: None,
    })
}

/// Values in deviations come from the body, which can echo a private value.
pub(super) fn masked(check: SchemaCheck, masker: &Masker) -> SchemaCheck {
    SchemaCheck {
        deviations: check
            .deviations
            .into_iter()
            .map(|deviation| Deviation {
                expected: masker.apply(&deviation.expected),
                actual: masker.apply(&deviation.actual),
                ..deviation
            })
            .collect(),
        note: check.note.map(|note| masker.apply(&note)),
        ..check
    }
}
