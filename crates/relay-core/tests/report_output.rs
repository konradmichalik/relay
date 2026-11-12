use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use relay_core::report::{
    Check, CheckStatus, RequestInfo, RequestResult, ResponseInfo, ResultError, ResultWarning,
    RunSummary, ScriptLog, ScriptPhase, exit_code, to_json, to_junit,
};

fn passed(name: &str) -> Check {
    Check {
        name: name.to_owned(),
        status: CheckStatus::Passed,
        message: None,
        line: None,
    }
}

fn result(id: &str) -> RequestResult {
    RequestResult {
        id: id.to_owned(),
        file: PathBuf::from("api/books.http"),
        line: 3,
        name: Some("List books".to_owned()),
        request: Some(RequestInfo {
            method: "GET".to_owned(),
            url: "http://localhost:8787/books?a=<b>".to_owned(),
        }),
        response: Some(ResponseInfo {
            status: 200,
            duration: Duration::from_millis(12),
            size_bytes: 61,
        }),
        checks: vec![passed("status is 200")],
        globals_set: vec![],
        warnings: vec![],
        error: None,
        exchange: None,
        schema: None,
        logs: vec![],
    }
}

fn summary(results: Vec<RequestResult>) -> RunSummary {
    RunSummary {
        tool_version: "0.1.0".to_owned(),
        started_at: UNIX_EPOCH + Duration::from_secs(1_794_301_200),
        duration: Duration::from_millis(2410),
        environment: Some("local".to_owned()),
        workspace: PathBuf::from("/tmp/ws"),
        results,
        cancelled: false,
        not_run: 0,
    }
}

fn failed_check() -> Check {
    Check {
        name: "created".to_owned(),
        status: CheckStatus::Failed,
        message: Some("expected 201 & got <403>".to_owned()),
        line: Some(12),
    }
}

fn error(kind: &str) -> ResultError {
    ResultError {
        kind: kind.to_owned(),
        message: "boom".to_owned(),
        location: None,
        phase: None,
        script_location: None,
    }
}

#[test]
fn exit_code_is_zero_when_everything_passed() {
    assert_eq!(exit_code(&summary(vec![result("a#1")])), 0);
}

#[test]
fn exit_code_is_one_for_a_failed_check() {
    let mut failing = result("a#1");
    failing.checks.push(failed_check());

    assert_eq!(exit_code(&summary(vec![failing])), 1);
}

#[test]
fn script_errors_count_as_failed_checks() {
    let mut failing = result("a#1");
    failing.error = Some(error("script.exception"));

    assert_eq!(exit_code(&summary(vec![failing])), 1);
}

#[test]
fn exit_code_prefers_parse_over_transport_over_check() {
    let mut check = result("a#1");
    check.checks.push(failed_check());
    let mut transport = result("a#2");
    transport.error = Some(error("transport.refused"));
    let mut parse = result("a#3");
    parse.error = Some(error("resolve.missing_variable"));

    assert_eq!(
        exit_code(&summary(vec![check.clone(), transport.clone()])),
        2
    );
    assert_eq!(exit_code(&summary(vec![check, transport, parse])), 3);
}

#[test]
fn json_report_carries_schema_version_counts_and_results() {
    let mut failing = result("api/books.http#2");
    failing.checks.push(failed_check());
    let json = to_json(&summary(vec![result("api/books.http#1"), failing]));

    assert_eq!(json["schemaVersion"], 1);
    assert_eq!(json["tool"]["name"], "relay");
    assert_eq!(json["run"]["startedAt"], "2026-11-10T09:00:00Z");
    assert_eq!(json["run"]["durationMs"], 2410);
    assert_eq!(json["run"]["status"], "failed");
    assert_eq!(json["run"]["exitCode"], 1);
    assert_eq!(json["run"]["counts"]["requests"], 2);
    assert_eq!(json["run"]["counts"]["passed"], 1);
    assert_eq!(json["run"]["counts"]["failed"], 1);
    assert_eq!(json["results"][1]["checks"][1]["status"], "failed");
    assert_eq!(json["results"][1]["checks"][1]["line"], 12);
    assert_eq!(json["results"][0]["response"]["durationMs"], 12);
}

#[test]
fn json_report_counts_errors_separately() {
    let mut broken = result("a#1");
    broken.response = None;
    broken.error = Some(error("transport.refused"));
    let json = to_json(&summary(vec![broken]));

    assert_eq!(json["run"]["counts"]["errors"], 1);
    assert_eq!(json["run"]["counts"]["failed"], 0);
    assert_eq!(json["results"][0]["error"]["kind"], "transport.refused");
    assert_eq!(json["results"][0]["response"], serde_json::Value::Null);
}

#[test]
fn junit_report_escapes_text_and_marks_failures() {
    let mut failing = result("api/books.http#2");
    failing.checks.push(failed_check());
    let xml = to_junit(&summary(vec![result("api/books.http#1"), failing]));

    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
    assert!(xml.contains("<testsuites name=\"relay\" tests=\"5\" failures=\"1\" errors=\"0\""));
    assert!(xml.contains("<testsuite name=\"api/books.http\""));
    assert!(xml.contains("classname=\"api/books.http#2\" name=\"created\""));
    assert!(xml.contains("<failure message=\"expected 201 &amp; got &lt;403&gt;\"/>"));
}

#[test]
fn junit_report_turns_request_errors_into_error_elements() {
    let mut broken = result("api/books.http#1");
    broken.checks.clear();
    broken.error = Some(error("transport.refused"));
    let xml = to_junit(&summary(vec![broken]));

    assert!(xml.contains("errors=\"1\""));
    assert!(xml.contains(
        "name=\"Response\" time=\"0.012\">\n      <error type=\"transport.refused\" message=\"boom\"/>"
    ));
}

#[test]
fn junit_report_has_a_response_testcase_for_every_request() {
    let mut unchecked = result("api/books.http#2");
    unchecked.checks.clear();
    let mut throwing = result("api/books.http#3");
    throwing.error = Some(error("script.exception"));
    let xml = to_junit(&summary(vec![
        result("api/books.http#1"),
        unchecked,
        throwing,
    ]));

    for id in ["#1", "#2", "#3"] {
        assert!(
            xml.contains(&format!(
                "classname=\"api/books.http{id}\" name=\"Response\" time=\"0.012\"/>"
            )),
            "{id}: {xml}"
        );
    }
    assert!(
        xml.contains("tests=\"6\" failures=\"1\" errors=\"0\""),
        "{xml}"
    );
}

#[test]
fn json_report_lists_warnings_without_changing_the_outcome() {
    let mut warned = result("api/books.http#1");
    warned.warnings.push(ResultWarning {
        kind: "resolve.missing_variable".to_owned(),
        message: "variable `nope` is not defined".to_owned(),
        line: 2,
    });
    let json = to_json(&summary(vec![warned, result("api/books.http#2")]));

    let warning = &json["results"][0]["warnings"][0];
    assert_eq!(warning["kind"], "resolve.missing_variable");
    assert_eq!(warning["message"], "variable `nope` is not defined");
    assert_eq!(warning["line"], 2);
    assert_eq!(json["results"][1]["warnings"], serde_json::json!([]));
    assert_eq!(json["run"]["exitCode"], 0);
    assert_eq!(json["run"]["counts"]["passed"], 2);
}

#[test]
fn json_report_lists_handler_logs_with_their_handler() {
    let mut logged = result("api/books.http#1");
    logged.logs = vec![
        ScriptLog {
            handler: ScriptPhase::PreRequest,
            message: "signing".to_owned(),
        },
        ScriptLog {
            handler: ScriptPhase::Response,
            message: "status 200".to_owned(),
        },
    ];
    let json = to_json(&summary(vec![logged, result("api/books.http#2")]));

    assert_eq!(
        json["results"][0]["logs"],
        serde_json::json!([
            { "handler": "preRequest", "message": "signing" },
            { "handler": "response", "message": "status 200" },
        ])
    );
    assert_eq!(json["results"][1]["logs"], serde_json::json!([]));
}

#[test]
fn junit_report_skips_the_response_of_a_request_its_pre_request_handler_stopped() {
    let mut stopped = result("api/books.http#1");
    stopped.request = None;
    stopped.response = None;
    stopped.checks.clear();
    stopped.error = Some(error("script.exception"));
    let xml = to_junit(&summary(vec![stopped, result("api/books.http#2")]));

    assert!(
        xml.contains(
            "name=\"Response\" time=\"0.000\">\n      <skipped message=\"not sent: the pre-request handler failed\"/>"
        ),
        "{xml}"
    );
    assert!(
        xml.contains("<failure type=\"script.exception\" message=\"boom\"/>"),
        "{xml}"
    );
    assert!(
        xml.contains("tests=\"4\" failures=\"1\" errors=\"0\" skipped=\"1\""),
        "{xml}"
    );
}
