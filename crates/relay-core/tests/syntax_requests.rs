mod common;

use common::{error_kinds, only_request, parse, slice, warning_kinds};
use relay_core::{Protocol, RequestStatus};

#[test]
fn empty_file_has_no_requests() {
    let parsed = parse("");
    assert!(parsed.requests.is_empty());
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn comment_only_file_has_no_requests() {
    let parsed = parse("# just a note\n// another\n\n");
    assert!(parsed.requests.is_empty());
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn request_line_with_method_url_and_version() {
    let parsed = parse("POST https://example.test/items HTTP/1.1\n");
    let request = only_request(&parsed);
    assert_eq!(request.method.value, "POST");
    assert!(!request.method_implicit);
    assert_eq!(request.url.text, "https://example.test/items");
    assert_eq!(
        request.http_version.as_ref().map(|v| v.value.as_str()),
        Some("HTTP/1.1")
    );
    assert_eq!(request.protocol, Protocol::Http);
    assert_eq!(request.status, RequestStatus::Ready);
}

#[test]
fn short_form_get_with_plain_url() {
    let parsed = parse("https://example.test/ping\n");
    let request = only_request(&parsed);
    assert_eq!(request.method.value, "GET");
    assert!(request.method_implicit);
    assert_eq!(request.url.text, "https://example.test/ping");
}

#[test]
fn short_form_get_starting_with_variable() {
    let parsed = parse("{{host}}/ping");
    let request = only_request(&parsed);
    assert!(request.method_implicit);
    assert_eq!(request.url.text, "{{host}}/ping");
}

#[test]
fn indented_lines_continue_the_url() {
    let text =
        "GET https://example.test/api\n    /items\n    ?page=1\n    &size=10 HTTP/2\nAccept: */*\n";
    let parsed = parse(text);
    let request = only_request(&parsed);
    assert_eq!(
        request.url.text,
        "https://example.test/api/items?page=1&size=10"
    );
    assert_eq!(
        request.http_version.as_ref().map(|v| v.value.as_str()),
        Some("HTTP/2")
    );
    assert_eq!(request.headers.len(), 1);
}

#[test]
fn method_without_url_is_an_error() {
    let parsed = parse("GET\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.missing_url"]);
}

#[test]
fn separators_split_requests_and_carry_titles() {
    let text = "### First call\nGET https://a.test\n\n###\nGET https://b.test\n### Third\nGET https://c.test\n";
    let parsed = parse(text);
    let titles: Vec<_> = parsed
        .requests
        .iter()
        .map(|r| r.title.as_ref().map(|t| t.value.clone()))
        .collect();
    assert_eq!(
        titles,
        vec![Some("First call".into()), None, Some("Third".into())]
    );
    let urls: Vec<_> = parsed
        .requests
        .iter()
        .map(|r| r.url.text.as_str())
        .collect();
    assert_eq!(
        urls,
        vec!["https://a.test", "https://b.test", "https://c.test"]
    );
}

#[test]
fn name_forms_are_recognised() {
    let text = "# @name first\nGET https://a.test\n###\n# @name = second\nGET https://b.test\n###\n// @name third\nGET https://c.test\n###\n# @name=fourth\nGET https://d.test\n";
    let parsed = parse(text);
    let names: Vec<_> = parsed
        .requests
        .iter()
        .map(|r| r.name.as_ref().map(|n| n.value.clone()))
        .collect();
    assert_eq!(
        names,
        vec![
            Some("first".into()),
            Some("second".into()),
            Some("third".into()),
            Some("fourth".into())
        ]
    );
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn explicit_name_wins_over_title_for_the_key() {
    let parsed = parse("### Login flow\n# @name login\nPOST https://a.test/login\n");
    let request = only_request(&parsed);
    assert_eq!(request.key, "login");
    assert_eq!(
        request.title.as_ref().map(|t| t.value.as_str()),
        Some("Login flow")
    );
}

#[test]
fn title_is_the_key_without_explicit_name() {
    let parsed = parse("### Health check\nGET https://a.test/health\n");
    assert_eq!(only_request(&parsed).key, "Health check");
}

#[test]
fn unnamed_requests_are_addressed_by_position() {
    let parsed = parse(
        "GET https://a.test\n###\n# @name named\nGET https://b.test\n###\nGET https://c.test\n",
    );
    let keys: Vec<_> = parsed.requests.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, vec!["#1", "named", "#3"]);
    let positions: Vec<_> = parsed.requests.iter().map(|r| r.position).collect();
    assert_eq!(positions, vec![1, 2, 3]);
}

#[test]
fn duplicate_names_get_their_position_appended() {
    let parsed = parse(
        "# @name item\nGET https://a.test\n###\n# @name other\nGET https://b.test\n###\n# @name item\nGET https://c.test\n",
    );
    let keys: Vec<_> = parsed.requests.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, vec!["item#1", "other", "item#2"]);
}

#[test]
fn duplicate_titles_count_among_duplicates_only() {
    let parsed = parse(
        "GET https://a.test\n### Duplicate title\nGET https://b.test\n### Duplicate title\nGET https://c.test\n",
    );
    let keys: Vec<_> = parsed.requests.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, vec!["#1", "Duplicate title#1", "Duplicate title#2"]);
}

#[test]
fn comment_only_blocks_do_not_take_a_position() {
    let parsed = parse("# header comment\n###\nGET https://a.test\n");
    assert_eq!(only_request(&parsed).key, "#1");
}

#[test]
fn block_without_request_line_is_an_error() {
    let parsed = parse("###\n# @no-log\n###\nGET https://a.test\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.missing_request_line"]);
    assert_eq!(only_request(&parsed).status, RequestStatus::Ready);
}

#[test]
fn unsupported_protocols_are_parsed_and_marked() {
    let text = "WEBSOCKET ws://a.test/socket\n###\nGRAPHQL https://a.test/graphql\n\nquery { items }\n###\nGRPC a.test:443/pkg.Service/Method\n";
    let parsed = parse(text);
    let protocols: Vec<_> = parsed.requests.iter().map(|r| r.protocol).collect();
    assert_eq!(
        protocols,
        vec![Protocol::WebSocket, Protocol::GraphQl, Protocol::Grpc]
    );
    assert!(
        parsed
            .requests
            .iter()
            .all(|r| r.status == RequestStatus::Unsupported)
    );
    assert_eq!(
        warning_kinds(&parsed),
        vec!["parse.unsupported_protocol"; 3]
    );
    assert!(error_kinds(&parsed).is_empty());
}

#[test]
fn request_span_covers_the_block() {
    let text = "### A\nGET https://a.test\n\n### B\nGET https://b.test\n";
    let parsed = parse(text);
    assert_eq!(
        slice(text, parsed.requests[0].span),
        "### A\nGET https://a.test\n\n"
    );
    assert_eq!(
        slice(text, parsed.requests[1].span),
        "### B\nGET https://b.test\n"
    );
}

#[test]
fn a_leading_byte_order_mark_is_not_part_of_the_first_line() {
    let parsed = parse("\u{FEFF}GET http://x/\n");
    let request = only_request(&parsed);
    assert_eq!(request.method.value, "GET");
    assert_eq!(request.url.text, "http://x/");
    assert!(error_kinds(&parsed).is_empty());

    let parsed = parse("\u{FEFF}### Title\nGET http://x/\n");
    let request = only_request(&parsed);
    assert_eq!(
        request.title.as_ref().map(|t| t.value.as_str()),
        Some("Title")
    );
}
