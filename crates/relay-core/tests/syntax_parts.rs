mod common;

use std::time::Duration;

use common::{error_kinds, only_request, parse, slice, warning_kinds};
use relay_core::{BodyPart, DirectiveKind, HandlerKind, RequestStatus};

#[test]
fn directives_are_recorded_on_the_request() {
    let text = "# @no-redirect\n# @no-log\n// @no-cookie-jar\n# @no-auto-encoding\n# @timeout 5\n# @connection-timeout 250ms\nGET https://a.test\n";
    let parsed = parse(text);
    let kinds: Vec<_> = only_request(&parsed)
        .directives
        .iter()
        .map(|d| d.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        vec![
            DirectiveKind::NoRedirect,
            DirectiveKind::NoLog,
            DirectiveKind::NoCookieJar,
            DirectiveKind::NoAutoEncoding,
            DirectiveKind::Timeout(Duration::from_secs(5)),
            DirectiveKind::ConnectionTimeout(Duration::from_millis(250)),
        ]
    );
}

#[test]
fn timeout_units_are_understood() {
    let parsed = parse("# @timeout 2m\n# @connection-timeout 3s\nGET https://a.test\n");
    let kinds: Vec<_> = only_request(&parsed)
        .directives
        .iter()
        .map(|d| d.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        vec![
            DirectiveKind::Timeout(Duration::from_secs(120)),
            DirectiveKind::ConnectionTimeout(Duration::from_secs(3)),
        ]
    );
}

#[test]
fn invalid_timeout_disables_only_that_request() {
    let parsed = parse("# @timeout soon\nGET https://a.test\n###\nGET https://b.test\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.invalid_directive_value"]);
    assert_eq!(parsed.requests[0].status, RequestStatus::Invalid);
    assert_eq!(parsed.requests[1].status, RequestStatus::Ready);
}

#[test]
fn in_place_variables_are_file_level() {
    let parsed = parse("@host = https://a.test\n@token=abc {{suffix}}\n\n###\nGET {{host}}/x\n");
    let vars: Vec<_> = parsed
        .variables
        .iter()
        .map(|v| (v.name.value.as_str(), v.value.value.as_str()))
        .collect();
    assert_eq!(
        vars,
        vec![("host", "https://a.test"), ("token", "abc {{suffix}}")]
    );
    assert_eq!(parsed.variables[1].variables[0].name, "suffix");
    assert_eq!(parsed.requests.len(), 1);
}

#[test]
fn in_place_variable_without_equals_is_an_error() {
    let parsed = parse("@host https://a.test\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.invalid_variable"]);
}

#[test]
fn headers_until_blank_line() {
    let parsed = parse("GET https://a.test\nAccept: application/json\n# note\nX-Trace:abc\n\n");
    let headers: Vec<_> = only_request(&parsed)
        .headers
        .iter()
        .map(|h| (h.name.value.as_str(), h.value.value.as_str()))
        .collect();
    assert_eq!(
        headers,
        vec![("Accept", "application/json"), ("X-Trace", "abc")]
    );
    assert!(only_request(&parsed).body.is_none());
}

#[test]
fn header_without_colon_disables_only_its_block() {
    let parsed = parse("GET https://a.test\nAccept application/json\n###\nGET https://b.test\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.header_missing_colon"]);
    assert_eq!(parsed.requests[0].status, RequestStatus::Invalid);
    assert_eq!(parsed.requests[1].status, RequestStatus::Ready);
}

#[test]
fn body_runs_until_handler_without_trailing_blank_lines() {
    let text = "POST https://a.test\nContent-Type: application/json\n\n{\n  \"a\": 1\n}\n\n> {% client.log(1) %}\n";
    let parsed = parse(text);
    let body = only_request(&parsed).body.as_ref().expect("body");
    assert_eq!(slice(text, body.span), "{\n  \"a\": 1\n}");
    assert_eq!(only_request(&parsed).response_handlers.len(), 1);
}

#[test]
fn body_runs_until_next_separator() {
    let text = "POST https://a.test\n\nline one\n\nline two\n\n###\nGET https://b.test\n";
    let parsed = parse(text);
    let body = parsed.requests[0].body.as_ref().expect("body");
    assert_eq!(slice(text, body.span), "line one\n\nline two");
}

#[test]
fn body_from_file() {
    let parsed = parse("POST https://a.test\n\n< ./payload.json\n");
    let body = only_request(&parsed).body.as_ref().expect("body");
    assert_eq!(body.parts.len(), 1);
    match &body.parts[0] {
        BodyPart::File { path, .. } => assert_eq!(path.value, "./payload.json"),
        BodyPart::Inline { .. } => panic!("expected file part"),
    }
}

#[test]
fn xml_body_is_not_a_file_reference() {
    let parsed = parse("POST https://a.test\n\n<root>\n</root>\n");
    let body = only_request(&parsed).body.as_ref().expect("body");
    assert!(matches!(body.parts.as_slice(), [BodyPart::Inline { .. }]));
}

#[test]
fn multipart_body_records_boundary_and_parts() {
    let text = "POST https://a.test/upload\nContent-Type: multipart/form-data; boundary=\"WebBoundary\"\n\n--WebBoundary\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\n\n< ./a.txt\n--WebBoundary--\n";
    let parsed = parse(text);
    let body = only_request(&parsed).body.as_ref().expect("body");
    assert_eq!(body.multipart_boundary.as_deref(), Some("WebBoundary"));
    assert_eq!(body.parts.len(), 3);
    assert!(matches!(body.parts[1], BodyPart::File { .. }));
}

#[test]
fn multi_line_response_handler() {
    let text = "GET https://a.test\n\n> {%\n    client.test(\"ok\", () => {});\n%}\n";
    let parsed = parse(text);
    let handler = &only_request(&parsed).response_handlers[0];
    match &handler.kind {
        HandlerKind::Script { code } => {
            assert_eq!(code.value, "\n    client.test(\"ok\", () => {});\n");
        }
        HandlerKind::File { .. } => panic!("expected script"),
    }
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn file_response_handler() {
    let parsed = parse("GET https://a.test\n\n> ./checks.js\n");
    match &only_request(&parsed).response_handlers[0].kind {
        HandlerKind::File { path } => assert_eq!(path.value, "./checks.js"),
        HandlerKind::Script { .. } => panic!("expected file"),
    }
}

#[test]
fn handler_right_after_headers() {
    let parsed = parse("GET https://a.test\nAccept: */*\n> {% client.log(1) %}\n");
    assert_eq!(only_request(&parsed).response_handlers.len(), 1);
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn unclosed_handler_is_an_error() {
    let parsed = parse("GET https://a.test\n\n> {%\nclient.log(1);\n###\nGET https://b.test\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.unclosed_handler"]);
    assert_eq!(parsed.requests[0].status, RequestStatus::Invalid);
    assert_eq!(parsed.requests[1].status, RequestStatus::Ready);
}

#[test]
fn pre_request_handlers_are_stored_without_diagnostics() {
    let text = "< {%\n  request.variables.set(\"a\", \"1\");\n%}\nGET https://a.test\n###\n< ./setup.js\nGET https://b.test\n";
    let parsed = parse(text);
    assert_eq!(parsed.requests[0].pre_request_handlers.len(), 1);
    assert_eq!(parsed.requests[1].pre_request_handlers.len(), 1);
    assert!(warning_kinds(&parsed).is_empty());
    assert!(error_kinds(&parsed).is_empty());
}

#[test]
fn a_second_pre_request_handler_is_a_portability_warning() {
    let text = "< {% request.variables.set(\"a\", \"1\"); %}\n< ./setup.js\nGET https://a.test\n";
    let parsed = parse(text);
    assert_eq!(parsed.requests[0].pre_request_handlers.len(), 2);
    assert_eq!(
        warning_kinds(&parsed),
        vec!["parse.multiple_pre_request_handlers"]
    );
    assert_eq!(parsed.diagnostics[0].span.start.line, 2);
    assert_eq!(parsed.requests[0].status, RequestStatus::Ready);
}

#[test]
fn response_redirects() {
    let parsed = parse(
        "GET https://a.test\n\n> {% client.log(1) %}\n>> ./out.json\n###\nGET https://b.test\n\n>>! {{dir}}/out.json\n",
    );
    let first = parsed.requests[0]
        .response_redirect
        .as_ref()
        .expect("redirect");
    assert_eq!(first.path.value, "./out.json");
    assert!(!first.overwrite);
    let second = parsed.requests[1]
        .response_redirect
        .as_ref()
        .expect("redirect");
    assert_eq!(second.path.value, "{{dir}}/out.json");
    assert!(second.overwrite);
}

#[test]
fn content_after_handler_is_an_error() {
    let parsed = parse("GET https://a.test\n\n> {% client.log(1) %}\nstray\n");
    assert_eq!(error_kinds(&parsed), vec!["parse.unexpected_line"]);
}

#[test]
fn variable_references_carry_spans() {
    let text = "GET {{host}}/items/{{ id }}\nAuthorization: Bearer {{token}}\n\n{\"user\": \"{{user.name}}\"}\n";
    let parsed = parse(text);
    let request = only_request(&parsed);
    let url_vars: Vec<_> = request
        .url
        .variables
        .iter()
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(url_vars, vec!["host", "id"]);
    assert_eq!(slice(text, request.url.variables[1].span), "{{ id }}");
    assert_eq!(request.headers[0].variables[0].name, "token");
    let body = request.body.as_ref().expect("body");
    assert_eq!(body.variables[0].name, "user.name");
    assert_eq!(slice(text, body.variables[0].span), "{{user.name}}");
}

#[test]
fn unclosed_variable_reference_warns() {
    let parsed = parse("GET https://a.test/{{id\n");
    assert_eq!(warning_kinds(&parsed), vec!["parse.unclosed_variable"]);
}

#[test]
fn crlf_line_endings() {
    let text = "### A\r\nPOST https://a.test\r\nAccept: */*\r\n\r\n{}\r\n\r\n> {%\r\nclient.log(1);\r\n%}\r\n";
    let parsed = parse(text);
    let request = only_request(&parsed);
    assert_eq!(request.url.text, "https://a.test");
    assert_eq!(request.headers[0].value.value, "*/*");
    assert_eq!(slice(text, request.body.as_ref().expect("body").span), "{}");
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn spans_have_one_based_line_and_column() {
    let text = "# c\nGET https://a.test\nX-Ä: {{v}}\n";
    let parsed = parse(text);
    let var = &only_request(&parsed).headers[0].variables[0];
    assert_eq!((var.span.start.line, var.span.start.column), (3, 6));
    assert_eq!((var.span.end.line, var.span.end.column), (3, 11));
    let method = &only_request(&parsed).method;
    assert_eq!((method.span.start.line, method.span.start.column), (2, 1));
}

#[test]
fn round_trip_survives_odd_input() {
    for text in [
        "\n\n\n",
        "###",
        "### only title",
        "GET",
        "> {%",
        "  indented\n\tGET x\n",
        "GET https://a.test\r\n\r\n\r\n",
        "POST x\n\n<\n>\n>>\n>>!\n",
        "@\n@=\n# @name\n# @timeout\nGET x",
        "GET x\n\n> {% a %} trailing\n",
        "ünïcödé\r\n### ✓\r\nGET {{",
    ] {
        parse(text);
    }
}
