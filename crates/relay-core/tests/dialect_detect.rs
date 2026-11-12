mod common;

use std::fs;
use std::path::Path;

use common::{parse, slice};
use relay_core::dialect::{Dialect, DialectReport, analyze};
use relay_core::{Diagnostic, Severity};

fn report(text: &str) -> DialectReport {
    analyze(&parse(text))
}

fn fixture(name: &str) -> DialectReport {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/dialects")
        .join(name);
    let text = fs::read_to_string(&path).expect("fixture");
    analyze(&relay_core::parse_file(&path, &text))
}

fn codes(report: &DialectReport) -> Vec<&'static str> {
    report.hints.iter().map(|d| d.kind.code()).collect()
}

/// The single hint of `text`, with the source it points at.
fn single(text: &str) -> (Diagnostic, String) {
    let report = report(text);
    assert_eq!(report.hints.len(), 1, "{:#?}", report.hints);
    let hint = report.hints[0].clone();
    let at = slice(text, hint.span).to_owned();
    (hint, at)
}

fn assert_hint(text: &str, code: &str, severity: Severity, at: &str, mentions: &str) {
    let (hint, found) = single(text);
    assert_eq!(hint.kind.code(), code);
    assert_eq!(hint.severity, severity, "{code}");
    assert_eq!(found, at, "{code}");
    assert!(
        hint.message.contains(mentions),
        "{code}: {:?} lacks {mentions:?}",
        hint.message
    );
}

#[test]
fn jetbrains_files_have_no_hints() {
    let report = fixture("jetbrains.http");

    assert_eq!(report.dialect, Dialect::JetBrains);
    assert!(report.hints.is_empty(), "{:#?}", report.hints);
}

#[test]
fn every_fixture_outside_dialects_reads_as_jetbrains() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    for dir in ["project", "docs"] {
        for entry in fs::read_dir(root.join(dir)).expect("dir").flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "http") {
                let text = fs::read_to_string(&path).expect("fixture");
                let report = analyze(&relay_core::parse_file(&path, &text));
                assert_eq!(report.dialect, Dialect::JetBrains, "{}", path.display());
                assert!(report.hints.is_empty(), "{}", path.display());
            }
        }
    }
}

#[test]
fn rest_client_fixture_is_detected() {
    let report = fixture("rest-client.http");

    assert_eq!(report.dialect, Dialect::RestClient);
    assert!(codes(&report).contains(&"dialect.rest_client.request_variable"));
}

#[test]
fn httpyac_fixture_is_detected() {
    let report = fixture("httpyac.http");

    assert_eq!(report.dialect, Dialect::HttpYac);
    assert!(codes(&report).contains(&"dialect.httpyac.assertion"));
}

#[test]
fn mixed_fixture_is_detected() {
    assert_eq!(fixture("mixed.http").dialect, Dialect::Mixed);
}

#[test]
fn shared_system_variables_alone_read_as_rest_client() {
    assert_eq!(
        report("GET http://h/{{$guid}}\n").dialect,
        Dialect::RestClient
    );
}

#[test]
fn hints_are_never_errors_and_come_in_source_order() {
    for name in ["rest-client.http", "httpyac.http", "mixed.http"] {
        let report = fixture(name);
        assert!(
            report.hints.iter().all(|d| d.severity != Severity::Error),
            "{name}"
        );
        let offsets: Vec<_> = report.hints.iter().map(|d| d.span.start.offset).collect();
        let mut sorted = offsets.clone();
        sorted.sort_unstable();
        assert_eq!(offsets, sorted, "{name}");
    }
}

#[test]
fn evidence_lists_the_lines_of_the_signals() {
    let report = report("GET http://h/a\n\n###\nGET http://h/{{$guid}}\n");

    assert_eq!(report.evidence_lines(), vec![4]);
}

#[test]
fn handler_code_is_not_scanned() {
    let text = "GET http://h/a\n\n> {%\n  const x = \"{{$guid}}\";\n  // ?? status\n%}\n";

    assert!(report(text).hints.is_empty());
}

#[test]
fn request_variable() {
    assert_hint(
        "# @name login\nGET http://h/a\n\n###\nGET http://h/b\nAuthorization: Bearer {{login.response.body.$.token}}\n",
        "dialect.rest_client.request_variable",
        Severity::Hint,
        "{{login.response.body.$.token}}",
        "client.global.set",
    );
}

#[test]
fn guid() {
    assert_hint(
        "GET http://h/{{$guid}}\n",
        "dialect.rest_client.guid",
        Severity::Hint,
        "{{$guid}}",
        "{{$uuid}}",
    );
}

#[test]
fn process_env() {
    assert_hint(
        "GET http://h/{{$processEnv USER_NAME}}\n",
        "dialect.rest_client.process_env",
        Severity::Hint,
        "{{$processEnv USER_NAME}}",
        "{{$env.USER_NAME}}",
    );
}

#[test]
fn dotenv() {
    assert_hint(
        "GET http://h/{{$dotenv API_KEY}}\n",
        "dialect.rest_client.dotenv",
        Severity::Hint,
        "{{$dotenv API_KEY}}",
        "http-client.private.env.json",
    );
}

#[test]
fn datetime_iso_maps_to_iso_timestamp() {
    assert_hint(
        "GET http://h/?at={{$datetime iso8601}}\n",
        "dialect.rest_client.datetime",
        Severity::Hint,
        "{{$datetime iso8601}}",
        "{{$isoTimestamp}}",
    );
}

#[test]
fn local_datetime() {
    assert_hint(
        "GET http://h/?at={{$localDatetime rfc1123}}\n",
        "dialect.rest_client.datetime",
        Severity::Hint,
        "{{$localDatetime rfc1123}}",
        "request.variables.set",
    );
}

#[test]
fn random_int_range() {
    assert_hint(
        "GET http://h/?n={{$randomInt 5 200}}\n",
        "dialect.rest_client.random_int_range",
        Severity::Hint,
        "{{$randomInt 5 200}}",
        "{{$random.integer(5, 200)}}",
    );
}

#[test]
fn timestamp_offset() {
    assert_hint(
        "GET http://h/?t={{$timestamp -1 d}}\n",
        "dialect.rest_client.timestamp_offset",
        Severity::Hint,
        "{{$timestamp -1 d}}",
        "{{$timestamp}}",
    );
}

#[test]
fn aad_token() {
    assert_hint(
        "GET http://h/\nAuthorization: {{$aadToken}}\n",
        "dialect.rest_client.aad_token",
        Severity::Hint,
        "{{$aadToken}}",
        "$auth.token",
    );
}

#[test]
fn prompt() {
    assert_hint(
        "# @prompt otp Your one-time password\nGET http://h/?otp={{otp}}\n",
        "dialect.rest_client.prompt",
        Severity::Hint,
        "@prompt otp Your one-time password",
        "-P otp=",
    );
}

#[test]
fn note() {
    assert_hint(
        "# @note\nDELETE http://h/a\n",
        "dialect.rest_client.note",
        Severity::Hint,
        "@note",
        "without asking",
    );
}

#[test]
fn percent_encoded_variable() {
    assert_hint(
        "@q = a b\nGET http://h/{{%q}}\n",
        "dialect.rest_client.percent_encoded_variable",
        Severity::Hint,
        "{{%q}}",
        "{{q}}",
    );
}

#[test]
fn graphql_header() {
    assert_hint(
        "POST http://h/graphql\nX-REQUEST-TYPE: GraphQL\n\nquery { a }\n",
        "dialect.rest_client.graphql_header",
        Severity::Warning,
        "X-REQUEST-TYPE: GraphQL",
        "GRAPHQL",
    );
}

#[test]
fn file_body_with_variables() {
    assert_hint(
        "POST http://h/\nContent-Type: application/xml\n\n<@latin1 ./a.xml\n",
        "dialect.rest_client.file_body_variables",
        Severity::Warning,
        "<@latin1 ./a.xml",
        "< ./a.xml",
    );
}

#[test]
fn script_block_before_the_request() {
    assert_hint(
        "{{\n  exports.x = 1;\n}}\nGET http://h/{{x}}\n",
        "dialect.httpyac.script_block",
        Severity::Warning,
        "{{\n  exports.x = 1;\n}}",
        "< {%",
    );
}

#[test]
fn script_block_after_the_response() {
    let text = "GET http://h/\n\n{{@response\n  console.info(1);\n}}\n";
    let (hint, at) = single(text);

    assert_eq!(hint.kind.code(), "dialect.httpyac.script_block");
    assert_eq!(at, "{{@response\n  console.info(1);\n}}");
}

#[test]
fn assertion() {
    assert_hint(
        "GET http://h/\n\n?? status == 200\n",
        "dialect.httpyac.assertion",
        Severity::Warning,
        "?? status == 200",
        "client.test",
    );
}

#[test]
fn consecutive_assertions_are_one_hint() {
    let (_, at) = single("GET http://h/\n\n?? status == 200\n?? body id isNumber\n");

    assert_eq!(at, "?? status == 200\n?? body id isNumber");
}

#[test]
fn expression() {
    assert_hint(
        "GET http://h/{{ Math.floor(1.5) }}\n",
        "dialect.httpyac.expression",
        Severity::Hint,
        "{{ Math.floor(1.5) }}",
        "request.variables.set",
    );
}

#[test]
fn json_path_names_are_not_expressions() {
    assert!(
        report("GET http://h/{{a['x y']}}/{{b[0].c}}\n")
            .hints
            .is_empty()
    );
}

#[test]
fn response_reference() {
    assert_hint(
        "# @name login\nGET http://h/a\n\n###\nGET http://h/{{login.token}}\n",
        "dialect.httpyac.response_reference",
        Severity::Hint,
        "{{login.token}}",
        "client.global.set",
    );
}

#[test]
fn a_global_with_the_request_name_is_not_a_response_reference() {
    let text = "# @name login\nGET http://h/a\n\n> {% client.global.set(\"login\", {token: 1}); %}\n\n###\nGET http://h/{{login.token}}\n";

    assert!(report(text).hints.is_empty());
}

#[test]
fn prompt_variable() {
    assert_hint(
        "GET http://h/?u={{$input Username}}\n",
        "dialect.httpyac.prompt_variable",
        Severity::Hint,
        "{{$input Username}}",
        "-P",
    );
}

#[test]
fn reference() {
    assert_hint(
        "# @ref login\nGET http://h/\n",
        "dialect.httpyac.ref",
        Severity::Warning,
        "@ref login",
        "file order",
    );
}

#[test]
fn import() {
    assert_hint(
        "# @import ./shared.http\nGET http://h/\n",
        "dialect.httpyac.import",
        Severity::Warning,
        "@import ./shared.http",
        "http-client.env.json",
    );
}

#[test]
fn loop_metadata() {
    assert_hint(
        "# @loop for 3\nGET http://h/\n",
        "dialect.httpyac.loop",
        Severity::Warning,
        "@loop for 3",
        "once",
    );
}

#[test]
fn no_reject_unauthorized() {
    assert_hint(
        "# @no-reject-unauthorized\nGET https://h/\n",
        "dialect.httpyac.no_reject_unauthorized",
        Severity::Warning,
        "@no-reject-unauthorized",
        "verifyHostCertificate",
    );
}

#[test]
fn disabled() {
    assert_hint(
        "# @disabled\nGET http://h/\n",
        "dialect.httpyac.disabled",
        Severity::Warning,
        "@disabled",
        "sent",
    );
}

#[test]
fn other_metadata() {
    assert_hint(
        "# @sleep 500\nGET http://h/\n",
        "dialect.httpyac.metadata",
        Severity::Hint,
        "@sleep 500",
        "comment",
    );
}

#[test]
fn title_points_to_the_separator() {
    assert_hint(
        "# @title Books\nGET http://h/\n",
        "dialect.httpyac.metadata",
        Severity::Hint,
        "@title Books",
        "### Books",
    );
}

#[test]
fn graphql_body() {
    assert_hint(
        "POST http://h/graphql\nContent-Type: application/json\n\nquery Books {\n  books { id }\n}\n",
        "dialect.httpyac.graphql_body",
        Severity::Warning,
        "query Books {",
        "GRAPHQL",
    );
}

#[test]
fn graphql_requests_are_not_flagged() {
    assert!(
        report("GRAPHQL http://h/graphql\n\nquery Books { id }\n")
            .hints
            .is_empty()
    );
}

#[test]
fn jetbrains_directives_and_dynamic_variables_are_not_flagged() {
    let text = "# @name a\n# @no-redirect\n# @no-log\n# @timeout 5\n// @no-cookie-jar\nGET http://h/{{$uuid}}/{{$random.uuid}}/{{$timestamp}}/{{$isoTimestamp}}/{{$randomInt}}/{{$random.integer(1, 5)}}\n";

    assert!(report(text).hints.is_empty(), "{:#?}", report(text).hints);
}
