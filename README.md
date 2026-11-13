<p align="center">
  <img src="app/src-tauri/icons/128x128.png" width="96" height="96" alt="relay logo">
</p>

<h1 align="center">relay</h1>

A calm, fast client for `.http` files in the JetBrains HTTP Client dialect. relay runs the files already in your repository as they are: a CLI as one static binary with `ijhttp`-compatible flags and exit codes, and a macOS app on the same Rust core that edits and sends them in place.

> [!NOTE]
> relay is a prototype in beta. Expect rough edges and changes between releases.

## ✨ Features

- **CLI:** `run`, `send`, `check` and `import` for `.http` files, JUnit and JSON reports, `ijhttp`-compatible exit codes ([CLI reference](docs/cli.md))
- **Desktop app:** editor with a send button in every request, response panel with history, runner for files and folders, command palette, environment switcher with a production guard ([Desktop app](docs/app.md))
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

Not released yet, and the first release is not signed or notarised (see [known limitations](docs/app.md#known-limitations)). To build it from source you also need Node.js with npm:

```bash
cd app
npm ci
npm run tauri -- build --bundles app    # target/release/bundle/macos/relay.app
```

The bundle contains the CLI; Settings › Terminal links it to `/usr/local/bin/relay`.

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
