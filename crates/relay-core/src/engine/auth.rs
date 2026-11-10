//! `Authorization` shorthands of the `JetBrains` dialect.
//!
//! - `Basic user password` (exactly two whitespace-separated tokens) is sent as
//!   `Basic base64(user:password)`, like `ijhttp` 2025.2. One token (already encoded) or more
//!   than two tokens are sent as written, as `ijhttp` does. The scheme is matched
//!   case-sensitively; `ijhttp` drops the header entirely for `basic`, relay sends it as written.
//! - `Digest user password` is never sent as written: the first request goes without
//!   `Authorization`, and a `401` with a `Digest` challenge is answered once (RFC 7616: MD5,
//!   SHA-256 and their `-sess` variants, `qop=auth` or no `qop`). `ijhttp` 2025.2 sends the
//!   shorthand literally and does not answer the challenge.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use md5::Md5;
use sha2::{Digest as _, Sha256};

use crate::exchange::Response;

/// Credentials from an `Authorization: Digest user password` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DigestCredentials {
    pub user: String,
    pub password: String,
}

/// Expands the Basic shorthand and takes out the Digest shorthand, so it is never sent.
pub(crate) fn prepare(
    headers: &[(String, String)],
) -> (Vec<(String, String)>, Option<DigestCredentials>) {
    let mut digest = None;
    let mut prepared = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        if !name.eq_ignore_ascii_case("authorization") {
            prepared.push((name.clone(), value.clone()));
            continue;
        }
        if let Some((user, password)) = shorthand(value, "Basic") {
            let encoded = STANDARD.encode(format!("{user}:{password}"));
            prepared.push((name.clone(), format!("Basic {encoded}")));
        } else if let Some((user, password)) = shorthand(value, "Digest") {
            digest = Some(DigestCredentials {
                user: user.to_owned(),
                password: password.to_owned(),
            });
        } else {
            prepared.push((name.clone(), value.clone()));
        }
    }
    (prepared, digest)
}

fn shorthand<'a>(value: &'a str, scheme: &str) -> Option<(&'a str, &'a str)> {
    let rest = value.trim_start().strip_prefix(scheme)?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut tokens = rest.split_whitespace();
    match (tokens.next(), tokens.next(), tokens.next()) {
        (Some(user), Some(password), None) => Some((user, password)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Algorithm {
    Md5,
    Sha256,
}

/// A parsed `WWW-Authenticate: Digest …` challenge the engine can answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Challenge {
    realm: String,
    nonce: String,
    opaque: Option<String>,
    algorithm: Algorithm,
    session: bool,
    /// The algorithm token as the server wrote it, echoed back.
    algorithm_name: Option<String>,
    qop_auth: bool,
}

/// The first Digest challenge of a `401` response that relay supports.
pub(crate) fn challenge(response: &Response) -> Option<Challenge> {
    if response.status != 401 {
        return None;
    }
    response
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("www-authenticate"))
        .find_map(|(_, value)| parse_challenge(value))
}

fn parse_challenge(value: &str) -> Option<Challenge> {
    let value = value.trim_start();
    let (scheme, rest) = value.split_once(char::is_whitespace)?;
    if !scheme.eq_ignore_ascii_case("digest") {
        return None;
    }
    let params = parse_params(rest);
    let get = |key: &str| {
        params
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.clone())
    };
    let algorithm_name = get("algorithm");
    let (algorithm, session) = match algorithm_name.as_deref().map(str::to_ascii_uppercase) {
        None => (Algorithm::Md5, false),
        Some(name) => match name.as_str() {
            "MD5" => (Algorithm::Md5, false),
            "MD5-SESS" => (Algorithm::Md5, true),
            "SHA-256" => (Algorithm::Sha256, false),
            "SHA-256-SESS" => (Algorithm::Sha256, true),
            _ => return None,
        },
    };
    let qop_auth = match get("qop") {
        None => false,
        Some(qop)
            if qop
                .split(',')
                .any(|q| q.trim().eq_ignore_ascii_case("auth")) =>
        {
            true
        }
        Some(_) => return None,
    };
    Some(Challenge {
        realm: get("realm")?,
        nonce: get("nonce")?,
        opaque: get("opaque"),
        algorithm,
        session,
        algorithm_name,
        qop_auth,
    })
}

/// `key=value` and `key="quoted, value"` pairs separated by commas.
fn parse_params(input: &str) -> Vec<(String, String)> {
    let mut params = Vec::new();
    let mut rest = input;
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let Some((key, after)) = rest.split_once('=') else {
            return params;
        };
        let after = after.trim_start();
        let (value, remainder) = if let Some(quoted) = after.strip_prefix('"') {
            let mut value = String::new();
            let mut chars = quoted.char_indices();
            let mut end = quoted.len();
            while let Some((index, c)) = chars.next() {
                match c {
                    '\\' => {
                        if let Some((_, escaped)) = chars.next() {
                            value.push(escaped);
                        }
                    }
                    '"' => {
                        end = index + 1;
                        break;
                    }
                    _ => value.push(c),
                }
            }
            (value, &quoted[end..])
        } else {
            let end = after.find(',').unwrap_or(after.len());
            (after[..end].trim().to_owned(), &after[end..])
        };
        params.push((key.trim().to_owned(), value));
        rest = remainder;
    }
}

/// The `Authorization` value answering `challenge` for `method` on request target `uri`.
pub(crate) fn authorization(
    credentials: &DigestCredentials,
    challenge: &Challenge,
    method: &str,
    uri: &str,
    cnonce: &str,
) -> String {
    let nc = "00000001";
    let hash = |input: &str| hex_hash(challenge.algorithm, input);
    let mut ha1 = hash(&format!(
        "{}:{}:{}",
        credentials.user, challenge.realm, credentials.password
    ));
    if challenge.session {
        ha1 = hash(&format!("{ha1}:{}:{cnonce}", challenge.nonce));
    }
    let ha2 = hash(&format!("{method}:{uri}"));
    let response = if challenge.qop_auth {
        hash(&format!(
            "{ha1}:{}:{nc}:{cnonce}:auth:{ha2}",
            challenge.nonce
        ))
    } else {
        hash(&format!("{ha1}:{}:{ha2}", challenge.nonce))
    };

    let mut value = format!(
        "Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\"",
        quote(&credentials.user),
        quote(&challenge.realm),
        quote(&challenge.nonce),
    );
    if let Some(algorithm) = &challenge.algorithm_name {
        let _ = write!(value, ", algorithm={algorithm}");
    }
    let _ = write!(value, ", response=\"{response}\"");
    if challenge.qop_auth {
        let _ = write!(value, ", qop=auth, nc={nc}, cnonce=\"{cnonce}\"");
    }
    if let Some(opaque) = &challenge.opaque {
        let _ = write!(value, ", opaque=\"{}\"", quote(opaque));
    }
    value
}

fn quote(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn hex_hash(algorithm: Algorithm, input: &str) -> String {
    let bytes = match algorithm {
        Algorithm::Md5 => Md5::digest(input.as_bytes()).to_vec(),
        Algorithm::Sha256 => Sha256::digest(input.as_bytes()).to_vec(),
    };
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// A fresh client nonce for one Digest answer.
pub(crate) fn cnonce() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> Vec<(String, String)> {
        vec![("Authorization".to_owned(), value.to_owned())]
    }

    #[test]
    fn basic_with_user_and_password_is_encoded() {
        let (prepared, digest) = prepare(&headers("Basic user password"));
        assert_eq!(prepared, headers("Basic dXNlcjpwYXNzd29yZA=="));
        assert_eq!(digest, None);
        let (prepared, _) = prepare(&headers("Basic   user    password"));
        assert_eq!(prepared, headers("Basic dXNlcjpwYXNzd29yZA=="));
        let (prepared, _) = prepare(&headers("Basic üser pässword"));
        assert_eq!(prepared, headers("Basic w7xzZXI6cMOkc3N3b3Jk"));
    }

    #[test]
    fn other_basic_values_are_sent_as_written() {
        for value in [
            "Basic dXNlcjpwYXNzd29yZA==",
            "Basic user my secret pass",
            "Basic user:password",
            "basic user password",
            "Bearer a b",
        ] {
            assert_eq!(prepare(&headers(value)).0, headers(value), "{value}");
        }
    }

    #[test]
    fn digest_shorthand_is_taken_out() {
        let (prepared, digest) = prepare(&headers("Digest Mufasa secret"));
        assert!(prepared.is_empty());
        assert_eq!(
            digest,
            Some(DigestCredentials {
                user: "Mufasa".to_owned(),
                password: "secret".to_owned(),
            })
        );
    }

    fn rfc7616(algorithm: &str) -> Challenge {
        parse_challenge(&format!(
            "Digest realm=\"http-auth@example.org\", qop=\"auth, auth-int\", \
             algorithm={algorithm}, nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", \
             opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\""
        ))
        .expect("challenge")
    }

    fn mufasa(password: &str) -> DigestCredentials {
        DigestCredentials {
            user: "Mufasa".to_owned(),
            password: password.to_owned(),
        }
    }

    #[test]
    fn rfc7616_md5_and_sha256_examples() {
        let cnonce = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";
        let md5 = authorization(
            &mufasa("Circle of Life"),
            &rfc7616("MD5"),
            "GET",
            "/dir/index.html",
            cnonce,
        );
        assert!(
            md5.contains("response=\"8ca523f5e9506fed4657c9700eebdbec\""),
            "{md5}"
        );
        let sha = authorization(
            &mufasa("Circle of Life"),
            &rfc7616("SHA-256"),
            "GET",
            "/dir/index.html",
            cnonce,
        );
        assert_eq!(
            sha,
            "Digest username=\"Mufasa\", realm=\"http-auth@example.org\", \
             nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", uri=\"/dir/index.html\", \
             algorithm=SHA-256, \
             response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\", \
             qop=auth, nc=00000001, cnonce=\"f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ\", \
             opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\""
        );
    }

    #[test]
    fn rfc2617_example() {
        let challenge = parse_challenge(
            "Digest realm=\"testrealm@host.com\", qop=\"auth,auth-int\", \
             nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\", \
             opaque=\"5ccc069c403ebaf9f0171e9517f40e41\"",
        )
        .expect("challenge");
        let value = authorization(
            &mufasa("Circle Of Life"),
            &challenge,
            "GET",
            "/dir/index.html",
            "0a4f113b",
        );
        assert!(
            value.contains("response=\"6629fae49393a05397450978507c4ef1\""),
            "{value}"
        );
        assert!(!value.contains("algorithm"), "{value}");
    }

    #[test]
    fn unsupported_challenges_are_ignored() {
        assert_eq!(parse_challenge("Basic realm=\"x\""), None);
        assert_eq!(
            parse_challenge("Digest realm=\"x\", nonce=\"n\", algorithm=SHA-512-256"),
            None
        );
        assert_eq!(
            parse_challenge("Digest realm=\"x\", nonce=\"n\", qop=\"auth-int\""),
            None
        );
        assert_eq!(parse_challenge("Digest realm=\"x\""), None);
    }
}
