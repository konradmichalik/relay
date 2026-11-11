//! `relay://open?path=…` handoff from `relay open` (D13).
//!
//! Any website or app can open a `relay://` URL (concept §12), so a URL only ever names a folder
//! or file to show: `open` is the only host, `path` the only parameter read, and the path must be
//! absolute, free of `..` and exist. Nothing is sent, run or written because of a URL.

use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{App, AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_deep_link::DeepLinkExt;

/// Event to the main window with the absolute path to open, read by `ipc.onOpenRequest`.
pub const OPEN_REQUEST_EVENT: &str = "open-request";

const MAIN_WINDOW: &str = "main";

/// Longer URLs are not a path `relay open` produced; the limit keeps parsing cheap.
const MAX_URL_LEN: usize = 8192;

/// File to append `app-received <unix µs>` to, written by `relay open` as well (`scripts/measure-open.sh`).
const TRACE_VAR: &str = "RELAY_TRACE_OPEN";

/// Why a `relay://` URL was ignored.
#[derive(Debug, PartialEq, Eq)]
pub enum Rejected {
    NotOpen,
    TooLong,
    MissingPath,
    DuplicatePath,
    Encoding,
    NotAbsolute,
    ParentDir,
    NotFound,
}

/// The last accepted path. On a cold start the URL arrives before the webview listens, so the
/// frontend takes it once with `take_open_request` after subscribing.
#[derive(Default)]
pub struct PendingOpen(Mutex<Option<String>>);

/// Registers the URL handler; call from `setup` after the deep-link plugin is added.
pub fn setup(app: &App) {
    app.manage(PendingOpen::default());
    let handle = app.handle().clone();
    app.deep_link()
        .on_open_url(move |event| handle_urls(&handle, event.urls()));
    // Linux and Windows pass the launch URL as an argument instead of an event.
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        handle_urls(app.handle(), urls);
    }
}

/// Brings the main window to the front when an open request arrives.
pub fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// Tauri injects `State` by value into commands.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
pub fn take_open_request(pending: State<'_, PendingOpen>) -> Option<String> {
    pending.0.lock().ok().and_then(|mut path| path.take())
}

fn handle_urls(app: &AppHandle, urls: Vec<Url>) {
    for url in urls {
        match parse_open_url(&url).map(|path| path.to_str().map(str::to_owned)) {
            Ok(Some(path)) => deliver(app, path),
            Ok(None) => eprintln!("relay: open request ignored: path is not UTF-8"),
            Err(reason) => eprintln!("relay: open request ignored: {reason:?}"),
        }
    }
}

fn deliver(app: &AppHandle, path: String) {
    if let Ok(mut pending) = app.state::<PendingOpen>().0.lock() {
        *pending = Some(path.clone());
    }
    focus_main(app);
    if let Err(error) = app.emit_to(MAIN_WINDOW, OPEN_REQUEST_EVENT, path) {
        eprintln!("relay: open request not delivered: {error}");
    }
    trace("app-received");
}

/// The canonical path of a `relay://open?path=<absolute path>` URL.
pub fn parse_open_url(url: &Url) -> Result<PathBuf, Rejected> {
    if url.as_str().len() > MAX_URL_LEN {
        return Err(Rejected::TooLong);
    }
    let is_open = url.scheme() == "relay"
        && url.host_str() == Some("open")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(url.path(), "" | "/");
    if !is_open {
        return Err(Rejected::NotOpen);
    }
    let mut values = url
        .query()
        .unwrap_or_default()
        .split('&')
        .filter_map(|pair| pair.strip_prefix("path="));
    let raw = values.next().ok_or(Rejected::MissingPath)?;
    if values.next().is_some() {
        return Err(Rejected::DuplicatePath);
    }
    let decoded = percent_decode(raw).ok_or(Rejected::Encoding)?;
    let path = Path::new(&decoded);
    if !path.is_absolute() {
        return Err(Rejected::NotAbsolute);
    }
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(Rejected::ParentDir);
    }
    std::fs::canonicalize(path).map_err(|_| Rejected::NotFound)
}

/// Strict `%XX` decoding into UTF-8 without NUL; `+` stays `+` (this is not form encoding).
fn percent_decode(raw: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
}

/// Appends `<event> <unix µs>` to the file named in `RELAY_TRACE_OPEN`; off when it is unset.
pub fn trace(event: &str) {
    let Some(file) = std::env::var_os(TRACE_VAR) else {
        return;
    };
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros());
    if let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(log, "{event} {micros}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(url: &str) -> Result<PathBuf, Rejected> {
        parse_open_url(&Url::parse(url).expect("url"))
    }

    fn canonical(path: &std::path::Path) -> PathBuf {
        std::fs::canonicalize(path).expect("canonical")
    }

    #[test]
    fn absolute_existing_folder_is_accepted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let url = format!("relay://open?path={}", dir.path().display());

        assert_eq!(parse(&url), Ok(canonical(dir.path())));
    }

    #[test]
    fn existing_file_is_accepted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("api.http");
        std::fs::write(&file, "GET http://localhost\n").expect("write");

        assert_eq!(
            parse(&format!("relay://open?path={}", file.display())),
            Ok(canonical(&file))
        );
    }

    #[test]
    fn encoded_characters_are_decoded_without_plus_as_space() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("a b+c&d=ü");
        std::fs::create_dir(&folder).expect("mkdir");
        let url = format!(
            "relay://open?path={}/a%20b%2Bc%26d%3D%C3%BC",
            dir.path().display()
        );

        assert_eq!(parse(&url), Ok(canonical(&folder)));
    }

    #[test]
    fn other_parameters_are_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let url = format!(
            "relay://open?line=12&path={}&env=prod&run=1",
            dir.path().display()
        );

        assert_eq!(parse(&url), Ok(canonical(dir.path())));
    }

    #[test]
    fn other_schemes_hosts_and_paths_are_rejected() {
        for url in [
            "https://open?path=/tmp",
            "relay://run?path=/tmp",
            "relay://send?path=/tmp",
            "relay://OPEN?path=/tmp",
            "relay://open/extra?path=/tmp",
            "relay://user@open?path=/tmp",
            "relay://open:8080?path=/tmp",
            "relay:open?path=/tmp",
        ] {
            assert_eq!(parse(url), Err(Rejected::NotOpen), "{url}");
        }
    }

    #[test]
    fn missing_or_repeated_path_is_rejected() {
        assert_eq!(parse("relay://open"), Err(Rejected::MissingPath));
        assert_eq!(parse("relay://open?file=/tmp"), Err(Rejected::MissingPath));
        assert_eq!(
            parse("relay://open?path=/tmp&path=/"),
            Err(Rejected::DuplicatePath)
        );
    }

    #[test]
    fn malformed_encoding_is_rejected() {
        assert_eq!(parse("relay://open?path=/tmp%zz"), Err(Rejected::Encoding));
        assert_eq!(parse("relay://open?path=/tmp%2"), Err(Rejected::Encoding));
        assert_eq!(parse("relay://open?path=/tmp%FF"), Err(Rejected::Encoding));
        assert_eq!(parse("relay://open?path=/tmp%00x"), Err(Rejected::Encoding));
        assert_eq!(parse("relay://open?path="), Err(Rejected::NotAbsolute));
    }

    #[test]
    fn relative_and_parent_paths_are_rejected() {
        assert_eq!(parse("relay://open?path=tmp"), Err(Rejected::NotAbsolute));
        assert_eq!(parse("relay://open?path=./tmp"), Err(Rejected::NotAbsolute));
        assert_eq!(parse("relay://open?path=~/tmp"), Err(Rejected::NotAbsolute));
        assert_eq!(
            parse("relay://open?path=/tmp/../etc"),
            Err(Rejected::ParentDir)
        );
        assert_eq!(
            parse("relay://open?path=/tmp/%2E%2E/etc"),
            Err(Rejected::ParentDir)
        );
    }

    #[test]
    fn missing_path_is_rejected() {
        assert_eq!(
            parse("relay://open?path=/no/such/relay/folder"),
            Err(Rejected::NotFound)
        );
    }

    #[test]
    fn overlong_url_is_rejected() {
        let url = format!("relay://open?path=/{}", "a".repeat(MAX_URL_LEN));

        assert_eq!(parse(&url), Err(Rejected::TooLong));
    }
}
