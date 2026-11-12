//! Signals inside `{{…}}` references: REST Client system and request
//! variables, httpYac prompts, expressions and named response references.

use std::collections::BTreeSet;

use super::{Blocks, DialectHint, Found, inside};
use crate::syntax::{HandlerKind, ParsedFile};

const SET_GLOBAL: &str = "client.global.set(";

/// Characters that cannot appear in a variable name or `JSONPath` without brackets.
const EXPRESSION: &[char] = &[
    '(', ')', '+', '*', '?', ':', '=', '!', '<', '>', '|', '&', ';', ',',
];

pub(super) fn scan(parsed: &ParsedFile, blocks: &Blocks, found: &mut Found<'_>) {
    let names = Names::of(parsed);
    for reference in parsed.variable_refs() {
        if inside(blocks, reference.span.start.offset) {
            continue;
        }
        if let Some((hint, message)) = classify(&reference.name, &names) {
            found.push(
                hint,
                reference.span.start.offset,
                reference.span.end.offset,
                message,
            );
        }
    }
}

/// Request names, in-place variables and globals that handlers set, for response references.
struct Names {
    requests: BTreeSet<String>,
    defined: BTreeSet<String>,
}

impl Names {
    fn of(parsed: &ParsedFile) -> Self {
        let requests = parsed
            .requests
            .iter()
            .filter_map(|request| request.name.as_ref())
            .map(|name| name.value.clone())
            .collect();
        let mut defined: BTreeSet<String> = parsed
            .variables
            .iter()
            .map(|var| var.name.value.clone())
            .collect();
        let handlers = parsed
            .requests
            .iter()
            .flat_map(|r| r.pre_request_handlers.iter().chain(&r.response_handlers));
        for handler in handlers {
            if let HandlerKind::Script { code } = &handler.kind {
                defined.extend(set_globals(&code.value));
            }
        }
        Self { requests, defined }
    }
}

fn classify(name: &str, names: &Names) -> Option<(DialectHint, String)> {
    if name.starts_with('$') {
        return system(name);
    }
    if let Some(inner) = name.strip_prefix('%') {
        let inner = inner.trim();
        return Some((
            DialectHint::RestClientPercentEncodedVariable,
            format!(
                "VS Code REST Client percent-encodes `{{{{%{inner}}}}}`; IntelliJ and ijhttp send it literally and relay \
reports it missing. Use `{{{{{inner}}}}}`: the URL is encoded when sent, in the path only spaces, so store reserved \
characters such as `&` already encoded"
            ),
        ));
    }
    if let Some(found) = request_variable(name) {
        return Some(found);
    }
    if !name.contains('[') && (name.contains(EXPRESSION) || name.contains(char::is_whitespace)) {
        return Some((
            DialectHint::HttpYacExpression,
            format!(
                "httpYac evaluates `{name}` as JavaScript; IntelliJ and ijhttp send it literally and relay reports it \
missing. Compute it in a pre-request handler, `< {{% request.variables.set(\"value\", …); %}}`, and use `{{{{value}}}}`"
            ),
        ));
    }
    response_reference(name, names)
}

/// REST Client system variables; `IntelliJ` ones such as `$uuid` or `$random.integer()` pass.
fn system(name: &str) -> Option<(DialectHint, String)> {
    let (head, args) = name
        .split_once(char::is_whitespace)
        .map_or((name, ""), |(head, args)| (head, args.trim()));
    let unknown = "IntelliJ and ijhttp do not know it and relay reports it unsupported";
    let found = match head {
        "$guid" => (
            DialectHint::RestClientGuid,
            format!(
                "`{{{{$guid}}}}` is VS Code REST Client syntax; {unknown}. Use `{{{{$uuid}}}}` or `{{{{$random.uuid}}}}`, \
which all three generate"
            ),
        ),
        "$processEnv" => {
            let var = args.trim_start_matches('%');
            (
                DialectHint::RestClientProcessEnv,
                format!(
                    "`$processEnv` is VS Code REST Client syntax; {unknown}. Use `{{{{$env.{var}}}}}`; relay reads it \
only when the workspace trust allows it (`--allow-env {var}`)"
                ),
            )
        }
        "$dotenv" => {
            let var = args.trim_start_matches('%');
            (
                DialectHint::RestClientDotenv,
                format!(
                    "`$dotenv` reads a `.env` file in VS Code REST Client and httpYac; IntelliJ, ijhttp and relay do \
not read `.env` files. Move `{var}` into `http-client.private.env.json` and use `{{{{{var}}}}}`"
                ),
            )
        }
        "$datetime" | "$localDatetime" => (DialectHint::RestClientDatetime, datetime(head, args)),
        "$randomInt" if !args.is_empty() => {
            (DialectHint::RestClientRandomIntRange, random_int(args))
        }
        "$timestamp" if !args.is_empty() => (
            DialectHint::RestClientTimestampOffset,
            format!(
                "A `$timestamp` offset is VS Code REST Client syntax; {unknown}. `{{{{$timestamp}}}}` without offset \
is portable; for an offset, compute the value in a pre-request handler with `request.variables.set`"
            ),
        ),
        "$aadToken" | "$oidcAccessToken" => (
            DialectHint::RestClientAadToken,
            format!(
                "`{head}` is VS Code REST Client syntax; {unknown}. Configure OAuth 2.0 under `Security.Auth` in the \
env file and use `{{{{$auth.token(\"<id>\")}}}}`; relay supports the Client Credentials and Password grants"
            ),
        ),
        "$input" | "$password" | "$pick" | "$multipick" => (
            DialectHint::HttpYacPromptVariable,
            format!(
                "httpYac asks for this value (`{head}`) when sending; IntelliJ, ijhttp and relay never prompt. Put the value into \
`http-client.private.env.json`, or pass it to `ijhttp` and `relay run` with `-P name=value`"
            ),
        ),
        _ => return None,
    };
    Some(found)
}

fn datetime(head: &str, args: &str) -> String {
    let unknown = "IntelliJ and ijhttp do not know it and relay reports it unsupported";
    if head == "$datetime" && args == "iso8601" {
        return format!(
            "`{{{{$datetime iso8601}}}}` is VS Code REST Client syntax; {unknown}. Use `{{{{$isoTimestamp}}}}`, the \
current UTC time in ISO 8601"
        );
    }
    format!(
        "`{head}` is VS Code REST Client syntax; {unknown}. There is no built-in equivalent: compute the value in a \
pre-request handler with `request.variables.set` (`{{{{$isoTimestamp}}}}` gives the current UTC time)"
    )
}

fn random_int(args: &str) -> String {
    let unknown = "IntelliJ and ijhttp do not know it and relay reports it unsupported";
    let bounds: Vec<_> = args.split_whitespace().collect();
    let equivalent = match bounds.as_slice() {
        [from, to] if from.parse::<i64>().is_ok() && to.parse::<i64>().is_ok() => {
            format!("`{{{{$random.integer({from}, {to})}}}}`")
        }
        _ => "`{{$random.integer(from, to)}}`".to_owned(),
    };
    format!(
        "`$randomInt` with bounds is VS Code REST Client syntax; {unknown}. IntelliJ and ijhttp take {equivalent} \
(upper bound exclusive); relay supports only `{{{{$randomInt}}}}` (0 to 999) so far"
    )
}

/// `{{login.response.body.$.token}}` and the other request variable forms.
fn request_variable(name: &str) -> Option<(DialectHint, String)> {
    let mut parts = name.splitn(4, '.');
    let request = parts.next()?;
    let side = parts.next()?;
    let part = parts.next()?;
    let path = parts.next().unwrap_or("*");
    let valid_request = !request.is_empty()
        && request
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !valid_request || !matches!(side, "response" | "request") {
        return None;
    }
    let value = match (side, part) {
        ("response", "body") => body_expression(path),
        ("response", "headers") => format!("response.headers.valueOf(\"{path}\")"),
        ("request", "body" | "headers") => "…".to_owned(),
        _ => return None,
    };
    let global = global_name(path);
    Some((
        DialectHint::RestClientRequestVariable,
        format!(
            "`{{{{{name}}}}}` reads `{request}` the way VS Code REST Client does; IntelliJ and ijhttp send it literally \
and relay reports it missing. Store the value in the response handler of `{request}`: \
`> {{% client.global.set(\"{global}\", {value}); %}}`, then use `{{{{{global}}}}}`"
        ),
    ))
}

/// `response.body.a.b` for a simple `$.a.b`, else the whole body.
fn body_expression(path: &str) -> String {
    let simple = path.strip_prefix("$.").filter(|rest| {
        rest.split('.').all(|key| {
            !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    });
    simple.map_or_else(
        || "response.body".to_owned(),
        |rest| format!("response.body.{rest}"),
    )
}

/// The last plain key of a path, `value` when there is none.
fn global_name(path: &str) -> String {
    path.rsplit(['.', '[', ']', '$', '*', '/', '@'])
        .find(|key| !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or("value")
        .to_owned()
}

/// `{{login.token}}` where `login` is a request name of the file and nothing else defines it.
fn response_reference(name: &str, names: &Names) -> Option<(DialectHint, String)> {
    let root = name.split(['.', '[']).next()?;
    if !names.requests.contains(root) || names.defined.contains(root) {
        return None;
    }
    let path = name[root.len()..].trim_start_matches('.');
    let value = if path.is_empty() {
        "response.body".to_owned()
    } else {
        format!("response.body.{path}")
    };
    let global = global_name(path);
    Some((
        DialectHint::HttpYacResponseReference,
        format!(
            "httpYac fills `{{{{{name}}}}}` from the response of `{root}`; IntelliJ and ijhttp send it literally and \
relay reports it missing. Store the value in the response handler of `{root}`: \
`> {{% client.global.set(\"{global}\", {value}); %}}`, then use `{{{{{global}}}}}`"
        ),
    ))
}

/// Names in `client.global.set("name"`, `('name'` or `` (`name` ``.
fn set_globals(code: &str) -> Vec<String> {
    code.match_indices(SET_GLOBAL)
        .filter_map(|(idx, _)| {
            let rest = code[idx + SET_GLOBAL.len()..].trim_start();
            let quote = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\'' | '`'))?;
            let rest = &rest[1..];
            rest.find(quote).map(|end| rest[..end].to_owned())
        })
        .collect()
}
