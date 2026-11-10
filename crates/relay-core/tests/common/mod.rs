#![allow(dead_code)]

use std::path::Path;

use relay_core::{ParsedFile, Request, Severity, parse_file};

pub fn parse(text: &str) -> ParsedFile {
    let parsed = parse_file(Path::new("test.http"), text);
    assert_round_trip(&parsed, text);
    parsed
}

pub fn assert_round_trip(parsed: &ParsedFile, text: &str) {
    let rebuilt: String = parsed
        .segments
        .iter()
        .map(|segment| parsed.segment_text(segment))
        .collect();
    assert_eq!(rebuilt, text, "round trip must reproduce the input");
}

pub fn only_request(parsed: &ParsedFile) -> &Request {
    assert_eq!(parsed.requests.len(), 1, "expected exactly one request");
    &parsed.requests[0]
}

pub fn error_kinds(parsed: &ParsedFile) -> Vec<&'static str> {
    parsed
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.kind.code())
        .collect()
}

pub fn warning_kinds(parsed: &ParsedFile) -> Vec<&'static str> {
    parsed
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| d.kind.code())
        .collect()
}

pub fn slice(text: &str, span: relay_core::Span) -> &str {
    &text[span.range()]
}
