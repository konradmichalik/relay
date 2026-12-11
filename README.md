<div align="center">

<img src="app/src-tauri/icons/128x128.png" alt="" width="96">

# relay

A calm, fast client for `.http` files in the JetBrains HTTP Client dialect.<br>
Learn more at <a href="https://konradmichalik.github.io/relay/">konradmichalik.github.io/relay</a>

[![CI](https://github.com/konradmichalik/relay/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/konradmichalik/relay/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/konradmichalik/relay)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-dark.png">
  <img src="docs/images/app-light.png" width="680" alt="The relay app showing catalog.http with the List books request and its 200 response, a passed check and the matching API spec operation">
</picture>

</div>

---

relay runs the request files already in your repository as they are: no import, no account, no new format. A macOS app edits and sends them in place, and a CLI runs the same files in CI.

> [!NOTE]
> relay is a prototype in beta. Expect rough edges and changes between releases.

## ✨ Features

- [**CLI**](docs/cli.md): `run`, `send`, `check` and `import` for `.http` files, JUnit and JSON reports, `ijhttp`-compatible flags and exit codes
- [**Desktop app**](docs/app.md): editor with a send button in every request, form view, response history and diff, runner, command palette, environment switcher with a production guard
- [**API specs**](docs/spec.md): OpenAPI 3.0, 3.1 and Swagger 2.0 for completion and hover docs, a schema check on every response and a coverage report of endpoints without a request
- [**Response handlers**](docs/script-api.md): the `client` and `response` script API of the JetBrains HTTP Client, including `client.test`
- [**Same results in both**](conformance/README.md): app and CLI share one Rust core, checked against `ijhttp`

## 🔥 Installation

### Requirements

- CLI: macOS or Linux
- App: macOS 13 or later
- To build from source: Rust (the toolchain is pinned in `rust-toolchain.toml`), plus Node.js with npm for the app

### From source

```bash
git clone https://github.com/konradmichalik/relay.git
cd relay
cargo install --locked --path crates/relay-cli
```

To build the app as well:

```bash
cd app
npm ci
npm run tauri -- build --bundles app    # target/release/bundle/macos/relay.app
```

The bundle contains the CLI. Settings › Terminal links it to `/usr/local/bin/relay`.

### Homebrew

Not released yet. From the first release on: the CLI as a formula, the app as a cask that depends on it.

```bash
brew install konradmichalik/tap/relay
brew install --cask konradmichalik/tap/relay-app
```

> [!IMPORTANT]
> The first app release is not signed or notarised. macOS blocks the first launch: open the app with right-click › Open ([known limitations](docs/app.md#known-limitations)).

## 🚀 Quick start

Put a request in a `.http` file, with a check on the response:

```http
### List books
GET {{host}}/books
Accept: application/json

> {%
  client.test("responds with 200", () => client.assert(response.status === 200));
%}
```

Name the host in `http-client.env.json` next to it, and replace it with your API:

```json
{ "local": { "host": "https://api.example.com" } }
```

```bash
relay run books.http --env local
```

```text
books.http  1 request  1 ms
  ✓ GET  List books  200 · 1 ms · 1 check
1 request · 1 passed · 0 failed · 0 errors · 0.0 s
```

The exit code is `0` when every request and check passed ([exit codes](docs/cli.md#exit-codes)). With the app installed, `relay .` opens the folder in it.

## ⚡ Usage

| Command | What it does | Example |
|---|---|---|
| `relay run` | Runs files or folders in order and reports every request and check | `relay run api/ --env staging` |
| `relay send` | Sends one request and prints the response, without running handlers | `relay send books.http --env local` |
| `relay check` | Parses and resolves requests without sending them | `relay check api/ --env local` |
| `relay import curl` | Turns a curl command into a `.http` request | `pbpaste \| relay import curl --to api/books.http` |
| `relay spec coverage` | Lists the spec's operations with and without a request | `relay spec coverage api/ --spec openapi.yaml` |
| `relay open` | Opens a folder or file in the app, short form `relay <path>` | `relay .` |
| `relay completions` | Prints a completion script for zsh, bash or fish | `relay completions zsh > ~/.zfunc/_relay` |

Add `--spec openapi.yaml` to `relay run` to compare every response with the spec. Flags, reports and the migration path from `ijhttp` are in the [CLI reference](docs/cli.md).

## 📚 Documentation

| Page | What is inside |
|---|---|
| [`docs/cli.md`](docs/cli.md) | Every command and flag, exit codes, environments, variables, workspace trust, production guard, migrating from `ijhttp` |
| [`docs/app.md`](docs/app.md) | The desktop app: opening folders, sending and running, keyboard shortcuts, settings, installing the CLI, known limitations |
| [`docs/spec.md`](docs/spec.md) | How OpenAPI and Swagger specs are detected, loaded and checked, and where the checks stop |
| [`docs/script-api.md`](docs/script-api.md) | Which members of the JetBrains script API relay implements, and what it does with the rest |
| [`docs/output-schema.md`](docs/output-schema.md) | JSON report format (`--json`, `--report json`) |
| [`docs/benchmarks.md`](docs/benchmarks.md) | Baseline timings against the performance budget |
| [`docs/concept.md`](docs/concept.md) | Product concept, UX, trust model |
| [`docs/implementation.md`](docs/implementation.md) | Decisions, milestones, deviations from the concept |
| [`docs/ipc.md`](docs/ipc.md) | Contract between the app's frontend and its Rust backend |
| [`CHANGELOG.md`](CHANGELOG.md) | Release notes |
| [`conformance/README.md`](conformance/README.md) | How relay is compared against `ijhttp` |

## 🧑‍💻 Contributing

Build, test and lint commands, the code layout and the commit format are in [`AGENTS.md`](AGENTS.md). Fixtures are synthetic: never copy `.http` or env files from client projects into the repository.

## 💎 Credits

Icons by [Tabler Icons](https://tabler.io/icons) (MIT). The request format and script API follow the [JetBrains HTTP Client](https://www.jetbrains.com/help/idea/exploring-http-syntax.html).

## ⭐ License

This project is licensed under [MIT](LICENSE).
