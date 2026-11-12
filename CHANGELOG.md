# Changelog

## 0.1.0 (unreleased)

First release: the `relay` CLI and the macOS app, both on one Rust core.

### CLI

- `relay run` for files and folders with `ijhttp`-compatible exit codes (`0`, `1`, `2`, `3`, `64`, `130`), JUnit and JSON reports (`--report`, `--json`), `--bail` and Ctrl+C handling
- `relay send` for one request, `relay check` to parse and resolve without sending, `relay import curl` to turn a cURL command into a request
- `relay open` and `relay <path>` hand a folder or file to the app
- Environments from `http-client.env.json` and the private env file, globals, dynamic variables, OAuth 2.0 (client credentials, password), Basic and Digest auth, cookies, proxy from the environment
- Response handlers in JavaScript with the `client` and `response` API of the JetBrains HTTP Client
- Workspace trust: `{{$env.NAME}}` and files outside the workspace need `--allow-env` and `--allow-outside-workspace`
- Production guard: writing requests against an environment named like `prod`, `production` or `live` ask first, `--yes` skips the question
- `relay completions` for zsh, bash and fish

### App

- Folder sidebar with requests per file, tabs with preview, editor with highlighting, variable hover (⌘I), missing variables before sending and a send button in every request
- Response panel with status, checks, timing, redirects, headers and a body view with folding and search; history per request with `[` and `]`
- Runner for files and folders (⌘⇧R) with live progress, failures-only filter, re-run failed, JUnit export and the matching `relay run` command
- Command palette (⌘K) for requests, commands and variables
- Environment switcher (⌘E), production guard confirmed with ⇧⌘↵, folder trust banner
- Settings: language, launch behaviour, trust and production pattern, theme, font, text size, CLI install, clearing the response history, About with the conformance baseline
- Bundled CLI with "Install command line tool", skipped when relay comes from Homebrew
- English and German

### Known limitations

- The app is not signed or notarised; open it the first time with right-click › Open
- The app is macOS only
- Pre-request handlers, interactive OAuth flows and network settings (timeouts, proxy) come later

Verified against `ijhttp` 2025.2 (see `conformance/README.md`).
