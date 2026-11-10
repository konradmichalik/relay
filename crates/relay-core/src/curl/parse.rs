use std::fmt::Write as _;

use super::shell::split_words;
use super::{BasicAuth, CurlBody, CurlError, CurlRequest, FormField, FormValue};

/// Flags that take no value and have no equivalent in a `.http` request, with the reason.
const IGNORED_SWITCHES: &[(&str, &str)] = &[
    ("--compressed", "relay sends no Accept-Encoding of its own"),
    ("-k", "relay always verifies TLS certificates"),
    ("--insecure", "relay always verifies TLS certificates"),
    (
        "-L",
        "relay follows redirects unless `# @no-redirect` is set",
    ),
    (
        "--location",
        "relay follows redirects unless `# @no-redirect` is set",
    ),
    ("-s", "output option"),
    ("--silent", "output option"),
    ("-S", "output option"),
    ("--show-error", "output option"),
    ("-i", "output option"),
    ("--include", "output option"),
    ("-v", "output option"),
    ("--verbose", "output option"),
    ("-f", "output option"),
    ("--fail", "output option"),
    ("-g", "relay does not glob URLs"),
    ("--globoff", "relay does not glob URLs"),
    ("-N", "output option"),
    ("--no-buffer", "output option"),
    ("--http1.1", "relay speaks HTTP/1.1"),
    ("--http2", "relay speaks HTTP/1.1"),
];

/// Flags with a value that is skipped together with the flag.
const IGNORED_WITH_VALUE: &[&str] = &[
    "-o",
    "--output",
    "-m",
    "--max-time",
    "--connect-timeout",
    "--retry",
    "-c",
    "--cookie-jar",
    "-w",
    "--write-out",
    "-x",
    "--proxy",
    "--cacert",
    "-E",
    "--cert",
    "--key",
    "--resolve",
    "--max-redirs",
];

/// Short flags that take a value; the value may be attached (`-XPOST`).
const SHORT_WITH_VALUE: &str = "XHdFuAebomcwxE";

pub fn parse_curl(command: &str) -> Result<CurlRequest, CurlError> {
    let words = split_words(command)?;
    let mut words = words.into_iter();
    if words.next().as_deref() != Some("curl") {
        return Err(CurlError::NotCurl);
    }
    let mut builder = Builder::default();
    while let Some(word) = words.next() {
        if word.starts_with("--") {
            let value = takes_value(&word).then(|| words.next()).flatten();
            builder.flag(&word, value);
        } else if word.len() > 1 && word.starts_with('-') {
            builder.short_flags(&word, &mut words);
        } else {
            builder.positional(word);
        }
    }
    builder.finish()
}

fn takes_value(flag: &str) -> bool {
    matches!(
        flag,
        "--request"
            | "--header"
            | "--data"
            | "--data-ascii"
            | "--data-binary"
            | "--data-raw"
            | "--data-urlencode"
            | "--json"
            | "--form"
            | "--form-string"
            | "--user"
            | "--url"
            | "--user-agent"
            | "--referer"
            | "--cookie"
            | "--oauth2-bearer"
    ) || IGNORED_WITH_VALUE.contains(&flag)
}

enum Data {
    Text(String),
    File(String),
}

#[derive(Default)]
struct Builder {
    method: Option<String>,
    url: Option<String>,
    headers: Vec<(String, String)>,
    removed_headers: Vec<String>,
    basic_auth: Option<BasicAuth>,
    data: Vec<Data>,
    json: bool,
    form: Vec<FormField>,
    get: bool,
    head: bool,
    notes: Vec<String>,
}

impl Builder {
    fn short_flags(&mut self, word: &str, words: &mut impl Iterator<Item = String>) {
        for (idx, c) in word.char_indices().skip(1) {
            let flag = format!("-{c}");
            if SHORT_WITH_VALUE.contains(c) {
                let rest = &word[idx + c.len_utf8()..];
                let value = if rest.is_empty() {
                    words.next()
                } else {
                    Some(rest.to_owned())
                };
                self.flag(&flag, value);
                return;
            }
            self.flag(&flag, None);
        }
    }

    fn positional(&mut self, word: String) {
        if self.url.is_none() {
            self.url = Some(word);
        } else {
            self.notes.push(format!(
                "ignored extra argument `{word}`: one request per import"
            ));
        }
    }

    fn flag(&mut self, flag: &str, value: Option<String>) {
        let canonical = long_name(flag);
        let Some(value) = value else {
            self.switch(flag, canonical);
            return;
        };
        match canonical {
            "--request" => self.method = Some(value),
            "--header" => self.header(&value),
            "--data" | "--data-ascii" | "--data-binary" => self.data(flag, value),
            "--data-raw" => self.data.push(Data::Text(value)),
            "--data-urlencode" => self.data.push(Data::Text(url_encode_data(&value))),
            "--json" => {
                self.json = true;
                self.data(flag, value);
            }
            "--form" => self.form(&value),
            "--form-string" => self.form_string(&value),
            "--user" => self.user(&value),
            "--url" => self.positional(value),
            "--user-agent" => self.headers.push(("User-Agent".to_owned(), value)),
            "--referer" => self.headers.push(("Referer".to_owned(), value)),
            "--cookie" => self.cookie(value),
            "--oauth2-bearer" => self
                .headers
                .push(("Authorization".to_owned(), format!("Bearer {value}"))),
            _ => self.notes.push(format!("ignored `{flag} {value}`")),
        }
    }

    fn switch(&mut self, flag: &str, canonical: &str) {
        match canonical {
            "--get" => self.get = true,
            "--head" => self.head = true,
            _ if takes_value(canonical) => {
                self.notes.push(format!("ignored `{flag}`: missing value"));
            }
            _ => match IGNORED_SWITCHES.iter().find(|(name, _)| *name == flag) {
                Some((_, reason)) => self.notes.push(format!("ignored `{flag}`: {reason}")),
                None => self.notes.push(format!("ignored unknown flag `{flag}`")),
            },
        }
    }

    fn header(&mut self, raw: &str) {
        if let Some(name) = raw.strip_suffix(';')
            && !name.contains(':')
        {
            self.headers.push((name.trim().to_owned(), String::new()));
            return;
        }
        let Some((name, value)) = raw.split_once(':') else {
            self.notes.push(format!("ignored header `{raw}`: no colon"));
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        if value.is_empty() {
            // `-H 'Name:'` removes a header curl would add on its own.
            self.removed_headers.push(name.to_owned());
        } else {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }

    fn data(&mut self, flag: &str, value: String) {
        match value.strip_prefix('@') {
            Some("-") => self
                .notes
                .push(format!("ignored `{flag} @-`: reading the body from stdin")),
            Some(path) => self.data.push(Data::File(path.to_owned())),
            None => self.data.push(Data::Text(value)),
        }
    }

    fn form(&mut self, raw: &str) {
        let Some((name, value)) = raw.split_once('=') else {
            self.notes
                .push(format!("ignored form field `{raw}`: no `=`"));
            return;
        };
        let value = if let Some(spec) = value.strip_prefix('@') {
            let mut params = spec.split(';');
            let path = params.next().unwrap_or_default().to_owned();
            let mut content_type = None;
            for param in params {
                match param.split_once('=') {
                    Some(("type", ty)) => content_type = Some(ty.to_owned()),
                    _ => self.notes.push(format!(
                        "ignored `;{param}` of form field `{name}`: the file name is taken from the path"
                    )),
                }
            }
            FormValue::File { path, content_type }
        } else if let Some(path) = value.strip_prefix('<') {
            FormValue::Contents {
                path: path.to_owned(),
            }
        } else {
            FormValue::Text(value.to_owned())
        };
        if let FormValue::File { path, .. } | FormValue::Contents { path } = &value {
            self.notes.push(format!(
                "form field `{name}` reads `{path}` relative to the .http file, not the current directory"
            ));
        }
        self.form.push(FormField {
            name: name.to_owned(),
            value,
        });
    }

    fn form_string(&mut self, raw: &str) {
        let (name, value) = raw.split_once('=').unwrap_or((raw, ""));
        self.form.push(FormField {
            name: name.to_owned(),
            value: FormValue::Text(value.to_owned()),
        });
    }

    fn user(&mut self, raw: &str) {
        let (user, password) = raw.split_once(':').map_or_else(
            || (raw, None),
            |(user, password)| (user, Some(password.to_owned())),
        );
        if password.is_none() {
            self.notes.push(format!(
                "`-u {raw}` has no password; curl would prompt for it, the request uses `{{{{password}}}}`"
            ));
        }
        self.basic_auth = Some(BasicAuth {
            user: user.to_owned(),
            password,
        });
    }

    fn cookie(&mut self, value: String) {
        if value.contains('=') {
            self.headers.push(("Cookie".to_owned(), value));
        } else {
            self.notes.push(format!(
                "ignored `-b {value}`: cookie files are not imported"
            ));
        }
    }

    fn finish(mut self) -> Result<CurlRequest, CurlError> {
        let mut url = self.url.take().ok_or(CurlError::MissingUrl)?;
        if !self.form.is_empty() && !self.data.is_empty() {
            self.notes
                .push("curl refuses `-d` together with `-F`; the form fields are kept".to_owned());
            self.data.clear();
        }
        let body = if self.get {
            self.append_query(&mut url);
            None
        } else {
            self.body()
        };
        if self.has_header("Authorization") && self.basic_auth.take().is_some() {
            self.notes
                .push("ignored `-u`: an explicit Authorization header wins".to_owned());
        }
        self.derived_headers(body.as_ref());
        let method = self.method.take().unwrap_or_else(|| {
            let inferred = if self.head {
                "HEAD"
            } else if body.is_some() {
                "POST"
            } else {
                "GET"
            };
            inferred.to_owned()
        });
        Ok(CurlRequest {
            method,
            url,
            headers: self.headers,
            basic_auth: self.basic_auth,
            body,
            notes: self.notes,
        })
    }

    fn append_query(&mut self, url: &mut String) {
        let mut pairs = Vec::new();
        for data in self.data.drain(..) {
            match data {
                Data::Text(text) => pairs.push(text),
                Data::File(path) => self.notes.push(format!(
                    "ignored `-d @{path}` with `-G`: file data in the query"
                )),
            }
        }
        if pairs.is_empty() {
            return;
        }
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&pairs.join("&"));
    }

    fn body(&mut self) -> Option<CurlBody> {
        if !self.form.is_empty() {
            return Some(CurlBody::Form(std::mem::take(&mut self.form)));
        }
        if let [Data::File(path)] = self.data.as_slice() {
            self.notes.push(format!(
                "the body is read from `{path}` relative to the .http file, not the current directory"
            ));
            return Some(CurlBody::File(path.clone()));
        }
        if self.data.is_empty() {
            return None;
        }
        let parts: Vec<String> = self
            .data
            .drain(..)
            .map(|data| match data {
                Data::Text(text) => text,
                Data::File(path) => {
                    self.notes.push(format!(
                        "`@{path}` together with other data is kept as literal text"
                    ));
                    format!("@{path}")
                }
            })
            .collect();
        Some(CurlBody::Text(parts.join("&")))
    }

    /// The headers curl adds for body flags, unless given or removed with `-H 'Name:'`.
    fn derived_headers(&mut self, body: Option<&CurlBody>) {
        let content_type = match body {
            Some(CurlBody::Text(_) | CurlBody::File(_)) if self.json => "application/json",
            Some(CurlBody::Text(_) | CurlBody::File(_)) => "application/x-www-form-urlencoded",
            _ => return,
        };
        self.derive("Content-Type", content_type);
        if self.json {
            self.derive("Accept", "application/json");
        }
    }

    fn derive(&mut self, name: &str, value: &str) {
        let removed = self
            .removed_headers
            .iter()
            .any(|r| r.eq_ignore_ascii_case(name));
        if !removed && !self.has_header(name) {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(header, _)| header.eq_ignore_ascii_case(name))
    }
}

fn long_name(flag: &str) -> &str {
    match flag {
        "-X" => "--request",
        "-H" => "--header",
        "-d" => "--data",
        "-F" => "--form",
        "-u" => "--user",
        "-A" => "--user-agent",
        "-e" => "--referer",
        "-b" => "--cookie",
        "-G" => "--get",
        "-I" => "--head",
        other => other,
    }
}

/// `--data-urlencode`: `content`, `=content` or `name=content`, content percent-encoded.
fn url_encode_data(raw: &str) -> String {
    match raw.split_once('=') {
        Some(("", content)) => percent_encode(content),
        Some((name, content)) => format!("{name}={}", percent_encode(content)),
        None => percent_encode(raw),
    }
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}
