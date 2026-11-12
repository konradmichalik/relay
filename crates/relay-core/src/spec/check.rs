//! The result of checking one response against the spec (concept §7.4 "Enrich").

use std::fmt;

/// How a response compares to the spec. Only [`SchemaOutcome::is_finding`] outcomes
/// fail a run, and only with `--spec-strict`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaOutcome {
    /// Content type and body match the documented response.
    Matches,
    /// At least one deviation; see [`SchemaCheck::deviations`].
    Deviates,
    /// The operation does not document the received status, not even by range or `default`.
    UndocumentedStatus,
    /// The status is documented without a body schema, so there is nothing to validate.
    NoSchema,
    /// No operation for this method and path; a coverage signal, never a finding.
    NotInSpec,
    /// Several operations match equally well; nothing is validated.
    Ambiguous,
    /// The check could not run, e.g. a body above the size limit; see [`SchemaCheck::note`].
    Skipped,
}

impl SchemaOutcome {
    /// Deviations and undocumented status codes: warnings by default, failures with `--spec-strict`.
    #[must_use]
    pub fn is_finding(self) -> bool {
        matches!(self, Self::Deviates | Self::UndocumentedStatus)
    }

    /// The stable name in the JSON report and the app.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Matches => "matches",
            Self::Deviates => "deviates",
            Self::UndocumentedStatus => "undocumentedStatus",
            Self::NoSchema => "noSchema",
            Self::NotInSpec => "notInSpec",
            Self::Ambiguous => "ambiguous",
            Self::Skipped => "skipped",
        }
    }
}

/// The operation a request was matched to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedOperation {
    /// Upper case, as in [`super::Operation::method`].
    pub method: String,
    /// The path template (`/catalog/books/{bookId}`).
    pub path: String,
    pub operation_id: Option<String>,
}

impl fmt::Display for MatchedOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method, self.path)
    }
}

/// One place where the body differs from the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deviation {
    /// `user.groups[0]`; `body` for the body itself.
    pub path: String,
    /// JSON pointer of the same place (`/user/groups/0`), for highlighting.
    pub pointer: String,
    /// The JSON Schema keyword that failed (`type`, `required`, ...), or `contentType`
    /// and `json` for a wrong media type or a body that does not parse.
    pub keyword: String,
    /// In plain words: `array<string>`, `required field`, `one of open, returned`.
    pub expected: String,
    /// In plain words: `string "admin"`, `missing`, `text/html`.
    pub actual: String,
}

impl Deviation {
    /// `user.groups: expected array<string>, got string "admin"`.
    #[must_use]
    pub fn message(&self) -> String {
        format!(
            "{}: expected {}, got {}",
            self.path, self.expected, self.actual
        )
    }
}

/// What the spec says about one response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaCheck {
    pub outcome: SchemaOutcome,
    pub operation: Option<MatchedOperation>,
    /// The documented response key that applied: `200`, `2XX` or `default`.
    pub response: Option<String>,
    /// The component the body schema refers to (`Book`, `Book[]` for an array of them).
    pub schema_name: Option<String>,
    /// The documented media type the response was compared with.
    pub media_type: Option<String>,
    /// At most [`super::MAX_DEVIATIONS`], in the order the validator found them.
    pub deviations: Vec<Deviation>,
    /// Deviations beyond the ones listed.
    pub more_deviations: usize,
    /// Why nothing was validated, or what was left out (unresolved references).
    pub note: Option<String>,
}

impl SchemaCheck {
    pub(crate) fn new(outcome: SchemaOutcome) -> Self {
        Self {
            outcome,
            operation: None,
            response: None,
            schema_name: None,
            media_type: None,
            deviations: Vec::new(),
            more_deviations: 0,
            note: None,
        }
    }

    /// One line for a failed check or a summary: `1 schema deviation: title: expected ...`,
    /// `status 500 is not documented for GET /books`. `None` when there is no finding.
    #[must_use]
    pub fn finding(&self) -> Option<String> {
        match self.outcome {
            SchemaOutcome::Deviates => {
                let count = self.deviations.len() + self.more_deviations;
                let noun = if count == 1 {
                    "deviation"
                } else {
                    "deviations"
                };
                let first = self
                    .deviations
                    .first()
                    .map(|d| format!(": {}", d.message()))
                    .unwrap_or_default();
                Some(format!("{count} schema {noun}{first}"))
            }
            SchemaOutcome::UndocumentedStatus => Some(
                self.note
                    .clone()
                    .unwrap_or_else(|| "the status is not documented".to_owned()),
            ),
            _ => None,
        }
    }
}
