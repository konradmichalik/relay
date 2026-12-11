# Changelog

## 0.1.0 (2026-12-11)

First release: the `relay` CLI and the macOS app, both on one Rust core, verified against `ijhttp` 2025.2 (see `conformance/README.md`).

### CLI

- `relay run` for files and folders with `ijhttp`-compatible exit codes (`0`, `1`, `2`, `3`, `64`, `130`), JUnit and JSON reports (`--report`, `--json`), `--bail` and Ctrl+C handling
- `relay send` for one request, `relay check` to parse and resolve without sending, `relay import curl` to turn a cURL command into a request
- `relay open` and `relay <path>` hand a folder or file to the app
- Environments from `http-client.env.json` and the private env file, globals, dynamic variables, OAuth 2.0 (mock, client credentials, password), Basic and Digest auth, cookies
- Pre-request and response handlers in JavaScript with the `client` and `response` API of the JetBrains HTTP Client
- Timeouts, redirect limit and proxy: `--connect-timeout`, `--socket-timeout`, `--max-redirects`, `--proxy`, `--no-proxy`, and the proxy variables from the environment
- API specs (OpenAPI 3.0, 3.1, Swagger 2.0): `--spec` checks every response against its schema, `--spec-strict` turns deviations into failed checks, `relay spec coverage` lists the endpoints without a request
- `relay check` points out syntax of VS Code REST Client and httpYac files that the JetBrains dialect reads differently
- Workspace trust: `{{$env.NAME}}` and files outside the workspace need `--allow-env` and `--allow-outside-workspace`
- Production guard: writing requests against an environment named like `prod`, `production` or `live` ask first, `--yes` skips the question
- Private values are masked in output, reports and history
- `relay completions` for zsh, bash and fish

### App

- Folder sidebar with requests per file, tabs with preview, editor with highlighting, variable hover (⌘I), missing variables before sending and a send button in every request
- Text/Form toggle: edit a request as a form that changes only the edited bytes of the file
- Response panel with status, checks, timing, redirects, headers and a body view with folding and search; history per request with `[` and `]`, and a Diff tab against an earlier response
- Runner for files and folders (⌘⇧R) with live progress, failures-only filter, re-run failed, JUnit export and the matching `relay run` command
- Variables screen (⌘⇧E): every name a file can see, its value, its source and what it overrides
- API specs from the folder, by URL or from the server: matching operation in each request, docs tab, hover descriptions, completion, schema deviations in the response and endpoint coverage
- Read-only view of the handler and body files a request refers to, also at the line a script error names
- Command palette (⌘K) for requests, commands and variables, new request (⌘N)
- Environment switcher (⌘E), production guard confirmed with ⇧⌘↵, folder trust banner
- Asks before unsaved edits are lost: when you open another folder, quit (⌘Q) or close the window
- Settings: language, launch behaviour, trust and production pattern, network (timeouts, redirects, proxy), theme, font, text size, CLI install, clearing the response history, About with the conformance baseline
- Bundled CLI with "Install command line tool", skipped when relay comes from Homebrew
- English and German

### Known limitations

- The app is not signed or notarised, and will not be; open a downloaded copy the first time with right-click › Open. The Homebrew cask removes the quarantine flag
- The app is macOS only
- Quitting from the Dock, with an Apple Event or at logout does not ask about unsaved edits
- Interactive OAuth flows, importing Postman, HAR and Insomnia files, and other protocols come later
