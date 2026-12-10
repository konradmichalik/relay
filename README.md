<p align="center">
  <img src="app/src-tauri/icons/128x128.png" width="96" height="96" alt="relay logo">
</p>

<h1 align="center">relay</h1>

A calm, fast client for `.http` files in the JetBrains HTTP Client dialect. relay runs the files already in your repository as they are: a CLI as one static binary with `ijhttp`-compatible flags and exit codes, and a macOS app on the same Rust core that edits and sends them in place.

> [!NOTE]
> relay is a prototype in beta. Expect rough edges and changes between releases.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-dark.png">
    <img src="docs/images/app-light.png" width="680" alt="The relay app showing catalog.http with the List books request and its 200 response, a passed check and the matching API spec operation">
  </picture>
</p>

## ✨ Features

- **CLI:** `run`, `send`, `check` and `import` for `.http` files, JUnit and JSON reports, `ijhttp`-compatible exit codes, response checks against an OpenAPI spec ([CLI reference](docs/cli.md))
- **Desktop app:** editor with a send button in every request, form view, response panel with history and diff, runner for files and folders, API spec docs, command palette, environment switcher with a production guard ([Desktop app](docs/app.md))
- **Same results in both:** one Rust core parses, resolves, sends and runs response handlers, verified against `ijhttp` ([conformance](conformance/README.md))

## 🔥 Installation

### Requirements

- CLI: macOS or Linux
- App: macOS 13 or later
- To build from source: Rust (the toolchain is pinned in `rust-toolchain.toml`)

### From source

```bash
git clone https://github.com/konradmichalik/relay.git
cd relay
cargo install --locked --path crates/relay-cli
```

### Homebrew

Not released yet. From the first release on, relay installs with Homebrew:

```bash
brew install konradmichalik/tap/relay
```

### Desktop app

Not released yet, and the first release is not signed or notarised: macOS blocks the first launch, open it with right-click › Open ([known limitations](docs/app.md#known-limitations)). To build it from source you also need Node.js with npm:

```bash
cd app
npm ci
npm run tauri -- build --bundles app    # target/release/bundle/macos/relay.app
```

The bundle contains the CLI; Settings › Terminal links it to `/usr/local/bin/relay`.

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

## 📚 Documentation

| Page | What is inside |
|---|---|
| [`docs/cli.md`](docs/cli.md) | Every command and flag, exit codes, environments, variables, workspace trust, production guard |
| [`docs/app.md`](docs/app.md) | The desktop app: opening folders, sending and running, keyboard shortcuts, settings, installing the CLI |
| [`docs/output-schema.md`](docs/output-schema.md) | JSON report format (`--json`, `--report json`) |
| [`docs/concept.md`](docs/concept.md) | Product concept, UX, trust model |
| [`docs/implementation.md`](docs/implementation.md) | Decisions, milestones, deviations from the concept |
| [`docs/ipc.md`](docs/ipc.md) | Contract between the app's frontend and its Rust backend |
| [`CHANGELOG.md`](CHANGELOG.md) | Release notes |
| [`conformance/README.md`](conformance/README.md) | How relay is compared against `ijhttp` |

## ⭐ License

[MIT](LICENSE)
