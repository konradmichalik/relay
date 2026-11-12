//! Request URL as sent. The rules mirror `ijhttp` 2025.2; see the module
//! docs of [`crate::resolve`] for the probes behind them.

use std::fmt::Write as _;

/// Characters `java.net.URI` rejects in a path; `ijhttp` then fails the request.
const PATH_ILLEGAL: &[u8] = b"\"<>\\^`{|}[]";
/// The same for a query, where `[` and `]` are allowed.
const QUERY_ILLEGAL: &[u8] = b"\"<>\\^`{|}";

/// Builds the absolute URL to send from the substituted request-line text.
///
/// # Errors
///
/// A message naming the character or escape `ijhttp` would reject.
pub(crate) fn finalize(text: &str, host: Option<&str>, raw: bool) -> Result<String, String> {
    let absolute = absolute(text, host);
    let after_scheme = absolute.find("://").map_or(0, |i| i + 3);
    let rest = &absolute[after_scheme..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (prefix, tail) = absolute.split_at(after_scheme + authority_end);
    let target = if raw {
        raw_target(tail)?
    } else {
        encoded_target(tail)?
    };
    Ok(format!("{prefix}{target}"))
}

/// `ijhttp` checks the scheme case-sensitively and otherwise prepends
/// `http://`, after dropping one leading slash.
pub(super) fn absolute(text: &str, host: Option<&str>) -> String {
    if text.starts_with("http://") || text.starts_with("https://") {
        return text.to_owned();
    }
    match (text.strip_prefix('/'), host) {
        (Some(_), Some(host)) => format!("http://{}{text}", host.trim()),
        (Some(stripped), None) => format!("http://{stripped}"),
        (None, _) => format!("http://{text}"),
    }
}

fn encoded_target(tail: &str) -> Result<String, String> {
    let (path, query) = match (tail.find('?'), tail.find('#')) {
        (_, Some(hash)) if tail.find('?').is_none_or(|q| hash < q) => (&tail[..hash], None),
        (Some(q), _) => (&tail[..q], Some(&tail[q + 1..])),
        (None, _) => (tail, None),
    };
    let mut out = encode_path(path, false)?;
    if let Some(query) = query
        .map(encode_query)
        .transpose()?
        .filter(|q| !q.is_empty())
    {
        out.push('?');
        out.push_str(&query);
    }
    Ok(out)
}

fn raw_target(tail: &str) -> Result<String, String> {
    let tail = tail.split('#').next().unwrap_or_default();
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (tail, None),
    };
    let mut out = encode_path(path, true)?;
    if let Some(query) = query {
        check(query, QUERY_ILLEGAL, true)?;
        out.push('?');
        out.push_str(&non_ascii_escaped(query));
    }
    Ok(out)
}

fn encode_path(path: &str, raw: bool) -> Result<String, String> {
    check(path, PATH_ILLEGAL, raw)?;
    let path = if path.is_empty() { "/" } else { path };
    let escaped = non_ascii_escaped(path);
    Ok(if raw {
        escaped
    } else {
        escaped.replace(' ', "%20")
    })
}

fn check(part: &str, illegal: &[u8], space_illegal: bool) -> Result<(), String> {
    let bytes = part.as_bytes();
    for (idx, &byte) in bytes.iter().enumerate() {
        let bad = illegal.contains(&byte)
            || byte.is_ascii_control()
            || (byte == b' ' && space_illegal)
            || (byte == b'%' && !is_escape(bytes, idx));
        if bad {
            return Err(format!(
                "illegal character `{}` in URL",
                char::from(byte).escape_default()
            ));
        }
    }
    Ok(())
}

fn is_escape(bytes: &[u8], idx: usize) -> bool {
    bytes.len() > idx + 2
        && bytes[idx + 1].is_ascii_hexdigit()
        && bytes[idx + 2].is_ascii_hexdigit()
}

/// hyper only accepts ASCII request targets, so non-ASCII is always escaped.
pub(super) fn non_ascii_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            push_escaped(&mut out, ch.to_string().as_bytes());
        }
    }
    out
}

/// Each `&`-separated pair is percent-decoded and re-encoded like
/// `java.net.URLEncoder`; empty pairs and `=` before an empty value are dropped.
/// The message names only the position: the query may hold private values.
fn encode_query(query: &str) -> Result<String, String> {
    let bytes = query.as_bytes();
    if let Some(idx) = (0..bytes.len()).find(|&i| bytes[i] == b'%' && !is_escape(bytes, i)) {
        return Err(format!(
            "incomplete escape `%` at character {} of the query",
            idx + 1
        ));
    }
    let pairs: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let mut encoded = form_encode(&decode(key));
            if !value.is_empty() {
                encoded.push('=');
                encoded.push_str(&form_encode(&decode(value)));
            }
            encoded
        })
        .collect();
    Ok(pairs.join("&"))
}

/// Expects every `%` to start a valid escape (checked by [`encode_query`]).
pub(super) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        let escaped = text
            .get(idx + 1..idx + 3)
            .filter(|_| bytes[idx] == b'%')
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = escaped {
            out.push(byte);
            idx += 3;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => push_escaped(&mut out, &[byte]),
        }
    }
    out
}

fn push_escaped(out: &mut String, bytes: &[u8]) {
    for byte in bytes {
        let _ = write!(out, "%{byte:02X}");
    }
}
