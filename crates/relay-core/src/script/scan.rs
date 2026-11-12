//! Which variables a handler sets, read from its text without running it. Used where running
//! would be wrong (a check before sending, `relay check`); computed names are not recognised.

/// Names set by `client.global.set(...)` and `request.variables.set(...)` with a string literal
/// as first argument.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Assigned {
    pub globals: Vec<String>,
    pub request_variables: Vec<String>,
    /// A `request.variables.set` whose name is not a literal; any name may be set.
    pub computed_request_variable: bool,
}

const SET_GLOBAL: &str = "client.global.set(";
const SET_VARIABLE: &str = "request.variables.set(";

#[must_use]
pub fn assigned_names(code: &str) -> Assigned {
    let globals = calls(code, SET_GLOBAL).into_iter().flatten().collect();
    let variables = calls(code, SET_VARIABLE);
    Assigned {
        globals,
        computed_request_variable: variables.iter().any(Option::is_none),
        request_variables: variables.into_iter().flatten().collect(),
    }
}

/// The first argument of every `call` in `code`: `Some(name)` for `"name"`, `'name'` or
/// `` `name` ``, `None` for anything else.
fn calls(code: &str, call: &str) -> Vec<Option<String>> {
    code.match_indices(call)
        .map(|(idx, _)| {
            let rest = code[idx + call.len()..].trim_start();
            let quote = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\'' | '`'))?;
            let rest = &rest[1..];
            let end = rest.find(quote)?;
            let name = &rest[..end];
            (!(quote == '`' && name.contains("${"))).then(|| name.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_names_are_read_from_set_calls() {
        let assigned = assigned_names(
            "client.global.set(\"a\", 1);\nclient.global.set( 'b', x); client.global.set(name, 2)\nrequest.variables.set(`c`, 3);",
        );
        assert_eq!(assigned.globals, ["a", "b"]);
        assert_eq!(assigned.request_variables, ["c"]);
        assert!(!assigned.computed_request_variable);
    }

    #[test]
    fn computed_request_variable_names_are_flagged() {
        let assigned =
            assigned_names("request.variables.set(`k${i}`, 1); request.variables.set(n, 2);");
        assert!(assigned.request_variables.is_empty());
        assert!(assigned.computed_request_variable);
    }
}
