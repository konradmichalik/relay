//! YAML to JSON values on the event API of `saphyr-parser`, which reports a
//! position for every node; serde-based YAML crates drop them.
//!
//! Scalars follow the YAML 1.2 core schema. Keys become strings as written
//! (`200:` is the key `"200"`, not a number). Anchors and aliases are expanded,
//! with a node budget against alias bombs, and `<<` merge keys are applied
//! because many specs use them although YAML 1.2 dropped them. Only the first
//! document of a stream is read.

use std::borrow::Cow;
use std::collections::HashMap;

use saphyr_parser::{Event, Parser, ScalarStyle, ScanError, Span, Tag};
use serde_json::{Map, Number, Value};

use super::diagnostic::{SourceLocation, SpecDiagnostic, SpecDiagnosticKind};
use super::source::{KeyLines, MAX_KEY_DEPTH, Parsed};
use crate::json_pointer::push_segment;

/// Nodes an expanded document may have, relative to its size: written out,
/// every node takes at least one byte, so aliases may multiply the document
/// tenfold but not more, which stops alias bombs early.
fn node_budget(text: &str) -> usize {
    text.len().saturating_mul(10).max(100_000)
}

/// Deeper nesting is refused, so recursive walks over the value cannot overflow the stack.
const MAX_NESTING: usize = 256;

enum Frame {
    Seq {
        items: Vec<Value>,
        anchor: usize,
    },
    Map {
        map: Map<String, Value>,
        key: Option<String>,
        anchor: usize,
    },
}

struct Builder<'s> {
    source: &'s str,
    stack: Vec<Frame>,
    anchors: HashMap<usize, (Value, usize)>,
    nodes: usize,
    budget: usize,
    lines: KeyLines,
    root: Option<Value>,
}

pub(crate) fn parse(text: &str, source: &str) -> Result<Parsed, SpecDiagnostic> {
    let mut builder = Builder {
        source,
        stack: Vec::new(),
        anchors: HashMap::new(),
        nodes: 0,
        budget: node_budget(text),
        lines: KeyLines::new(),
        root: None,
    };
    for event in Parser::new_from_str(text) {
        let (event, span) = event.map_err(|err| scan_error(&err, source))?;
        match event {
            Event::DocumentEnd if builder.root.is_some() => break,
            Event::Scalar(text, style, anchor, tag) => {
                builder.scalar(text, style, anchor, tag.as_deref(), span)?;
            }
            Event::SequenceStart(anchor, _) => builder.open(
                Frame::Seq {
                    items: Vec::new(),
                    anchor,
                },
                span,
            )?,
            Event::MappingStart(anchor, _) => builder.open(
                Frame::Map {
                    map: Map::new(),
                    key: None,
                    anchor,
                },
                span,
            )?,
            Event::SequenceEnd | Event::MappingEnd => builder.close(span)?,
            Event::Alias(id) => builder.alias(id, span)?,
            _ => {}
        }
    }
    Ok(Parsed {
        value: builder.root.unwrap_or(Value::Null),
        lines: builder.lines,
    })
}

impl Builder<'_> {
    fn scalar(
        &mut self,
        text: Cow<'_, str>,
        style: ScalarStyle,
        anchor: usize,
        tag: Option<&Tag>,
        span: Span,
    ) -> Result<(), SpecDiagnostic> {
        if self.expects_key() {
            self.set_key(text.into_owned(), span);
            return Ok(());
        }
        let value = scalar_value(text, style, tag);
        if anchor > 0 {
            self.anchors.insert(anchor, (value.clone(), 1));
        }
        self.push(value, 1, span)
    }

    fn expects_key(&self) -> bool {
        matches!(self.stack.last(), Some(Frame::Map { key: None, .. }))
    }

    fn set_key(&mut self, key: String, span: Span) {
        let depth = self.stack.len();
        if depth <= MAX_KEY_DEPTH {
            let mut pointer = self.pointer();
            push_segment(&mut pointer, &key);
            let start = span.start;
            self.lines.insert(pointer, (start.line(), start.col() + 1));
        }
        if let Some(Frame::Map { key: slot, .. }) = self.stack.last_mut() {
            *slot = Some(key);
        }
    }

    /// The pointer of the node being built, from the keys and indices on the stack.
    fn pointer(&self) -> String {
        let mut pointer = String::new();
        let parents = self.stack.len().saturating_sub(1);
        for frame in &self.stack[..parents] {
            match frame {
                Frame::Seq { items, .. } => push_segment(&mut pointer, &items.len().to_string()),
                Frame::Map { key, .. } => push_segment(&mut pointer, key.as_deref().unwrap_or("")),
            }
        }
        pointer
    }

    fn open(&mut self, frame: Frame, span: Span) -> Result<(), SpecDiagnostic> {
        if self.expects_key() {
            return Err(self.error(span, "mapping keys must be scalars"));
        }
        if self.stack.len() >= MAX_NESTING {
            return Err(self.error(span, "nested too deeply"));
        }
        self.stack.push(frame);
        Ok(())
    }

    fn close(&mut self, span: Span) -> Result<(), SpecDiagnostic> {
        let (value, anchor) = match self.stack.pop() {
            Some(Frame::Seq { items, anchor }) => (Value::Array(items), anchor),
            Some(Frame::Map { map, anchor, .. }) => (Value::Object(map), anchor),
            None => return Ok(()),
        };
        if anchor > 0 {
            let size = node_count(&value);
            self.anchors.insert(anchor, (value.clone(), size));
        }
        self.push(value, 1, span)
    }

    fn alias(&mut self, id: usize, span: Span) -> Result<(), SpecDiagnostic> {
        let Some((value, size)) = self.anchors.get(&id).cloned() else {
            return Err(self.error(span, "alias to an unknown anchor"));
        };
        if self.expects_key() {
            let key = match value {
                Value::String(s) => s,
                other => other.to_string(),
            };
            self.set_key(key, span);
            return Ok(());
        }
        self.push(value, size, span)
    }

    fn push(&mut self, value: Value, size: usize, span: Span) -> Result<(), SpecDiagnostic> {
        self.nodes += size;
        if self.nodes > self.budget {
            return Err(self.error(span, "the document expands to too many nodes (alias loop?)"));
        }
        match self.stack.last_mut() {
            None => self.root = Some(value),
            Some(Frame::Seq { items, .. }) => items.push(value),
            Some(Frame::Map { map, key, .. }) => {
                let key = key.take().unwrap_or_default();
                if key == "<<" {
                    merge(map, value);
                } else {
                    map.insert(key, value);
                }
            }
        }
        Ok(())
    }

    fn error(&self, span: Span, message: &str) -> SpecDiagnostic {
        SpecDiagnostic::error(
            SpecDiagnosticKind::InvalidSyntax,
            self.source,
            Some(SourceLocation {
                source: self.source.to_owned(),
                line: span.start.line(),
                column: span.start.col() + 1,
            }),
            format!("invalid YAML: {message}"),
        )
    }
}

/// `<<: *base` or `<<: [*a, *b]`: keys already present win, as in YAML 1.1.
fn merge(map: &mut Map<String, Value>, value: Value) {
    let sources = match value {
        Value::Array(items) => items,
        other => vec![other],
    };
    for source in sources {
        if let Value::Object(entries) = source {
            for (key, value) in entries {
                map.entry(key).or_insert(value);
            }
        }
    }
}

fn node_count(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(node_count).sum::<usize>(),
        Value::Object(map) => 1 + map.values().map(node_count).sum::<usize>(),
        _ => 1,
    }
}

fn scalar_value(text: Cow<'_, str>, style: ScalarStyle, tag: Option<&Tag>) -> Value {
    if let Some(tag) = tag
        && tag.is_yaml_core_schema()
        && tag.suffix == "str"
    {
        return Value::String(text.into_owned());
    }
    if style != ScalarStyle::Plain {
        return Value::String(text.into_owned());
    }
    plain_value(&text).unwrap_or_else(|| Value::String(text.into_owned()))
}

/// The YAML 1.2 core schema; infinities and NaN stay strings, JSON has no such numbers.
fn plain_value(text: &str) -> Option<Value> {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Some(Value::Null),
        "true" | "True" | "TRUE" => return Some(Value::Bool(true)),
        "false" | "False" | "FALSE" => return Some(Value::Bool(false)),
        _ => {}
    }
    let first = text.as_bytes()[0];
    if !(first.is_ascii_digit() || matches!(first, b'-' | b'+' | b'.')) {
        return None;
    }
    if let Some(hex) = text.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).ok().map(Value::from);
    }
    if let Some(oct) = text.strip_prefix("0o") {
        return u64::from_str_radix(oct, 8).ok().map(Value::from);
    }
    if is_integer(text) {
        let digits = text.strip_prefix('+').unwrap_or(text);
        if let Ok(n) = digits.parse::<i64>() {
            return Some(Value::from(n));
        }
        if let Ok(n) = digits.parse::<u64>() {
            return Some(Value::from(n));
        }
    }
    if is_float(text) {
        return text
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number);
    }
    None
}

fn is_integer(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// `[-+]? ( \. [0-9]+ | [0-9]+ ( \. [0-9]* )? ) ( [eE] [-+]? [0-9]+ )?`
fn is_float(text: &str) -> bool {
    let body = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(idx) => (&body[..idx], Some(&body[idx + 1..])),
        None => (body, None),
    };
    let (int, frac) = match mantissa.split_once('.') {
        Some((int, frac)) => (int, Some(frac)),
        None => (mantissa, None),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = digits(int)
        && frac.is_none_or(digits)
        && (!int.is_empty() || frac.is_some_and(|f| !f.is_empty()));
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['-', '+']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    mantissa_ok && exponent_ok
}

fn scan_error(err: &ScanError, source: &str) -> SpecDiagnostic {
    let marker = err.marker();
    SpecDiagnostic::error(
        SpecDiagnosticKind::InvalidSyntax,
        source,
        Some(SourceLocation {
            source: source.to_owned(),
            line: marker.line(),
            column: marker.col() + 1,
        }),
        format!("invalid YAML: {}", err.info()),
    )
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use serde_json::json;

    use super::*;

    fn value(text: &str) -> Value {
        parse(text, "t.yaml").map(|p| p.value).unwrap()
    }

    #[test]
    fn core_schema_scalars() {
        let v = value(
            "a: 1\nb: -2.5\nc: true\nd: ~\ne: '1'\nf: 0x1F\ng: 1e3\nh: .inf\ni: 3.1.0\nj: !!str 12\nk: +7\n",
        );
        assert_eq!(
            v,
            json!({"a": 1, "b": -2.5, "c": true, "d": null, "e": "1", "f": 31,
                   "g": 1000.0, "h": ".inf", "i": "3.1.0", "j": "12", "k": 7})
        );
    }

    #[test]
    fn numeric_keys_stay_as_written() {
        let v = value("responses:\n  200:\n    description: ok\n  4XX: {description: bad}\n");
        assert_eq!(
            v,
            json!({"responses": {"200": {"description": "ok"}, "4XX": {"description": "bad"}}})
        );
    }

    #[test]
    fn anchors_aliases_and_merge_keys() {
        let v = value("base: &b {x: 1, y: 2}\nuse:\n  <<: *b\n  y: 3\nlist: [*b]\n");
        assert_eq!(
            v,
            json!({"base": {"x": 1, "y": 2}, "use": {"x": 1, "y": 3}, "list": [{"x": 1, "y": 2}]})
        );
    }

    #[test]
    fn key_lines_and_columns() {
        let parsed = parse(
            "openapi: 3.1.0\npaths:\n  /books/{id}:\n    get:\n      summary: x\n",
            "t.yaml",
        )
        .unwrap();
        assert_eq!(parsed.lines.get("/paths"), Some(&(2, 1)));
        assert_eq!(parsed.lines.get("/paths/~1books~1{id}/get"), Some(&(4, 5)));
        assert_eq!(
            parsed.lines.get("/paths/~1books~1{id}/get/summary"),
            Some(&(5, 7))
        );
    }

    #[test]
    fn sequence_indices_in_pointers() {
        let parsed = parse("servers:\n  - url: /a\n  - url: /b\n", "t.yaml").unwrap();
        assert_eq!(parsed.lines.get("/servers/1/url"), Some(&(3, 5)));
    }

    #[test]
    fn syntax_errors_carry_the_line() {
        let err = parse("a: 1\nb: [1, 2\nc: 3\n", "t.yaml").err().unwrap();
        assert_eq!(err.kind, SpecDiagnosticKind::InvalidSyntax);
        assert!(err.location.is_some_and(|l| l.line >= 2));
    }

    #[test]
    fn alias_bombs_are_refused() {
        let mut text = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for i in 1..12 {
            let alias = format!("*a{}", i - 1);
            let items = [alias.as_str(); 10].join(", ");
            let _ = writeln!(text, "a{i}: &a{i} [{items}]");
        }
        let err = parse(&text, "t.yaml").err().unwrap();
        assert!(err.message.contains("too many nodes"), "{}", err.message);
    }

    #[test]
    fn only_the_first_document_counts() {
        assert_eq!(value("a: 1\n---\nb: 2\n"), json!({"a": 1}));
    }
}
