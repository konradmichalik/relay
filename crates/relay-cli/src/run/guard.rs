//! Production guard for `relay run` (concept §8.2.1): writing requests against
//! a production environment are confirmed before anything is sent.

use std::io::{BufRead, IsTerminal, Write};

use relay_core::runner::{ProductionPattern, RunError, writing_summary};

/// `Ok` when the run may start. `ask` puts the question to the user and returns
/// `None` when nobody can answer (stdin is not a terminal).
pub fn check(
    environment: Option<&str>,
    pattern: &ProductionPattern,
    methods: Vec<String>,
    yes: bool,
    ask: impl FnOnce(&str) -> Option<bool>,
) -> Result<(), RunError> {
    let Some(environment) = environment.filter(|name| pattern.matches(name)) else {
        return Ok(());
    };
    if methods.is_empty() || yes {
        return Ok(());
    }
    let question = format!(
        "Send {} to production environment \"{environment}\"? [y/N] ",
        writing_summary(&methods)
    );
    match ask(&question) {
        Some(true) => Ok(()),
        answer => Err(RunError::ProductionConfirmationRequired {
            environment: environment.to_owned(),
            methods,
            declined: answer.is_some(),
        }),
    }
}

/// Asks on stderr and reads the answer from stdin, if stdin is a terminal.
pub fn ask_on_terminal(question: &str) -> Option<bool> {
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return None;
    }
    Some(confirm(question, &mut stdin.lock(), &mut std::io::stderr()))
}

/// Only `y` or `yes` (any case) confirms; anything else, end of input included, declines.
fn confirm(question: &str, input: &mut impl BufRead, out: &mut impl Write) -> bool {
    let _ = write!(out, "{question}");
    let _ = out.flush();
    let mut answer = String::new();
    if input.read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn methods(list: &[&str]) -> Vec<String> {
        list.iter().map(|m| (*m).to_owned()).collect()
    }

    fn guard(
        env: Option<&str>,
        list: &[&str],
        yes: bool,
        answer: Option<bool>,
    ) -> Result<(), RunError> {
        check(
            env,
            &ProductionPattern::default(),
            methods(list),
            yes,
            |_| answer,
        )
    }

    #[test]
    fn writing_to_production_without_a_terminal_needs_yes() {
        let error =
            guard(Some("prod"), &["POST", "DELETE", "POST"], false, None).expect_err("needs --yes");

        assert_eq!(error.kind(), "usage.production_confirmation_required");
        assert_eq!(
            error.to_string(),
            "3 writing requests (POST, DELETE) to production environment \"prod\" need confirmation; pass --yes to send them"
        );
    }

    #[test]
    fn declining_on_a_terminal_is_the_same_usage_error() {
        let error = guard(Some("live"), &["PUT"], false, Some(false)).expect_err("declined");

        assert_eq!(error.kind(), "usage.production_confirmation_required");
        assert!(error.to_string().starts_with("not confirmed;"), "{error}");
    }

    #[test]
    fn yes_or_a_confirmation_lets_the_run_start() {
        assert!(guard(Some("prod"), &["POST"], true, None).is_ok());
        assert!(guard(Some("prod"), &["POST"], false, Some(true)).is_ok());
    }

    #[test]
    fn nothing_is_asked_outside_production_or_without_writes() {
        let ask = |_: &str| -> Option<bool> { panic!("must not ask") };
        let pattern = ProductionPattern::default();
        assert!(check(Some("local"), &pattern, methods(&["POST"]), false, ask).is_ok());
        assert!(check(None, &pattern, methods(&["POST"]), false, ask).is_ok());
        assert!(check(Some("prod"), &pattern, Vec::new(), false, ask).is_ok());
    }

    #[test]
    fn question_names_count_methods_and_environment() {
        let mut asked = String::new();
        let _ = check(
            Some("prod"),
            &ProductionPattern::default(),
            methods(&["POST", "DELETE"]),
            false,
            |question| {
                asked = question.to_owned();
                Some(true)
            },
        );

        assert_eq!(
            asked,
            "Send 2 writing requests (POST, DELETE) to production environment \"prod\"? [y/N] "
        );
    }

    #[test]
    fn only_y_or_yes_confirms() {
        for (input, expected) in [
            ("y\n", true),
            ("YES\n", true),
            (" yes \n", true),
            ("\n", false),
            ("n\n", false),
            ("yep\n", false),
            ("", false),
        ] {
            let mut out = Vec::new();
            assert_eq!(
                confirm("Q? ", &mut input.as_bytes(), &mut out),
                expected,
                "{input:?}"
            );
            assert_eq!(out, b"Q? ");
        }
    }
}
