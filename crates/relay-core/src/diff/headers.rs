use serde::Serialize;

use super::Change;

/// Headers that change on every response without saying anything about it. The view hides
/// their changes by default and counts them apart.
const VOLATILE: &[&str] = &[
    "age",
    "cf-ray",
    "date",
    "etag",
    "expires",
    "last-modified",
    "ratelimit-remaining",
    "ratelimit-reset",
    "request-id",
    "server-timing",
    "traceparent",
    "tracestate",
    "x-amz-id-2",
    "x-amz-request-id",
    "x-amzn-requestid",
    "x-amzn-trace-id",
    "x-correlation-id",
    "x-ratelimit-remaining",
    "x-ratelimit-reset",
    "x-request-id",
    "x-response-time",
    "x-runtime",
    "x-trace-id",
];

/// One header that differs; values of a repeated header are joined with `, ` in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeaderChange {
    /// As written in the current response, or in the base when it was removed.
    pub name: String,
    pub change: Change,
    pub before: Option<String>,
    pub after: Option<String>,
    /// Listed in [`is_volatile`]; changes on every response.
    pub volatile: bool,
}

/// Whether `name` (any case) is a header that changes on every response, such as `Date`.
#[must_use]
pub fn is_volatile(name: &str) -> bool {
    VOLATILE.contains(&name.to_ascii_lowercase().as_str())
}

/// Names compare without case; base order first, then names only the current response has.
pub(super) fn diff(before: &[(String, String)], after: &[(String, String)]) -> Vec<HeaderChange> {
    let before = grouped(before);
    let after = grouped(after);
    let mut changes = Vec::new();
    for (key, name, value) in &before {
        match after.iter().find(|(other, ..)| other == key) {
            None => changes.push(change(name, Change::Removed, Some(value), None)),
            Some((_, current, current_value)) if current_value != value => {
                changes.push(change(
                    current,
                    Change::Changed,
                    Some(value),
                    Some(current_value),
                ));
            }
            Some(_) => {}
        }
    }
    for (key, name, value) in &after {
        if !before.iter().any(|(other, ..)| other == key) {
            changes.push(change(name, Change::Added, None, Some(value)));
        }
    }
    changes
}

fn change(
    name: &str,
    change: Change,
    before: Option<&String>,
    after: Option<&String>,
) -> HeaderChange {
    HeaderChange {
        name: name.to_owned(),
        change,
        before: before.cloned(),
        after: after.cloned(),
        volatile: is_volatile(name),
    }
}

/// `(lower-case name, name as first written, values joined)` in first-seen order.
fn grouped(headers: &[(String, String)]) -> Vec<(String, String, String)> {
    let mut groups: Vec<(String, String, String)> = Vec::new();
    for (name, value) in headers {
        let key = name.to_ascii_lowercase();
        if let Some(group) = groups.iter_mut().find(|(other, ..)| *other == key) {
            group.2.push_str(", ");
            group.2.push_str(value);
        } else {
            groups.push((key, name.clone(), value.clone()));
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn names_compare_without_case() {
        let before = headers(&[("Content-Type", "application/json")]);
        let after = headers(&[("content-type", "application/json")]);

        assert_eq!(diff(&before, &after), []);
    }

    #[test]
    fn added_removed_and_changed_headers_are_listed() {
        let before = headers(&[("Content-Type", "text/plain"), ("X-Old", "1")]);
        let after = headers(&[("content-type", "application/json"), ("X-New", "2")]);

        let changes = diff(&before, &after);

        assert_eq!(
            changes,
            [
                HeaderChange {
                    name: "content-type".to_owned(),
                    change: Change::Changed,
                    before: Some("text/plain".to_owned()),
                    after: Some("application/json".to_owned()),
                    volatile: false,
                },
                HeaderChange {
                    name: "X-Old".to_owned(),
                    change: Change::Removed,
                    before: Some("1".to_owned()),
                    after: None,
                    volatile: false,
                },
                HeaderChange {
                    name: "X-New".to_owned(),
                    change: Change::Added,
                    before: None,
                    after: Some("2".to_owned()),
                    volatile: false,
                },
            ]
        );
    }

    #[test]
    fn date_and_request_ids_are_volatile() {
        let before = headers(&[("Date", "Mon"), ("X-Request-Id", "a")]);
        let after = headers(&[("Date", "Tue"), ("X-Request-Id", "b")]);

        let changes = diff(&before, &after);

        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|change| change.volatile));
        assert!(!is_volatile("Content-Type"));
    }

    #[test]
    fn repeated_headers_compare_as_one_list() {
        let before = headers(&[("Set-Cookie", "a=1"), ("Set-Cookie", "b=2")]);
        let same = headers(&[("set-cookie", "a=1"), ("SET-COOKIE", "b=2")]);
        let reordered = headers(&[("Set-Cookie", "b=2"), ("Set-Cookie", "a=1")]);

        assert_eq!(diff(&before, &same), []);
        let changes = diff(&before, &reordered);
        assert_eq!(changes[0].before.as_deref(), Some("a=1, b=2"));
        assert_eq!(changes[0].after.as_deref(), Some("b=2, a=1"));
    }

    #[test]
    fn masked_values_compare_as_masked() {
        let before = headers(&[("Authorization", "***")]);
        let after = headers(&[("Authorization", "***")]);

        assert_eq!(diff(&before, &after), []);
    }
}
