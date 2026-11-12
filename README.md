# relay

A calm, fast client for `.http` files in the JetBrains HTTP Client dialect. The `.http` files in your repository already describe your API, but running them headless means `ijhttp` and a JDK, and the GUI clients want everything imported into their own format. relay runs the same files as they are: a CLI as one static binary, with `ijhttp`-compatible flags and exit codes so CI scripts can switch by calling `relay run` instead, and a macOS app on the same Rust core that edits and sends the files in place.

## ✨ Features

- **CLI:** `run`, `send`, `check` and `import` for `.http` files, JUnit and JSON reports, `ijhttp`-compatible exit codes ([CLI reference](docs/cli.md))
- **Desktop app:** editor with a send button in every request, response panel with history, runner for files and folders, command palette, environment switcher with a production guard ([Desktop app](docs/app.md))
- **Same results in both:** one Rust core parses, resolves, sends and runs response handlers, verified against `ijhttp` ([conformance](conformance/README.md))

## 🔒 Trust commitments

1. **No account, ever.** No login screen, no "sign in to unlock".
2. **Your files work without relay.** relay never writes anything into `.http` files that IntelliJ cannot read.
3. **Nothing moves behind a paywall later.** If relay is ever monetised, it is through clearly separate additions, never by removing what exists.
4. **No network calls you did not trigger.** No telemetry, no update check without opt-in, no cloud.
5. **If relay dies, nothing is lost.** The repository keeps working in IntelliJ and `ijhttp` (and largely in httpYac and Kulala).
6. **Opening a repository does not expose your machine.** A workspace you have not trusted cannot read files outside itself or your environment variables. On the CLI that takes `--allow-env` and `--allow-outside-workspace`.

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

### Homebrew and installer script

Not released yet. From the first release on, binaries for macOS (Apple Silicon and Intel) and Linux (x86_64 and arm64) are published on GitHub Releases, together with a shell installer and a Homebrew formula:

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

## 🚀 Quick start

```bash
relay run api/ --env local                    # run every .http file below api/
relay send api/books.http#list --env local    # send one request, print the response
relay check api/ --env staging                # parse and resolve without sending
relay import curl 'curl -X POST https://example.test/books -d title=Dune' --to api/books.http
relay .                                       # open the current folder in the app
```

## ⚡ Usage in CI

```bash
relay run api/ --env ci --report junit        # writes reports/report.xml
relay run api/ --env ci --json > result.json  # JSON on stdout, with schemaVersion
relay run api/ --env ci --spec openapi.yaml --spec-strict   # responses must match the spec
relay spec coverage api/ --spec openapi.yaml  # which operations have requests
```

| Exit code | Meaning |
|---|---|
| `0` | All requests sent, all checks passed |
| `1` | At least one check failed (or a spec finding with `--spec-strict`) |
| `2` | Transport error (DNS, connect, TLS, timeout) |
| `3` | Parse or resolve error (syntax, missing variable, missing file, trust rule) |
| `64` | Usage error, detected before any request is sent |
| `130` | Interrupted (Ctrl+C) |

When a run has several kinds of failure, `3` wins over `2`, and `2` over `1`. Output is plain when piped, with `NO_COLOR` or with `CI=true`.

Coming from `ijhttp`: replace `ijhttp` with `relay run`, add `--allow-env` if your files use `{{$env.NAME}}`, and pass `--report --report-dir <dir>` instead of `--report=<dir>`. See [Migrating from ijhttp](docs/cli.md#migrating-from-ijhttp).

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
