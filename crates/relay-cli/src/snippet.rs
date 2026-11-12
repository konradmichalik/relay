//! Parse and resolve errors with the offending source line and a caret, drawn by `miette`.

use miette::{GraphicalReportHandler, GraphicalTheme, LabeledSpan, MietteDiagnostic, NamedSource};
use relay_core::{Severity, Span};

use crate::style::Style;

/// What to point at.
pub struct Located<'a> {
    pub file: &'a str,
    pub source: &'a str,
    pub span: Span,
    pub kind: &'a str,
    pub message: &'a str,
    pub severity: Severity,
    /// Shown below the snippet, such as the dialect hint that explains an error.
    pub help: Option<String>,
}

/// The rendered report, ending with a newline.
pub fn render(located: &Located<'_>, style: Style) -> String {
    let theme = if style.color {
        GraphicalTheme::unicode()
    } else {
        GraphicalTheme::unicode_nocolor()
    };
    let severity = match located.severity {
        Severity::Error => miette::Severity::Error,
        Severity::Warning => miette::Severity::Warning,
        Severity::Hint => miette::Severity::Advice,
    };
    let start = located.span.start.offset.min(located.source.len());
    let len = located.span.len().min(located.source.len() - start);
    let mut diagnostic = MietteDiagnostic::new(located.message.to_owned())
        .with_code(located.kind.to_owned())
        .with_severity(severity)
        .with_label(LabeledSpan::at(start..start + len, "here"));
    if let Some(help) = &located.help {
        diagnostic = diagnostic.with_help(help.clone());
    }
    let report = miette::Report::new(diagnostic)
        .with_source_code(NamedSource::new(located.file, located.source.to_owned()));
    let mut out = String::new();
    let handler = GraphicalReportHandler::new_themed(theme).with_links(false);
    if handler.render_report(&mut out, report.as_ref()).is_err() {
        return format!("{}: {}\n", located.kind, located.message);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_core::parse_file;

    #[test]
    fn the_snippet_names_file_line_and_column_and_shows_the_line() {
        let source = "GET http://h/{{missing}}\n";
        let parsed = parse_file(std::path::Path::new("api.http"), source);
        let span = parsed.requests[0].url.variables[0].span;

        let out = render(
            &Located {
                file: "api.http",
                source,
                span,
                kind: "resolve.missing_variable",
                message: "variable missing is not defined",
                severity: Severity::Error,
                help: None,
            },
            Style {
                color: false,
                rich: true,
            },
        );

        assert!(out.contains("api.http:1:14"), "{out}");
        assert!(out.contains("GET http://h/{{missing}}"), "{out}");
        assert!(
            out.contains('^') || out.contains('▲') || out.contains("─┬─"),
            "{out}"
        );
        assert!(out.contains("resolve.missing_variable"), "{out}");
    }
}
