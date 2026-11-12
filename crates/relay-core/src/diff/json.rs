use serde::Serialize;
use serde_json::Value;

use super::Change;

/// Changes listed per body; the rest is counted in `omitted`.
pub const MAX_CHANGES: usize = 1000;

/// One JSON value that differs, at an RFC 6901 pointer (`""` is the whole body).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonChange {
    pub pointer: String,
    pub change: Change,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
}

/// An array whose length differs; arrays compare by index, so the extra items show as added
/// or removed at the end, and an insertion at the front shows as changes all the way down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayLength {
    pub pointer: String,
    pub before: usize,
    pub after: usize,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct JsonDiff {
    pub changes: Vec<JsonChange>,
    pub arrays: Vec<ArrayLength>,
    pub omitted: usize,
}

/// Objects compare by key (current order first, then removed keys), arrays by index; a value
/// that changes type is one change at its pointer.
pub(super) fn diff(before: &Value, after: &Value) -> JsonDiff {
    let mut out = JsonDiff::default();
    walk(before, after, &mut String::new(), &mut out);
    out
}

fn walk(before: &Value, after: &Value, pointer: &mut String, out: &mut JsonDiff) {
    match (before, after) {
        (Value::Object(old), Value::Object(new)) => {
            for (key, value) in new {
                let len = push(pointer, key);
                match old.get(key) {
                    Some(previous) => walk(previous, value, pointer, out),
                    None => record(out, pointer, Change::Added, None, Some(value)),
                }
                pointer.truncate(len);
            }
            for (key, value) in old.iter().filter(|(key, _)| !new.contains_key(*key)) {
                let len = push(pointer, key);
                record(out, pointer, Change::Removed, Some(value), None);
                pointer.truncate(len);
            }
        }
        (Value::Array(old), Value::Array(new)) => {
            if old.len() != new.len() {
                out.arrays.push(ArrayLength {
                    pointer: pointer.clone(),
                    before: old.len(),
                    after: new.len(),
                });
            }
            for index in 0..old.len().max(new.len()) {
                let len = push(pointer, &index.to_string());
                match (old.get(index), new.get(index)) {
                    (Some(previous), Some(value)) => walk(previous, value, pointer, out),
                    (None, value) => record(out, pointer, Change::Added, None, value),
                    (previous, None) => record(out, pointer, Change::Removed, previous, None),
                }
                pointer.truncate(len);
            }
        }
        _ if before != after => record(out, pointer, Change::Changed, Some(before), Some(after)),
        _ => {}
    }
}

fn record(
    out: &mut JsonDiff,
    pointer: &str,
    change: Change,
    before: Option<&Value>,
    after: Option<&Value>,
) {
    if out.changes.len() == MAX_CHANGES {
        out.omitted += 1;
        return;
    }
    out.changes.push(JsonChange {
        pointer: pointer.to_owned(),
        change,
        before: before.cloned(),
        after: after.cloned(),
    });
}

/// Appends `/token` escaped as RFC 6901 asks; returns the length to truncate back to.
fn push(pointer: &mut String, token: &str) -> usize {
    let len = pointer.len();
    pointer.push('/');
    pointer.push_str(&token.replace('~', "~0").replace('/', "~1"));
    len
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn pointers(diff: &JsonDiff) -> Vec<(&str, Change)> {
        diff.changes
            .iter()
            .map(|change| (change.pointer.as_str(), change.change))
            .collect()
    }

    #[test]
    fn nested_fields_are_added_removed_and_changed() {
        let before = json!({ "id": 1, "book": { "title": "A", "isbn": "x" }, "old": true });
        let after = json!({ "id": 1, "book": { "title": "B", "pages": 3 } });

        let diff = diff(&before, &after);

        assert_eq!(
            pointers(&diff),
            [
                ("/book/title", Change::Changed),
                ("/book/pages", Change::Added),
                ("/book/isbn", Change::Removed),
                ("/old", Change::Removed),
            ]
        );
        assert_eq!(diff.changes[0].before, Some(json!("A")));
        assert_eq!(diff.changes[0].after, Some(json!("B")));
        assert_eq!(diff.changes[1].before, None);
    }

    #[test]
    fn pointer_tokens_are_escaped() {
        let diff = diff(
            &json!({ "a/b": 1, "c~d": 1 }),
            &json!({ "a/b": 2, "c~d": 2 }),
        );

        assert_eq!(
            pointers(&diff),
            [("/a~1b", Change::Changed), ("/c~0d", Change::Changed)]
        );
    }

    #[test]
    fn arrays_compare_by_index_and_note_a_length_change() {
        let diff = diff(
            &json!({ "tags": ["a", "b"] }),
            &json!({ "tags": ["a", "c", "d"] }),
        );

        assert_eq!(
            pointers(&diff),
            [("/tags/1", Change::Changed), ("/tags/2", Change::Added)]
        );
        assert_eq!(
            diff.arrays,
            [ArrayLength {
                pointer: "/tags".to_owned(),
                before: 2,
                after: 3
            }]
        );
    }

    #[test]
    fn a_type_change_is_one_change() {
        let diff = diff(&json!({ "book": { "id": 1 } }), &json!({ "book": null }));

        assert_eq!(pointers(&diff), [("/book", Change::Changed)]);
        let root = super::diff(&json!([1]), &json!({ "a": 1 }));
        assert_eq!(pointers(&root), [("", Change::Changed)]);
    }

    #[test]
    fn equal_values_have_no_changes() {
        let value = json!({ "token": "***", "list": [1, { "a": null }] });

        assert_eq!(diff(&value, &value.clone()), JsonDiff::default());
    }

    #[test]
    fn changes_beyond_the_cap_are_counted() {
        let before = Value::Array((0..MAX_CHANGES + 5).map(|n| json!(n)).collect());
        let after = Value::Array((0..MAX_CHANGES + 5).map(|n| json!(n + 1)).collect());

        let diff = diff(&before, &after);

        assert_eq!(diff.changes.len(), MAX_CHANGES);
        assert_eq!(diff.omitted, 5);
    }
}
