//! Production guard (concept §6.3, §8.2.1): which environments count as
//! production and which methods write.
//!
//! A pattern is a `|`-separated list of words, not a regular expression. A
//! word matches case-insensitively when it stands on its own in the
//! environment name: at the start or after a character that is not a letter
//! or digit, and at the end or before such a character. With the default
//! `prod|production|live`, `prod`, `Production`, `live`, `prod-eu` and
//! `eu_live` match; `product`, `preprod` and `prodeu` do not.

/// The pattern used when none is configured.
pub const DEFAULT_PRODUCTION_PATTERN: &str = "prod|production|live";

/// Methods that do not change state (RFC 9110 §9.2.1). Every other method, a custom or `WebDAV`
/// verb included, needs confirmation in production.
const SAFE_METHODS: &[&str] = &["GET", "HEAD", "OPTIONS", "TRACE"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionPattern {
    words: Vec<String>,
}

impl Default for ProductionPattern {
    fn default() -> Self {
        Self::parse(DEFAULT_PRODUCTION_PATTERN).unwrap_or(Self { words: Vec::new() })
    }
}

impl ProductionPattern {
    /// # Errors
    ///
    /// A message when the pattern is empty or contains an empty word (`a||b`, `|a`).
    pub fn parse(pattern: &str) -> Result<Self, String> {
        let words: Vec<String> = pattern
            .split('|')
            .map(|word| word.trim().to_ascii_lowercase())
            .collect();
        if words.iter().any(String::is_empty) {
            return Err(format!(
                "production pattern `{pattern}` contains an empty word; use words separated by `|`"
            ));
        }
        Ok(Self { words })
    }

    #[must_use]
    pub fn matches(&self, environment: &str) -> bool {
        let name = environment.to_ascii_lowercase();
        self.words.iter().any(|word| contains_word(&name, word))
    }
}

fn contains_word(name: &str, word: &str) -> bool {
    let is_boundary = |ch: Option<char>| ch.is_none_or(|c| !c.is_alphanumeric());
    name.match_indices(word).any(|(start, _)| {
        is_boundary(name[..start].chars().next_back())
            && is_boundary(name[start + word.len()..].chars().next())
    })
}

#[must_use]
pub fn is_writing(method: &str) -> bool {
    !SAFE_METHODS
        .iter()
        .any(|safe| method.eq_ignore_ascii_case(safe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pattern_matches_whole_words() {
        let pattern = ProductionPattern::default();
        for name in [
            "prod",
            "PROD",
            "Production",
            "live",
            "prod-eu",
            "eu_live",
            "eu.prod",
            "my prod",
        ] {
            assert!(pattern.matches(name), "{name}");
        }
        for name in [
            "product", "preprod", "prodeu", "lively", "local", "staging", "", "deliver",
        ] {
            assert!(!pattern.matches(name), "{name}");
        }
    }

    #[test]
    fn custom_pattern_replaces_the_default() {
        let pattern = ProductionPattern::parse("customer-a|PRD").expect("pattern");
        assert!(pattern.matches("customer-a"));
        assert!(pattern.matches("prd"));
        assert!(pattern.matches("eu-customer-a"));
        assert!(!pattern.matches("prod"));
        assert!(!pattern.matches("customer-ab"));
    }

    #[test]
    fn a_word_may_repeat_inside_the_name() {
        assert!(ProductionPattern::default().matches("prodx-prod"));
    }

    #[test]
    fn empty_words_are_rejected() {
        assert!(ProductionPattern::parse("").is_err());
        assert!(ProductionPattern::parse("prod||live").is_err());
        assert!(ProductionPattern::parse("prod|").is_err());
    }

    #[test]
    fn writing_methods_ignore_case() {
        assert!(is_writing("post"));
        assert!(is_writing("DELETE"));
        assert!(!is_writing("GET"));
        assert!(!is_writing("get"));
        assert!(!is_writing("HEAD"));
        assert!(!is_writing("OPTIONS"));
        assert!(!is_writing("TRACE"));
    }

    #[test]
    fn every_method_that_is_not_known_to_be_safe_is_writing() {
        for method in ["PURGE", "MOVE", "COPY", "MKCOL", "LOCK", "PROPPATCH", "FOO"] {
            assert!(is_writing(method), "{method}");
        }
    }
}
