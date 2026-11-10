#[path = "resolve_support/mod.rs"]
mod support;

use relay_core::env::{EnvVariable, ValueSource, Visibility};
use serde_json::json;
use support::{Workspace, error_codes, url};

fn sent(line: &str) -> String {
    let ws = Workspace::new();
    url(&ws.parse(&format!("GET {line}\n")), &ws.ctx())
}

fn sent_raw(line: &str) -> String {
    let ws = Workspace::new();
    url(
        &ws.parse(&format!("# @no-auto-encoding\nGET {line}\n")),
        &ws.ctx(),
    )
}

fn rejected(prefix: &str, line: &str) -> Vec<&'static str> {
    let ws = Workspace::new();
    error_codes(&ws.parse(&format!("{prefix}GET {line}\n")), &ws.ctx())
}

#[test]
fn missing_scheme_defaults_to_http() {
    assert_eq!(sent("localhost:8799/a?b=1"), "http://localhost:8799/a?b=1");
    assert_eq!(sent("https://h/x"), "https://h/x");
    assert_eq!(sent("/onlypath"), "http://onlypath/");
}

#[test]
fn a_path_only_url_takes_the_host_header() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET /hh?w=1\nHost: {{h}}\n");
    let mut ctx = ws.ctx();
    ctx.env.public.insert(
        "h".to_owned(),
        EnvVariable {
            value: json!("localhost:8799"),
            source: ValueSource {
                file: "e.json".into(),
                environment: "dev".to_owned(),
                visibility: Visibility::Public,
            },
        },
    );

    assert_eq!(url(&parsed, &ctx), "http://localhost:8799/hh?w=1");
}

#[test]
fn an_empty_path_becomes_a_slash() {
    assert_eq!(sent("http://h:1"), "http://h:1/");
    assert_eq!(sent("http://h?a=1"), "http://h/?a=1");
}

#[test]
fn default_path_encoding_only_touches_spaces_and_non_ascii() {
    assert_eq!(
        sent("http://h/a b/ä/%20/%41/+:@;=!$'()*,~&/end"),
        "http://h/a%20b/%C3%A4/%20/%41/+:@;=!$'()*,~&/end"
    );
}

#[test]
fn characters_ijhttp_rejects_in_the_path_are_invalid() {
    for ch in [
        "|", "[", "]", "\"", "<", ">", "^", "`", "\\", "}", "%", "%zz",
    ] {
        assert_eq!(
            rejected("", &format!("http://h/x{ch}y")),
            vec!["resolve.invalid_url"],
            "{ch}"
        );
    }
}

#[test]
fn default_query_encoding_follows_java_url_encoder() {
    assert_eq!(
        sent("http://h/q?sp=a b&u=ä&p=|&e=%20&A=%41&pl=+&c=:@;,~&x=!$'()*&br=[]\"<>^`\\}&q=?/"),
        "http://h/q?sp=a+b&u=%C3%A4&p=%7C&e=+&A=A&pl=%2B&c=%3A%40%3B%2C%7E\
         &x=%21%24%27%28%29*&br=%5B%5D%22%3C%3E%5E%60%5C%7D&q=%3F%2F"
    );
}

#[test]
fn query_keys_values_and_separators() {
    assert_eq!(sent("http://h/?k=x=y&k%3D2=v"), "http://h/?k=x%3Dy&k%3D2=v");
    assert_eq!(
        sent("http://h/?empty=&flag&a=%26"),
        "http://h/?empty&flag&a=%26"
    );
    assert_eq!(sent("http://h/?a=1#frag x"), "http://h/?a=1%23frag+x");
    assert_eq!(sent("http://h/e3?"), "http://h/e3");
    assert_eq!(sent("http://h/?a=1&&b=2&"), "http://h/?a=1&b=2");
}

#[test]
fn an_invalid_percent_escape_in_the_query_is_rejected() {
    assert_eq!(
        rejected("", "http://h/?p=100%"),
        vec!["resolve.invalid_url"]
    );
}

#[test]
fn substituted_values_are_encoded_too() {
    let ws = Workspace::new();
    let parsed = ws.parse("@s = x y&z\n\nGET http://h/{{s}}?q={{s}}\n");

    assert_eq!(url(&parsed, &ws.ctx()), "http://h/x%20y&z?q=x+y&z");
}

#[test]
fn no_auto_encoding_sends_the_target_as_written() {
    assert_eq!(
        sent_raw("http://h/x%20y/+:@?k=x+y&e=%20&b=[]&q=a=b&&"),
        "http://h/x%20y/+:@?k=x+y&e=%20&b=[]&q=a=b&&"
    );
    assert_eq!(sent_raw("http://h/ä?u=ä"), "http://h/%C3%A4?u=%C3%A4");
    assert_eq!(sent_raw("http://h/e2?a=1#frag"), "http://h/e2?a=1");
}

#[test]
fn no_auto_encoding_still_rejects_characters_ijhttp_rejects() {
    let raw = "# @no-auto-encoding\n";
    for target in [
        "http://h/a b",
        "http://h/?a=b c",
        "http://h/?a=|",
        "http://h/[x]",
    ] {
        assert_eq!(
            rejected(raw, target),
            vec!["resolve.invalid_url"],
            "{target}"
        );
    }
}

#[test]
fn url_errors_do_not_echo_resolved_values() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/?t={{token}}\n");
    let mut ctx = ws.ctx();
    ctx.cli_private_variables
        .insert("token".to_owned(), "s3cr%et".to_owned());
    let request = parsed.requests.last().expect("request");

    let diagnostics = relay_core::resolve::resolve(&parsed, request, &ctx).expect_err("bad escape");

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].kind.code(), "resolve.invalid_url");
    assert!(
        diagnostics[0].message.contains("escape"),
        "{}",
        diagnostics[0].message
    );
    assert!(
        !diagnostics[0].message.contains("s3cr"),
        "{}",
        diagnostics[0].message
    );
}
