//! Payloads of the M2-10 commands (missing-variable action, example workspace, saving a body),
//! in the shape of `app/src/lib/ipc/contract.ts`.

use serde::{Deserialize, Serialize};

/// A value to write into the private env file. No `Debug`: the value must not reach a log.
#[derive(Clone, Deserialize)]
pub struct PrivateVariable {
    /// The `.http` file the variable is missing in.
    pub path: String,
    pub environment: String,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedPrivateVariable {
    /// Relative to the workspace, `/`-separated.
    pub file: String,
}

/// Where a response body is kept: a request of a live run, or a history entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum BodySource {
    #[serde(rename_all = "camelCase")]
    Run { run_id: String, request_id: String },
    #[serde(rename_all = "camelCase")]
    History {
        history_key: String,
        entry_id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn body_sources_deserialize_from_both_contract_shapes() {
        let run: BodySource =
            serde_json::from_value(json!({"runId": "run-1", "requestId": "a.http#x"}))
                .expect("run");
        let history: BodySource =
            serde_json::from_value(json!({"historyKey": "a.http#x", "entryId": "e-1"}))
                .expect("history");
        assert_eq!(
            run,
            BodySource::Run {
                run_id: "run-1".to_owned(),
                request_id: "a.http#x".to_owned()
            }
        );
        assert_eq!(
            history,
            BodySource::History {
                history_key: "a.http#x".to_owned(),
                entry_id: "e-1".to_owned()
            }
        );
    }

    #[test]
    fn saved_private_variables_name_the_file() {
        let saved = SavedPrivateVariable {
            file: "api/http-client.private.env.json".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(saved).expect("json"),
            json!({"file": "api/http-client.private.env.json"})
        );
    }
}
