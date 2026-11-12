//! Payloads of the wave 3 commands (variables, trust, settings, cURL), in the shape of
//! `app/src/lib/ipc/contract.ts`.

use std::path::Path;

use relay_core::env::{EnvLines, ValueSource, Visibility};
use relay_core::resolve::{self, Explanation};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct VariableQuery {
    pub path: String,
    pub text: String,
    pub offset: usize,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariableListQuery {
    /// The `.http` file whose folder starts the env file lookup; `None` for the workspace root.
    pub path: Option<String>,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VariableSourceKind {
    Inline,
    Global,
    PublicEnv,
    PrivateEnv,
    Dynamic,
    ProcessEnv,
    /// Set by one of the request's pre-request handlers, read from their text without running.
    PreRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariableSource {
    pub kind: VariableSourceKind,
    pub file: Option<String>,
    pub environment: Option<String>,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableInfo {
    pub name: String,
    pub value: Option<String>,
    pub masked: bool,
    pub source: Option<VariableSource>,
    pub overrides: Vec<VariableSource>,
    pub blocked_by_trust: bool,
}

impl VariableInfo {
    /// `file` is the `.http` file the explanation was made for; paths become relative to `root`.
    /// Env sources get the line of the top-level name from `lines`.
    pub fn new(explanation: Explanation, file: &Path, root: &Path, lines: &mut EnvLines) -> Self {
        let name = top_level(&explanation.name);
        let mut source = |s: &resolve::VariableSource| {
            VariableSource::new(s, file, root, |env| lines.line(env, name))
        };
        Self {
            source: explanation.source.as_ref().and_then(&mut source),
            overrides: explanation.overrides.iter().filter_map(source).collect(),
            name: explanation.name,
            value: explanation.value,
            masked: explanation.masked,
            blocked_by_trust: explanation.blocked_by_trust,
        }
    }
}

impl VariableSource {
    /// `None` for `-V`/`-P`, which only the CLI sets, and for once values, which only a send
    /// carries.
    fn new(
        source: &resolve::VariableSource,
        file: &Path,
        root: &Path,
        env_line: impl FnOnce(&ValueSource) -> Option<usize>,
    ) -> Option<Self> {
        let plain = |kind| Self {
            kind,
            file: None,
            environment: None,
            line: None,
        };
        Some(match source {
            resolve::VariableSource::InPlace { span } => Self {
                file: Some(relative(file, root)),
                line: Some(span.start.line),
                ..plain(VariableSourceKind::Inline)
            },
            resolve::VariableSource::Env(value) => Self {
                file: Some(relative(&value.file, root)),
                environment: Some(value.environment.clone()),
                line: env_line(value),
                ..plain(match value.visibility {
                    Visibility::Public => VariableSourceKind::PublicEnv,
                    Visibility::Private => VariableSourceKind::PrivateEnv,
                })
            },
            resolve::VariableSource::Global => plain(VariableSourceKind::Global),
            resolve::VariableSource::Dynamic | resolve::VariableSource::Auth { .. } => {
                plain(VariableSourceKind::Dynamic)
            }
            resolve::VariableSource::OsEnv => plain(VariableSourceKind::ProcessEnv),
            resolve::VariableSource::Request => plain(VariableSourceKind::PreRequest),
            resolve::VariableSource::Cli
            | resolve::VariableSource::CliPrivate
            | resolve::VariableSource::Once => return None,
        })
    }
}

/// `user` for `user.id`, `$.user[0]` and `user`: env files key their values by it.
fn top_level(name: &str) -> &str {
    let name = name.strip_prefix("$.").unwrap_or(name);
    name.split(['.', '[']).next().unwrap_or(name)
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariableOverviewQuery {
    /// The active `.http` file; `None` for the workspace root (env files and globals only).
    pub path: Option<String>,
    /// Its unsaved text; ignored without `path`.
    pub text: Option<String>,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariableRevealQuery {
    pub path: Option<String>,
    pub text: Option<String>,
    pub environment: Option<String>,
    pub name: String,
}

/// One row of the variables screen: the explanation plus whether the active file uses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableEntry {
    #[serde(flatten)]
    pub info: VariableInfo,
    pub used: bool,
}

/// `/`-separated below `root`, the path as given otherwise.
pub fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustNeeds {
    pub trusted: bool,
    pub env_names: Vec<String>,
    pub outside_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSettings {
    pub production_pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum CurlImport {
    Converted { ok: bool, text: String },
    Failed { ok: bool, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_core::env::ValueSource;
    use std::path::PathBuf;

    #[test]
    fn sources_serialize_in_the_contract_shape() {
        let root = Path::new("/w");
        let private = resolve::VariableSource::Env(ValueSource {
            file: PathBuf::from("/w/sub/http-client.private.env.json"),
            environment: "local".to_owned(),
            visibility: Visibility::Private,
        });
        let info = VariableInfo::new(
            Explanation {
                name: "host".to_owned(),
                value: Some("***".to_owned()),
                masked: true,
                source: Some(private),
                overrides: vec![resolve::VariableSource::Cli, resolve::VariableSource::OsEnv],
                blocked_by_trust: false,
            },
            Path::new("/w/api.http"),
            root,
            &mut EnvLines::default(),
        );

        let json = serde_json::to_value(&info).expect("json");

        assert_eq!(
            json,
            serde_json::json!({
                "name": "host",
                "value": "***",
                "masked": true,
                "source": {"kind": "privateEnv", "file": "sub/http-client.private.env.json", "environment": "local", "line": null},
                "overrides": [{"kind": "processEnv", "file": null, "environment": null, "line": null}],
                "blockedByTrust": false
            })
        );
    }

    #[test]
    fn names_set_by_a_pre_request_handler_have_their_own_kind() {
        let info = VariableInfo::new(
            Explanation {
                name: "sig".to_owned(),
                value: None,
                masked: false,
                source: Some(resolve::VariableSource::Request),
                overrides: vec![resolve::VariableSource::Global],
                blocked_by_trust: false,
            },
            Path::new("/w/api.http"),
            Path::new("/w"),
            &mut EnvLines::default(),
        );

        let json = serde_json::to_value(&info).expect("json");

        assert_eq!(json["source"]["kind"], "preRequest");
        assert_eq!(json["overrides"][0]["kind"], "global");
    }

    #[test]
    fn curl_imports_serialize_as_the_contract_union() {
        let ok = CurlImport::Converted {
            ok: true,
            text: "GET http://h\n".to_owned(),
        };
        let failed = CurlImport::Failed {
            ok: false,
            message: "no URL".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(ok).expect("json"),
            serde_json::json!({"ok": true, "text": "GET http://h\n"})
        );
        assert_eq!(
            serde_json::to_value(failed).expect("json"),
            serde_json::json!({"ok": false, "message": "no URL"})
        );
    }
}
