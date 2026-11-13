//! The spec check after each response (concept §7.4): advisory by default, a failed check
//! with `--spec-strict`, so exit codes and report counts keep their meaning.

use crate::exchange::{ResolvedRequest, Response};
use crate::report::{Check, CheckStatus};
use crate::resolve::Masker;
use crate::spec::{Deviation, SchemaCheck, Spec, check_response_redacted};

/// Name of the check a strict run adds for a finding.
pub const STRICT_CHECK: &str = "Response matches the spec";

pub(super) fn check(
    spec: &Spec,
    sent: &ResolvedRequest,
    response: &Response,
    masker: &Masker,
) -> SchemaCheck {
    let content_type = response
        .headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.as_str());
    check_response_redacted(
        spec,
        &sent.method,
        &sent.url,
        response.status,
        content_type,
        &response.body,
        &|text| masker.apply(text),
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

/// Values and keys in deviations come from the body, which can echo a private value.
pub(super) fn masked(check: SchemaCheck, masker: &Masker) -> SchemaCheck {
    SchemaCheck {
        deviations: check
            .deviations
            .into_iter()
            .map(|deviation| Deviation {
                // The path and the pointer carry the keys of the body, which can be a secret too.
                path: masker.apply(&deviation.path),
                pointer: masker.apply(&deviation.pointer),
                expected: masker.apply(&deviation.expected),
                actual: masker.apply(&deviation.actual),
                ..deviation
            })
            .collect(),
        note: check.note.map(|note| masker.apply(&note)),
        ..check
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::SchemaOutcome;

    #[test]
    fn a_key_of_the_body_is_masked_in_the_path_and_the_pointer_too() {
        let secret = "s3cr3t-key-value".to_owned();
        let masker = Masker::new([&secret]);
        let mut check = SchemaCheck::new(SchemaOutcome::Deviates);
        check.deviations.push(Deviation {
            path: format!("data[\"{secret}\"]"),
            pointer: format!("/data/{secret}"),
            keyword: "type".to_owned(),
            expected: "string".to_owned(),
            actual: "integer 1".to_owned(),
        });

        let shown = masked(check, &masker);

        let deviation = &shown.deviations[0];
        assert!(!deviation.path.contains("s3cr3t"), "{deviation:?}");
        assert!(!deviation.pointer.contains("s3cr3t"), "{deviation:?}");
    }
}
