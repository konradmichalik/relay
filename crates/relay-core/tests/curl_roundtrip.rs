use std::path::Path;

use relay_core::curl::{parse_curl, to_curl, to_http};
use relay_core::exchange::{RequestOptions, ResolvedRequest};
use relay_core::resolve::{ResolveContext, resolve};
use relay_core::syntax::parse_file;

/// `.http` text back to a resolved request, as `relay send --as-curl` sees it.
fn resolve_block(http: &str) -> ResolvedRequest {
    let parsed = parse_file(Path::new("/tmp/imported.http"), http);
    let request = parsed.requests.first().expect("one request");
    let ctx = ResolveContext::new("/tmp".into());
    resolve(&parsed, request, &ctx)
        .unwrap_or_else(|errors| panic!("resolves: {errors:?}\n{http}"))
        .request
}

fn http_from_curl(command: &str) -> String {
    to_http(&parse_curl(command).unwrap_or_else(|e| panic!("parses {command}: {e}")))
}

#[test]
fn curl_to_http_to_curl_is_stable() {
    let commands = [
        "curl https://api.example.com/ping",
        "curl -X DELETE 'https://api.example.com/books/1?force=true' -H 'X-Trace: 1'",
        "curl https://api.example.com/login -u alice:pw -d 'user=alice&remember=1'",
        "curl -X PUT https://api.example.com/books/1 -H 'Content-Type: application/json' --data-raw '{\"title\":\"It'\\''s\"}'",
        "curl -G https://api.example.com/search -d q=dune -H 'Accept: application/json'",
        "curl --head https://api.example.com/",
        "curl -X GET https://api.example.com/odd -H 'Content-Type: text/plain' -d 'body on get'",
    ];
    for command in commands {
        let first = http_from_curl(command);
        let exported = to_curl(&resolve_block(&first));
        let second = http_from_curl(&exported);
        assert_eq!(first, second, "curl: {command}\nexported: {exported}");
        assert_eq!(
            to_curl(&resolve_block(&second)),
            exported,
            "export is a fixpoint"
        );
    }
}

#[test]
fn curl_export_quotes_for_the_shell() {
    let request = ResolvedRequest {
        method: "POST".to_owned(),
        url: "https://x.test/a?b=1&c=2".to_owned(),
        headers: vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("X-Quote".to_owned(), "it's".to_owned()),
        ],
        body: Some(b"{\"a\": \"it's\"}".to_vec()),
        options: RequestOptions::default(),
    };

    assert_eq!(
        to_curl(&request),
        "curl -L 'https://x.test/a?b=1&c=2' \\\n  \
         -H 'Content-Type: application/json' \\\n  \
         -H 'X-Quote: it'\\''s' \\\n  \
         --data-binary '{\"a\": \"it'\\''s\"}'\n"
    );
}

#[test]
fn curl_export_names_the_method_only_when_curl_would_pick_another() {
    let mut request = ResolvedRequest {
        method: "GET".to_owned(),
        url: "http://127.0.0.1:1/x".to_owned(),
        headers: Vec::new(),
        body: None,
        options: RequestOptions {
            follow_redirects: false,
            ..RequestOptions::default()
        },
    };
    assert_eq!(to_curl(&request), "curl 'http://127.0.0.1:1/x'\n");

    request.method = "DELETE".to_owned();
    assert_eq!(to_curl(&request), "curl -X DELETE 'http://127.0.0.1:1/x'\n");

    request.method = "POST".to_owned();
    request.body = Some(b"a".to_vec());
    assert_eq!(
        to_curl(&request),
        "curl 'http://127.0.0.1:1/x' \\\n  -H 'Content-Type:' \\\n  --data-binary 'a'\n"
    );
}

#[test]
fn curl_export_writes_binary_bodies_with_ansi_c_quoting() {
    let request = ResolvedRequest {
        method: "POST".to_owned(),
        url: "http://h/x".to_owned(),
        headers: Vec::new(),
        body: Some(vec![0xff, b'a', b'\'', b'\n']),
        options: RequestOptions {
            follow_redirects: false,
            ..RequestOptions::default()
        },
    };

    let exported = to_curl(&request);
    assert_eq!(
        exported,
        "curl 'http://h/x' \\\n  -H 'Content-Type:' \\\n  --data-binary $'\\xffa\\'\\n'\n"
    );
}

#[test]
fn basic_shorthand_is_exported_as_user_flag() {
    let request = ResolvedRequest {
        method: "GET".to_owned(),
        url: "http://h/x".to_owned(),
        headers: vec![("Authorization".to_owned(), "Basic alice pw".to_owned())],
        body: None,
        options: RequestOptions {
            follow_redirects: false,
            ..RequestOptions::default()
        },
    };

    assert_eq!(to_curl(&request), "curl 'http://h/x' \\\n  -u 'alice:pw'\n");
}
