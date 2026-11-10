use std::fmt::Write as _;

use super::shell::{quote, quote_bytes};
use super::{CurlBody, CurlRequest, FormField, FormValue};
use crate::exchange::ResolvedRequest;

/// Boundary of imported multipart bodies, as in the `IntelliJ` HTTP Client examples.
const BOUNDARY: &str = "WebAppBoundary";

/// One `.http` request block titled `### Imported from curl`, ending with a line break.
#[must_use]
pub fn to_http(request: &CurlRequest) -> String {
    let mut out = format!(
        "### Imported from curl\n{} {}\n",
        request.method, request.url
    );
    let form = matches!(request.body, Some(CurlBody::Form(_)));
    let multipart = format!("multipart/form-data; boundary={BOUNDARY}");
    let mut wrote_multipart = false;
    for (name, value) in &request.headers {
        let is_multipart = name.eq_ignore_ascii_case("Content-Type")
            && value.to_ascii_lowercase().starts_with("multipart/");
        if form && is_multipart {
            if !wrote_multipart {
                let _ = writeln!(out, "{name}: {multipart}");
                wrote_multipart = true;
            }
            continue;
        }
        let _ = writeln!(out, "{name}: {value}");
    }
    if form && !wrote_multipart {
        let _ = writeln!(out, "Content-Type: {multipart}");
    }
    if let Some(auth) = &request.basic_auth {
        let password = auth.password.as_deref().unwrap_or("{{password}}");
        let _ = writeln!(out, "Authorization: Basic {} {password}", auth.user);
    }
    match &request.body {
        None => {}
        Some(CurlBody::Text(text)) => {
            out.push('\n');
            out.push_str(text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
        Some(CurlBody::File(path)) => {
            let _ = write!(out, "\n< {}\n", relative(path));
        }
        Some(CurlBody::Form(fields)) => {
            out.push('\n');
            for field in fields {
                write_field(&mut out, field);
            }
            let _ = writeln!(out, "--{BOUNDARY}--");
        }
    }
    out
}

fn write_field(out: &mut String, field: &FormField) {
    let _ = writeln!(out, "--{BOUNDARY}");
    let disposition = format!("Content-Disposition: form-data; name=\"{}\"", field.name);
    match &field.value {
        FormValue::Text(text) => {
            let _ = write!(out, "{disposition}\n\n{text}\n");
        }
        FormValue::File { path, content_type } => {
            let file_name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            let _ = writeln!(out, "{disposition}; filename=\"{file_name}\"");
            if let Some(content_type) = content_type {
                let _ = writeln!(out, "Content-Type: {content_type}");
            }
            let _ = write!(out, "\n< {}\n", relative(path));
        }
        FormValue::Contents { path } => {
            let _ = write!(out, "{disposition}\n\n< {}\n", relative(path));
        }
    }
}

/// `.http` file references are relative to the file; a bare name gets `./`.
fn relative(path: &str) -> String {
    if path.starts_with(['.', '/', '~']) {
        path.to_owned()
    } else {
        format!("./{path}")
    }
}

/// The `curl` command that sends `request` the way relay would, quoted for a
/// POSIX shell, one option per continuation line, ending with a line break.
#[must_use]
pub fn to_curl(request: &ResolvedRequest) -> String {
    let mut first = String::from("curl");
    let inferred = if request.body.is_some() {
        "POST"
    } else {
        "GET"
    };
    if request.method == "HEAD" && request.body.is_none() {
        first.push_str(" --head");
    } else if request.method != inferred {
        let _ = write!(first, " -X {}", request.method);
    }
    if request.options.follow_redirects {
        first.push_str(" -L");
    }
    let _ = write!(first, " {}", quote(&request.url));
    let mut lines = vec![first];
    for (name, value) in &request.headers {
        lines.push(header_option(name, value));
    }
    if let Some(body) = &request.body {
        let has_content_type = request
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("Content-Type"));
        if !has_content_type {
            // curl would add `application/x-www-form-urlencoded`; relay sends none.
            lines.push(format!("-H {}", quote("Content-Type:")));
        }
        lines.push(format!("--data-binary {}", quote_bytes(body)));
    }
    let mut out = lines.join(" \\\n  ");
    out.push('\n');
    out
}

/// `Authorization: Basic user password` (the `.http` shorthand) becomes `-u user:password`.
fn header_option(name: &str, value: &str) -> String {
    if name.eq_ignore_ascii_case("Authorization")
        && let Some(credentials) = value.strip_prefix("Basic ")
        && let Some((user, password)) = credentials.trim().split_once(' ')
    {
        return format!("-u {}", quote(&format!("{user}:{}", password.trim())));
    }
    format!("-H {}", quote(&format!("{name}: {value}")))
}
