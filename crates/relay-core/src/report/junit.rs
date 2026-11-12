use std::fmt::Write as _;

use super::model::{CheckStatus, RequestResult, RunSummary};
use crate::spec::SchemaCheck;

/// One `<testcase>`: the request's `Response`, a check, or a handler that threw.
struct Case<'a> {
    classname: &'a str,
    name: &'a str,
    seconds: f64,
    failure: Option<Element<'a>>,
    /// Spec findings of the `Response` case; advisory unless the run was strict.
    system_out: Option<String>,
}

/// What a testcase that did not pass contains.
enum Element<'a> {
    /// The request was not sent, so its `Response` neither passed nor failed.
    Skipped {
        message: &'a str,
    },
    Failure {
        kind: Option<&'a str>,
        message: &'a str,
    },
    Error {
        kind: &'a str,
        message: &'a str,
    },
}

/// `JUnit` XML as written by `ijhttp --report`: one test suite per file.
#[must_use]
pub fn to_junit(summary: &RunSummary) -> String {
    let suites = group_by_file(&summary.results);
    let cases: Vec<Vec<Case>> = suites.iter().map(|(_, rs)| cases(rs)).collect();
    let all = cases.iter().flatten();
    let Tally {
        failures,
        errors,
        skipped,
    } = tally(all.clone());

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        xml,
        "<testsuites name=\"relay\" tests=\"{}\" failures=\"{failures}\" errors=\"{errors}\" skipped=\"{skipped}\" time=\"{:.3}\">",
        all.count(),
        summary.duration.as_secs_f64()
    );
    for ((file, _), suite) in suites.iter().zip(&cases) {
        write_suite(&mut xml, file, suite);
    }
    xml.push_str("</testsuites>\n");
    xml
}

fn group_by_file(results: &[RequestResult]) -> Vec<(String, Vec<&RequestResult>)> {
    let mut suites: Vec<(String, Vec<&RequestResult>)> = Vec::new();
    for result in results {
        let file = result.file.display().to_string();
        match suites.iter_mut().find(|(name, _)| *name == file) {
            Some((_, members)) => members.push(result),
            None => suites.push((file, vec![result])),
        }
    }
    suites
}

/// Like `ijhttp`, every request gets a `Response` testcase that carries the error when it was not sent.
const RESPONSE: &str = "Response";

/// The `Response` of a request whose pre-request handler threw: the handler's own testcase
/// carries the failure, so the response is skipped rather than failed a second time.
const NOT_SENT: &str = "not sent: the pre-request handler failed";

fn cases<'a>(results: &[&'a RequestResult]) -> Vec<Case<'a>> {
    let mut cases = Vec::new();
    for result in results {
        let seconds = result
            .response
            .as_ref()
            .map_or(0.0, |r| r.duration.as_secs_f64());
        let (script_error, request_error) = match &result.error {
            Some(error) if error.kind.starts_with("script.") => (Some(error), None),
            other => (None, other.as_ref()),
        };
        // Response handlers run only after a response, so a script error without one is the
        // pre-request handler's.
        let not_sent = script_error.is_some() && result.response.is_none();
        let response = match request_error {
            Some(error) => Some(Element::Error {
                kind: &error.kind,
                message: &error.message,
            }),
            None if not_sent => Some(Element::Skipped { message: NOT_SENT }),
            None => None,
        };
        cases.push(Case {
            classname: &result.id,
            name: RESPONSE,
            seconds,
            failure: response,
            system_out: result.schema.as_ref().and_then(schema_out),
        });
        for check in &result.checks {
            let failure = (check.status == CheckStatus::Failed).then(|| Element::Failure {
                kind: None,
                message: check.message.as_deref().unwrap_or(""),
            });
            cases.push(Case {
                classname: &result.id,
                name: &check.name,
                seconds,
                failure,
                system_out: None,
            });
        }
        if let Some(error) = script_error {
            cases.push(Case {
                classname: &result.id,
                name: result.name.as_deref().unwrap_or(&result.id),
                seconds,
                failure: Some(Element::Failure {
                    kind: Some(&error.kind),
                    message: &error.message,
                }),
                system_out: None,
            });
        }
    }
    cases
}

/// `GET /books/{id} 200 Book: 1 schema deviation: …`, further deviations one per line.
fn schema_out(check: &SchemaCheck) -> Option<String> {
    let finding = check.finding()?;
    let subject = [
        check.operation.as_ref().map(ToString::to_string),
        check.response.clone(),
        check.schema_name.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let mut out = format!("{subject}: {finding}");
    for deviation in check.deviations.iter().skip(1) {
        out.push('\n');
        out.push_str(&deviation.message());
    }
    if check.more_deviations > 0 {
        let _ = write!(out, "\n{} more", check.more_deviations);
    }
    Some(out)
}

#[derive(Default)]
struct Tally {
    failures: usize,
    errors: usize,
    skipped: usize,
}

fn tally<'a>(cases: impl Iterator<Item = &'a Case<'a>>) -> Tally {
    cases.fold(Tally::default(), |tally, case| match case.failure {
        Some(Element::Failure { .. }) => Tally {
            failures: tally.failures + 1,
            ..tally
        },
        Some(Element::Error { .. }) => Tally {
            errors: tally.errors + 1,
            ..tally
        },
        Some(Element::Skipped { .. }) => Tally {
            skipped: tally.skipped + 1,
            ..tally
        },
        None => tally,
    })
}

fn write_suite(xml: &mut String, file: &str, cases: &[Case]) {
    let Tally {
        failures,
        errors,
        skipped,
    } = tally(cases.iter());
    let _ = writeln!(
        xml,
        "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failures}\" errors=\"{errors}\" skipped=\"{skipped}\">",
        escape(file),
        cases.len()
    );
    for case in cases {
        let open = format!(
            "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\"",
            escape(case.classname),
            escape(case.name),
            case.seconds
        );
        let mut children: Vec<String> = case.failure.iter().map(element).collect();
        if let Some(out) = &case.system_out {
            children.push(format!("<system-out>{}</system-out>", escape(out)));
        }
        if children.is_empty() {
            let _ = writeln!(xml, "{open}/>");
        } else {
            let _ = writeln!(xml, "{open}>");
            for child in children {
                let _ = writeln!(xml, "      {child}");
            }
            xml.push_str("    </testcase>\n");
        }
    }
    xml.push_str("  </testsuite>\n");
}

fn element(failure: &Element) -> String {
    match failure {
        Element::Skipped { message } => format!("<skipped message=\"{}\"/>", escape(message)),
        Element::Failure {
            kind: None,
            message,
        } => {
            format!("<failure message=\"{}\"/>", escape(message))
        }
        Element::Failure {
            kind: Some(kind),
            message,
        } => {
            format!(
                "<failure type=\"{}\" message=\"{}\"/>",
                escape(kind),
                escape(message)
            )
        }
        Element::Error { kind, message } => {
            format!(
                "<error type=\"{}\" message=\"{}\"/>",
                escape(kind),
                escape(message)
            )
        }
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}
