use serde_json::Value;

/// One step below the root of a variable expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    Key(String),
    Index(usize),
}

/// A parsed `{{…}}` name: `root.key['other.key'][0]`, optionally `$.`-prefixed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Expr {
    pub root: String,
    pub steps: Vec<Step>,
}

/// The top-level name of a `{{…}}` expression (`user` for `user.id`), `None` when invalid.
pub(crate) fn parse_root(name: &str) -> Option<String> {
    parse(name).map(|expr| expr.root)
}

/// `None` when the name is not a valid expression.
pub(super) fn parse(name: &str) -> Option<Expr> {
    let name = name.strip_prefix("$.").unwrap_or(name);
    let root_end = name.find(['.', '[']).unwrap_or(name.len());
    let root = &name[..root_end];
    if root.is_empty() {
        return None;
    }
    let mut rest = &name[root_end..];
    let mut steps = Vec::new();
    while !rest.is_empty() {
        let (step, next) = parse_step(rest)?;
        steps.push(step);
        rest = next;
    }
    Some(Expr {
        root: root.to_owned(),
        steps,
    })
}

fn parse_step(text: &str) -> Option<(Step, &str)> {
    if let Some(after) = text.strip_prefix('.') {
        let end = after.find(['.', '[']).unwrap_or(after.len());
        let key = &after[..end];
        return (!key.is_empty()).then(|| (Step::Key(key.to_owned()), &after[end..]));
    }
    let inner = text.strip_prefix('[')?;
    for quote in ['\'', '"'] {
        if let Some(quoted) = inner.strip_prefix(quote) {
            let close = quoted.find(quote)?;
            let next = quoted[close + 1..].strip_prefix(']')?;
            return Some((Step::Key(quoted[..close].to_owned()), next));
        }
    }
    let close = inner.find(']')?;
    let index = inner[..close].trim().parse().ok()?;
    Some((Step::Index(index), &inner[close + 1..]))
}

pub(super) fn walk<'v>(value: &'v Value, steps: &[Step]) -> Option<&'v Value> {
    steps.iter().try_fold(value, |current, step| match step {
        Step::Key(key) => current.get(key.as_str()),
        Step::Index(index) => current.get(*index),
    })
}
