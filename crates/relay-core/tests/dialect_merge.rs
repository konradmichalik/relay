mod common;

use std::path::Path;

use common::parse;
use relay_core::dialect::{Explained, analyze, explain};
use relay_core::workspace::outline;
use relay_core::{Diagnostic, DiagnosticKind, Severity};

fn reference_error(text: &str, kind: DiagnosticKind) -> Diagnostic {
    let parsed = parse(text);
    let span = parsed.requests[0].url.variables[1].span;
    Diagnostic::error(kind, span, "dynamic variable `$guid` is not supported")
}

#[test]
fn a_hint_on_the_span_of_an_error_becomes_its_explanation() {
    let text = "GET http://h/{{host}}/{{$guid}}\n";
    let error = reference_error(text, DiagnosticKind::UnsupportedVariable);
    let hints = analyze(&parse(text)).hints;

    let merged = explain(vec![error.clone()], hints.clone());

    assert_eq!(
        merged,
        vec![Explained {
            diagnostic: error,
            hint: Some(hints[0].clone()),
        }]
    );
}

#[test]
fn hints_without_a_diagnostic_on_their_span_stay_on_their_own() {
    let text = "# @note\nGET http://h/{{host}}/{{$guid}}\n";
    let error = reference_error(text, DiagnosticKind::UnsupportedVariable);
    let hints = analyze(&parse(text)).hints;
    assert_eq!(hints.len(), 2);

    let merged = explain(vec![error], hints);

    let codes: Vec<_> = merged
        .iter()
        .map(|e| {
            (
                e.diagnostic.kind.code(),
                e.hint.as_ref().map(|h| h.kind.code()),
            )
        })
        .collect();
    assert_eq!(
        codes,
        vec![
            ("dialect.rest_client.note", None),
            (
                "resolve.unsupported_variable",
                Some("dialect.rest_client.guid")
            ),
        ]
    );
}

#[test]
fn the_outline_reports_a_script_block_once_with_the_parse_warning_explained() {
    let text = "{{\n  exports.a = 1;\n}}\n\nGET http://h/a\n";

    let outline = outline(Path::new("api.http"), text);

    let first: Vec<_> = outline.diagnostics.iter().filter(|d| d.line == 1).collect();
    assert_eq!(first.len(), 1, "{:#?}", outline.diagnostics);
    assert_eq!(first[0].kind, "parse.unclosed_variable");
    assert!(
        first[0].message.contains("httpYac runs `{{ … }}` blocks"),
        "{}",
        first[0].message
    );
    assert_eq!(outline.diagnostic_count, outline.diagnostics.len());
}

#[test]
fn lone_hints_keep_their_severity_and_message() {
    let text = "# @note\nGET http://h/a\n";

    let merged = explain(Vec::new(), analyze(&parse(text)).hints);

    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].diagnostic.severity, Severity::Hint);
    assert!(merged[0].hint.is_none());
}
