//! Masking of private values in outputs (concept §12, `docs/implementation.md` §7).
//!
//! Masking works by value, not by position: the sent URL is re-encoded after
//! substitution, so the inserted text cannot be located reliably. Each value
//! is replaced as written and in the forms the URL encoder produces (path and
//! query encoding). Values and forms shorter than [`MIN_LEN`] characters are
//! left alone, because replacing them would also hit unrelated text; such a
//! value stays visible.

use std::borrow::Cow;
use std::fmt::Write as _;

use super::url::{decode, form_encode, non_ascii_escaped};

/// Text that replaces a private value.
pub const MASK: &str = "***";

/// Shorter values are not masked.
const MIN_LEN: usize = 4;

/// Replaces known private values in texts meant for output.
#[derive(Debug, Clone, Default)]
pub struct Masker {
    /// Longest first, so a value containing another one is replaced whole.
    needles: Vec<String>,
}

impl Masker {
    #[must_use]
    pub fn new<'a>(secrets: impl IntoIterator<Item = &'a String>) -> Self {
        let mut needles: Vec<String> = secrets
            .into_iter()
            .filter(|value| long_enough(value))
            .flat_map(|value| forms(value))
            .filter(|form| long_enough(form))
            .collect();
        needles.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        needles.dedup();
        Self { needles }
    }

    /// A value that does not occur costs one search, not a copy of the text: a response body is
    /// copied once per value it contains instead of once per form of every private value.
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        let mut out = Cow::Borrowed(text);
        for needle in &self.needles {
            if out.contains(needle.as_str()) {
                out = Cow::Owned(out.replace(needle, MASK));
            }
        }
        out.into_owned()
    }
}

fn long_enough(text: &str) -> bool {
    text.chars().count() >= MIN_LEN
}

/// The value as written, as it can appear in a sent URL and as a JSON body echoes it.
fn forms(value: &str) -> Vec<String> {
    let escaped = non_ascii_escaped(value);
    let (json, json_ascii) = json_forms(value);
    vec![
        value.to_owned(),
        escaped.replace(' ', "%20"),
        escaped,
        form_encode(value),
        form_encode(&decode(value)),
        json,
        json_ascii,
    ]
}

/// The value inside a JSON string: with quotes, backslashes and control characters escaped, and
/// again with every non-ASCII character as `\uXXXX`, which is what many servers print.
fn json_forms(value: &str) -> (String, String) {
    let quoted = serde_json::to_string(value).unwrap_or_default();
    let json = quoted
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or_default()
        .to_owned();
    let mut ascii = String::with_capacity(json.len());
    for character in json.chars() {
        if character.is_ascii() {
            ascii.push(character);
        } else {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                let _ = write!(ascii, "\\u{unit:04x}");
            }
        }
    }
    (json, ascii)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masker(values: &[&str]) -> Masker {
        let owned: Vec<String> = values.iter().map(|v| (*v).to_owned()).collect();
        Masker::new(&owned)
    }

    #[test]
    fn replaces_every_occurrence() {
        assert_eq!(
            masker(&["s3cret"]).apply("a=s3cret&b=s3cret"),
            "a=***&b=***"
        );
    }

    #[test]
    fn replaces_encoded_forms() {
        let m = masker(&["two words", "grüße+x"]);
        assert_eq!(m.apply("/two%20words?q=two+words"), "/***?q=***");
        assert_eq!(m.apply("?q=gr%C3%BC%C3%9Fe%2Bx"), "?q=***");
    }

    #[test]
    fn replaces_decoded_query_form() {
        assert_eq!(masker(&["ab%2Fcd"]).apply("?q=ab%2Fcd"), "?q=***");
        assert_eq!(masker(&["ab%41cd"]).apply("?q=abAcd"), "?q=***");
    }

    #[test]
    fn replaces_the_forms_a_json_body_echoes_it_in() {
        let m = masker(&["pa\"ss\\word", "grüße-geheim"]);
        assert_eq!(m.apply(r#"{"echo":"pa\"ss\\word"}"#), r#"{"echo":"***"}"#);
        assert_eq!(
            m.apply(r#"{"echo":"gr\u00fc\u00dfe-geheim"}"#),
            r#"{"echo":"***"}"#
        );
    }

    #[test]
    fn longer_values_win_over_contained_ones() {
        assert_eq!(masker(&["abcd", "abcdef"]).apply("x abcdef"), "x ***");
    }

    #[test]
    fn values_that_do_not_occur_leave_the_text_as_it_is() {
        let values: Vec<String> = (0..50).map(|i| format!("secret-{i:02}")).collect();
        let m = Masker::new(&values);
        assert_eq!(m.apply("nothing private here"), "nothing private here");
        assert_eq!(m.apply("a secret-07 b secret-49"), "a *** b ***");
        assert_eq!(Masker::default().apply("s3cret"), "s3cret");
    }

    #[test]
    fn short_values_are_kept() {
        assert_eq!(masker(&["abc", ""]).apply("abc"), "abc");
        assert_eq!(masker(&["%41%42"]).apply("AB"), "AB");
    }
}
