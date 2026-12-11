# Contributing

## Build from source

Requirements: Rust (the toolchain is pinned in `rust-toolchain.toml`), plus Node.js with npm for the app.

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

## Develop

Test, lint and run commands, the code layout and the conventions are in [`AGENTS.md`](AGENTS.md).

- Commit format: `<type>: <description>`, with type one of feat, fix, refactor, docs, test, chore, perf, ci. One commit per logical change.
- Fixtures are synthetic. Never copy `.http` or env files from client projects into the repository.
- New dependencies must pass `cargo deny check`.
