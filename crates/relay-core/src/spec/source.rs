//! Turns spec text into a JSON value plus the lines of its keys.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use super::diagnostic::{SourceLocation, SpecDiagnostic, SpecDiagnosticKind};
use super::{json_lines, yaml};

/// Keys up to this many levels below the root get a line: `/paths/{path}/{method}`
/// and `/components/schemas/{name}/properties/{field}` both fit.
pub(crate) const MAX_KEY_DEPTH: usize = 5;

/// `(line, column)`, 1-based, per JSON pointer of a mapping key.
pub(crate) type KeyLines = HashMap<String, (usize, usize)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecFormat {
    Json,
    Yaml,
}

impl SpecFormat {
    /// From the extension; anything but `.json` is read as YAML, which also accepts most JSON.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "json" => Some(Self::Json),
            "yaml" | "yml" => Some(Self::Yaml),
            _ => None,
        }
    }

    /// JSON when the first non-blank character opens an object or array.
    #[must_use]
    pub fn sniff(text: &str) -> Self {
        match text.trim_start().chars().next() {
            Some('{' | '[') => Self::Json,
            _ => Self::Yaml,
        }
    }
}

pub(crate) struct Parsed {
    pub value: Value,
    pub lines: KeyLines,
}

pub(crate) fn parse(
    text: &str,
    format: SpecFormat,
    source: &str,
) -> Result<Parsed, SpecDiagnostic> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match format {
        SpecFormat::Json => parse_json(text, source),
        SpecFormat::Yaml => yaml::parse(text, source),
    }
}

fn parse_json(text: &str, source: &str) -> Result<Parsed, SpecDiagnostic> {
    let value: Value = serde_json::from_str(text).map_err(|err| {
        let location = (err.line() > 0).then(|| SourceLocation {
            source: source.to_owned(),
            line: err.line(),
            column: err.column().max(1),
        });
        SpecDiagnostic::error(
            SpecDiagnosticKind::InvalidSyntax,
            source,
            location,
            format!("invalid JSON: {}", strip_position(&err.to_string())),
        )
    })?;
    Ok(Parsed {
        lines: json_lines::key_lines(text, MAX_KEY_DEPTH),
        value,
    })
}

/// `serde_json` appends " at line L column C", which the location already carries.
fn strip_position(message: &str) -> &str {
    message
        .rfind(" at line ")
        .map_or(message, |idx| &message[..idx])
}

/// Appends one escaped JSON pointer segment (RFC 6901).
pub(crate) fn push_segment(pointer: &mut String, segment: &str) {
    pointer.push('/');
    for c in segment.chars() {
        match c {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            c => pointer.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_syntax_error_has_a_line() {
        let err = parse("{\n  \"a\": 1,\n  oops\n}", SpecFormat::Json, "x.json")
            .err()
            .unwrap();
        assert_eq!(err.kind, SpecDiagnosticKind::InvalidSyntax);
        assert_eq!(err.location.as_ref().map(|l| l.line), Some(3));
        assert!(!err.message.contains("at line"), "{}", err.message);
    }

    #[test]
    fn pointer_segments_are_escaped() {
        let mut pointer = String::new();
        for segment in ["paths", "/a~b/{id}", "get"] {
            push_segment(&mut pointer, segment);
        }
        assert_eq!(pointer, "/paths/~1a~0b~1{id}/get");
    }

    #[test]
    fn format_from_extension_and_content() {
        assert_eq!(
            SpecFormat::from_path(Path::new("a/OPENAPI.JSON")),
            Some(SpecFormat::Json)
        );
        assert_eq!(
            SpecFormat::from_path(Path::new("a.yml")),
            Some(SpecFormat::Yaml)
        );
        assert_eq!(SpecFormat::from_path(Path::new("a.txt")), None);
        assert_eq!(SpecFormat::sniff("  \n{\"openapi\": 1}"), SpecFormat::Json);
        assert_eq!(SpecFormat::sniff("openapi: 3.1.0"), SpecFormat::Yaml);
    }
}
