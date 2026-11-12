//! Line-based signals: `{{ … }}` script blocks, `??` assertions, `<@` file
//! bodies and `# @tag` metadata. Handler code (`{% … %}`) is never scanned,
//! because `{{` or `??` inside JavaScript are ordinary text there.

use super::{Blocks, DialectHint, Found};
use crate::syntax::{ParsedFile, SegmentKind};

/// httpYac metadata with no effect in the other tools beyond being ignored.
const HTTPYAC_METADATA: &[&str] = &[
    "description",
    "jwt",
    "inject",
    "sleep",
    "save",
    "openWith",
    "extension",
    "ratelimit",
    "no-response-view",
    "no-streaming-log",
    "no-client-cert",
    "proxy",
    "no-proxy",
    "debug",
    "verbose",
    "keepStreaming",
    "grpc-reflection",
];

/// One line of the source without its terminator; `start` is its byte offset.
struct Line<'a> {
    start: usize,
    text: &'a str,
    kind: SegmentKind,
}

impl Line<'_> {
    fn trimmed(&self) -> &str {
        self.text.trim()
    }

    /// Offset of the first non-blank byte.
    fn first(&self) -> usize {
        self.start + (self.text.len() - self.text.trim_start().len())
    }

    /// Offset after the last non-blank byte.
    fn last(&self) -> usize {
        self.start + self.text.trim_end().len()
    }
}

/// Reports line signals and returns the script blocks it found.
pub(super) fn scan(parsed: &ParsedFile, found: &mut Found<'_>) -> Blocks {
    let mut blocks = Blocks::new();
    let mut open: Option<usize> = None;
    let mut assertions: Option<(usize, usize)> = None;
    for line in lines(parsed) {
        if let Some(start) = open {
            if line.trimmed().starts_with("}}") {
                blocks.push(start..line.last());
                open = None;
            }
            continue;
        }
        let trimmed = line.trimmed();
        if trimmed.starts_with("??") {
            let start = assertions.map_or(line.first(), |(start, _)| start);
            assertions = Some((start, line.last()));
            continue;
        }
        if let Some((start, end)) = assertions.take() {
            found.push(
                DialectHint::HttpYacAssertion,
                start,
                end,
                ASSERTION.to_owned(),
            );
        }
        if is_script_opening(trimmed) {
            open = Some(line.first());
        } else if let Some(rest) = trimmed.strip_prefix("<@") {
            file_body(found, &line, rest);
        } else if line.kind == SegmentKind::Comment {
            metadata(found, &line);
        }
    }
    if let Some((start, end)) = assertions {
        found.push(
            DialectHint::HttpYacAssertion,
            start,
            end,
            ASSERTION.to_owned(),
        );
    }
    if let Some(start) = open {
        blocks.push(start..found.text.trim_end().len());
    }
    for block in &blocks {
        found.push(
            DialectHint::HttpYacScriptBlock,
            block.start,
            block.end,
            SCRIPT_BLOCK.to_owned(),
        );
    }
    blocks
}

const ASSERTION: &str = "httpYac checks `??` lines; IntelliJ, ijhttp and relay send them as part of the body. \
Write the check in a response handler: `> {% client.test(\"status\", () => client.assert(response.status === 200)); %}`";

const SCRIPT_BLOCK: &str = "httpYac runs `{{ … }}` blocks as JavaScript; IntelliJ, ijhttp and relay read them as \
request lines, headers or body text. Use a pre-request handler `< {% … %}` before the request line or a response \
handler `> {% … %}` after the request; `exports.x = v` becomes `request.variables.set(\"x\", v)` or \
`client.global.set(\"x\", v)`";

/// `{{` alone, `{{@response`-style hooks or `{{+` global scripts, without a closing `}}` on the line.
fn is_script_opening(trimmed: &str) -> bool {
    trimmed.strip_prefix("{{").is_some_and(|rest| {
        !rest.contains("}}") && (rest.is_empty() || rest.starts_with(['@', '+']))
    })
}

fn file_body(found: &mut Found<'_>, line: &Line<'_>, rest: &str) {
    let (encoding, path) = match rest.chars().next() {
        Some(c) if !c.is_whitespace() => rest
            .split_once(char::is_whitespace)
            .map_or((rest, ""), |(enc, path)| (enc, path.trim())),
        _ => ("", rest.trim()),
    };
    let charset = if encoding.is_empty() {
        String::new()
    } else {
        format!(", but always read the file as UTF-8, not {encoding}")
    };
    let message = format!(
        "`<@` reads `{path}` with variables replaced in VS Code REST Client and httpYac; IntelliJ, ijhttp and relay \
send the line as body text. Write `< {path}`: all three replace variables in file bodies already{charset}"
    );
    found.push(
        DialectHint::RestClientFileBodyVariables,
        line.first(),
        line.last(),
        message,
    );
}

fn metadata(found: &mut Found<'_>, line: &Line<'_>) {
    let trimmed = line.trimmed();
    let body = trimmed
        .strip_prefix("//")
        .unwrap_or_else(|| trimmed.trim_start_matches('#'))
        .trim_start();
    let Some(tag) = body.strip_prefix('@') else {
        return;
    };
    let (word, rest) = tag
        .split_once(char::is_whitespace)
        .map_or((tag, ""), |(word, rest)| (word, rest.trim()));
    let Some((hint, message)) = metadata_hint(word, rest) else {
        return;
    };
    let start = line.start + (body.as_ptr() as usize - line.text.as_ptr() as usize);
    found.push(hint, start, line.last(), message);
}

fn metadata_hint(word: &str, rest: &str) -> Option<(DialectHint, String)> {
    let first = rest.split_whitespace().next().unwrap_or("name");
    let found = match word {
        "prompt" => (
            DialectHint::RestClientPrompt,
            format!(
                "VS Code REST Client asks for `{first}` before sending; IntelliJ, ijhttp and relay never prompt. \
Put `{first}` into `http-client.private.env.json`, or pass it to `ijhttp` and `relay run` with `-P {first}=…`"
            ),
        ),
        "note" => (
            DialectHint::RestClientNote,
            "VS Code REST Client asks for confirmation before sending; IntelliJ, ijhttp and relay send the request \
without asking (relay asks only before runs against a production environment)"
                .to_owned(),
        ),
        "ref" | "forceRef" => (
            DialectHint::HttpYacRef,
            format!(
                "httpYac sends `{first}` before this request; IntelliJ, ijhttp and relay do not. Place `{first}` \
earlier in the file order and store what you need with `client.global.set` in its response handler"
            ),
        ),
        "import" => (
            DialectHint::HttpYacImport,
            format!(
                "httpYac loads variables and requests from `{first}`; IntelliJ, ijhttp and relay ignore the line. \
Share variables through `http-client.env.json` instead"
            ),
        ),
        "loop" => (
            DialectHint::HttpYacLoop,
            "httpYac sends this request repeatedly; IntelliJ, ijhttp and relay send it once. Write one request per case"
                .to_owned(),
        ),
        "no-reject-unauthorized" => (
            DialectHint::HttpYacNoRejectUnauthorized,
            "httpYac skips certificate verification; IntelliJ, ijhttp and relay still verify. IntelliJ and ijhttp \
accept `\"SSLConfiguration\": {\"verifyHostCertificate\": false}` in the environment of the private env file; relay \
always verifies certificates"
                .to_owned(),
        ),
        "disabled" => (
            DialectHint::HttpYacDisabled,
            "httpYac skips this request; it is still sent by IntelliJ, ijhttp and relay. Comment it out or move it to \
another file"
                .to_owned(),
        ),
        "title" => (
            DialectHint::HttpYacMetadata,
            format!(
                "`@title` is httpYac metadata; IntelliJ, ijhttp and relay read the line as a comment. Name the \
request with `### {rest}` instead"
            ),
        ),
        _ if HTTPYAC_METADATA.contains(&word) => (
            DialectHint::HttpYacMetadata,
            format!(
                "`@{word}` is httpYac metadata; IntelliJ, ijhttp and relay read the line as a comment and ignore it"
            ),
        ),
        _ => return None,
    };
    Some(found)
}

/// Every source line with the kind of the segment it belongs to, handler code left out.
fn lines(parsed: &ParsedFile) -> impl Iterator<Item = Line<'_>> {
    parsed
        .segments
        .iter()
        .filter(|segment| {
            !matches!(
                segment.kind,
                SegmentKind::PreRequestHandler | SegmentKind::ResponseHandler
            )
        })
        .flat_map(move |segment| {
            let base = segment.span.start.offset;
            let text = parsed.segment_text(segment);
            text.split_inclusive('\n').scan(base, move |offset, raw| {
                let start = *offset;
                *offset += raw.len();
                let text = raw.trim_end_matches(['\n', '\r']);
                Some(Line {
                    start,
                    text,
                    kind: segment.kind,
                })
            })
        })
}
