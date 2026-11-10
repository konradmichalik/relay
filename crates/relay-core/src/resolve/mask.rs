//! Masking of private values in outputs (concept §12, `docs/implementation.md` §7).
//!
//! Masking works by value, not by position: the sent URL is re-encoded after
//! substitution, so the inserted text cannot be located reliably. Each value
//! is replaced as written and in the forms the URL encoder produces (path and
//! query encoding). Values and forms shorter than [`MIN_LEN`] characters are
//! left alone, because replacing them would also hit unrelated text; such a
//! value stays visible.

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

    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        self.needles
            .iter()
            .fold(text.to_owned(), |out, needle| out.replace(needle, MASK))
    }
}

fn long_enough(text: &str) -> bool {
    text.chars().count() >= MIN_LEN
}

/// The value as written and as it can appear in a sent URL.
fn forms(value: &str) -> [String; 5] {
    let escaped = non_ascii_escaped(value);
    [
        value.to_owned(),
        escaped.replace(' ', "%20"),
        escaped,
        form_encode(value),
        form_encode(&decode(value)),
    ]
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
    fn longer_values_win_over_contained_ones() {
        assert_eq!(masker(&["abcd", "abcdef"]).apply("x abcdef"), "x ***");
    }

    #[test]
    fn short_values_are_kept() {
        assert_eq!(masker(&["abc", ""]).apply("abc"), "abc");
        assert_eq!(masker(&["%41%42"]).apply("AB"), "AB");
    }
}
