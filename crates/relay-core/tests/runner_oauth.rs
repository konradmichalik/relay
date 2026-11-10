//! `{{$auth.token("id")}}` is acquired before the request is resolved and masked like a secret.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::{CheckStatus, to_json};
use support::{run, start_echo, write};

const AUTHORIZED: &str = "GET {{host}}/echo\nAuthorization: Bearer {{$auth.token(\"api\")}}\n\n> {%\n  client.test(\"sent\", () => client.assert(response.body.headers.authorization[0] === \"Bearer t-mock\", \"header\"));\n%}\n";

#[tokio::test]
async fn mock_tokens_reach_the_server_and_stay_out_of_the_report() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", AUTHORIZED);
    let mut options = support::options(temp.path(), &host);
    let env = write(
        temp.path(),
        "http-client.env.json",
        &format!(
            r#"{{"local": {{"host": "{host}", "Security": {{"Auth": {{"api": {{"Type": "Mock", "Token": "t-mock"}}}}}}}}}}"#
        ),
    );
    options.public_env_file = Some(env);

    let summary = run(options, &[file]).await.expect("run");

    let result = &summary.results[0];
    assert_eq!(result.error, None);
    assert_eq!(result.checks.len(), 1);
    assert_eq!(result.checks[0].status, CheckStatus::Passed);
    let json = to_json(&summary).to_string();
    assert!(!json.contains("t-mock"), "{json}");
}
