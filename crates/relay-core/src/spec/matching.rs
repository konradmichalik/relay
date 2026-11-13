//! Request to operation matching (concept §7.3).
//!
//! 1. The request URL is split into host, port and path; query and fragment
//!    are ignored. Path segments are percent-decoded one by one, so `%2F`
//!    stays inside its segment. Empty segments are dropped, which makes a
//!    trailing slash or a doubled slash irrelevant.
//! 2. Every server of the operation (its own, its path's, else the spec's;
//!    `/` when there are none) is expanded with each variable's default and
//!    `enum` values. A server whose host and port equal the request's and
//!    whose path is a prefix of the request path is stripped first. When no
//!    host matches, as with a local DDEV host against the production server
//!    of the spec, the server path is stripped without looking at the host.
//!    The whole request path is tried last, after every server path that is a
//!    prefix. A server URL without scheme or `//` (`/v1`, `v1`) is a path.
//! 3. The rest is matched against the path template segment by segment:
//!    literal segments beat mixed ones (`{id}.json`), which beat plain
//!    parameters, compared from left to right.
//! 4. Ranking: host match, then the longer stripped server path, then the
//!    template rank. Several operations on the best rank are ambiguous. A
//!    path that matches only with other methods is "not in spec" and lists them.

use percent_encoding::percent_decode_str;
use serde::Serialize;

use super::model::{Operation, Server};

/// Server variable combinations tried per server; real specs have a handful.
const MAX_EXPANSIONS: usize = 64;

/// The result of [`super::Spec::match_request`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SpecMatch {
    Matched(OperationMatch),
    /// Equally good candidates, best first by spec order; the app offers a chooser.
    Ambiguous {
        candidates: Vec<OperationMatch>,
    },
    /// No operation for this method and path. `methods` lists the methods the
    /// spec documents for the same path, if any (a hint, never an error).
    NotInSpec {
        methods: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationMatch {
    /// Index into [`super::Spec::operations`].
    pub operation: usize,
    /// Values of the template parameters, percent-decoded, in template order.
    pub path_params: Vec<PathParam>,
    /// The expanded server URL whose path was stripped; `None` when the whole
    /// request path was matched.
    pub server: Option<String>,
    /// The request host and port equal the server's.
    pub host_matched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathParam {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Host {
    name: String,
    port: Option<u16>,
}

#[derive(Debug, Clone)]
struct Base {
    url: String,
    host: Option<Host>,
    /// `None` for a segment that still holds an unexpanded `{variable}`.
    segments: Vec<Option<String>>,
}

#[derive(Debug, Clone)]
enum Piece {
    Literal(String),
    Param(String),
}

#[derive(Debug, Clone)]
enum Segment {
    Literal(String),
    Param(String),
    Mixed(Vec<Piece>),
}

impl Segment {
    fn rank(&self) -> u8 {
        match self {
            Self::Literal(_) => 2,
            Self::Mixed(_) => 1,
            Self::Param(_) => 0,
        }
    }
}

#[derive(Debug, Clone)]
struct CompiledOperation {
    server_set: usize,
    method: String,
    segments: Vec<Segment>,
}

/// Prepared at load time so a match only compares strings.
#[derive(Debug, Clone, Default)]
pub(crate) struct Matcher {
    server_sets: Vec<Vec<Base>>,
    operations: Vec<CompiledOperation>,
}

/// `(host matched, stripped server segments, template ranks)`; greater is better.
type Rank = (bool, usize, Vec<u8>);

impl Matcher {
    pub fn new(servers: &[Server], operations: &[Operation]) -> Self {
        let mut keys: Vec<&[Server]> = vec![servers];
        let mut server_sets = vec![expand_all(servers)];
        let operations = operations
            .iter()
            .map(|op| {
                let server_set = if op.servers.is_empty() {
                    0
                } else if let Some(idx) = keys.iter().position(|k| *k == op.servers.as_slice()) {
                    idx
                } else {
                    keys.push(&op.servers);
                    server_sets.push(expand_all(&op.servers));
                    keys.len() - 1
                };
                CompiledOperation {
                    server_set,
                    method: op.method.to_ascii_uppercase(),
                    segments: compile_template(&op.path),
                }
            })
            .collect();
        Self {
            server_sets,
            operations,
        }
    }

    pub fn find(&self, method: &str, url: &str) -> SpecMatch {
        let request = parse_url(url);
        let path: Vec<String> = request.segments.iter().map(|s| decode(s)).collect();
        let candidates: Vec<Vec<Candidate>> = self
            .server_sets
            .iter()
            .map(|set| candidates(set, request.host.as_ref(), &path))
            .collect();
        let method = method.to_ascii_uppercase();
        let mut best: Vec<(Rank, OperationMatch)> = Vec::new();
        let mut other_methods: Vec<String> = Vec::new();
        for (idx, op) in self.operations.iter().enumerate() {
            let Some((rank, found)) = candidates[op.server_set]
                .iter()
                .find_map(|c| match_template(&op.segments, &path[c.start..]).map(|p| (c, p)))
                .map(|(c, params)| {
                    let rank = (
                        c.host_matched,
                        c.start,
                        op.segments.iter().map(Segment::rank).collect(),
                    );
                    let found = OperationMatch {
                        operation: idx,
                        path_params: params,
                        server: c.server.clone(),
                        host_matched: c.host_matched,
                    };
                    (rank, found)
                })
            else {
                continue;
            };
            if op.method != method {
                if !other_methods.contains(&op.method) {
                    other_methods.push(op.method.clone());
                }
                continue;
            }
            match best.first().map(|(r, _)| rank.cmp(r)) {
                None | Some(std::cmp::Ordering::Equal) => best.push((rank, found)),
                Some(std::cmp::Ordering::Greater) => best = vec![(rank, found)],
                Some(std::cmp::Ordering::Less) => {}
            }
        }
        let mut matches: Vec<OperationMatch> = best.into_iter().map(|(_, m)| m).collect();
        match matches.len() {
            0 => {
                other_methods.sort();
                SpecMatch::NotInSpec {
                    methods: other_methods,
                }
            }
            1 => SpecMatch::Matched(matches.remove(0)),
            _ => SpecMatch::Ambiguous {
                candidates: matches,
            },
        }
    }
}

/// Where the template part of the request path starts, best first.
#[derive(Debug)]
struct Candidate {
    start: usize,
    host_matched: bool,
    server: Option<String>,
}

fn candidates(set: &[Base], host: Option<&Host>, path: &[String]) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = set
        .iter()
        .filter(|base| is_prefix(&base.segments, path))
        .map(|base| Candidate {
            start: base.segments.len(),
            host_matched: host.is_some() && base.host.as_ref() == host,
            server: Some(base.url.clone()),
        })
        .collect();
    // The whole path comes last, for a template that already spells out the server path.
    if !found.iter().any(|c| c.start == 0) {
        found.push(Candidate {
            start: 0,
            host_matched: false,
            server: None,
        });
    }
    found.sort_by(|a, b| (b.host_matched, b.start).cmp(&(a.host_matched, a.start)));
    found
}

fn is_prefix(base: &[Option<String>], path: &[String]) -> bool {
    base.len() <= path.len()
        && base
            .iter()
            .zip(path)
            .all(|(b, p)| b.as_ref().is_none_or(|b| b == p))
}

fn match_template(template: &[Segment], path: &[String]) -> Option<Vec<PathParam>> {
    if template.len() != path.len() {
        return None;
    }
    let mut params = Vec::new();
    for (segment, value) in template.iter().zip(path) {
        match segment {
            Segment::Literal(literal) => {
                if literal != value {
                    return None;
                }
            }
            Segment::Param(name) => {
                if value.is_empty() {
                    return None;
                }
                params.push(PathParam {
                    name: name.clone(),
                    value: value.clone(),
                });
            }
            Segment::Mixed(pieces) => params.extend(match_mixed(pieces, value)?),
        }
    }
    Some(params)
}

/// `{id}.json`, `v{major}.{minor}`: each parameter takes at least one
/// character, up to the next literal piece.
fn match_mixed(pieces: &[Piece], value: &str) -> Option<Vec<PathParam>> {
    let mut params = Vec::new();
    let mut pos = 0;
    for (idx, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Literal(literal) => {
                if !value[pos..].starts_with(literal.as_str()) {
                    return None;
                }
                pos += literal.len();
            }
            Piece::Param(name) => {
                let rest = &value[pos..];
                let first = rest.chars().next()?.len_utf8();
                let end = match pieces.get(idx + 1) {
                    Some(Piece::Literal(next)) => first + rest[first..].find(next.as_str())?,
                    Some(Piece::Param(_)) => first,
                    None => rest.len(),
                };
                params.push(PathParam {
                    name: name.clone(),
                    value: rest[..end].to_owned(),
                });
                pos += end;
            }
        }
    }
    (pos == value.len()).then_some(params)
}

fn compile_template(path: &str) -> Vec<Segment> {
    path.split('/')
        .filter(|s| !s.is_empty())
        .map(compile_segment)
        .collect()
}

fn compile_segment(segment: &str) -> Segment {
    let pieces = pieces(segment);
    match pieces.as_slice() {
        [Piece::Param(name)] => Segment::Param(name.clone()),
        [Piece::Literal(literal)] => Segment::Literal(literal.clone()),
        _ if pieces.iter().all(|p| matches!(p, Piece::Literal(_))) => {
            Segment::Literal(segment.to_owned())
        }
        _ => Segment::Mixed(pieces),
    }
}

/// Splits on `{name}`; an unclosed brace stays literal.
fn pieces(segment: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = segment;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|c| open + c) else {
            break;
        };
        if open > 0 {
            pieces.push(Piece::Literal(rest[..open].to_owned()));
        }
        pieces.push(Piece::Param(rest[open + 1..close].to_owned()));
        rest = &rest[close + 1..];
    }
    if !rest.is_empty() {
        pieces.push(Piece::Literal(rest.to_owned()));
    }
    pieces
}

fn decode(segment: &str) -> String {
    percent_decode_str(segment).decode_utf8_lossy().into_owned()
}

struct ParsedUrl<'a> {
    host: Option<Host>,
    segments: Vec<&'a str>,
}

/// Lenient: absolute URLs, `//host/path`, `host:port/path` without scheme
/// (as `.http` files allow) and bare paths.
fn parse_url(url: &str) -> ParsedUrl<'_> {
    let url = url.trim();
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let url = &url[..end];
    let (scheme, rest) = match url.find("://") {
        Some(idx) => (Some(url[..idx].to_ascii_lowercase()), Some(&url[idx + 3..])),
        None => match url.strip_prefix("//") {
            Some(rest) => (None, Some(rest)),
            None if url.starts_with('/') || url.is_empty() => (None, None),
            None => (Some("http".to_owned()), Some(url)),
        },
    };
    let (host, path) = match rest {
        Some(rest) => {
            let slash = rest.find('/').unwrap_or(rest.len());
            (
                parse_host(&rest[..slash], scheme.as_deref()),
                &rest[slash..],
            )
        }
        None => (None, url),
    };
    ParsedUrl {
        host,
        segments: path.split('/').filter(|s| !s.is_empty()).collect(),
    }
}

fn parse_host(authority: &str, scheme: Option<&str>) -> Option<Host> {
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if authority.is_empty() || authority.contains('{') {
        return None;
    }
    let (name, port) = if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']')?;
        (&rest[..close], rest[close + 1..].strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port {
        Some(port) => Some(port.parse().ok()?),
        None => match scheme {
            Some("http" | "ws") => Some(80),
            Some("https" | "wss") => Some(443),
            _ => None,
        },
    };
    Some(Host {
        name: name.to_ascii_lowercase(),
        port,
    })
}

fn expand_all(servers: &[Server]) -> Vec<Base> {
    if servers.is_empty() {
        return vec![base("/")];
    }
    servers
        .iter()
        .flat_map(expand)
        .map(|url| base(&url))
        .collect()
}

/// Every combination of variable values, default first.
fn expand(server: &Server) -> Vec<String> {
    let mut urls = vec![server.url.clone()];
    for var in &server.variables {
        let placeholder = format!("{{{}}}", var.name);
        if !server.url.contains(&placeholder) {
            continue;
        }
        let mut values = vec![var.default.clone()];
        for value in &var.enum_values {
            if !values.contains(value) {
                values.push(value.clone());
            }
        }
        urls = urls
            .iter()
            .flat_map(|url| {
                values
                    .iter()
                    .map(|v| url.replace(&placeholder, v))
                    .collect::<Vec<_>>()
            })
            .take(MAX_EXPANSIONS)
            .collect();
    }
    urls
}

fn base(url: &str) -> Base {
    // OpenAPI reads a server URL without scheme as relative to the spec, so `v1` is no host.
    let rooted = if url.contains("://") || url.starts_with('/') {
        url.to_owned()
    } else {
        format!("/{url}")
    };
    let parsed = parse_url(&rooted);
    Base {
        url: url.to_owned(),
        host: parsed.host,
        segments: parsed
            .segments
            .iter()
            .map(|s| (!s.contains('{')).then(|| decode(s)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(params: &[PathParam]) -> Vec<(&str, &str)> {
        params
            .iter()
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect()
    }

    #[test]
    fn mixed_segments() {
        let pieces = pieces("v{major}.{minor}");
        let params = match_mixed(&pieces, "v2.10").unwrap();
        assert_eq!(names(&params), [("major", "2"), ("minor", "10")]);
        assert!(match_mixed(&pieces, "v.1").is_none());
        let json = pieces_of("{id}.json");
        assert_eq!(
            names(&match_mixed(&json, "b-1.json").unwrap()),
            [("id", "b-1")]
        );
        assert!(match_mixed(&json, "b-1.xml").is_none());
    }

    fn pieces_of(s: &str) -> Vec<Piece> {
        pieces(s)
    }

    #[test]
    fn url_parsing() {
        let url = parse_url("HTTPS://User@API.Example.com/v1/books/?q=1#x");
        assert_eq!(
            url.host,
            Some(Host {
                name: "api.example.com".into(),
                port: Some(443)
            })
        );
        assert_eq!(url.segments, ["v1", "books"]);
        let url = parse_url("localhost:8787/books");
        assert_eq!(
            url.host,
            Some(Host {
                name: "localhost".into(),
                port: Some(8787)
            })
        );
        let url = parse_url("http://[::1]:8080/a");
        assert_eq!(
            url.host,
            Some(Host {
                name: "::1".into(),
                port: Some(8080)
            })
        );
        assert!(parse_url("/books").host.is_none());
    }

    #[test]
    fn variables_expand_default_first() {
        let server = Server {
            url: "https://{region}.example.com/{v}".into(),
            description: None,
            variables: vec![
                super::super::model::ServerVariable {
                    name: "region".into(),
                    default: "eu".into(),
                    enum_values: vec!["us".into(), "eu".into()],
                    description: None,
                },
                super::super::model::ServerVariable {
                    name: "v".into(),
                    default: "v1".into(),
                    enum_values: vec![],
                    description: None,
                },
            ],
        };
        assert_eq!(
            expand(&server),
            ["https://eu.example.com/v1", "https://us.example.com/v1"]
        );
    }
}
