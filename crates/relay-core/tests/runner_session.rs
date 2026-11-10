//! Cookies and `client.global.headers` carry over from one request to the next, across files.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::{CheckStatus, RunSummary};
use support::{options, run, start_echo, write};

fn assert_all_passed(summary: &RunSummary) {
    for result in &summary.results {
        assert_eq!(result.error, None, "{}: {result:#?}", result.id);
        assert!(!result.checks.is_empty(), "{} has no checks", result.id);
        for check in &result.checks {
            assert_eq!(
                check.status,
                CheckStatus::Passed,
                "{} / {}: {:?}",
                result.id,
                check.name,
                check.message
            );
        }
    }
}

const SETS_COOKIES: &str = "\
### Login
GET {{host}}/login?__header=Set-Cookie:sess%3Dabc%3B%20Path%3D/

> {% client.test(\"no cookie yet\", () => client.assert(response.body.headers.cookie === undefined)); %}

### Skipped
# @no-cookie-jar
GET {{host}}/echo?__header=Set-Cookie:nojar%3D1%3B%20Path%3D/

> {% client.test(\"still sent\", () => client.assert(response.body.headers.cookie[0] === \"sess=abc\")); %}
";

const READS_COOKIES: &str = "\
### Next file
GET {{host}}/echo

> {% client.test(\"jar carried over\", () => client.assert(response.body.headers.cookie[0] === \"sess=abc\", JSON.stringify(response.body.headers.cookie))); %}
";

#[tokio::test]
async fn cookies_reach_the_next_file_and_no_cookie_jar_does_not_store() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(temp.path(), "a.http", SETS_COOKIES);
    let second = write(temp.path(), "b.http", READS_COOKIES);

    let summary = run(options(temp.path(), &host), &[first, second])
        .await
        .expect("run");

    assert_all_passed(&summary);
}

const SETS_HEADERS: &str = "\
### Set
GET {{host}}/echo

> {%
  client.global.headers.set(\"X-Global\", \"g1\");
  client.global.headers.set(\"X-Both\", \"global\");
  client.global.headers.set(\"X-Env\", request.environment.get(\"host\"));
%}

### Own header wins
GET {{host}}/echo
x-both: local

> {%
  client.test(\"own wins\", () => client.assert(JSON.stringify(response.body.headers[\"x-both\"]) === '[\"local\"]'));
  client.test(\"global added\", () => client.assert(response.body.headers[\"x-global\"][0] === \"g1\"));
%}
";

const READS_HEADERS: &str = "\
### Next file
GET {{host}}/echo

> {%
  client.test(\"carried over\", () => client.assert(response.body.headers[\"x-both\"][0] === \"global\"));
  client.test(\"env value\", () => client.assert(response.body.headers[\"x-env\"][0].startsWith(\"http://127.0.0.1:\")));
  client.global.headers.clear(\"X-Global\");
%}

### Cleared
GET {{host}}/echo

> {% client.test(\"cleared\", () => client.assert(response.body.headers[\"x-global\"] === undefined)); %}
";

#[tokio::test]
async fn global_headers_apply_to_later_requests_unless_the_request_sets_them() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(temp.path(), "a.http", SETS_HEADERS);
    let second = write(temp.path(), "b.http", READS_HEADERS);

    let summary = run(options(temp.path(), &host), &[first, second])
        .await
        .expect("run");

    assert_eq!(summary.results[0].checks, Vec::new());
    let rest = RunSummary {
        results: summary.results[1..].to_vec(),
        ..summary
    };
    assert_all_passed(&rest);
}
