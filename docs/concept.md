# relay: a calm, fast desktop client for `.http` files

> Concept version 1.3 · November 2026 (fact-checked against the JetBrains documentation, see §11.3; aligned with the design canvas after review comments)
> Status: **approved for implementation.** Frozen until M0 and M2 deliver measurements; then revised with data. Every number in this document is a **target to validate**, not a measured fact.
> Companion document: `docs/implementation.md` (plan, repository layout, issues, conformance suite).
> Changes in 1.3 (pre-M0 review): workspace trust model (§12.1), platform TLS verification, CLI production guard, exit code precedence, MVP scope of the form toggle and "Diff to previous" clarified, launch handoff via URL scheme, Homebrew packaging, signal colours that pass non-text contrast, `.rest` files, UI test strategy, facts still to verify marked ⚠.

---

## 0. Summary

relay is a macOS-first desktop app (Tauri 2 + Rust core) that opens the `.http` files already living in a repository and lets you send, inspect and test them with a GUI that is calmer and faster than Postman-style clients.

Three ideas carry the product:

1. **The file is the source of truth.** No import into a database, no proprietary format, no account. relay reads and writes plain `.http` files in the JetBrains HTTP Client dialect, so the same files keep working in PhpStorm/IntelliJ and `ijhttp`, and largely in httpYac and Kulala.
2. **Clarity over feature density.** One representation per piece of state, details only when they carry information, one accent colour for action.
3. **Fast from anywhere, especially the terminal.** `relay .` opens the current folder in under half a second; `relay run api/ --env staging` runs the same files headless in CI with JUnit or JSON output.

The positioning in one line: **relay is to `.http` what Bruno is to `.bru`, minus the lock-in.**

---

## 0.1 Decisions

| Topic | Decision | Notes |
|---|---|---|
| Name | **relay** | Collision with Meta's Relay (GraphQL) accepted. Package names fall back to `relay-http` where `relay` is taken (Homebrew, crates.io, npm). Other tools that ship a binary named `relay` are checked before the first release (see implementation D1). |
| License | **MIT** | Chosen to lower the bar for company adoption and contributions. |
| UI language | **English** | German as first localization. All UI strings go through a message catalog from the first commit. The design mockups use the English source strings. |
| Platform & stack | macOS first, Tauri 2 + Svelte 5, Rust core shared with the CLI | Linux/Windows possible later, not a goal for 0.x |
| Order of work | CLI first (M0, M1), GUI second (M2+) | Validates compatibility before any UI cost |
| Pre-request handlers `< {% %}` | v0.2 | Response handlers are in the MVP. Revisited if the M0 fixture inventory shows real files depend on them |
| Workspace trust | Untrusted workspaces cannot read files outside the workspace or OS environment variables | See §12.1 |
| Font (IBM Plex vs. SF Pro/Mono) | Decided in the M2 prototype | Default for the prototype: IBM Plex, bundled locally |
| Runner placement | Decided in the M2 prototype | Default: replaces the response panel (6.3) |
| Concept changes | Frozen until M0/M2 results | Then revised with measurements |

---

## 1. Problem and idea

`.http` files are a good format: readable, diffable, committed next to the code they exercise, with environments, response handlers and assertions. But outside JetBrains IDEs the experience is thin:

- **IntelliJ users** have a great editor integration, but must open a full IDE with the project to fire one request.
- **Everyone else on the team** (frontend devs in VS Code, QA, PMs) has only partial options: VS Code REST Client ignores response handler scripts; a newer VS Code extension ("HTTP-Client (IntelliJ style)") runs the dialect but is bound to the editor; `ijhttp` has no GUI and its ZIP distribution needs JDK 25+ (Docker and Homebrew builds exist).
- **GUI clients** (Postman, Insomnia, Bruno, Yaak) all use their own storage format. Adopting them means migrating requests out of the repo's `.http` files or keeping two copies.

relay fills that gap: a dedicated GUI and CLI for the files that already exist, with full support for the JetBrains dialect including JavaScript response handlers.

---

## 2. Users and use cases

| Who | Situation | What relay gives them |
|---|---|---|
| Backend dev using PhpStorm | Wants to hit an endpoint without opening the project in the IDE | `relay api/auth.http` from the terminal, window in < 0.5 s |
| Frontend dev using VS Code | Repo has `.http` files with checks that VS Code REST Client ignores | Full JetBrains dialect with runner and history outside the editor |
| QA / reviewer | Needs to run a folder of requests as a test suite and see what failed | Runner view with grouped results, jump to failing line |
| CI pipeline | Wants to run the same files headless | `relay run` with JUnit/JSON, exit codes, no JDK |
| Anyone switching from Postman | Has a Postman collection, wants files in the repo | One-way import to `.http` with an honest report of what did not translate |

Primary persona for the MVP: **the developer who already has `.http` files in a repo** (the author's own situation in TYPO3/PHP projects, typically against local DDEV hosts with mkcert certificates). Every MVP decision is judged against this person.

---

## 3. Market and positioning

### 3.1 Landscape (November 2026)

Entries marked ⚠ contain facts from after the last verification pass and are checked again before they go into the README.

| Product | Format · tech | Strengths | Weaknesses | relay takes | relay avoids |
|---|---|---|---|---|---|
| **JetBrains HTTP Client** | `.http`/`.rest` reference · IDE plugin, `ijhttp` (ZIP needs JDK 25+ ⚠; Docker; Homebrew) | Defines the format; handler scripts; OAuth 2.0; gutter "run"; JUnit output | Only inside the IDE; the CLI lacks SSL configuration and OAuth 2.0 | Dialect and script API one to one; send action inside the request block | IDE lock-in; JVM dependency |
| **httpYac** | `.http` superset · Node CLI + VS Code | Strongest CLI for `.http`; many protocols and auth helpers | No desktop GUI; superset features break portability | CLI ergonomics; ijhttp-compatible flags | Silent dialect drift |
| **Kulala.nvim** | `.http` · Neovim | Single-key response views; previous responses with `[` / `]` | Editor-bound | Response history attached to the response | – |
| **VS Code REST Client** | `.http` own dialect · VS Code | Very popular, simple | No JavaScript handlers | Simplicity of "send under cursor" | – |
| **HTTP-Client (IntelliJ style)** ⚠ | `.http` IntelliJ dialect · VS Code extension (new) | Runs IntelliJ syntax incl. pre-request and response scripts, env files, cookies in VS Code | Editor-bound; no standalone runner UI or CLI | Proof of demand outside JetBrains | Editor lock-in |
| **Coax** ⚠ | `.http` · Electron + SQLite | Opens `.http` directly, open source | Second data store next to the files; scripts on roadmap | Zero-import entry | Database as shadow copy of the files |
| **Bruno** | `.bru`, OpenCollection YAML · Electron | Git-native; large community; V3 denser UI; runner timings; unresolved-variable hints | Own formats; folder inheritance binds users to Bruno; Electron weight; ~10 tabs per request | Variable diagnostics; runner timings and filters | Proprietary format; tab sprawl |
| **Yaak** | Own files mirrored to disk · Tauri + Rust | Fast, minimal chrome, keyboard-driven | Own format; paid licence for commercial use | Keyboard-first; Tauri proves speed | Licence surprises at work |
| **HTTPie Desktop** | Own, cloud sync · Electron | Column layout; Mac feel; onboarding via demo response | Electron; cloud model; own format | Columns instead of stacked panels; empty states that teach | Empty panels on first launch |
| **Insomnia** | Own · Electron (Kong) | Clean UI, many protocols, Local Vault today | 2023: v8 forced login and pushed local data into the cloud; trust damaged (fork "Insomnium") | Clear request/response split | Any dependency on accounts or servers |
| **Thunder Client** | Own JSON · VS Code | In the editor, close to code | Git sync moved behind a paywall in 2023; run limits on free tier | Proximity to the repo | Moving features behind paywalls later |
| **RapidAPI for Mac (Paw)** | Own · native macOS | Truly native; beloved by Mac users | **Discontinued by Nokia, September 2026** ⚠ | Mac conventions and speed | Dependence on a corporate product roadmap |
| **Postman** | Own, cloud · Electron | Feature breadth; de-facto import standard | Cluttered UI, account/cloud pressure, slow start | Collection import | Feature density on one screen |

### 3.1.1 Patterns across the market

- **Trust breaks happen at the business-model level**, not the feature level: forced login (Insomnia), paywalled storage (Thunder Client), discontinuation (Paw), cloud push (Postman). Users remember this longer than any feature.
- **Local-first won the argument.** Every growing tool since 2023 (Bruno, Yaak, Voiden, Coax) stores data locally. This is now table stakes, not a differentiator. The differentiator is *which* local format.
- **Electron is the most cited performance complaint.** Native or Tauri clients get explicit praise for speed.
- **No product combines** an open, already-used file format + a fast Mac UI + a CLI with feature parity. That is relay's gap.

### 3.2 Where relay sits

- **vs. Bruno / Yaak / Postman:** no proprietary format. Users can leave relay at any time and keep working in their IDE.
- **vs. Coax:** files on disk are the only state (no database), full JetBrains handler support from day one, Rust core with a JDK-free CLI.
- **vs. `ijhttp` / httpYac:** a GUI that makes results, variables and failures visible, and a JDK-free CLI that also handles non-interactive OAuth 2.0 grants, which `ijhttp` does not support.
- **vs. VS Code extensions:** relay works without an editor, has a runner view, history and a CI-grade CLI from the same engine.
- **vs. Paw:** fills the "fast native-feeling Mac client" gap that just opened.

### 3.3 Honest limits of the format

`.http` has no folder-level inheritance (auth, headers, scripts per folder) and no per-request documentation field. Bruno has both. relay will **not** add proprietary extensions to close this gap, because that would break the files in IntelliJ. It softens the gap in the UI instead (shared variables, the `$shared` environment ⚠, snippets, environment files).

### 3.4 Trust commitments (derived from competitor failures)

These go into the README on day one:

1. **No account, ever.** No login screen, no "sign in to unlock".
2. **Your files work without relay.** relay never writes anything into `.http` files that IntelliJ cannot read.
3. **Nothing moves behind a paywall later.** If relay is ever monetised, it is through clearly separate additions, never by removing what exists.
4. **No network calls you did not trigger.** No telemetry, no update check without opt-in, no cloud.
5. **If relay dies, nothing is lost.** The repo keeps working in IntelliJ and `ijhttp` (and largely in httpYac and Kulala).
6. **Opening a repository does not expose your machine.** A workspace you have not trusted cannot read files outside itself or your environment variables (§12.1).

---

## 4. Product principles

1. **The file is the truth.** Everything a user creates lives in `.http`/`.rest` and `http-client*.env.json` files. App-private state (history, window layout, which environment counts as production, workspace trust) lives in `~/Library/Application Support/relay/`, never in the repo.
2. **One representation per state.** If information is visible in one place, it is not repeated in another (see 6.8).
3. **Details only when they carry information.** Passing checks collapse to one line, failing checks open themselves. Timing appears on demand.
4. **Colour means something, but never alone.** Cobalt = action or focus. Amber/red = environment risk or failed result. Everything else is graphite. Every signal colour is paired with a glyph, a label or a shape.
5. **Fast is a feature.** Performance targets are part of the definition of done (section 10).
6. **The CLI is a first-class citizen**, not an afterthought (section 8).
7. **Compatibility is visible.** relay tells you when a file uses features that other clients will ignore.
8. **Scope discipline.** Rule of three before abstractions; defer architecture decisions until real usage data exists. Post-MVP features do not appear as disabled controls in the MVP build.
9. **Every state is designed.** Empty, loading, failing, huge, conflicting: each has a defined look and a next step (section 6.7).
10. **Trust is a feature.** The commitments in 3.4 are product requirements, not marketing.

---

## 5. Scope

### 5.1 MVP (v0.1)

- Open a folder, watch it, show `.http` and `.rest` files and the requests inside them.
- CodeMirror 6 text editor for `.http` with syntax highlighting, variable highlighting and a "Send" action per request block.
- JetBrains dialect for: requests incl. short-form GET, `###` separators, names (`###` title, `# @name`), comments (`#`, `//`), in-place variables, `{{…}}` substitution with JSONPath semantics (dotted names address nested env values), env files with directory lookup, request directives (`@no-redirect`, `@no-log`, `@no-cookie-jar`, `@no-auto-encoding`, `@timeout`, `@connection-timeout`), body from file `<`, multipart, response redirect `>>` / `>>!`, `Authorization: Basic/Digest user password` shorthand, dynamic variables, `$env.NAME` (subject to workspace trust, §12.1), `> {% %}` response handlers (§11.3 lists the API surface). Pre-request handlers `< {% %}` in v0.2.
- OAuth 2.0 from env-file auth configurations: `Mock`, `Client Credentials` and `Password` grants (non-interactive, also in the CLI). Interactive grants later.
- Requests the MVP cannot execute (WebSocket, GraphQL, gRPC, collection iteration) are parsed and reported with a clear "not supported yet" diagnostic.
- Response view: body (pretty/raw), headers, status/time/size, checks, timing breakdown on demand, per-request history (`‹ n / m ›`).
- Environment switcher with production guard (GUI and CLI).
- Workspace trust prompt (§12.1).
- Runner: run a file or folder, grouped results, failed checks expanded, JUnit export.
- CLI: `relay .`, `relay open`, `relay <file>[:line]`, `relay run`, `relay send`, `relay check`.
- Import: cURL (paste or command). Export: copy as cURL.
- All states from the catalogue (6.7) that apply to MVP features are implemented, including light/dark, narrow window and reduced motion.

### 5.2 Later (only after the MVP is used daily)

- Form view that writes back losslessly into the text (needs a concrete syntax tree, see section 9.3), including the Text/Form toggle.
- Variables & provenance view as a dedicated screen (the hover popover ships in the MVP).
- "Cross-check with ijhttp" in the runner when `ijhttp` is installed locally.
- "Diff to previous" response tab (history and `[` / `]` ship in the MVP).
- API schema layer: docs tab, field descriptions, completion, schema checks, coverage (section 7).
- Postman, HAR, Insomnia, OpenAPI importers.
- VS Code REST Client and httpYac dialect detection with portability hints.
- OpenCollection (Bruno 3) read support.
- `pm`/`bru` compatibility shims for imported scripts.
- GraphQL, WebSocket, gRPC, SSE.
- Linux and Windows builds (Tauri makes them cheap, but they are not a goal for v0.x).

### 5.3 Non-goals

- Cloud sync, accounts, team workspaces. Git is the collaboration layer.
- Proprietary extensions to the `.http` format.
- API design / OpenAPI *editing* / mock servers. (Reading specs to enrich requests and responses is in scope, see section 7.)
- AI chat inside the app (may be revisited; Bruno v4 shows demand, but it competes with clarity).
- Being a general-purpose code editor.

---

## 6. UX concept

### 6.1 Design status

The canvas (see references) now holds twelve boards, all following the v2 rules. Boards show the full product; features listed in 5.2 (Text/Form toggle, "Diff to previous" tab, schema elements) are hidden in the MVP build.

| Board | Purpose | Status |
|---|---|---|
| Main view – text | Reference screen: files → editor → response, send in block, history on the response, collapsed checks/timing, request-count badges, "Test file" entry, body view switcher; also shows the post-MVP "Diff to previous" tab and Text/Form toggle | Interactive (send, checks, timing, text/form, many-tabs tweak) |
| Main view – form | Same screen with the form view: sections instead of tabs, writes into the file (post-MVP) | Interactive (same tweaks) |
| Test runner | Folder run with live progress, "failures only" filter, copyable CLI command, "‹ Response" back link | Interactive |
| Variables & provenance | Values per environment, source of each value, resolution chain | Static |
| Import | One-way conversion with preview of resulting files and honest notes | Static, phase 2 |
| UI foundations v2 | Tokens, type scale, grid, components, principles, shortcuts, motion | Reference |
| State catalogue | 16 states: start, sending, network errors, response types, file/script errors, runner | Reference |
| Window variants | Dark mode, narrow window, first launch | Reference |
| Competitors | Strengths, weaknesses, what relay takes and avoids, where it shows in the design | Reference |
| API schema & docs | Endpoint completion, matched operation in the block, "Docs" tab, field descriptions on hover, schema check (pass / deviation) | Interactive (tabs, deviation tweak) |
| Settings | macOS settings window with seven sections (General, Workspace, Network, Appearance, Terminal, Privacy, About) and increased-contrast comparison | Interactive (tabs) |
| Command palette & upload | ⌘K with requests, spec endpoints, commands, variables; form view for multipart with file fields | Static |

Remaining design gaps: VoiceOver walkthrough, schema-specific states as tiles in the catalogue (they are specified in 7.6), dark variants of the secondary screens, the "+n" tab menu and the sidebar context menu as drawn popovers, the "Diff to previous" view itself, the workspace trust prompt.

The canvas follows the 1.3 review: production confirmation with `⇧⌘↵` (6.3), signal colours that pass 3:1 and ✓/✕/– glyphs in sidebar and runner (6.2, 6.4), no `⌘/` for Text/Form (6.3), English canvas title.

### 6.2 Layout

```
┌──────────────────────────────────────────────────────────────────────────┐
│ ● ● ●  [▤]  typo3-pulse        [ Jump to …            ⌘K ]   [■ staging▾]│ 44 px, 2 px env line
├────────────┬───────────────────────────────┬─────────────────────────────┤
│ Files      │ auth.http │ pages.http ▸ Test file │ POST staging…/auth/login ‹7/7›│ 36 px
│  api       │                               │ ■ 200 OK  184 ms  1.2 KB     │ 36 px
│   auth.http ✓3│ ┌ ### Login [▶ Send ⌘↵] ──┐ │ Body Header Raw        JSON ▾│ 36 px
│    POST …  │ │ POST {{baseUrl}}/auth/login│ │ {                            │
│    GET  …  │ │ …                          │ │   "token": "eyJ…",           │
│   pages.htt│ └────────────────────────────┘ │   …                          │
│  env files │ ### Current user               │ ✓ 2 checks passed · token →… │ 36 px, expands
├────────────┴───────────────────────────────┴─────────────────────────────┤
│ IntelliJ format ⓘ                                              L 5, C 12 │ 24 px
└──────────────────────────────────────────────────────────────────────────┘
  224 px            flexible (min 480)                 flexible (min 360)
```

- Sidebar collapsible (`⌘B`), response panel collapsible (`⌘⌥R`), widths persisted per workspace.
- Below ~1100 px window width the response panel moves under the editor instead of squeezing.
- **Sidebar badges:** every file shows its number of requests and the result of its last run as a glyph in its signal colour: ✓ (all passed), ✕ (at least one failed), – (not run). The glyph carries the meaning, the colour reinforces it. Requests are counted rather than checks because the number of `client.test` calls changes while editing.
- **Tabs:** tabs shrink from 168 to 72 px and truncate with an ellipsis; identical file names get their folder as a suffix; when they no longer fit, a "+n ▾" menu lists the rest with search (`⌘⇧A`) and the active tab always stays visible. A single click in the sidebar opens a preview tab (italic) that the next click replaces; editing or double-click keeps it. Unsaved files show a dot. `⌘W` closes, `⌘⇧T` reopens, `⌘1`–`⌘9` jump, context menu offers "Close others" and "Close to the right".

### 6.3 Interaction rules

- **Send** = `⌘↵` on the request under the cursor. The inline button exists for discoverability.
- **Run file / folder** = `⌘⇧R`, the "Test file" button in the tab bar, "Test" in the sidebar context menu, the command palette or the Run menu. Opens the runner in place of the response panel, not as a modal; "‹ Response" or `⎋` returns.
- **Workspace** = `⌘O` opens recent folders; switching opens a new window (`⌥` for same window).
- **Import** = `⌘⇧I`; `⌘I` is reserved for the variable under the cursor.
- **Environment** = `⌘E` opens the switcher; the 2 px line in the title bar always shows the active environment colour, and the switcher always shows the environment name.
- **Production guard:** an environment marked as production (by name pattern `prod|production|live`, overridable per workspace in app settings) colours the switcher red and asks before sending `POST`, `PUT`, `PATCH`, `DELETE`. The confirmation is a single keystroke, `⇧⌘↵`, not a dialog with reading. Plain `↵` and `⌘↵` are ignored while the confirmation is shown, so the send shortcut pressed twice out of habit cannot pass the guard. `⎋` cancels. The CLI applies the same rule (8.2.1).
- **Variables:** hover or `⌘I` on `{{name}}` shows value, source file and environment, and what it overrides. Missing values are underlined in red in the editor and listed in the status row.
- **History:** `[` / `]` in the response panel. History is per request, capped (e.g. last 50 responses, bodies above 1 MB stored truncated).
- **Body view:** detected from `Content-Type`, switchable per response: JSON (pretty), text, hex; XML and HTML add source/preview, images preview/hex. The Raw tab always shows the unmodified bytes with headers.
- **External changes:** the file watcher reloads silently; a transient toast appears only when the user's unsaved edits conflict with an external change.
- **Later (5.2):** "Diff to previous" is a response tab that compares the current response with the previous one of the same request (status, headers, added/removed/changed JSON fields); `‹ ›` picks an older base. The Text/Form toggle gets its own shortcut; `⌘/` stays "toggle comment" as in every editor.

### 6.4 Visual system ("Graphite & Cobalt")

| Token | Value | Use |
|---|---|---|
| `surface` | `#F3F4F6` | Window background |
| `bar` | `#EEF0F3` | Title bar, sidebar, status bar |
| `content` | `#FFFFFF` | Editor, response |
| `line` | `#DDE1E6` | Borders, neutral selection |
| `ink` | `#14171C` | Primary text, active tab marker |
| `text` | `#3A414C` | Body text |
| `muted` | `#5E6673` | Secondary text (≥ 4.5:1 on all surfaces) |
| `action` | `#2446D8` | Send button, links, focus ring; nothing else |
| `variable` | `#1C35A8` | `{{variables}}` in code |
| `ok` / `ok-text` | `#1E9450` / `#1A7F45` | 2xx, passing checks |
| `warn` / `warn-text` | `#C77700` / `#8F4B00` | 3xx, staging-like environments |
| `risk` / `risk-text` | `#E5484D` / `#B42318` | 4xx/5xx, failing checks, production |

- Signal fills (`ok`, `warn`, `risk`) reach at least 3:1 against `content`, `bar` and `surface` (WCAG 1.4.11): `#1E9450` 3.4:1, `#C77700` 3.0:1, `#E5484D` 3.4:1 on `bar`. The earlier values `#22A55B` (2.8:1) and `#F5A524` (1.8:1 on `bar`) failed. Dark mode tokens are checked the same way.
- Type: IBM Plex Sans 11/12/13 px for UI, IBM Plex Mono 12 px for code, URLs, status, times. (Alternative to test: SF Pro + SF Mono for a more native feel and zero font loading.)
- Grid: 4 px base. Heights: 24 list rows, 28 controls, 36 tab/header bars, 44 title bar, 24 status bar.
- Radii: 4 px small controls, 6 px controls, 8–10 px surfaces. Shadows only for popovers, dialogs, toasts.
- Signal colours appear as 8 px squares, glyphs or icons, always next to a text or glyph that carries the same meaning; text next to them uses the dark `-text` variant.
- Methods in three tiers by effect, not one colour per method: reading (outline), writing (filled grey), destructive (red tint).

### 6.5 Motion

- 120–280 ms, ease-out `cubic-bezier(.2,0,0,1)`, no spring or bounce.
- Results fade in 3 px from below; check marks draw; timing bars grow from the left; running requests show a spinner or a 1 px sweeping line.
- Runner: one row at a time changes from pending → running → result; the segmented progress bar has one segment per request.
- Animation is added only under `prefers-reduced-motion: no-preference`; without it nothing moves.
- Motion must never delay information: the response is rendered immediately, animation is decoration on top.

### 6.6 Native feel in a webview

Lessons from HTTPie's "macOS-ification" apply directly to Tauri:

- Default arrow cursor everywhere except text fields; no hand cursor on buttons.
- UI text not selectable; code and responses selectable.
- Minimal hover effects; focus rings for keyboard users.
- Real macOS menu bar with all commands and shortcuts (Tauri menu API).
- Traffic lights integrated into the title bar (`titleBarStyle: Overlay`).
- Respect system light/dark mode and accent colour where it does not conflict with the action colour.

### 6.7 States and variants catalogue

Every row has a defined look (see the state catalogue board) and a next action. All states reuse the response status row: signal square + short text left, measurements right, explanation and at most three actions below, the main action in cobalt.

**Workspace**

| Variant | Behaviour |
|---|---|
| Empty folder / no `.http` or `.rest` | Explain the search rules; actions: new file, paste cURL, open example |
| Huge repo / monorepo | Ignore `node_modules`, `vendor`, `.git`, `.ddev`, `var/cache` and everything in `.gitignore`; index in background, sidebar shows files as they are found |
| Nested env files | IntelliJ looks for an environment in the `.http` file's directory first, then in parent directories, then elsewhere in the project; relay follows this (confirmed by conformance) and shows which file won in the variable popover |
| Read-only files, files outside Git, symlinks | Editable unless read-only; read-only shows a lock and disables the form view. Symlinks pointing outside the workspace count as outside (§12.1) |
| Private env file not gitignored | Persistent warning in the status bar with "add to .gitignore" |
| Multiple windows on the same folder | Allowed; both watch the same files, last write wins with conflict detection |
| Workspace not yet trusted | Sending works; file references outside the workspace and `$env.*` are blocked with a "Trust this folder" action (§12.1) |

**Requests and files**

| Variant | Behaviour |
|---|---|
| Unnamed requests | Sidebar shows `METHOD path`; `# @name` optional |
| Unnamed / duplicate names | Like IntelliJ: unnamed requests are addressed by position (`#1`), duplicates get their position appended; `relay send file#name` reports ambiguity and accepts `file#3` |
| Syntax error | Inline marker with line and fix suggestion; send disabled for that block only |
| Body from file `< ./body.json`, handler from file `> handler.js` | Resolved relative to the `.http` file and confined to the workspace (§12.1); missing files are a pre-send error |
| Multipart, file upload | Text view in MVP; form support later |
| Dynamic variables (`$uuid`, `$timestamp`, `$random.*`) | Resolved at send time; popover shows "new value per send" |
| Cookies | Per-workspace cookie jar, inspectable, clearable |

**Environments**

| Variant | Behaviour |
|---|---|
| No env files | Variables resolve from files and runtime only; switcher shows "no environment" |
| Value missing in selected env | Underlined in the editor, send blocked with "add to private.env.json" / "enter once" |
| Production detected | Red switcher, 2 px red line, confirmation with `⇧⌘↵` for writing methods |
| Env renamed or removed while selected | Fall back to "no environment" with a notice |

**Network**

| Variant | Behaviour |
|---|---|
| Sending | Shows phase (connecting, TLS, waiting for first byte, downloading) and elapsed time; cancel with `⎋` |
| Connection refused / DNS failure | Transport error look (not an HTTP status); local hosts suggest "is DDEV/OrbStack running?" |
| Timeout | Shows which phase hung; defaults 60 s connect and 60 s read (as in IntelliJ); `# @timeout` / `# @connection-timeout` with units |
| Self-signed / mkcert certificates | Certificates are verified against the macOS trust store (keychain), so mkcert roots installed by DDEV work without configuration; per-host exception as explicit action, never a global "disable TLS" |
| Proxy | System proxy by default; `HTTP(S)_PROXY` respected in CLI |
| HTTP/2, IPv6 `localhost` | Supported; `localhost` tries IPv4 and IPv6 |
| macOS Local Network permission (since macOS 15) | The app declares `NSLocalNetworkUsageDescription`; requests to LAN IPs may trigger the system prompt; explain once, link to System Settings if denied. The CLI inherits the permission of the terminal app |

**Responses**

| Variant | Behaviour |
|---|---|
| Empty / 204 | "No body" with headers visible |
| Large (> 5 MB) | Stream to disk, show first 256 KB, JSONPath filter and search over the full body |
| Binary / image / PDF | Preview for images, type and size otherwise; save, hex view |
| HTML / XML | Source by default; sandboxed preview without scripts and network |
| Redirects | Chain visible; `# @no-redirect` per request |
| Non-UTF-8, gzip/br | Decoded transparently; raw view shows bytes |
| Streaming (SSE, chunked) | Later; MVP shows final body |

**Scripts**

| Variant | Behaviour |
|---|---|
| Exception in handler | Response stays visible, handler error with file:line, variables not set |
| Infinite loop / long script | Per-script time limit (e.g. 2 s) and memory limit; marked as aborted |
| `console.log` output | "Script output" view, like Kulala's |

**Runner**

| Variant | Behaviour |
|---|---|
| Empty folder | "No requests found" with path; in the CLI a usage error (exit 64, `usage.no_requests`) |
| Cancelled | Keeps results, shows not-run count; CLI exit code 130 |
| Bail on first failure | Optional, mirrors `--bail` |
| Flaky request | Re-run failed only; history shows previous outcome |
| Order | Sequential in file order (needed for `client.global` chains); parallel only as explicit later option |

**Window and system**

| Variant | Behaviour |
|---|---|
| Light / dark | Follows the system; separate token set (dark action colour `#3D5FE8`) |
| Narrow window (< 1100 px) | Response moves below the editor with a draggable divider; sidebar collapses |
| Increased contrast | Lines and secondary text darken; focus rings thicker |
| Reduced motion | No animation |
| Larger text (macOS text size) | UI scales by rem; code size adjustable separately |
| Full screen, multiple displays | Standard macOS behaviour; window state per workspace |
| Many open tabs | Shrink, truncate, folder suffix for duplicates, "+n" overflow menu, preview tab (see 6.2) |
| VoiceOver / keyboard only | All actions reachable by keyboard; status changes announced via `aria-live` |

**First launch and updates**

| Variant | Behaviour |
|---|---|
| First launch | No account, no tour: open folder, drag folder, recent list, "install command line tool" |
| Opened via CLI | Skips the start window entirely |
| Update available | Only if the user opted in to update checks; never blocks work |

### 6.8 How the competitor analysis shows up in the design

| Lesson | Where it is visible |
|---|---|
| Postman's density hurts | One place per state; collapsed checks; no request bar |
| Insomnia's login broke trust | First-launch window without any account UI |
| Bruno's tab sprawl | Form view with sections that only appear when used |
| Bruno's variable hints are useful | Variable popover and provenance view, pre-send blocking |
| Yaak's keyboard focus | `⌘↵`, `⌘K`, `[` `]`, shortcuts printed on buttons |
| HTTPie's column layout and onboarding | Three columns; every empty state has a next step |
| Kulala's response history | `‹ n / m ›` in the response header |
| Paw's native feel | Native menus, default cursor, system dark mode, no web-like hover effects |
| IntelliJ's in-file run | Send button inside the active request block |
| Thunder Client's paywall | Runner and CLI without limits, stated in the trust commitments |

### 6.9 Settings window

Classic macOS settings window (`⌘,`) with a toolbar. "Workspace" applies to the current folder, everything else globally. All settings live in app data, never in the repo. Sections or entries that belong to post-MVP features (API specs, cross-check with `ijhttp`) appear only with those features.

| Section | Contents |
|---|---|
| General | Launch behaviour (reopen workspaces / start window), remember environment per workspace, editor (code size, tab size, wrap), interface language, update check (off by default) |
| Workspace | Trust status (trusted folders, revoke), production pattern and per-environment override, ignored folders, response history size; API specs (local, remote URL, "ask the server" on click) from M5 |
| Network | Connect/read timeouts (60 s defaults), redirects, HTTP/2, cookies, proxy (system/manual/none), trusted hosts, streaming threshold for large responses |
| Appearance | Theme (system/light/dark), contrast, motion, fonts (Plex or SF), response view defaults |
| Terminal | CLI install status with reinstall/uninstall, what `relay .` opens, `relay://` links, shell completions, detected local `ijhttp`; "Cross-check with ijhttp" once it exists |
| Privacy | No telemetry, no network on launch, history and body limits (`@no-log` respected), masking private values, optional keychain storage, clear history/cookies/cached specs |
| About | Version and build, links (GitHub, changelog, docs, issues), conformance baseline (the `ijhttp` version this release was verified against), the trust commitments, MIT license and open-source acknowledgements |

**`ijhttp` in relay:** relay never needs, installs or updates `ijhttp`. About shows the conformance baseline; a newer baseline arrives with the next relay update. If `ijhttp` is found on the machine, the Terminal section shows its version and path, and the runner can optionally run the same requests through it and mark differences (post-MVP).

---

## 7. API schemas and documentation

Many APIs ship an OpenAPI description or at least a JSON Schema. relay uses it as a **knowledge layer over the existing `.http` files**: it explains requests and responses, completes what you type and points out deviations, without copying the spec into requests and without changing the file format.

### 7.1 Why this is a differentiator

- **IntelliJ** already completes request URLs and JSON bodies from local or remote OpenAPI specs, and lets you generate requests from a spec. relay must at least match this to be a credible companion for `.http` users.
- **Postman, Insomnia, Yaak, Bruno** treat a spec mainly as an **import source**: they generate a collection, which then drifts from the spec (Bruno adds a sync on top). The spec and the requests become two copies.
- **relay keeps them apart and connected live:** requests stay in `.http`, the spec stays where it is, and relay overlays documentation and checks at runtime. When the spec changes, the overlay changes; nothing needs re-importing.

### 7.2 Where specs come from

| Source | How | Stored |
|---|---|---|
| Local files in the repo | Auto-detected: `openapi.{yaml,yml,json}`, `swagger.{yaml,json}`, `*.openapi.*`, files under `docs/`, `api/`, `spec/` with an `openapi:`/`swagger:` root key | Nothing stored; read from the repo |
| Remote URL | Added in workspace settings | URL and cached copy in app data, with "loaded at" timestamp |
| Ask the server | Explicit button only: tries common paths (`/openapi.json`, `/v3/api-docs`, `/swagger.json`, `/api-docs`) on the current environment's host | Same as remote URL |
| JSON Schema files | Referenced from a spec or added manually | As above |
| Later | GraphQL introspection, AsyncAPI | – |

Supported formats: OpenAPI 3.0 and 3.1, Swagger 2.0 (converted internally). `$ref` resolution for local and same-origin references; external URLs only after the user added them.

### 7.3 Matching requests to operations

1. Resolve the request URL with the current environment.
2. Strip the spec's server URL (or match against all `servers`, including variables); fall back to matching only the path when hosts differ (e.g. local DDEV host vs. production server in the spec).
3. Match method + path against path templates (`/pages/{id}`), preferring literal segments over parameters.
4. Show the result in the request block header ("POST /auth/login · Anmelden"); ambiguous matches show a chooser; no match shows "not in spec" (useful as a coverage signal, never an error).

### 7.4 What it enables

**Show**

- **Docs tab** in the response panel: summary, description, parameters, request body schema, documented responses with their schemas and examples, link to the spec line.
- **Field descriptions on hover** in the response body: type, required, description, source schema. Fields not in the schema are marked subtly.
- **Completion** in the editor and the command palette: endpoints (method + path + summary), query/path parameters, JSON body keys and enum values.

**Enrich**

- **Schema check after each response:** the body is validated against the schema documented for the received status code. The result appears in the checks line ("Response matches 200 LoginResponse" or "1 schema deviation") with the exact path (`user.groups: expected array<string>, got string`).
- **Advisory by default:** a deviation is a hint, not a failed check, so specs that are slightly out of date do not turn every run red. Users opt in to strictness per run (`--spec-strict`) or by inserting a real check.
- **Undocumented status codes** (e.g. a 500 the spec does not mention) are flagged.
- **Pre-send hints** for missing required parameters or body fields; shown, never blocking.

**Generate**

- **Create a request from an operation** (palette: `⌥↵` on an endpoint that has no request yet; docs tab: "insert example body"). The result is ordinary `.http` text.
- **"Insert schema check as client.test"** writes portable JavaScript into the response handler (status and required keys), so the check also runs in IntelliJ and `ijhttp`. relay never adds proprietary annotations to `.http` files.
- **Coverage:** "9 of 24 endpoints have requests", listed in the sidebar and in `relay spec coverage`.

### 7.5 CLI

```sh
relay check api/ --spec openapi.yaml      # requests vs. spec: unknown endpoints, missing required fields
relay run api/ --spec openapi.yaml        # adds schema validation to the report (warnings)
relay run api/ --spec openapi.yaml --spec-strict   # deviations fail the run (exit 1)
relay spec coverage --json                # which operations have requests
```

JSON output adds a `schema` object per result (`matchedOperation`, `deviations[]`), versioned via `schemaVersion`.

### 7.6 States

| State | Behaviour |
|---|---|
| No spec found | Nothing shown; settings explain how to add one |
| Spec invalid | Status bar notice with file:line; spec features disabled, everything else works |
| Remote spec unreachable | Use cached copy with "as of" date; never block |
| Spec changed on disk | Re-index in background; open docs tab updates |
| Request not in spec | "Not in spec" in the block header; counted in coverage |
| Several matching operations | Chooser in the block header; choice remembered per request in app data |
| Status code not documented | Hint in the checks line |
| Schema deviation | Path, expected, actual; field highlighted in the body |
| Huge spec (several MB) | Parsed and indexed in Rust off the UI thread; target < 300 ms for 5 MB |

### 7.7 Scope

Not in the MVP. Planned as two steps after the GUI MVP: **docs tab, hover descriptions and completion** first (read-only, low risk), then **schema checks, coverage and CLI flags**. Validation uses a Rust JSON Schema validator in the core, shared by GUI and CLI.

---

## 8. CLI concept

The CLI is a single Rust binary (`relay`). It is distributed as a Homebrew formula and as a standalone binary (GitHub Releases); the app bundle carries a copy for "Install command line tool" (section 14 covers packaging).

### 8.1 Launching the GUI

```sh
relay                      # open the current folder as workspace
relay .                    # same
relay open <path>          # canonical form; always means "open in the GUI"
relay ~/Sites/typo3-pulse  # open a folder
relay api/auth.http        # open folder of the file, focus the file
relay api/auth.http:12     # … and put the cursor on line 12 (request under cursor selected)
relay api/auth.http#login  # … and select the request named "login"
relay -e staging .         # open with environment preselected
```

A bare path is a shortcut for `relay open <path>`. If a path collides with a subcommand name (a folder called `run` or `check`), the subcommand wins and `relay open run` or `relay ./run` opens the folder.

Launch path, optimised for speed:

1. CLI resolves the path and calls `open "relay://open?path=…&line=…&env=…"`. Launch Services delivers the URL as an Apple Event to the running app, or starts the app and delivers it on launch. One path covers both cases and the race when two invocations start at once.
2. **App running:** the app focuses or creates a window. Target: window visible < 100 ms.
3. **App not running:** target interactive < 500 ms on Apple Silicon.

If M2 measurements show the URL handoff misses the 100 ms target, a Unix socket (`~/Library/Application Support/relay/relay.sock`, mode `0600`, messages carry `schemaVersion`) is added as a fast path for the running app. Not before.

The same `relay://open` scheme serves IDE integrations (PhpStorm "External Tool", Raycast, Alfred).

### 8.2 Headless commands

```sh
relay run api/                         # run all .http files in a folder
relay run api/auth.http --env staging  # one file, one environment
relay run api/ --report junit          # writes reports/report.xml (ijhttp-compatible location)
relay run api/ --report json           # machine-readable, with schemaVersion
relay run api/ --bail                  # stop at first failure
relay run api/ --allow-env             # allow {{$env.*}} (see 12.1)
relay send api/auth.http#login         # send one request, print response
relay send api/auth.http:12 --raw      # raw response for piping into jq
relay check api/                       # parse + resolve only, no network (lint)
relay import curl 'curl -X POST …'     # append a request to a file or stdout
```

Design rules:

- **ijhttp-compatible flags where they overlap** (`--env`, `--env-file`, `--private-env-file`, `-V name=value`, `-P name=value`, `-L HEADERS|VERBOSE`, `--report`), so existing CI scripts can switch by replacing the binary name, plus `--allow-env` where files use `$env.*`. The flag surface and exit behaviour are covered by conformance cases, not only the request semantics.
- **Exit codes:** `0` all passed, `1` at least one check failed, `2` transport error, `3` parse/resolve error, `64` usage error, `130` interrupted. When a run has several kinds of failure, the most severe wins: `3` > `2` > `1`. Usage errors (`64`) are detected before any request is sent.
- **Output:** human-readable by default when stdout is a TTY (colours, same grouping as the runner view); plain when piped; `--json` everywhere for scripts. JSON output carries `schemaVersion`.
- **No JDK, no Node.** One static binary; startup target < 20 ms for `relay --version`, < 50 ms to first request.
- Shell completions for zsh, bash, fish (`relay completions zsh`), including request names inside files.

### 8.2.1 CLI variants

| Situation | Behaviour |
|---|---|
| App not installed (CI) | `relay run`/`send`/`check` work standalone; `relay .` prints how to install the app |
| URL handoff fails (app missing or broken) | Print the reason and how to install or repair the app; exit 64 |
| Not a TTY, `NO_COLOR`, `CI=true` | Plain output, no spinners, no colours |
| `Ctrl+C` during run | Stop after the current request, print partial summary, exit 130 |
| Path is a file inside a repo | Trust boundary per file: nearest folder containing `.git`, otherwise the file's folder; files below `vendor/` or `node_modules/` are limited to their package folder (§12.1). Paths in output are shown relative to the first path's repository |
| No requests found in the given paths | Exit 64 (`usage.no_requests`), no report written |
| Unknown environment name | Exit 64 (`usage.unknown_environment`) with the list of available environments |
| Several `.http` files with the same request name | `file#name` is required; error lists candidates |
| Production environment, writing methods | Same name pattern as the GUI (`--production-pattern` overrides). On a TTY relay asks once per run; without a TTY it needs `--yes`, otherwise exit 64 (`usage.production_confirmation_required`) before anything is sent |
| `$env.*` used without `--allow-env` | Exit 3 (`resolve.env_not_allowed`) naming the variables |

### 8.3 CLI and GUI share one engine

`relay run` and the runner view call the same Rust code. A test that passes in the GUI passes in CI. The runner view shows the equivalent CLI command (including `--allow-env` when needed) so users can copy it into a pipeline.

---

## 9. Architecture

### 9.1 Components

```
┌──────────────────────── relay.app (Tauri 2) ────────────────────────┐
│  UI: Svelte 5 + CodeMirror 6                                         │
│     ▲ events / channels (small payloads)   ▲ custom protocol (bodies)│
│  ───┼──────────────────────────────────────┼───────────────────────  │
│  Rust core (library crate, shared with CLI)                          │
│   ├─ syntax    lossless parser, dialect detection, incremental       │
│   ├─ env       env files, resolution with provenance                 │
│   ├─ engine    HTTP via hyper, timings, cookies, platform TLS        │
│   ├─ script    rquickjs runtime, client/request/response API         │
│   ├─ runner    orchestration, reports (JUnit, JSON)                  │
│   └─ workspace file watching (notify), history store, trust          │
└──────────────────────────────────────────────────────────────────────┘
┌──── relay (CLI, clap) ────┐   uses the same core crate
└───────────────────────────┘
```

Start with **two crates (core, cli) plus the app**. Split `core` into the modules above as separate crates only when a second consumer needs one of them (rule of three).

**Engine:** `hyper` with a custom connector from the start, not `reqwest`. Two requirements decide it: `@no-auto-encoding` needs the request target sent exactly as written (`url::Url`, which `reqwest` builds on, normalises and encodes), and the phase timings (DNS, connect, TLS, first byte) need hooks in the connector. The price is that redirects, cookies, decompression and proxy handling are implemented in the core.

**TLS:** rustls with the platform verifier (`rustls-platform-verifier`), so certificates are checked against the macOS trust store, including mkcert roots, and against the system store on Linux CI.

### 9.2 Data flow

1. `workspace` watches the folder, debounces events (~50 ms), re-parses changed files.
2. `syntax` produces a tree per file; the UI receives a lightweight outline (requests, names, line ranges) for sidebar and editor gutters.
3. On send: `env` resolves variables (with provenance for the hover, and the trust check for `$env.*` and file references), `script` runs pre-request handlers, `engine` executes, `script` runs response handlers, results go to `runner`/history.
4. The UI gets status, timing and a body handle. Bodies are streamed through a Tauri custom protocol (`relay-body://<id>`) instead of being serialised into an IPC message.

### 9.3 Parsing and writing back

- MVP: the text editor is the only editing surface. The parser can be a straightforward hand-written or tree-sitter-based parser; it only needs to read.
- **One parser of record.** The Rust parser is the only source for outline, diagnostics and request boundaries. The Lezer grammar in the editor only highlights; both run against the same fixtures so that highlighting and the core do not drift apart.
- Phase 2 (form view): needs a **concrete syntax tree** that preserves comments, whitespace and ordering so that edits in the form produce minimal text diffs. This is the most expensive single feature in the concept and the main reason it is not in the MVP.

### 9.4 Script runtime

- `rquickjs` (QuickJS) embedded in Rust: small, starts in well under a millisecond, works identically in GUI and CLI.
- One isolated context per request execution; `client.global` persisted in the session store (and optionally per workspace in app data, never in the repo).
- API surface implemented against the JetBrains documentation; a conformance suite (section 13) keeps it honest.
- An async event loop for `await sleep()`, `setTimeout`/`clearTimeout` and promises, driven by the Rust runtime.
- A small bundled DOM implementation for XML response bodies; the Crypto API implemented in Rust and exposed to scripts.
- Timeouts and memory limits per script to keep the UI responsive.

### 9.5 Storage

| Data | Location | Reason |
|---|---|---|
| Requests, environments | Repo (`.http`, `.rest`, `http-client*.env.json`) | Source of truth, shared via Git |
| Private secrets | `http-client.private.env.json` (gitignored), optionally macOS Keychain | Compatible with IntelliJ; Keychain as opt-in |
| History, responses | `~/Library/Application Support/relay/<workspace-id>/history/` | Not repo state; capped size |
| UI state, production flags, trust | `~/Library/Application Support/relay/<workspace-id>/state.json` | Per user, per workspace |
| Remote spec URLs and cached specs | `~/Library/Application Support/relay/<workspace-id>/specs/` | Not repo state; refreshed on demand |

---

## 10. Performance budget

All targets on an Apple Silicon Mac (M-series), release build. They are acceptance criteria, measured in CI with benchmarks and on real projects before each release.

| Metric | Target |
|---|---|
| Cold start to interactive window | < 500 ms |
| `relay .` with app already running → window focused | < 100 ms |
| `relay --version` | < 20 ms |
| Open a workspace with 200 `.http` files | < 200 ms to sidebar, parsing continues in background |
| Re-parse after keystroke (1,000-line file) | < 5 ms |
| Overhead per request vs. raw `curl` | < 5 ms |
| Response handler script execution (typical) | < 2 ms |
| Render 1 MB JSON response (pretty) | < 100 ms to first paint |
| Idle memory, one window | < 150 MB, summed over the app process and its WebKit processes (WebContent, Networking, GPU), measured with `footprint` |
| App bundle size | < 20 MB |

Techniques:

- All parsing, resolution, HTTP and JSON formatting in Rust, off the UI thread.
- CodeMirror 6 instead of Monaco (much smaller, faster startup).
- Virtualised rendering for large bodies and long runner lists; stream bodies above 5 MB to disk.
- No web fonts at startup if SF is chosen; otherwise bundle the two Plex weights locally.
- Lazy-load secondary views (runner, import, variables) after first paint.
- No telemetry, no network calls on startup.

---

## 11. Compatibility

### 11.1 Dialect matrix (MVP target)

| Feature | JetBrains | relay MVP | httpYac | VS Code REST Client |
|---|---|---|---|---|
| `.http` and `.rest` files | ✓ | ✓ | ✓ | ✓ |
| Requests, `###`, names, comments, short-form GET | ✓ | ✓ | ✓ | ✓ |
| In-place variables `@x = …` | ✓ | ✓ | ✓ | ✓ |
| Env files with directory lookup, public + private | ✓ | ✓ | ✓ | – (settings.json) |
| `$shared` environment ⚠ | ✓ | ✓ | ? | – |
| JSONPath semantics in `{{…}}` (dotted names, collections) | ✓ (2024.2+) | names ✓, collection iteration later | partly | – |
| Directives (`@no-redirect`, `@timeout`, …) | ✓ | ✓ | partly | partly |
| Response handlers `> {% %}` | ✓ | ✓ | ✓ | – |
| Pre-request handlers `< {% %}` | ✓ | v0.2 | ✓ | – |
| Dynamic variables, `$env.NAME` | ✓ | ✓ (faker values approximate; `$env` subject to trust) | partly | partly |
| Response redirect `>>` / `>>!` | ✓ | ✓ (inside the workspace) | – | – |
| OAuth 2.0 (`$auth.token`) | ✓ (IDE only, not in `ijhttp`) | Mock, Client Credentials, Password | own auth helpers | – |
| SSL client certificates | ✓ (IDE only) | later | ✓ | ✓ |
| WebSocket / GraphQL / gRPC | ✓ | later | ✓ | partly |

The status bar shows the detected dialect; an info icon lists features the file uses that other clients ignore. This is shown, not enforced.

### 11.2 Formats

- MVP: cURL import, copy as cURL.
- Later, one-way to `.http`: Postman v2.1 (+ environments), HAR, Insomnia, OpenAPI 3.x.
- Later, read: OpenCollection YAML (Bruno 3+). `.bru` and Hurl only if users ask.
- Scripts from other tools are imported as comments with a clear note. A `pm`/`bru` shim is an idea for later, not a promise.

---

### 11.3 Verified facts from the JetBrains documentation (November 2026)

Checked against the official IntelliJ IDEA 2026.x help pages (references). Items marked ⚠ need confirmation through the conformance suite because the documentation is ambiguous or the item has not been checked yet.

- **Files:** `.http` and `.rest` extensions.
- **Comments and names:** `#` and `//` comment lines; names via `###` title, `# @name` or `# @name =`; unnamed requests use their position (`#1`); duplicate names get the position appended.
- **Directives** (comment lines before the request): `@no-redirect`, `@no-log`, `@no-cookie-jar`, `@no-auto-encoding`, `@timeout` (packets in established connections) and `@connection-timeout`, both 60 s by default, values in seconds or with `ms`/`s`/`m`.
- **Bodies:** inline, from file with `< ./file`, multipart with `filename` semantics; `Authorization: Basic user password` and `Digest user password` shorthands.
- **Response redirect:** `>>` (new file with suffix) and `>>!` (overwrite); predefined `{{$projectRoot}}` and `{{$historyFolder}}`.
- **Variables:** environment, global, in-place, per-request, plus built-in dynamic variables. Since 2024.2 all variables (except dynamic ones) are JSONPath expressions, so dotted names address nested JSON; collections trigger one request per element (`request.iteration()`, `request.templateValue()`).
- ⚠ **Precedence:** the documentation lists environment > global > in-place > per-request, but also says both that public values win over private ones and that private values override public ones. relay implements whatever `ijhttp` does and records it.
- **Env file lookup:** current directory, then parent directories, then the rest of the project. IntelliJ does not add the private file to `.gitignore` automatically. relay's warning addresses exactly this.
- ⚠ **`$shared` environment:** values under `$shared` apply to every environment. To be confirmed against the documentation and `ijhttp`.
- **Dynamic variables:** `$uuid`/`$random.uuid`, `$timestamp`, `$isoTimestamp`, `$randomInt`, `$random.integer/float/alphabetic/alphanumeric/hexadecimal/email`, Java-faker classes (`$random.name`, `$random.address`, …) with locale and seed modifiers, `$env.NAME` for OS environment variables, `$exampleServer` (IDE-internal).
- **Script API:** `client.test/assert/log/exit`, `client.global.set/get/isEmpty/clear/clearAll`, `client.global.headers.set/clear`, `client.variables.*`; `response.body` (JSON object, string, DOM `Document` for XML, or a text stream), `response.status`, `response.headers.valueOf/valuesOf`, `response.contentType.mimeType/charset`, `response.cookies()`, `response.cookiesByName()`; `request.variables.get/set` (pre-request), `request.environment.get`, `request.url`, `request.body`, `request.headers`, `request.method`; helpers `jsonPath()`, `await sleep(ms)`, `setTimeout`/`clearTimeout`, `console.log`; Crypto API in pre-request scripts; streaming via `onEachLine`/`onEachMessage`.
- **OAuth 2.0:** auth configurations in the public env file under `Security.Auth`, referenced as `{{$auth.token("id")}}` or `{{$auth.idToken("id")}}`; types `OAuth2` and `Mock`; grants Authorization Code (PKCE), Client Credentials, Device Authorization, Implicit, Password.
- **`ijhttp` CLI:** Docker image, ZIP (JDK 25+ ⚠) or Homebrew; flags `--env`, `--env-file`, `--private-env-file`, `-V`, `-P`, `-L`, `-D`, `--report` (JUnit at `reports/report.xml`); no SSL configuration and no OAuth 2.0. It reports results only as JUnit; requests sent and globals set are not part of its output.

Consequences for relay: the script runtime needs async support (timers, `sleep`), a DOM implementation for XML bodies and the Crypto API; the resolver needs JSONPath semantics; the runner must eventually support collection iteration; the conformance suite observes requests at the echo server rather than in `ijhttp` output.

---

## 12. Security and privacy

- No account, no telemetry, no cloud. Updates via signed Tauri updater or Homebrew.
- Secrets: private env file stays gitignored; relay warns if `http-client.private.env.json` is not ignored by Git. Optional Keychain storage per variable.
- Masked display of values from the private file; reveal on click.
- Production guard as described in 6.3 and 8.2.1.
- Script sandbox: no file system or network access from handler scripts beyond the documented API.
- Response history may contain tokens: stored only in app data, purge command in the menu and CLI (`relay history clear`).
- TLS: platform verification only; exceptions per host, never global. Redirects from https to http are refused (`transport.insecure_redirect`).

### 12.1 Workspace trust

A `.http` file is executable in effect: sending it can read local files and environment variables and transmit them to any host the file names. Cloning a repository and pressing send, or running `relay run` on a pull request from a fork in CI, must not leak a private key or a CI secret. Script sandboxing alone does not cover this, because the file syntax itself reads files (`< path`, `> handler.js`), writes files (`>>`, `>>!`) and reads the environment (`$env.NAME`).

The workspace root is determined per `.http` file: the nearest folder containing `.git`, otherwise the file's own folder. A file below `vendor/` or `node_modules/` gets its package folder as root (`vendor/acme/` for `vendor/acme/pkg/x.http`), so a dependency cannot read the project's files or env files without `--allow-outside-workspace`. Env files found by lookup must resolve inside that root; symlinks pointing outside are refused.

Rules:

| Capability | Untrusted workspace | Trusted workspace |
|---|---|---|
| Send requests, run handlers | ✓ | ✓ |
| `<`, `> file.js`, `>>`, `>>!` inside the workspace root | ✓ | ✓ |
| The same paths outside the workspace root (absolute paths, `..`, symlinks resolving outside) | Blocked | Asked once per path prefix, remembered in app data |
| `{{$env.NAME}}` | Blocked, names listed | ✓ |

- **GUI:** the first time a blocked capability is used, relay shows the variable names or paths and offers "Trust this folder". Trust is stored per workspace in app data and can be revoked in Settings › Workspace. Folders opened via `relay .` from a shell are not trusted automatically.
- **CLI:** there is no stored trust. `$env.*` needs `--allow-env` (all) or `--allow-env NAME,…`; paths outside the workspace need `--allow-outside-workspace`. Without the flag the run fails before sending (exit 3, `resolve.env_not_allowed` / `resolve.path_outside_workspace`). The migration note for `ijhttp` users names these flags.
- Values from `$env.*` are masked in all outputs like private env values.

---

## 13. Testing and quality

- **Conformance suite:** a folder of `.http` fixtures covering the JetBrains documentation. Each fixture runs through `ijhttp` (reference) and `relay run` against a local echo server that records every request per run; outputs (requests sent as recorded by the echo server, check results from JUnit/JSON, globals set as reported by an instrumentation handler) must match. Runs in CI. A second group covers the CLI surface (flags, exit codes, report locations).
- **TLS case:** a fixture against a host with a certificate from a locally created root CA in the trust store, the mkcert/DDEV situation.
- **Parser tests:** round-trip tests (parse → print = original) from day one, even before the form view needs them; the Lezer grammar is tested against the same fixtures.
- **Benchmarks:** criterion benchmarks for parse, resolve, script execution; startup measured with a scripted launch in CI on macOS runners.
- **UI:** WKWebView has no WebDriver, so Playwright cannot drive the macOS app ⚠ (check against the current Tauri documentation). Three layers instead: Playwright against the Svelte UI in the Vite dev server with mocked IPC (`@tauri-apps/api/mocks`) for the main flows (open, send, run, switch environment); `tauri-driver` smoke tests on Linux CI; a short manual macOS checklist before each release.
- **Dogfooding:** use relay on real TYPO3 projects with existing `.http` files before any public release. Fixtures committed to the repository are synthetic (see implementation M0-02).

---

## 14. Distribution and licensing

- macOS universal build, signed and notarised.
- **Homebrew:** the CLI is a formula (`relay`, fallback `relay-http`); the app is a cask that depends on the formula and does not link a binary of its own, so the two never conflict over the same link in `bin/`.
- CLI additionally as standalone binary (GitHub Releases) for CI without Homebrew.
- "Install command line tool" in the app links the bundled copy for users without Homebrew; it detects an existing Homebrew install and does nothing then. CLI and app talk only through the versioned `relay://` scheme, so different versions of both keep working together.
- License: **MIT**.
- Signing and notarisation need an Apple Developer Program membership.
- Localization: English source strings, German as first translation; string catalog checked in CI for missing keys.
- Repo layout: `crates/core`, `crates/cli`, `app/` (Tauri + Svelte), `fixtures/`, `docs/`.

---

## 15. Roadmap

| Milestone | Content | Exit criterion |
|---|---|---|
| **M0 · Spike** (3–4 weeks) | Parser + engine + rquickjs in CLI only, scoped to what the fixtures need; synthetic fixtures modelled on real TYPO3 `.http` files | Same results as `ijhttp` on those files |
| **M1 · CLI** | `relay run`, `send`, `check`, JUnit/JSON, exit codes, `ijhttp`-compatible flags, trust flags, non-interactive OAuth 2.0, remaining directives | Used in one real CI pipeline |
| **M2 · GUI MVP** | Main view v2, environment switcher, production guard, workspace trust, history, cURL import, `relay .` launch | Daily use for two weeks without falling back to the IDE for requests |
| **M3 · Runner** | Runner view, filters, copyable CLI command | Folder runs replace manual clicking |
| **M4 · Polish & release** | Empty/error/large states, menus, completions, signing, Homebrew | Public 0.1 |
| **M5 · Spec read** | Docs tab, hover descriptions, endpoint and body completion | Used on a real project with an OpenAPI file |
| **M6 · Spec checks** | Schema checks, coverage, `--spec` CLI flags | Catches a real spec/implementation drift |
| **Later** | Form view, variables screen, "Diff to previous", importers, dialects, protocols | Driven by real requests from users |

Building the CLI first is deliberate: it validates the hardest part (dialect and script compatibility) without any UI cost, and it is immediately useful.

Durations assume focused full-time work. As a side project, plan with a factor of two to three.

---

## 16. Risks and open questions

| Risk / question | Assessment | Mitigation |
|---|---|---|
| **Name "relay"** collides with Meta's Relay (GraphQL framework) and possibly other `relay` binaries | Accepted | Use "relay, the .http client" in descriptions; package fallback `relay-http`; check binary name collisions before release |
| JetBrains changes the handler API | Medium | Conformance suite against `ijhttp`; track JetBrains release notes |
| Tauri webview does not feel native enough | Medium | Native-feel checklist (6.6); measure, and if needed move only the shell (window, menus) to Swift later via the shared Rust core |
| Coax or Yaak adds full `.http` support | Medium | Differentiate on CLI parity, provenance and performance; stay focused |
| Lossless write-back (form view) is harder than expected | High | Not in MVP; text editor only until real demand |
| Small audience | Medium | It solves the author's own daily problem first; open source keeps cost of failure low |
| Performance targets unrealistic | Unknown | Measure in M0/M2; adjust targets with data, not assumptions |
| Env-file lookup rules differ from IntelliJ in edge cases | Medium | Verify against `ijhttp` in the conformance suite before M2 |
| macOS Local Network permission confuses users testing LAN devices | Low | Explain once, deep-link to System Settings |
| DOM for XML bodies and the Crypto API in QuickJS add weight | Medium | Bundle a small DOM implementation and implement crypto in Rust; both behind feature flags, measured against the size budget |
| JetBrains docs contradict themselves (variable precedence) | Medium | `ijhttp` is the reference; conformance cases document the behaviour |
| VS Code extensions cover the IntelliJ dialect for editor users | Medium | Focus on what an editor plugin cannot do: standalone UI, runner, CLI parity, OAuth in CI |
| Spec matching is wrong for APIs with unusual server/base-path setups | Medium | Path-only fallback, manual chooser, remembered per request |
| Trust commitments become costly later | Low | They are cheap for a local-first OSS tool; keep monetisation (if ever) additive |
| Malicious or careless `.http` files read local files or secrets | High | Workspace trust (§12.1); CLI flags instead of stored trust |
| Building on `hyper` means implementing redirects, cookies, proxy and decompression | Medium | Small, well-tested modules in the core; proxy support in M1, not M0 |
| `$env.*` blocked by default breaks drop-in replacement of `ijhttp` | Low | One flag (`--allow-env`), named in the error message and the migration note |
| Real fixtures depend on pre-request handlers or interactive OAuth grants | Medium | Fixture inventory first in M0; pull the feature forward if needed |

Open decisions (resolved in the M2 prototype):

1. Font: IBM Plex vs. system fonts (SF Pro / SF Mono).
2. Runner: replaces the response panel or opens as its own tab.

All other decisions are recorded in section 0.1.

---

## 17. References

Links marked ⚠ are checked again before they are used in the README.

- JetBrains HTTP request syntax: <https://www.jetbrains.com/help/idea/exploring-http-syntax.html>
- JetBrains HTTP Client variables: <https://www.jetbrains.com/help/idea/http-client-variables.html>
- JetBrains client and request/response API: <https://www.jetbrains.com/help/idea/http-client-reference.html>, <https://www.jetbrains.com/help/idea/http-response-reference.html>
- JetBrains OAuth 2.0 in the HTTP Client: <https://www.jetbrains.com/help/idea/oauth-2-0-authorization.html>
- HTTP-Client (IntelliJ style) for VS Code ⚠: <https://marketplace.visualstudio.com/items?itemName=eci99.http-client-ij-style>
- JetBrains HTTP Client and CLI: <https://www.jetbrains.com/help/idea/http-client-in-product-code-editor.html>, <https://www.jetbrains.com/help/idea/http-client-cli.html>
- httpYac: <https://github.com/anweber/httpyac>
- Kulala.nvim: <https://neovim.getkulala.net/docs/usage/basic-usage>
- Coax ⚠: <https://github.com/MelodicDevelopment/coax>
- Bruno OpenCollection YAML: <https://docs.usebruno.com/opencollection-yaml/overview.md>; Bruno V3 release: <https://usebruno.com/v3-release>; Bruno v4 ⚠: <https://blog.usebruno.com/bruno-v4-0-0-native-ai-typed-variables-and-apps>
- Yaak ⚠ (the repository was known as `mountain-loop/yaak`; confirm the current owner): <https://github.com/theleanbow/yaak>
- HTTPie UI case study (Evil Martians): <https://evilmartians.com/chronicles/ui-design-for-httpie-macos-vibes-for-the-api-testing-client>
- RapidAPI for Mac discontinued ⚠: <https://www.macg.co/logiciels/2026/09/nokia-annonce-labandon-immediat-de-rapidapi-pour-mac-ex-paw-311089>
- IntelliJ IDEA OpenAPI support (completion from specs, remote specs): <https://www.jetbrains.com/help/idea/2026.2/openapi.html>
- Insomnia 8 login backlash and Local Vault: <https://github.com/Kong/insomnia/discussions/6626>
- Thunder Client pricing: <https://www.thunderclient.com/pricing>
- Design exploration (canvas): <https://claude.ai/artifact/DarUWQ3VNhio2yQZwg3pbX>
