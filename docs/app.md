# Desktop app

The relay app opens a folder of `.http` files, edits them in place and sends requests on the same Rust core as the CLI. It never imports files into its own format and never writes anything into them that IntelliJ cannot read.

Table of contents:

- [Opening a folder](#opening-a-folder)
- [Sending and running](#sending-and-running)
- [Comparing responses](#comparing-responses)
- [Form view](#form-view)
- [API specs](#api-specs)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Settings](#settings)
- [Command line tool](#command-line-tool)
- [Known limitations](#known-limitations)

## Opening a folder

The start window offers Open Folder (⌘O), the recent folders, the bundled example workspace and, when the CLI is not installed yet, Install command line tool. There is no account and no tour.

From a terminal, `relay .` opens the current folder in the app and `relay api/books.http` opens the file's folder with the file:

```bash
cd ~/code/bookshelf
relay .
```

A folder you open is untrusted until you trust it in the banner. Untrusted folders send requests, but `{{$env.NAME}}` and body or handler files outside the folder stay blocked, the same rule as `--allow-env` and `--allow-outside-workspace` on the CLI.

## Sending and running

- **Send** the request under the cursor with ⌘↵ or the send chip in the active request block. The response panel shows status, checks, timing, headers and the body. JSON, text, XML and HTML source get a read-only view with folding and ⌘F search.
- **History:** `[` and `]` in the response panel step through the stored responses of the request (the last 50, private values masked, `# @no-log` requests not stored).
- **Diff:** the Diff tab compares the shown response with an earlier one of the same request ([Comparing responses](#comparing-responses)).
- **Run a file or folder** with ⌘⇧R, Test File in the tab bar, or Test in the sidebar context menu. The runner replaces the response panel and shows live progress, results grouped by file, a failures-only filter (kept, like Stop at first failure, until the window closes), Re-run Failed, JUnit export and the equivalent `relay run` command to copy. ⎋ or "‹ Response" goes back.
- **Variables:** hovering `{{name}}` (or ⌘I) shows its value, source and what it overrides. A name the request's pre-request handler sets shows "Set by the pre-request handler"; its value is known only when the request is sent.
- **Variables screen:** View › Variables (⌘⇧E, or "Variables" in the command palette) replaces the response panel, like the runner, and lists every name the active file can see in the selected environment: public and private env file, in-place `@name = value` lines, runtime globals of this window and names the file's pre-request handlers set. Each row shows the effective value, the source that decides it with file and line, and the sources it overrides. Names the file uses but nothing defines come first, marked "missing", with a field to save a value into the private env file. Private values show as `***`; Reveal shows one value until you hide it, reload or close the screen. An in-place variable's location opens the file at that line; env file locations show as `path:line` with a copy button, since the editor opens only `.http` files. The environment switches in place, the list filters by search (name, visible value, file), "Missing only" or the deciding source, and Clear session globals forgets the `client.global` values. Values given with Use once are never kept and do not appear. ⎋ or "‹ Response" goes back.
- **Production guard:** an environment whose name matches `prod|production|live` (configurable per folder) asks before `POST`, `PUT`, `PATCH` and `DELETE`. Confirm with ⇧⌘↵, cancel with ⎋.

## Comparing responses

The Diff tab sits next to Body, Header and Raw once the request has an earlier response in history. It compares the shown response (the latest, or the one `[` and `]` stepped to) with the response before it; ‹ and › (or `{` and `}`) pick an older base. The tab stays open while `[` and `]` step through history, so each response can be compared with its predecessor.

The summary line reads like `Status 200 → 404 · 3 headers · 5 fields changed`, followed by sections for status, headers and body. Every change carries `+` (added), `−` (removed) or `~` (changed) and the word for screen readers; colour only repeats it.

- **Headers** compare by name without case; a repeated header compares as one list in order. Headers that change on every response (`Date`, `Age`, `ETag`, `Expires`, `Last-Modified`, request and trace ids, rate limit counters) are hidden until you tick Volatile headers.
- **JSON bodies** compare field by field. Each change lists its JSON pointer with the old and the new value side by side; arrays compare by index, and a length change is noted. Clicking the pointer of an added or changed field shows it in the JSON body.
- **Text bodies** up to 256 KB compare line by line, with two lines of context around each change.
- **Binary or larger bodies** compare by size only.
- **Stored values** are compared as stored: private values masked as `***` compare equal even when the secret behind them changed, and a body history cut at 1 MB makes the body comparison partial, which the tab says.

## Form view

The Text/Form toggle in the tab bar, next to "Test file" (⌥⌘F, View › Toggle Form View) shows the request under the cursor as a form. The choice is kept per tab. ⌘/ stays "toggle comment" in the text.

- **Sections only when used:** name, method and URL are always there; Query parameters, Headers and Body appear when the request has them. "Add to the request" adds a missing one. Rows move up and down and are removed with the buttons at their end. With several requests in the file, the Request picker switches between them.
- **Writes into the file:** a field is written when it loses focus or on ↵, as one change of the editor text: the tab turns dirty, ⌘S saves, and ⌘Z undoes the last form change (as long as the focused field holds nothing unwritten). Only the edited part changes in the file; comments, directives, blank lines, line endings and `{{variables}}` stay as written, and nothing is written that IntelliJ reads differently.
- **Read-only parts:** handlers, `>>` redirects and bodies with `< file` parts (multipart uploads) show as text with "Edit in text", which switches to the text with the cursor on that line. A request with a syntax error opens in the text.
- **Read-only files** keep the text view; the Form button shows a lock.

## API specs

relay reads OpenAPI 3.0 and 3.1 and Swagger 2.0 specs as a layer over the `.http` files; nothing is imported and nothing is written into the files except what you choose to insert ([docs/spec.md](spec.md)).

- **Where specs come from:** files in the folder (`openapi.*`, `swagger.*`, `*.openapi.*`, specs below `docs/`, `api/` or `spec/`), re-read when they change; a spec by URL in Settings › Workspace, fetched only when you click Load or Reload and kept in the app data with its date; and Ask the server, which tries `/openapi.json`, `/v3/api-docs`, `/swagger.json` and `/api-docs` on the host of the active file's first request.
- **Block header:** each request shows the operation it matches with the selected environment ("POST /auth/login · Log in"), "not in spec", or a chooser when several operations match. The choice is remembered per request in the app data.
- **Docs tab:** summary, description, parameters, request body and documented responses with their schemas (nested objects collapsed) and examples, plus the spec file and line. Before the first send the response panel shows the docs right away.
- **Body hover:** in a JSON response, hovering a key (or ⌘I with the cursor in it) shows type, required, description and the schema it comes from for that status. Keys the schema does not list get a dotted underline.
- **Schema deviations:** the spec check line under the response counts the deviations; opened, each one is a button that shows its field in the JSON body. Deviating fields carry a wavy underline and the deviation as tooltip (a missing required field marks the object it is missing from).
- **Coverage:** the bottom of the sidebar says how many endpoints of the loaded specs have a request in the saved files ("12 of 13 endpoints have requests"). Click it for the endpoints without one; choosing an endpoint appends a request for it to the active file.
- **Completion:** endpoints on the request line, query parameters and their values, JSON body keys and enum values. The command palette lists the endpoints (`/` filter); ↵ opens a request that matches, ⌥↵ appends a new ordinary request for the endpoint to the active file.
- **Invalid spec:** the status bar names the file and line; only that spec's features are off.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| ⌘↵ | Send the request under the cursor |
| ⇧⌘↵ / ⎋ | Confirm or cancel the production guard |
| ⌘. | Cancel the running file run, otherwise the running send |
| ⌘⇧R | Test the current file |
| ⌘E | Switch environment |
| ⌘K | Command palette: requests, endpoints, commands and variables (`>` commands, `#` requests, `/` endpoints, `$` variables) |
| ⌥↵ | In the palette, on an endpoint: append a new request for it to the active file |
| ⌃Space | Complete endpoints, parameters and body keys from the spec |
| ⌘I | Value, source and overrides of the variable under the cursor; in a JSON response body, the documented field under the cursor |
| ⌘O | Open a folder (recent folders are in File › Open Recent) |
| ⌘N | New request: adds a blank request to the end of the open file, on the base URL the file already uses |
| ⌘⇧I | Import a cURL command into a new `.http` file |
| ⌘S | Save |
| ⌘W / ⌘⇧T | Close tab / reopen closed tab |
| ⌘1 to ⌘9 | Switch to tab 1 to 9 |
| ⌘⇧A | Show all tabs |
| ⌘⇧E | Show or hide the variables screen |
| ⌘B / ⌘⌥R | Toggle sidebar / toggle response panel |
| ⌥⌘F | Text or form view of the active tab |
| ⌘F / ⌘⇧F | Search in the focused editor or body view / find in the response |
| `[` / `]` | Older / newer response |
| `{` / `}` | In the Diff tab: older / newer base to compare with |
| ⌘, | Settings |
| ⎋ | Close the runner, cancel a running send, close sheets |

## Settings

Settings (⌘,) are stored in the app data folder, never in the repository.

| Section | What is inside |
|---|---|
| General | Interface language (switching reloads the window and closes tabs), on launch: start window or last folder, check for updates (off by default; when on, one request to the GitHub releases API at most once a day after launch, Check now on demand; Open release page opens the release of the version found) |
| Workspace | Trust of the open folder, production pattern, API specs (found in the folder, by URL, Ask the server) |
| Network | Connect and read timeout in seconds (60 by default), maximum redirects (10), proxy: environment variables (default), no proxy or a manual `http://` proxy with a no-proxy list. App-wide, for every run and send; a request's directives still win. Proxy credentials are refused, they belong into `HTTPS_PROXY`. The runner's CLI command repeats every value that differs from the default |
| Appearance | Theme (system, light, dark), font (IBM Plex or system), text size |
| Terminal | CLI install status with install, reinstall and uninstall, how `relay .` and `relay://open` links work, shell completions, a detected local `ijhttp` |
| Privacy | What relay stores and sends (no telemetry, no network on launch unless the update check is on), clear the response history of the open folder |
| About | Version, the `ijhttp` version this release was verified against, the trust commitments, links, license |

## Command line tool

The app bundle contains the CLI. Settings › Terminal › Install command line tool links it to `/usr/local/bin/relay`; macOS asks for an administrator password when that folder is not writable for you. Uninstall removes the link only if it points into this app.

The app does not install the CLI when relay already comes from Homebrew (the cask depends on the formula), when another `relay` sits at `/usr/local/bin/relay`, or while the app still runs from the disk image. Move it to Applications first.

Shell completions come from the CLI:

```bash
relay completions zsh > ~/.zfunc/_relay
```

## Known limitations

- The app is not signed or notarised, and will not be. macOS blocks the first launch of a downloaded copy; open it with right-click › Open, or remove the quarantine flag with `xattr -dr com.apple.quarantine /Applications/relay.app`. The Homebrew cask removes the flag on install.
- macOS only. The core and CLI run on Linux, the app is not built for it yet.
- Quitting from the Dock, with an Apple Event or at logout does not ask about unsaved edits. Quit (⌘Q) and the window's close button do.
