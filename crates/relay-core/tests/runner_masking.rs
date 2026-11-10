//! Private values (private env file, `-P`, `$env.*`) are masked in run results.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::RunSummary;
use relay_core::runner::RunOptions;
use support::{run, start_echo, write};

async fn run_one(http: &str, configure: impl FnOnce(&mut RunOptions)) -> RunSummary {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", http);
    let mut options = support::options(temp.path(), &host);
    options
        .cli_private_variables
        .insert("token".to_owned(), "SUPERSECRET".to_owned());
    options
        .cli_variables
        .insert("visible".to_owned(), "PUBLICVALUE".to_owned());
    configure(&mut options);
    run(options, &[file]).await.expect("run")
}

fn url(summary: &RunSummary) -> &str {
    &summary.results[0].request.as_ref().expect("request").url
}

#[tokio::test]
async fn private_cli_values_are_masked_in_the_url() {
    let summary = run_one("GET {{host}}/a?token={{token}}&v={{visible}}\n", |_| {}).await;

    assert!(
        url(&summary).ends_with("/a?token=***&v=PUBLICVALUE"),
        "{}",
        url(&summary)
    );
}

#[tokio::test]
async fn show_secrets_keeps_the_values() {
    let summary = run_one("GET {{host}}/a?token={{token}}\n", |options| {
        options.show_secrets = true;
    })
    .await;

    assert!(
        url(&summary).ends_with("/a?token=SUPERSECRET"),
        "{}",
        url(&summary)
    );
}

#[tokio::test]
async fn private_values_inside_in_place_variables_are_masked() {
    let summary = run_one(
        "@auth = Bearer-{{token}}\nGET {{host}}/a?h={{auth}}\n",
        |_| {},
    )
    .await;

    assert!(
        url(&summary).ends_with("/a?h=Bearer-***"),
        "{}",
        url(&summary)
    );
}

#[tokio::test]
async fn encoded_private_values_are_masked() {
    let summary = run_one("GET {{host}}/a b/{{token}}?q={{token}}\n", |options| {
        options
            .cli_private_variables
            .insert("token".to_owned(), "two words".to_owned());
    })
    .await;

    assert!(
        url(&summary).ends_with("/a%20b/***?q=***"),
        "{}",
        url(&summary)
    );
}

#[tokio::test]
async fn private_env_file_values_are_masked_in_check_messages() {
    let http = "GET {{host}}/a?token={{token}}\n\n> {%\n  client.test(\"t\", () => client.assert(false, \"got \" + response.body.target));\n%}\n";
    let summary = run_one(http, |options| {
        options.cli_private_variables.clear();
        let dir = options.workspace_root.clone();
        options.private_env_file = Some(write(
            &dir,
            "http-client.private.env.json",
            r#"{"local": {"token": "FILEPRIVATE"}}"#,
        ));
    })
    .await;

    let result = &summary.results[0];
    assert!(url(&summary).ends_with("/a?token=***"), "{}", url(&summary));
    let message = result.checks[0].message.as_deref().expect("message");
    assert!(!message.contains("FILEPRIVATE"), "{message}");
    assert!(message.contains("***"), "{message}");
}

#[tokio::test]
async fn values_shorter_than_four_characters_are_not_masked() {
    let summary = run_one("GET {{host}}/a?token={{token}}\n", |options| {
        options
            .cli_private_variables
            .insert("token".to_owned(), "abc".to_owned());
    })
    .await;

    assert!(url(&summary).ends_with("/a?token=abc"), "{}", url(&summary));
}
