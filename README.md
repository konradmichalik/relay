# relay

A calm, fast client for `.http` files in the JetBrains HTTP Client dialect. The `.http` files in your repository already describe your API, but running them headless means `ijhttp` and a JDK, and the GUI clients want everything imported into their own format. relay runs the same files as they are, as one static binary, with `ijhttp`-compatible flags and exit codes so CI scripts can switch by calling `relay run` instead. A desktop app on the same Rust core follows later; this repository currently ships the CLI.

## 🔒 Trust commitments

1. **No account, ever.** No login screen, no "sign in to unlock".
2. **Your files work without relay.** relay never writes anything into `.http` files that IntelliJ cannot read.
3. **Nothing moves behind a paywall later.** If relay is ever monetised, it is through clearly separate additions, never by removing what exists.
4. **No network calls you did not trigger.** No telemetry, no update check without opt-in, no cloud.
5. **If relay dies, nothing is lost.** The repository keeps working in IntelliJ and `ijhttp` (and largely in httpYac and Kulala).
6. **Opening a repository does not expose your machine.** A workspace you have not trusted cannot read files outside itself or your environment variables. On the CLI that takes `--allow-env` and `--allow-outside-workspace`.

## 🔥 Installation

### Requirements

- macOS or Linux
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

## 🚀 Quick start

```bash
relay run api/ --env local                    # run every .http file below api/
relay send api/books.http#list --env local    # send one request, print the response
relay check api/ --env staging                # parse and resolve without sending
relay import curl 'curl -X POST https://example.test/books -d title=Dune' --to api/books.http
```

## ⚡ Usage in CI

```bash
relay run api/ --env ci --report junit        # writes reports/report.xml
relay run api/ --env ci --json > result.json  # JSON on stdout, with schemaVersion
```

| Exit code | Meaning |
|---|---|
| `0` | All requests sent, all checks passed |
| `1` | At least one check failed |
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
| [`docs/output-schema.md`](docs/output-schema.md) | JSON report format (`--json`, `--report json`) |
| [`docs/concept.md`](docs/concept.md) | Product concept, UX, trust model |
| [`docs/implementation.md`](docs/implementation.md) | Decisions, milestones, deviations from the concept |
| [`conformance/README.md`](conformance/README.md) | How relay is compared against `ijhttp` |

## ⭐ License

[MIT](LICENSE)
