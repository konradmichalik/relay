//! Structural diff of two responses of the same request, the "Diff to previous" response tab
//! (concept §6.3): status, headers and the body.
//!
//! - Headers compare by name without case; the values of a repeated header are compared as one
//!   list in order. Changes of volatile headers such as `Date` are flagged, not dropped, so a
//!   caller can hide them ([`is_volatile`]).
//! - Bodies that are equal byte for byte are [`BodyDiff::Equal`]. Bodies that both parse as
//!   JSON compare value by value with JSON pointers ([`JsonChange`]). Other UTF-8 text without
//!   NUL bytes compares line by line up to [`TEXT_LIMIT`]. Anything else is
//!   [`BodyDiff::Opaque`] with both sizes.
//! - Inputs are what history stores: masked like the JSON report, so `***` compares equal to
//!   `***` and a secret that changed behind the mask does not show. A body history stored cut
//!   makes the comparison `partial`; a cut JSON body no longer parses and compares as text.

mod headers;
mod json;
mod text;

use serde::Serialize;

use crate::history::StoredResponse;

pub use headers::{HeaderChange, is_volatile};
pub use json::{ArrayLength, JsonChange, MAX_CHANGES};
pub use text::{Hunk, Line, LineOp, MAX_LINES, TEXT_LIMIT};

/// One side of a comparison.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    /// `None` when no response arrived.
    pub status: Option<u16>,
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
    /// The body is only the start of what arrived (history's body limit).
    pub truncated: bool,
}

impl<'a> From<&'a StoredResponse> for Side<'a> {
    fn from(stored: &'a StoredResponse) -> Self {
        Self {
            status: stored.entry.status,
            headers: &stored.entry.headers,
            body: &stored.body,
            truncated: stored.entry.body_truncated,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Added,
    Removed,
    Changed,
}

/// What differs from `before` (the base, an older response) to `after` (the current one).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseDiff {
    pub status: StatusDiff,
    pub headers: Vec<HeaderChange>,
    pub body: BodyDiff,
    /// A body of either side was stored cut, so the body comparison covers only its start.
    pub partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StatusDiff {
    pub before: Option<u16>,
    pub after: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OpaqueReason {
    /// Either body is not UTF-8 text.
    Binary,
    /// Either body is above [`TEXT_LIMIT`], or the lines that differ are too many to compare.
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BodyDiff {
    Equal {
        size: usize,
    },
    Json {
        changes: Vec<JsonChange>,
        /// Arrays whose length differs.
        arrays: Vec<ArrayLength>,
        /// Changes beyond [`MAX_CHANGES`].
        omitted: usize,
    },
    Text {
        hunks: Vec<Hunk>,
        added: usize,
        removed: usize,
        /// Lines beyond [`MAX_LINES`], counted but not listed.
        omitted: usize,
    },
    Opaque {
        reason: OpaqueReason,
        before_size: usize,
        after_size: usize,
    },
}

/// Compares `after` (the current response) with `before` (the base).
#[must_use]
pub fn diff(before: &Side<'_>, after: &Side<'_>) -> ResponseDiff {
    ResponseDiff {
        status: StatusDiff {
            before: before.status,
            after: after.status,
        },
        headers: headers::diff(before.headers, after.headers),
        body: body(before.body, after.body),
        partial: before.truncated || after.truncated,
    }
}

fn body(before: &[u8], after: &[u8]) -> BodyDiff {
    if before == after {
        return BodyDiff::Equal { size: after.len() };
    }
    if let (Some(old), Some(new)) = (parse_json(before), parse_json(after)) {
        let json::JsonDiff {
            changes,
            arrays,
            omitted,
        } = json::diff(&old, &new);
        return BodyDiff::Json {
            changes,
            arrays,
            omitted,
        };
    }
    let opaque = |reason| BodyDiff::Opaque {
        reason,
        before_size: before.len(),
        after_size: after.len(),
    };
    let (Some(old), Some(new)) = (as_text(before), as_text(after)) else {
        return opaque(OpaqueReason::Binary);
    };
    match text::diff(old, new) {
        Some(text::TextDiff {
            hunks,
            added,
            removed,
            omitted,
        }) => BodyDiff::Text {
            hunks,
            added,
            removed,
            omitted,
        },
        None => opaque(OpaqueReason::TooLarge),
    }
}

/// Above the text limit a body is not parsed either: the result would not fit the view.
fn parse_json(body: &[u8]) -> Option<serde_json::Value> {
    if body.len() > TEXT_LIMIT {
        return None;
    }
    serde_json::from_slice(body).ok()
}

fn as_text(body: &[u8]) -> Option<&str> {
    std::str::from_utf8(body)
        .ok()
        .filter(|text| !text.contains('\0'))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn side<'a>(status: u16, headers: &'a [(String, String)], body: &'a [u8]) -> Side<'a> {
        Side {
            status: Some(status),
            headers,
            body,
            truncated: false,
        }
    }

    #[test]
    fn status_headers_and_json_fields_are_compared() {
        let old_headers = headers(&[("Content-Type", "application/json"), ("Date", "Mon")]);
        let new_headers = headers(&[("content-type", "application/json"), ("Date", "Tue")]);
        let old = br#"{"id":1,"title":"A"}"#;
        let new = br#"{"id":1,"title":"B","isbn":"x"}"#;

        let diff = diff(&side(200, &old_headers, old), &side(404, &new_headers, new));

        assert_eq!(
            diff.status,
            StatusDiff {
                before: Some(200),
                after: Some(404)
            }
        );
        assert_eq!(diff.headers.len(), 1);
        assert!(diff.headers[0].volatile);
        let BodyDiff::Json { changes, .. } = &diff.body else {
            panic!("json diff, got {:?}", diff.body);
        };
        let found: Vec<_> = changes.iter().map(|c| c.pointer.as_str()).collect();
        assert_eq!(found, ["/title", "/isbn"]);
        assert!(!diff.partial);
    }

    #[test]
    fn equal_bodies_are_equal() {
        let diff = diff(&side(200, &[], b"same"), &side(200, &[], b"same"));

        assert_eq!(diff.body, BodyDiff::Equal { size: 4 });
        assert_eq!(diff.headers, []);
    }

    #[test]
    fn text_bodies_compare_by_line() {
        let diff = diff(
            &side(200, &[], b"<p>one</p>\n<p>two</p>"),
            &side(200, &[], b"<p>one</p>\n<p>three</p>"),
        );

        let BodyDiff::Text { added, removed, .. } = diff.body else {
            panic!("text diff, got {:?}", diff.body);
        };
        assert_eq!((added, removed), (1, 1));
    }

    #[test]
    fn binary_and_large_bodies_only_compare_sizes() {
        let binary = diff(
            &side(200, &[], &[0x89, b'P', b'N', b'G', 0xff]),
            &side(200, &[], &[0x89, b'P', b'N', b'G']),
        );
        let nul = diff(&side(200, &[], b"a\0b"), &side(200, &[], b"a\0c"));
        let big = "line\n".repeat(TEXT_LIMIT / 4);
        let large = diff(&side(200, &[], big.as_bytes()), &side(200, &[], b"x"));

        assert_eq!(
            binary.body,
            BodyDiff::Opaque {
                reason: OpaqueReason::Binary,
                before_size: 5,
                after_size: 4
            }
        );
        assert!(matches!(
            nul.body,
            BodyDiff::Opaque {
                reason: OpaqueReason::Binary,
                ..
            }
        ));
        assert!(matches!(
            large.body,
            BodyDiff::Opaque {
                reason: OpaqueReason::TooLarge,
                after_size: 1,
                ..
            }
        ));
    }

    #[test]
    fn a_truncated_body_makes_the_comparison_partial() {
        let cut = Side {
            truncated: true,
            ..side(200, &[], br#"{"items":[1,2"#)
        };

        let diff = diff(&side(200, &[], br#"{"items":[1]}"#), &cut);

        assert!(diff.partial);
        assert!(matches!(diff.body, BodyDiff::Text { .. }));
    }

    #[test]
    fn masked_values_compare_as_masked() {
        let secret = headers(&[("Authorization", "***")]);
        let old = br#"{"token":"***","n":1}"#;
        let new = br#"{"token":"***","n":2}"#;

        let diff = diff(&side(200, &secret, old), &side(200, &secret, new));

        assert_eq!(diff.headers, []);
        let BodyDiff::Json { changes, .. } = diff.body else {
            panic!("json diff");
        };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].pointer, "/n");
    }

    #[test]
    fn a_missing_response_has_no_status() {
        let failed = Side {
            status: None,
            headers: &[],
            body: b"",
            truncated: false,
        };

        let diff = diff(&failed, &side(200, &[], b""));

        assert_eq!(diff.status.before, None);
        assert_eq!(diff.body, BodyDiff::Equal { size: 0 });
    }

    #[test]
    fn the_diff_serialises_in_camel_case_with_a_kind() {
        let diff = diff(
            &side(200, &[], br#"{"a":1}"#),
            &side(200, &[], br#"{"a":2}"#),
        );

        let value = serde_json::to_value(&diff).expect("serialised");

        assert_eq!(
            value,
            json!({
                "status": { "before": 200, "after": 200 },
                "headers": [],
                "body": {
                    "kind": "json",
                    "changes": [{ "pointer": "/a", "change": "changed", "before": 1, "after": 2 }],
                    "arrays": [],
                    "omitted": 0
                },
                "partial": false
            })
        );
        let opaque = serde_json::to_value(BodyDiff::Opaque {
            reason: OpaqueReason::TooLarge,
            before_size: 1,
            after_size: 2,
        })
        .expect("serialised");
        assert_eq!(
            opaque,
            json!({ "kind": "opaque", "reason": "tooLarge", "beforeSize": 1, "afterSize": 2 })
        );
    }
}
