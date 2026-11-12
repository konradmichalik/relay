# Desktop app

The relay app opens a folder of `.http` files, edits them in place and sends requests on the same Rust core as the CLI. It never imports files into its own format and never writes anything into them that IntelliJ cannot read.

Table of contents:

- [Opening a folder](#opening-a-folder)
- [Sending and running](#sending-and-running)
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
- **Run a file or folder** with ⌘⇧R, Test File in the tab bar, or Test in the sidebar context menu. The runner replaces the response panel and shows live progress, results grouped by file, a failures-only filter, Re-run Failed, JUnit export and the equivalent `relay run` command to copy. ⎋ or "‹ Response" goes back.
- **Production guard:** an environment whose name matches `prod|production|live` (configurable per folder) asks before `POST`, `PUT`, `PATCH` and `DELETE`. Confirm with ⇧⌘↵, cancel with ⎋.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| ⌘↵ | Send the request under the cursor |
| ⇧⌘↵ / ⎋ | Confirm or cancel the production guard |
| ⌘. | Cancel the running file run, otherwise the running send |
| ⌘⇧R | Test the current file |
| ⌘E | Switch environment |
| ⌘K | Command palette: requests, commands and variables (`>` commands, `#` requests, `$` variables) |
| ⌘I | Value, source and overrides of the variable under the cursor |
| ⌘O | Open a folder (recent folders are in File › Open Recent) |
| ⌘⇧I | Import a cURL command into a new `.http` file |
| ⌘S | Save |
| ⌘W / ⌘⇧T | Close tab / reopen closed tab |
| ⌘1 to ⌘9 | Switch to tab 1 to 9 |
| ⌘⇧A | Show all tabs |
| ⌘B / ⌘⌥R | Toggle sidebar / toggle response panel |
| ⌘F / ⌘⇧F | Search in the focused editor or body view / find in the response |
| `[` / `]` | Older / newer response |
| ⌘, | Settings |
| ⎋ | Close the runner, cancel a running send, close sheets |

## Settings

Settings (⌘,) are stored in the app data folder, never in the repository.

| Section | What is inside |
|---|---|
| General | Interface language (switching reloads the window and closes tabs), on launch: start window or last folder, check for updates (off by default; when on, one request to the GitHub releases API at most once a day after launch, Check now on demand) |
| Workspace | Trust of the open folder, production pattern |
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

- The 0.1 app is not signed or notarised. macOS blocks the first launch; open it with right-click › Open, or remove the quarantine flag with `xattr -dr com.apple.quarantine /Applications/relay.app`.
- macOS only. The core and CLI run on Linux, the app is not built for it yet.
- No network settings: timeouts (60 s), the proxy from the environment and the redirect limit are fixed for now.
