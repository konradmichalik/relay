//! The form view (concept §5.2): reads one request of unsaved editor text into form values and
//! writes one structured edit back through `relay_core::edit`. Both work on the text the editor
//! holds, never on the file, so the editor applies the result like typing (undo, dirty state).

use std::path::Path;

use relay_core::edit::{RequestEdit, RequestForm, apply_edit, request_form as form_of};
use relay_core::syntax::parse_file;
use serde::{Deserialize, Serialize};

use crate::dto::CommandError;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestEditQuery {
    pub path: String,
    /// The editor text, possibly unsaved.
    pub text: String,
    /// `RequestOutline.index`.
    pub index: usize,
    pub edit: RequestEdit,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RequestEditResult {
    /// The whole text with the edit applied.
    pub text: String,
}

/// The form values of request `index` in `text`; `None` when the text has no such request.
#[tauri::command]
pub async fn request_form(path: String, text: String, index: usize) -> Option<RequestForm> {
    form_of(&parse_file(Path::new(&path), &text), index)
}

/// Applies one form edit; rejects with an `edit.*` kind when it cannot be written losslessly.
#[tauri::command]
pub async fn edit_request(query: RequestEditQuery) -> Result<RequestEditResult, CommandError> {
    edit(&query)
}

fn edit(query: &RequestEditQuery) -> Result<RequestEditResult, CommandError> {
    let parsed = parse_file(Path::new(&query.path), &query.text);
    apply_edit(&parsed, query.index, &query.edit)
        .map(|text| RequestEditResult { text })
        .map_err(|error| CommandError::new(error.kind, error.message))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn edits_arrive_as_tagged_camel_case_json() {
        let query: RequestEditQuery = serde_json::from_value(json!({
            "path": "/w/a.http",
            "text": "GET /a\nAccept: */*\n",
            "index": 1,
            "edit": { "kind": "setHeader", "index": 0, "name": "Accept", "value": "text/plain" },
        }))
        .expect("query");
        assert_eq!(
            edit(&query).expect("edit").text,
            "GET /a\nAccept: text/plain\n"
        );
    }

    #[test]
    fn refusals_carry_the_edit_kind() {
        let query: RequestEditQuery = serde_json::from_value(json!({
            "path": "/w/a.http",
            "text": "GET /a\n",
            "index": 1,
            "edit": { "kind": "addHeader", "name": "Bad Name", "value": "1" },
        }))
        .expect("query");
        assert_eq!(
            edit(&query).expect_err("refused").kind,
            "edit.invalid_value"
        );
    }

    #[test]
    fn form_serializes_in_camel_case() {
        let parsed = parse_file(
            Path::new("/w/a.http"),
            "### Ping\nhttps://x.test/a?q=1\n\n> {% client.log(1) %}\n",
        );
        let value = serde_json::to_value(form_of(&parsed, 1)).expect("json");
        assert_eq!(value["methodImplicit"], true);
        assert_eq!(value["query"][0], json!({"name": "q", "value": "1"}));
        assert_eq!(value["body"], json!({"kind": "none"}));
        assert_eq!(value["readOnly"][0]["kind"], "responseHandler");
    }
}
