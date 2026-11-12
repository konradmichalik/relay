//! Network flags of `relay run` and `relay send`: timeouts, redirect limit and proxy.

#[path = "support/mod.rs"]
mod support;

use std::process::Output;

use serde_json::Value;
use support::{Workspace, echo_host};

const REDIRECT: &str = "### Hop\nGET {{host}}/a?__status=302&__header=Location:/b\n";
const SLOW: &str = "### Slow\nGET {{host}}/slow?__delay=1000\n";
const PROXIED: &str = "### Via\nGET http://relay.invalid/via\n";

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("json: {}", stderr(out)))
}

fn run(ws: &Workspace, extra: &[&str]) -> Output {
    let mut args = vec!["run", "api.http", "--env", "local", "--json"];
    args.extend_from_slice(extra);
    ws.command(&args)
        .env_remove("HTTP_PROXY")
        .env_remove("http_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy")
        .output()
        .expect("relay runs")
}

#[test]
fn max_redirects_limits_the_redirects_of_every_request() {
    let ws = Workspace::new(REDIRECT);

    let limited = run(&ws, &["--max-redirects", "0"]);
    let default = run(&ws, &[]);

    assert_eq!(limited.status.code(), Some(2), "{}", stderr(&limited));
    assert_eq!(
        json(&limited)["results"][0]["error"]["kind"],
        "transport.too_many_redirects"
    );
    assert_eq!(default.status.code(), Some(0), "{}", stderr(&default));
}

#[test]
fn socket_timeout_takes_milliseconds_like_ijhttp() {
    let ws = Workspace::new(SLOW);

    let out = run(&ws, &["-t", "100"]);

    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert_eq!(
        json(&out)["results"][0]["error"]["kind"],
        "transport.timeout"
    );
}

#[test]
fn a_request_timeout_directive_wins_over_the_flag() {
    let ws = Workspace::new("### Slow\n# @timeout 5\nGET {{host}}/slow?__delay=300\n");

    let out = run(
        &ws,
        &["--socket-timeout", "100", "--connect-timeout", "100"],
    );

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn proxy_sends_every_request_through_the_given_proxy() {
    let ws = Workspace::new(PROXIED);

    // The echo server answers proxied requests too; `.invalid` never resolves.
    let out = run(&ws, &["--proxy", echo_host()]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn no_proxy_star_ignores_the_proxy_from_the_environment() {
    let ws = Workspace::new(REDIRECT);

    let out = ws
        .command(&[
            "run",
            "api.http",
            "--env",
            "local",
            "--json",
            "--no-proxy",
            "*",
        ])
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env_remove("http_proxy")
        .output()
        .expect("relay runs");

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn invalid_network_values_are_usage_errors() {
    let ws = Workspace::new(REDIRECT);
    for extra in [
        &["--connect-timeout", "abc"][..],
        &["--connect-timeout", "0"],
        &["-t", "-5"],
        &["--max-redirects", "-1"],
        &["--proxy", "socks5://user:secret@h:1"],
        &["--proxy", "http://"],
    ] {
        let out = run(&ws, extra);
        assert_eq!(out.status.code(), Some(64), "{extra:?}: {}", stderr(&out));
        assert!(!stderr(&out).contains("secret"), "{}", stderr(&out));
    }
}

#[test]
fn send_takes_the_same_network_flags() {
    let ws = Workspace::new(REDIRECT);

    let out = ws
        .command(&["send", "api.http", "--env", "local", "--max-redirects", "0"])
        .env_remove("HTTP_PROXY")
        .env_remove("http_proxy")
        .output()
        .expect("relay runs");

    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("transport.too_many_redirects"),
        "{}",
        stderr(&out)
    );
}
