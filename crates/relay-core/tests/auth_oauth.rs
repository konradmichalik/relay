//! OAuth 2.0 (`$auth.token`, `$auth.idToken`) against the echo server as token endpoint.

#[path = "auth_support/mod.rs"]
mod support;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use relay_core::auth::TokenCache;
use relay_core::engine::Engine as _;
use relay_core::resolve::{VariableSource, resolve};
use serde_json::Value;
use support::{answer, codes, engine, header, recorded, setup, start_echo};

const TOKEN_ANSWER: &str = r#"{"access_token":"t-1","expires_in":3600,"token_type":"Bearer"}"#;

fn oauth(addr: &str, extra: &str) -> String {
    format!(
        r#"{{"host": "http://{addr}", "Security": {{"Auth": {{"api": {{
            "Type": "OAuth2",
            "Grant Type": "Client Credentials",
            "Token URL": "http://{addr}/token{}",
            "Client ID": "my-client",
            "Client Secret": "{{{{clientSecret}}}}",
            "Scope": "read"{extra}
        }}}}}}}}"#,
        answer(TOKEN_ANSWER)
    )
}

const PRIVATE: &str = r#"{"clientSecret": "s3cret-value"}"#;

const API: &str = "GET {{host}}/data\nAuthorization: Bearer {{$auth.token(\"api\")}}\n";

fn pairs(text: &str) -> Vec<&str> {
    text.split('&').collect()
}

fn header_values(recorded: &Value, name: &str) -> Vec<String> {
    recorded["headers"][name]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn client_credentials_token_reaches_the_request() {
    let addr = start_echo().await;
    let mut s = setup(&oauth(&addr, ""), PRIVATE, API);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert_eq!(header(&resolved, "authorization"), Some("Bearer t-1"));
    assert_eq!(
        resolved.variables[1].source,
        VariableSource::Auth {
            id: "api".to_owned()
        }
    );
    let response = engine().send(&resolved.request).await.expect("sent");
    let echo: Value = serde_json::from_slice(&response.body).expect("json");
    assert_eq!(echo["headers"]["authorization"][0], "Bearer t-1");
}

#[tokio::test]
async fn client_credentials_default_to_basic_authentication() {
    let addr = start_echo().await;
    let mut s = setup(&oauth(&addr, ""), PRIVATE, API);
    s.prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    let runs = recorded(&addr).await;
    assert_eq!(runs.len(), 1);
    let token = &runs[0];
    assert_eq!(token["method"], "POST");
    assert_eq!(token["path"], "/token");
    let basic = format!("Basic {}", STANDARD.encode("my-client:s3cret-value"));
    assert_eq!(header_values(token, "authorization"), vec![basic]);
    assert_eq!(
        header_values(token, "content-type"),
        vec!["application/x-www-form-urlencoded".to_owned()]
    );
    let body = token["bodyText"].as_str().expect("body");
    assert_eq!(
        pairs(body),
        vec!["grant_type=client_credentials", "scope=read"]
    );
}

#[tokio::test]
async fn client_credentials_in_body() {
    let addr = start_echo().await;
    let extra = r#", "Client Credentials": "in body""#;
    let mut s = setup(&oauth(&addr, extra), PRIVATE, API);
    s.prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    let token = &recorded(&addr).await[0];
    assert!(header_values(token, "authorization").is_empty());
    let body = token["bodyText"].as_str().expect("body");
    assert_eq!(
        pairs(body),
        vec![
            "grant_type=client_credentials",
            "scope=read",
            "client_id=my-client",
            "client_secret=s3cret-value"
        ]
    );
}

#[tokio::test]
async fn password_grant_and_custom_parameters() {
    let addr = start_echo().await;
    let public = oauth(
        &addr,
        r#", "Username": "jane doe", "Password": "{{password}}",
        "Custom Request Parameters": {
            "audience": {"Value": "https://aud.example/", "Use": "In Token Request"},
            "resource": ["r1", "r2"],
            "prompt": {"Value": "login", "Use": "In Auth Request"},
            "plain": "p"
        },
        "Custom Request Headers": {"X-Tenant": "t1", "X-Auth-Only": {"Value": "no", "Use": "In Auth Request"}}"#,
    )
    .replace("Client Credentials\"", "Password\"");
    let private = r#"{"clientSecret": "s3cret-value", "password": "pa ss&word"}"#;
    let mut s = setup(&public, private, API);
    s.prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    let token = &recorded(&addr).await[0];
    let body = token["bodyText"].as_str().expect("body");
    assert_eq!(
        pairs(body),
        vec![
            "grant_type=password",
            "username=jane+doe",
            "password=pa+ss%26word",
            "scope=read",
            "audience=https%3A%2F%2Faud.example%2F",
            "resource=r1",
            "resource=r2",
            "plain=p"
        ]
    );
    assert_eq!(header_values(token, "x-tenant"), vec!["t1".to_owned()]);
    assert!(header_values(token, "x-auth-only").is_empty());
}

#[tokio::test]
async fn tokens_are_cached_per_run_until_they_expire() {
    let addr = start_echo().await;
    let http = format!("{API}\n###\n{API}");
    let mut s = setup(&oauth(&addr, ""), PRIVATE, &http);
    let mut cache = TokenCache::new();
    s.prepare_and_resolve(&mut cache, 0).await.expect("first");
    s.prepare_and_resolve(&mut cache, 1).await.expect("second");
    assert_eq!(recorded(&addr).await.len(), 1);

    let expired = oauth(&addr, "").replace("3600", "0");
    let addr2 = start_echo().await;
    let expired = expired.replace(&addr, &addr2);
    let mut s = setup(&expired, PRIVATE, &http);
    let mut cache = TokenCache::new();
    s.prepare_and_resolve(&mut cache, 0).await.expect("first");
    s.prepare_and_resolve(&mut cache, 1).await.expect("second");
    assert_eq!(recorded(&addr2).await.len(), 2);
}

#[tokio::test]
async fn tokens_and_auth_secrets_are_secret() {
    let addr = start_echo().await;
    let public = oauth(&addr, "").replace("t-1", "long-token-value");
    let mut s = setup(&public, PRIVATE, API);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert!(resolved.secrets.contains(&"long-token-value".to_owned()));
}

#[tokio::test]
async fn in_place_variables_can_carry_the_token() {
    let addr = start_echo().await;
    let http =
        "@bearer = Bearer {{$auth.token(\"api\")}}\nGET {{host}}/data\nAuthorization: {{bearer}}\n";
    let mut s = setup(&oauth(&addr, ""), PRIVATE, http);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert_eq!(header(&resolved, "authorization"), Some("Bearer t-1"));
}

#[tokio::test]
async fn id_tokens_from_the_token_response() {
    let addr = start_echo().await;
    let public = oauth(&addr, "").replace(
        &answer(TOKEN_ANSWER),
        &answer(r#"{"access_token":"t-1","id_token":"id-1"}"#),
    );
    let http = "GET {{host}}/data\nX-Id: {{$auth.idToken(\"api\")}}\n";
    let mut s = setup(&public, PRIVATE, http);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert_eq!(header(&resolved, "x-id"), Some("id-1"));
}

#[tokio::test]
async fn mock_tokens_need_no_network() {
    let public = r#"{"Security": {"Auth": {"m": {"Type": "Mock", "Token": "{{mockToken}}", "ID Token": "mock-id"}}}}"#;
    let http = "GET http://127.0.0.1:9/x\nA: {{$auth.token('m')}}\nB: {{$auth.idToken(\"m\")}}\n";
    let mut s = setup(public, r#"{"mockToken": "mock-access"}"#, http);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert_eq!(header(&resolved, "a"), Some("mock-access"));
    assert_eq!(header(&resolved, "b"), Some("mock-id"));
}

#[tokio::test]
async fn use_id_token_makes_token_return_the_id_token() {
    let public = r#"{"Security": {"Auth": {"m": {"Type": "Mock", "Token": "mock-access", "ID Token": "mock-id", "Use ID Token": true}}}}"#;
    let http = "GET http://127.0.0.1:9/x\nA: {{$auth.token(\"m\")}}\n";
    let mut s = setup(public, "{}", http);
    let resolved = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect("resolves");

    assert_eq!(header(&resolved, "a"), Some("mock-id"));
}

#[tokio::test]
async fn unknown_auth_ids_fail() {
    let http = "GET http://127.0.0.1:9/x\nA: {{$auth.token(\"nope\")}}\n";
    let mut s = setup("{}", "{}", http);
    let errors = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.unknown_auth"]);
    assert!(errors[0].message.contains("nope"), "{}", errors[0].message);
}

#[tokio::test]
async fn interactive_grants_are_not_supported() {
    for grant in ["Authorization Code", "Device Authorization", "Implicit"] {
        let public = format!(
            r#"{{"Security": {{"Auth": {{"a": {{"Type": "OAuth2", "Grant Type": "{grant}"}}}}}}}}"#
        );
        let http = "GET http://127.0.0.1:9/x\nA: {{$auth.token(\"a\")}}\n";
        let mut s = setup(&public, "{}", http);
        let errors = s
            .prepare_and_resolve(&mut TokenCache::new(), 0)
            .await
            .expect_err("fails");

        assert_eq!(codes(&errors), vec!["resolve.unsupported_auth_grant"]);
        assert!(errors[0].message.contains(grant), "{}", errors[0].message);
    }
}

#[tokio::test]
async fn token_endpoint_errors_name_the_status_but_not_the_secret() {
    let addr = start_echo().await;
    let public = oauth(&addr, "").replace(
        &answer(TOKEN_ANSWER),
        &format!(
            "{}&__status=401",
            answer(r#"{"error":"invalid_client","error_description":"bad s3cret-value"}"#)
        ),
    );
    let mut s = setup(&public, PRIVATE, API);
    let errors = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.auth_failed"]);
    let message = &errors[0].message;
    assert!(message.contains("401"), "{message}");
    assert!(message.contains("invalid_client"), "{message}");
    assert!(!message.contains("s3cret-value"), "{message}");
}

#[tokio::test]
async fn responses_without_access_token_fail() {
    let addr = start_echo().await;
    let public = oauth(&addr, "").replace(&answer(TOKEN_ANSWER), &answer(r#"{"x":1}"#));
    let mut s = setup(&public, PRIVATE, API);
    let errors = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.auth_failed"]);
}

#[tokio::test]
async fn unreachable_token_endpoints_fail() {
    let public = r#"{"Security": {"Auth": {"api": {"Type": "OAuth2", "Grant Type": "Client Credentials",
        "Token URL": "http://127.0.0.1:9/token", "Client ID": "c", "Client Secret": "s3cret-value"}}}}"#;
    let mut s = setup(
        public,
        "{}",
        API.replace("{{host}}", "http://127.0.0.1:9").as_str(),
    );
    let errors = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.auth_failed"]);
}

#[tokio::test]
async fn missing_variables_in_the_auth_config_fail() {
    let addr = start_echo().await;
    let mut s = setup(&oauth(&addr, ""), "{}", API);
    let errors = s
        .prepare_and_resolve(&mut TokenCache::new(), 0)
        .await
        .expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.missing_variable"]);
    assert!(errors[0].message.contains("api"), "{}", errors[0].message);
}

#[test]
fn resolving_without_acquiring_fails() {
    let public = r#"{"Security": {"Auth": {"m": {"Type": "Mock", "Token": "mock-access"}}}}"#;
    let http = "GET http://127.0.0.1:9/x\nA: {{$auth.token(\"m\")}}\n";
    let s = setup(public, "{}", http);
    let errors = resolve(&s.parsed, &s.parsed.requests[0], &s.ctx).expect_err("fails");

    assert_eq!(codes(&errors), vec!["resolve.auth_failed"]);
}
