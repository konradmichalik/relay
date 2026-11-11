use std::fmt::Write as _;

use super::model::{CheckStatus, RequestResult, RunSummary};

/// One `<testcase>`: the request's `Response`, a check, or a handler that threw.
struct Case<'a> {
    classname: &'a str,
    name: &'a str,
    seconds: f64,
    failure: Option<Failure<'a>>,
}

enum Failure<'a> {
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
    let (failures, errors) = tally(all.clone());

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        xml,
        "<testsuites name=\"relay\" tests=\"{}\" failures=\"{failures}\" errors=\"{errors}\" time=\"{:.3}\">",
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
        cases.push(Case {
            classname: &result.id,
            name: RESPONSE,
            seconds,
            failure: request_error.map(|error| Failure::Error {
                kind: &error.kind,
                message: &error.message,
            }),
        });
        for check in &result.checks {
            let failure = (check.status == CheckStatus::Failed).then(|| Failure::Failure {
                kind: None,
                message: check.message.as_deref().unwrap_or(""),
            });
            cases.push(Case {
                classname: &result.id,
                name: &check.name,
                seconds,
                failure,
            });
        }
        if let Some(error) = script_error {
            cases.push(Case {
                classname: &result.id,
                name: result.name.as_deref().unwrap_or(&result.id),
                seconds,
                failure: Some(Failure::Failure {
                    kind: Some(&error.kind),
                    message: &error.message,
                }),
            });
        }
    }
    cases
}

fn tally<'a>(cases: impl Iterator<Item = &'a Case<'a>>) -> (usize, usize) {
    cases.fold((0, 0), |(f, e), case| match case.failure {
        Some(Failure::Failure { .. }) => (f + 1, e),
        Some(Failure::Error { .. }) => (f, e + 1),
        None => (f, e),
    })
}

fn write_suite(xml: &mut String, file: &str, cases: &[Case]) {
    let (failures, errors) = tally(cases.iter());
    let _ = writeln!(
        xml,
        "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failures}\" errors=\"{errors}\">",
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
        match &case.failure {
            None => {
                let _ = writeln!(xml, "{open}/>");
            }
            Some(failure) => {
                let _ = writeln!(xml, "{open}>\n      {}\n    </testcase>", element(failure));
            }
        }
    }
    xml.push_str("  </testsuite>\n");
}

fn element(failure: &Failure) -> String {
    match failure {
        Failure::Failure {
            kind: None,
            message,
        } => {
            format!("<failure message=\"{}\"/>", escape(message))
        }
        Failure::Failure {
            kind: Some(kind),
            message,
        } => {
            format!(
                "<failure type=\"{}\" message=\"{}\"/>",
                escape(kind),
                escape(message)
            )
        }
        Failure::Error { kind, message } => {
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
