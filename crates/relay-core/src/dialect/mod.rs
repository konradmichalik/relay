//! Recognises `.http` files written for the VS Code REST Client or httpYac
//! and explains which lines run differently in `IntelliJ`, `ijhttp` and relay.
//!
//! Analysis runs on a [`ParsedFile`] and never changes it: hints are separate
//! [`Diagnostic`]s of kind [`DiagnosticKind::Dialect`] with severity
//! [`Severity::Hint`] or [`Severity::Warning`], never errors, so they cannot
//! change an exit code. Lines that relay already runs like the other tools
//! get no hint: `@name = value` file variables, `# @name`, `###` titles,
//! `# @no-redirect`, `# @no-log`, `# @no-cookie-jar`, `{{$timestamp}}` and
//! `{{$randomInt}}` without arguments, and the `IntelliJ` dynamic variables
//! httpYac also accepts.
//!
//! # Sources
//!
//! Read on 2026-11-12:
//!
//! - VS Code REST Client README (Huachao Mao),
//!   <https://github.com/Huachao/vscode-restclient/blob/master/README.md>:
//!   file variables, request variables
//!   `{{name.(response|request).(body|headers).(*|JSONPath|XPath|Header)}}`,
//!   `# @prompt name [description]`, `# @note`, `{{%name}}` (percent-encoded
//!   value), `<@ ./file` and `<@latin1 ./file`, GraphQL through the
//!   `X-REQUEST-TYPE: GraphQL` header, the system variables `$guid`,
//!   `$randomInt min max`, `$timestamp [offset]`, `$datetime` and
//!   `$localDatetime rfc1123|iso8601|"format" [offset]`,
//!   `$processEnv [%]name`, `$dotenv [%]name`, `$aadToken`,
//!   `$oidcAccessToken`, environments in `settings.json`
//!   (`rest-client.environmentVariables` with `$shared`).
//! - httpYac guide, <https://httpyac.github.io/guide/request.html>,
//!   `variables.html`, `metaData.html`, `assert.html`, `scripting.html`,
//!   `environments.html`: `{{ … }}` script blocks before (pre-request) and
//!   after (response) the request line, `{{@response` and other hooks,
//!   JavaScript expressions inside `{{ }}`, a named response stored as a
//!   variable (`{{login.token}}`), `?? status == 200` assertions, the
//!   metadata `@ref`, `@forceRef`, `@import`, `@loop`, `@disabled`,
//!   `@no-reject-unauthorized`, `@title`, `@description`, `@sleep`, `@jwt`
//!   and others, `{{$input}}`, `{{$password}}`, `{{$pick}}`, GraphQL bodies
//!   recognised by their `query`, `mutation` or `fragment` keyword, `.env`
//!   and `httpyac.config.js` environments, and support for most REST Client
//!   system variables and for `http-client.env.json`.
//! - `IntelliJ` HTTP Client,
//!   <https://www.jetbrains.com/help/idea/exploring-http-syntax.html> and
//!   <https://www.jetbrains.com/help/idea/http-client-variables.html>:
//!   `@name = value` in-place variables, `###`, `# @name` and `# @name =`,
//!   the `@no-*` and `@timeout` tags, `GRAPHQL` requests, the dynamic
//!   variables `$uuid`, `$random.uuid`, `$timestamp`, `$isoTimestamp`,
//!   `$randomInt`, `$random.integer(from, to)` (upper bound exclusive),
//!   `$env.NAME`, and `SSLConfiguration.verifyHostCertificate` in env files.
//!
//! # Detection
//!
//! Every hint is also a signal for a tool. REST Client only: request
//! variables, `@prompt`, `@note`, `{{%name}}`, `$aadToken`, the GraphQL
//! header. httpYac only: script blocks, `??`, expressions, named response
//! references, httpYac metadata, `$input`-style prompts, GraphQL bodies
//! without the header. Both (REST Client syntax httpYac also reads): the
//! other system variables and `<@`. A file with REST Client and httpYac
//! signals is [`Dialect::Mixed`]; one with only shared signals reads as REST
//! Client, where they come from; one without signals is
//! [`Dialect::JetBrains`].
//!
//! Environment files of the other tools (`.vscode/settings.json` with
//! `rest-client.environmentVariables`, `.env` for `$dotenv`,
//! `httpyac.config.js`, `.httpyac.json`, `.httpyac.js`) are never read for
//! their values: relay, like `ijhttp`, reads only `http-client.env.json` and
//! `http-client.private.env.json`. [`foreign_env_files`] only says that one
//! exists, so `relay check` can name the env files of the `JetBrains` client to move it into.
//!
//! A hint on the span of an error or warning is folded into it by
//! [`explain`], so a line is reported once.

mod env_files;
mod explain;
mod hint;
mod lines;
mod refs;
mod requests;

use serde::Serialize;

use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::span::LineIndex;
use crate::syntax::ParsedFile;

pub use env_files::{ForeignEnvFile, foreign_env_files};
pub use explain::{Explained, explain};
pub use hint::DialectHint;
use hint::Origin;

/// The tool a file appears to be written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Dialect {
    JetBrains,
    RestClient,
    HttpYac,
    Mixed,
}

impl Dialect {
    /// Human-readable name for status lines.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::JetBrains => "JetBrains HTTP Client",
            Self::RestClient => "VS Code REST Client",
            Self::HttpYac => "httpYac",
            Self::Mixed => "VS Code REST Client and httpYac",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DialectReport {
    pub dialect: Dialect,
    /// Portability hints in source order.
    pub hints: Vec<Diagnostic>,
}

impl DialectReport {
    /// 1-based lines of the signals that decided the dialect, ascending, each once.
    #[must_use]
    pub fn evidence_lines(&self) -> Vec<usize> {
        let mut lines: Vec<_> = self.hints.iter().map(|d| d.span.start.line).collect();
        lines.dedup();
        lines
    }
}

/// Detects the dialect of `parsed` and lists the lines that do not port.
#[must_use]
pub fn analyze(parsed: &ParsedFile) -> DialectReport {
    let mut found = Found::new(&parsed.source);
    let blocks = lines::scan(parsed, &mut found);
    refs::scan(parsed, &blocks, &mut found);
    requests::scan(parsed, &blocks, &mut found);
    let mut hints = found.hints;
    hints.sort_by_key(|d| (d.span.start.offset, d.span.end.offset));
    DialectReport {
        dialect: classify(&hints),
        hints,
    }
}

fn classify(hints: &[Diagnostic]) -> Dialect {
    let origins = hints.iter().filter_map(|d| match d.kind {
        DiagnosticKind::Dialect(hint) => Some(hint.origin()),
        _ => None,
    });
    let (mut rest_client, mut httpyac, mut both) = (false, false, false);
    for origin in origins {
        match origin {
            Origin::RestClient => rest_client = true,
            Origin::HttpYac => httpyac = true,
            Origin::Both => both = true,
        }
    }
    match (rest_client, httpyac, both) {
        (true, true, _) => Dialect::Mixed,
        (false, true, _) => Dialect::HttpYac,
        (true, false, _) | (false, false, true) => Dialect::RestClient,
        (false, false, false) => Dialect::JetBrains,
    }
}

/// Byte offsets of a `{{ … }}` script block, so references inside it are not reported twice.
pub(crate) type Blocks = Vec<std::ops::Range<usize>>;

fn inside(blocks: &Blocks, offset: usize) -> bool {
    blocks.iter().any(|block| block.contains(&offset))
}

struct Found<'a> {
    text: &'a str,
    index: LineIndex,
    hints: Vec<Diagnostic>,
}

impl<'a> Found<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            index: LineIndex::new(text),
            hints: Vec::new(),
        }
    }

    fn push(&mut self, hint: DialectHint, start: usize, end: usize, message: String) {
        debug_assert!(hint.severity() != Severity::Error);
        self.hints.push(Diagnostic {
            kind: DiagnosticKind::Dialect(hint),
            severity: hint.severity(),
            message,
            span: self.index.span(self.text, start, end),
        });
    }
}
