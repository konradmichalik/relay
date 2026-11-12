//! Folds a hint into the diagnostic that already reports its line, so `{{$guid}}` shows one
//! `resolve.unsupported_variable` error that explains the REST Client syntax instead of an
//! error and a hint on the same span.

use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};

/// A diagnostic and the dialect hint that explains it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explained {
    pub diagnostic: Diagnostic,
    /// The hint that starts where `diagnostic` starts; it is not reported separately.
    pub hint: Option<Diagnostic>,
}

impl Explained {
    /// The message followed by the hint's explanation on its own line.
    #[must_use]
    pub fn full_message(&self) -> String {
        match &self.hint {
            Some(hint) => format!("{}\n{}", self.diagnostic.message, hint.message),
            None => self.diagnostic.message.clone(),
        }
    }
}

/// Attaches each hint to the most severe diagnostic starting at the same byte; every
/// other hint stays a diagnostic of its own. The diagnostic keeps its kind and severity,
/// since it is the one that blocks. Source order.
#[must_use]
pub fn explain(diagnostics: Vec<Diagnostic>, hints: Vec<Diagnostic>) -> Vec<Explained> {
    let mut merged: Vec<Explained> = diagnostics
        .into_iter()
        .map(|diagnostic| Explained {
            diagnostic,
            hint: None,
        })
        .collect();
    let mut lone = Vec::new();
    for hint in hints {
        match target(&merged, &hint) {
            Some(idx) => merged[idx].hint = Some(hint),
            None => lone.push(Explained {
                diagnostic: hint,
                hint: None,
            }),
        }
    }
    merged.extend(lone);
    merged.sort_by_key(|e| (e.diagnostic.span.start.offset, e.diagnostic.span.end.offset));
    merged
}

fn target(merged: &[Explained], hint: &Diagnostic) -> Option<usize> {
    let rank = |severity: Severity| match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Hint => 2,
    };
    merged
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.hint.is_none()
                && !matches!(e.diagnostic.kind, DiagnosticKind::Dialect(_))
                && e.diagnostic.span.start.offset == hint.span.start.offset
        })
        .min_by_key(|(idx, e)| (rank(e.diagnostic.severity), *idx))
        .map(|(idx, _)| idx)
}
