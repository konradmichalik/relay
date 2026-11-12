//! The request as a pre-request handler sees it (`request.url`, `request.headers`,
//! `request.body`): the text as written and the text with every reference that can be resolved
//! at that point substituted.

use std::collections::BTreeMap;
use std::path::Path;

use crate::syntax::{ParsedFile, Request, VariableRef};

use super::request::{Missing, Mode, Resolver};
use super::{DynamicKey, ResolveContext, body, url};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderView {
    pub name: String,
    pub raw: String,
    pub substituted: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestView {
    pub method: String,
    /// With `http://` added like the sent URL, but not encoded.
    pub url_raw: String,
    pub url_substituted: String,
    pub headers: Vec<HeaderView>,
    /// `None` for a request without a body. File parts are included, unsubstituted.
    pub body_raw: Option<String>,
    pub body_substituted: Option<String>,
    /// Dynamic values drawn for the substituted texts; resolving with them as
    /// [`ResolveContext::pinned_dynamic`] sends the same values.
    pub dynamic: BTreeMap<DynamicKey, String>,
}

/// Never fails: references without a value stay as written, unreadable body files are left
/// out. Resolving the request reports those problems.
#[must_use]
pub fn view(file: &ParsedFile, request: &Request, ctx: &ResolveContext) -> RequestView {
    let base = file.path.parent().unwrap_or(Path::new(""));
    let mut raw = Resolver::with_mode(file, ctx, Mode::Raw);
    let mut sub = Resolver::with_mode(file, ctx, Mode::Substituted);
    let url_refs: Vec<&VariableRef> = request.url.variables.iter().collect();
    let url_substituted = sub.substitute(
        &request.url.text,
        &url_refs,
        request.url.span,
        Missing::Error,
    );
    let headers: Vec<HeaderView> = request
        .headers
        .iter()
        .map(|header| {
            let refs: Vec<&VariableRef> = header.variables.iter().collect();
            HeaderView {
                name: header.name.value.clone(),
                raw: header.value.value.clone(),
                substituted: sub.substitute(
                    &header.value.value,
                    &refs,
                    header.value.span,
                    Missing::Error,
                ),
            }
        })
        .collect();
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    let body_raw = request
        .body
        .as_ref()
        .map(|b| text(body::build(&mut raw, base, b)));
    let body_substituted = request
        .body
        .as_ref()
        .map(|b| text(body::build(&mut sub, base, b)));
    let host = |pick: fn(&HeaderView) -> &str| {
        headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("host"))
            .map(|h| pick(h).to_owned())
    };
    let raw_host = host(|h| &h.raw);
    let sub_host = host(|h| &h.substituted);
    RequestView {
        method: request.method.value.clone(),
        url_raw: url::absolute(&request.url.text, raw_host.as_deref()),
        url_substituted: url::absolute(&url_substituted, sub_host.as_deref()),
        body_raw,
        body_substituted,
        dynamic: sub.scope.drawn,
        headers,
    }
}
