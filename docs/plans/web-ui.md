# tyr web UI (`tyr webui`), MCP over HTTP, agent navigation: architecture and plan

> **Built; kept as the record of the plan.** Since then: `navigate` became `point`, with a
> message and several places, answered without waiting ([ADR 0023](../adr/0023-point-requests.md));
> the panes close to rails and open as drawers instead of the item pane moving below the
> perspective at 1100 px (SW-WEB-17); the top bar gives way by measure (SW-WEB-19); Review
> shows the item over the changed target (SW-WEB-18); icons are Lucide's; text is
> saved with Ctrl+Enter, and the fields are one form with **Save** (ADR 0021).
> Not built: the tests in a real browser (wasm-bindgen-test, fantoccini, `TYR_E2E`); the
> app's tests are native. The current rules are in `crates/tyr-web/DESIGN.md`,
> [the user guide](../guide/web-ui.md) and `reqs/sw/webui.md`.

## Context

tyr has three front ends today: CLI, MCP (stdio) and the TUI. The TUI has six perspectives: 1 Browse,
2 Document, 3 Check, 4 Review, 5 Impact, 6 Log. Its writes run through its actions menu.

The user wants a browser front end with:
- every browsing, viewing and reviewing capability of the TUI;
- full editing: fields, titles, item text, links, references, lists, queries and tables, and
  document prose, in **every file type**;
- WYSIWYG editing of Markdown, with a toggle to plain text;
- live updates when MCP, the CLI or a text editor changes files, with dirty drafts handled;
- light and dark mode;
- no git writes (git is read only, through `tyr_core::vcs`);
- the same words as the TUI and CLI;
- readiness for a future multi-user service with authentication.

Also in scope:
- `tyr mcp` over TCP (Streamable HTTP);
- `--mcp` on `tyr webui` and `tyr tui`;
- an agent `navigate` request that the user always acknowledges.

The plan was reviewed by a second model (Fable 5.2). Its findings are folded in.

**Decided with the user:**
- **Packaging:** `tyr webui` is a subcommand of the same binary (feature `webui`), and the server
  is its own library crate.
- **Frontend:** Rust/WASM with **Leptos (CSR)**. The **Markdown viewer and the WYSIWYG editor are
  our own**.
- **Saving:** text edits use an explicit save (Ctrl+S / Esc). Fields and links are saved at once.
- **Shared logic:** presentation-neutral TUI logic (fuzzy search, tree, neighbours, rows) moves
  into the core.
- **Visual style A + C** (mockups: https://claude.ai/artifact/8RCk6boU5NLu6GUhF3CCuq):
  - the shell, navigator, inspector and tables are "Ledger": IBM Plex Sans and IBM Plex Mono,
    neutral greys, one blue accent;
  - document and item text use Source Serif 4;
  - dark mode uses the "Console" palette.
- **Icons:** **Lucide**.
- **Independence:** tyr is a separate MIT project. Nothing from any company's internal material
  goes into it (design systems, names, branding, tools, data), and an organisation's default
  design system is never used for it.

**Decided in the implementing session (2026-12-06, the user away; recommendations taken):**
- **Open questions:** `webui` and `mcp-http` are default features; the new commands are
  `tyr tree`, `tyr search TEXT`, `tyr source FILE --from N --to M` and `tyr navigate`; the port
  is random with a discovery file, `webui.port` in `tyr-config.yml` fixes it; the hub retries
  unavailable externals on every watcher or poll tick; this plan is committed with M0;
  Leptos is pinned at **0.8.23** (MSRV 1.88), wasm-bindgen at **0.2.130**.
- **Spike 3 (types):** `tyr-core` compiles to `wasm32-unknown-unknown` with only uuid's `js`
  feature on that target. A Leptos hello world is 90 kB of wasm; a cdylib that also loads a
  model with the core is 2.2 MB before wasm-opt, and LTO drops what is not called. So there is
  **no `tyr-types` crate**: the web deserializes the core's own result types (they gain
  `Deserialize` as the web needs them) and `vocab` lives in `tyr_core::vocab`. CI builds the
  core for wasm32. (ADR 0020.)
- **No Trunk:** `cargo xtask web` runs `cargo build --target wasm32-unknown-unknown` and
  `wasm-bindgen` itself (version checked against `crates/tyr-web/Cargo.lock`), `wasm-opt` when
  found.
- **`tyr-web` is a workspace of its own** (excluded from the main one), so Leptos and web-sys stay
  out of the main lock file and the CI commands need no `--exclude`.
- **Spikes 1 and 2** move to where their code is written: the Markdown round-trip with
  `tyr-markdown` (M3), the `contenteditable` spike with the editor (M5). Plain mode (M4) ships
  first, so neither blocks the UI.
- **Stakeholder requirements** are added with the first feature that covers them (coverage
  stays 100 %): the concurrency one with M1a, the web UI one with M2/M3, navigation with M6.

**Done so far, and what changed from the plan (2026-12-07):**
- **Built:** M0, M1a, M2 (server, MCP over HTTP, `tyr webui`), M3 (read-only app at
  TUI parity: navigator, inspector, the six perspectives with word diffs, palette, keys,
  live updates, activity list), M4 (fields, title, plain text, links, new items, obsolete,
  delete, review, `check --fix`, `expected` on every write, drafts and the conflict
  banner; the reference/list/table builder over `ref`, with a live query preview; prose
  edited in the Document perspective with `edit_doc` `replace` + `line` + `expected`, the
  hash of the prose part), and from M6 `tyr navigate` / `tyr_navigate` with request cards.
- **Changed:** the app reads results as JSON values (typed results later); no `tyr tree`,
  `tyr search` or `tyr source` (the tree and fuzzy search run in the app on `list --full`;
  code files show their text as written); no `tyr-markdown` extraction (the app has its own
  escaping renderer, `crates/tyr-web/src/md.rs`); the TUI's views stay where they are; under
  1100 px the inspector goes below the perspective instead of into a drawer; no fonts are
  embedded and no icon set is used (system font stacks, text glyphs); `xtask` is a workspace
  of its own so that `cargo run` runs tyr; tests keep runtime files under
  `target/tyr-runtime` (`.cargo/config.toml`).
- **M4 as built:** `edit_doc` keeps its text-based `replace` rather than a line span; `line`
  chooses among repeats and `expected` is the prose part's hash (`doc` gives it), so an
  agent editing items of the same file does not block a prose edit. The Document
  perspective is not read again while prose or the builder is open; it says that changes
  wait.
- **M5 as built:** a rich text editor of our own on `contenteditable` (no editor library):
  `rich.rs` splits Markdown into blocks that join back byte for byte and edits only
  paragraphs, headings, flat lists and quotes with a strict inline subset; everything else is
  an atom edited as Markdown; unchanged blocks keep their bytes (tested on every Markdown file
  of the repository). Input rules change the DOM by hand, not with `execCommand`, which
  copied blocks around. References inserted are bare `<tyr-ref target="ID"/>` written by
  `assign_ids {paths: [file]}` after the save (`assign_ids` gained `paths`; the `check`
  operation never fixes, so the Check view's Fix button now uses `assign_ids` too). The
  three-way compare is a word diff of each side against the text both started from. Assets
  are served `no-cache` with an ETag. Not built: inline diagnostics in the editor, rich text
  for prose between items (it stays Markdown).
- **M6 as built:** a Model perspective (key 7: types, fields and links as tables, then
  `tyr-model.yaml` edited as text, checked before it is saved, with `expected` and a
  conflict choice); a `Runner::Dir` write tolerates a model that does not load, so a broken
  model can be repaired from the web. The tree builds only the rows in view (6000 items:
  a change shows after 0.45 s, was 4 s). Keyboard and screen reader: skip link, window
  titles, focus returned after the palette, help and feed, tree roles and levels, darker
  warning, success and control colours (a test checks contrast). A Content-Security-Policy
  without inline scripts. `tyr tui --mcp [--mcp-readonly|--mcp-files] [--port N]` serves
  MCP beside the TUI and takes `tyr_navigate` requests: ⚑ in the status line, `!` lists
  them, Enter goes, Delete declines, and the agent is told what the user chose.
- **Not built (known gaps):** inline diagnostics in the editor; rich text for prose
  between items (Markdown only); pasting HTML from another page may move a block's
  identity (`data-b`), so that block is written again from the editor (text kept,
  wrapping not); modals do not trap Tab.

**Found in the code, and fixed by this plan:**
- **No concurrency control.** Writes have no lock and no expected hash. `Conflict` is never raised
  for a file that changed underneath.
- **Stale snapshot after a link.** `link` and `unlink` do not refresh (`api/link.rs:182,252`).
- **Non-atomic writes.** `edit_model` and the rollbacks in `set`, `delete` and `edit_doc` use
  plain `fs::write`.
- **No editor model.** `doc` parts carry only `line` (`api/document.rs:647`).
- **Coupled to ratatui.** `tui/markdown.rs` and `tui/worddiff.rs` depend on ratatui. The other
  `tui/*.rs` row logic is portable.

## Architecture

### Crates (dependencies point downward; CI guards each rule)

| Crate | Role | Allowed deps |
|---|---|---|
| `tyr-markdown` (new, at M3) | Markdown → AST with byte spans, and a source-preserving serializer. Used by the core, the TUI (parsing; styling stays in the TUI), the editor and the viewer. | none |
| `tyr-types` (new, grown per milestone) | Only the wire types the web deserializes: item summaries, diagnostics, the args and results it calls, events, the envelope, error kinds, and `vocab` (perspective and action names, missing-feature messages, shared with the TUI) | serde; schemars behind an optional feature, so it stays out of the wasm |
| `tyr-core` | Domain and operations (unchanged role). New: per-operation write lock, hashes, `Delta`, `views` | as today |
| `tyr-server` (new, lib) | Base layer: hub, auth, host and origin checks, axum app, MCP HTTP endpoint. Feature `web`: assets, WebSocket events, watcher. **No UI knowledge.** | tokio (adds `rt-multi-thread`, `net`, `sync`, `time`, `signal`), axum (ws), notify |
| `tyr-editor` (new) | Editor model: blocks, positions, transactions, undo, Markdown bridge. Pure, tested natively. | tyr-markdown |
| `tyr-web` (new, wasm) | Leptos app: **all UI knowledge** | leptos, web-sys, tyr-types, tyr-editor |
| `tyr` | Subcommands. Features: `tui`, `mcp` (stdio), `mcp-http` (→ tyr-server base), `webui` (→ tyr-server web) | |

**Why Leptos.**
- A self-written editor needs synchronous access to the DOM and Selection, and to the
  `beforeinput` event (fired for every edit before it reaches the page). Leptos CSR has that
  through web-sys.
- Fine-grained signals update one card or block without diffing a virtual DOM, which would fight
  `contenteditable`.
- Dioxus desktop runs Rust outside the WebView, so selection events would cross IPC.
- A desktop app later: Tauri around the same app and server.
- The toolchain stays Rust-only: Trunk, wasm-bindgen-test, fantoccini. CSS is hand-written with
  custom properties.

**`tyr-types` scope.**
- 121 types derive `JsonSchema`, several with inherent impls (`ItemSummary::new`) and core
  deserializers. So `tyr-types` takes only what the web needs, moved per milestone, with
  free-function constructors left in the core.
- **The M0 spike decides between two ways:**
  - move `ItemSummary`, `Diagnostic` and `SetArgs`, and measure the churn;
  - or compile `tyr-core` to wasm32 behind a feature (check the size).

### Build, embedding, CI

- **Workspace.** `default-members` leaves out `tyr-web`. The current `cargo test`/`clippy`
  `--workspace` commands become `--workspace --exclude tyr-web`.
- **Assets.** `cargo xtask web` runs a pinned `trunk build --release` and copies `dist` into
  `crates/tyr-server/assets/`, listed in the package's `include`, so publishing works.
  - `build.rs` makes an `include_bytes!` table (no rust-embed), plus a build id. The UI compares
    that id with the server's and asks for a reload when they differ.
  - Without assets, a placeholder page explains how to build them.
  - **`TYR_REQUIRE_WEB=1`** (release CI) fails the build instead of embedding the placeholder.
- **CI jobs:**
  - a Linux `web` job: the wasm32 target, `trunk`, and `wasm-bindgen-cli` matching `Cargo.lock`;
    wasm-bindgen-test in headless Firefox and Chrome; a size budget;
  - end-to-end tests (fantoccini) behind `TYR_E2E=1`, on Linux;
  - feature matrix builds: none, `mcp`, `mcp-http`, `tui` without `mcp`, `webui` without `mcp`;
  - Rust 1.93.1 pin plus the stable canary, unchanged.

### Concurrency (core)

- **Lock per write operation**, not per edit:
  - `Operation::run` and `run_in` (`api/ops.rs:96,110`) take the lock for every non-read kind,
    **refresh the snapshot inside it**, check `expected`, then run.
  - So key allocation (`PREFIX-#`), duplicate checks and multi-file rollbacks are covered.
  - The CLI follows the same order.
- **The lock** is a mutex in the process plus an **advisory** cross-process lock file.
  - Location: in the user's runtime dir (`XDG_RUNTIME_DIR`, macOS `~/Library/Caches/tyr`,
    `%LOCALAPPDATA%\tyr`), keyed by a hash of the canonical root.
  - Opened with `O_NOFOLLOW`, with owner and mode verified. Uses `File::lock` (std).
  - Never a lock on a project file: Windows locks are mandatory and would block editors and git.
  - The ADR says it is advisory: editors ignore it, so `expected` and the atomic rename are the
    real protection.
- **`expected`** (optional) on every write:
  - an item's hash (of its source slice) for `set`, `link`, `unlink`, `ref`, `obsolete`,
    `review`, `delete`;
  - a part hash for `edit_doc`;
  - the model file's hash for `edit_model`.
  - Batches take one `expected` per entry (`create.items`, `delete.items`, `edit_doc.edits`,
    `review.items`). A mismatch returns `Conflict` with the current hash and text.
  - CLI `--expected HASH`.
  - `show`, `list --full` and `doc` return `hash`. ("version" is avoided: it means a commit in the
    Log.)
- **Fixes:**
  - `link`/`unlink` refresh;
  - `edit_model` and every rollback write atomically;
  - on Windows, a rename that fails because another process holds the file is retried briefly,
    then returns `Conflict`;
  - every server write runs under the in-process mutex, since the temp file name uses only the
    pid.
- **Change sets: `Delta::between(&old, &new)`.**
  - It compares two snapshots by item id and hash, whoever refreshed them. That gives added,
    changed and removed items, and changed files.
  - M2 ships on the full rescan the TUI already uses. A per-file cache inside `Workspace::refresh`
    comes only if `tyr info` timings on a large project show the need.

### Server

- **Hub.**
  - One `Workspace` per served project: the opened one and each external, as ADR 0013's MCP runs
    calls in the target project's own directory.
  - The opened project without a model `id` is addressed as `_`.
  - Each request gets a cheap clone of the workspace (it holds an `Arc<Snapshot>`), so reads run
    in parallel.
  - A file shared by several snapshots (a library loaded as an external) bumps the revision of
    every project that loads it.
  - The hub serves `init` when the opened directory has no model yet.
  - The sync core runs on `spawn_blocking`.
- **HTTP (`/api/v1`).**
  - `POST /projects/{project}/ops/{name}` runs any registry op. Its kind gates writes, and status
    codes come from the error-kind table.
  - `architecture.md`'s promise of `GET /ops/{name}` is updated: everything is POST with a JSON
    body.
  - **What the web needs beyond the CLI is a registry read operation**, so ADR 0003 holds (every
    op has a CLI command and an MCP tool):
    - `tree` (`tyr tree`, a text tree of the trace or the files);
    - `search` (`tyr search TEXT`, fuzzy);
    - `source` (`tyr source FILE --from N --to M`, lines of a file in the project, for the
      collapsed code view).
- **Revisions.**
  - Every response carries `revision`, and `hello` carries an `instance` id.
  - The client drops results and events older than its revision.
  - On a new instance or a reconnect, the client refetches everything.
  - `vcs` events invalidate Log and Impact whatever the revision.
- **WebSocket `/api/v1/events`.** A bidirectional envelope `{type, project?, revision?, …}`.
  - server→client: `hello`, `changed`, `vcs`, `navigate`;
  - client→server: `subscribe` now, with room for presence later.
  - `changed` carries `{source: web|mcp|disk, actor, files, items: {added, changed, removed}, check: {errors, gaps, warnings}}`,
    computed after the snapshot is published.
- **Watcher.**
  - `notify` watches **only the directories the scan walker yields** (`scan.rs` `disk_state`), of
    the project and its externals, non-recursively. It re-arms on directory events, so `target/`
    and `.git` never use up inotify watches.
  - Each event is a trigger: a 150 ms debounce, then for each named path a re-read and hash
    (modification times alone miss same-tick edits), then a refresh.
  - Events are sent only for a non-empty `Delta`. The writer publishes its snapshot before it
    releases the lock, so the watcher's echo of tyr's own write (the temp file and rename) yields
    an empty delta.
  - Fallback: poll every 2 s (as the TUI does) when the watcher fails (WSL `/mnt/c`, network
    drives), or when `TYR_WATCH=poll` is set.
  - VCS: `Vcs::watch_paths()` (git: HEAD, the index, the refs; `vcs::Watched`) leads to `vcs` events. Nothing
    outside `vcs/` knows about git.
- **Security, local.**
  - Binds to loopback, random port (`--port`).
  - `Host` must be exactly `127.0.0.1:P`, `localhost:P` or `[::1]:P`. A non-loopback `--host`
    needs `--allowed-host`.
  - **Every non-GET request** must have a same-origin `Origin` (or `Sec-Fetch-Site: same-origin`)
    and `Content-Type: application/json`. WebSocket upgrades check `Origin`.
  - The browser opens `/auth?code=…`, a **one-time code**, which is exchanged for a **session
    cookie named per port**. The cookie is HttpOnly, SameSite=Strict, and not the bearer token.
  - API clients use a Bearer token.
- **Multi-user seam.**
  - `trait Authenticator → Principal{id, name, access per project}` (`LocalSession` today, OIDC
    later).
  - `Access` goes into the workspace, and `actor` into events.
  - The hub is keyed by project, the API is versioned, and the event bus sits behind a trait.
  - Co-editing one text at the same time (a CRDT) is out of scope.
- **Starting it.**
  - `tyr webui [ITEM] [--port N] [--no-open] [--readonly] [--write-externals] [--mcp …]`.
  - The browser comes from `tyr-config.yml` `webui.browser`, else `TYR_BROWSER`/`BROWSER`, else
    the OS default (`opener.rs`).
  - A discovery file in the runtime dir (port, user-only permissions) makes a second `tyr webui`
    for the same root open the running server.

### MCP over HTTP (feature `mcp-http`)

- **`tyr mcp --port N [--host ADDR --allowed-host H] [--token T]`** serves rmcp Streamable HTTP at
  `/mcp`. Without `--port` it stays on stdio.
  - Every existing flag works on both transports: **`--files` (ADR 0017)**, `--readonly`,
    `--write-externals`.
  - The token comes from `--token`, `TYR_MCP_TOKEN`, or one **persisted per project** in the
    runtime dir, so client configs survive restarts.
  - On start it prints the URL and a ready-to-paste `claude mcp add --transport http …` line.
  - It uses the hub: shared workspaces, the lock, live revisions.
- **`tyr webui --mcp` and `tyr tui --mcp`** mount the same endpoint.
  - Their MCP access is set apart from the UI's: `--mcp-readonly`, `--mcp-files`. An agent kept
    read-only while the user edits is the common case.
  - MCP has its own Bearer token, separate from the browser session.
  - `tui --mcp` cannot print to stdout while the UI runs. It writes the URL and token to the
    discovery file, and shows them in the TUI's projects (`P`) popup.
  - It runs on a background thread with its own runtime, and a channel tells the TUI loop to
    reload at once and passes navigation requests. The TUI stays synchronous.
- **`mcp.rs`** `call()` takes a workspace provider: a fresh workspace per call (stdio, unchanged),
  or the hub.

### Agent navigation (`navigate`, after M4)

- **The operation.** A registry op `navigate`:
  - CLI `tyr navigate [ITEM] [--file F] [--perspective browse|doc|check|review|impact|log] [--message TEXT] [--wait SECONDS]`;
  - MCP `tyr_navigate`.
  - Kind Read, documented as having a side effect: it sends a request and changes no file.
  - Result: `{request, delivered_to, answer?}`, where the answer is one of `went`, `later`,
    `rejected`, `pending`.
- **Delivery.**
  - In-process when MCP runs inside `tyr webui --mcp` or `tyr tui --mcp`.
  - Otherwise (stdio MCP, CLI): to running UIs found through the discovery files, posted to their
    endpoints.
  - With no UI running: `delivered_to: []`, and a hint naming `` `tyr webui` `` and
    `` `tyr tui --mcp` ``.
  - No file queue (the review found partial writes, races and squatting).
  - `wait` never holds the hub lock.
  - The message is shown as plain text, at most 300 characters.
- **The user always decides; the UI never moves on its own.**
  - **Web:** a "Navigation requests (n)" button and a non-blocking banner ("The agent (MCP) asks
    to show you SW-7 in Review", with its message), with **Go there**, **Later** and **Reject**. A
    queue panel lists them all. An open draft stays a draft.
  - **TUI:** a footer badge `⇢ n requests`, and a free, AltGr-free key (chosen during the work)
    that opens the list: Enter go there, `l` later, `x` reject.

## Viewer and editor (own)

- **Model (`tyr-editor`).**
  - Blocks: paragraph, heading, list, quote/alert, code, GFM table, rule, and `TyrBlock{list|query|table}`
    (an atom with the server's rows).
  - **`Raw`** blocks and inlines for anything unsupported: kept, and edited as source.
  - Inlines: text with marks, the `TyrRef` chip (key and title), and hard break.
  - Transactions with inverse steps give undo and redo.
- **Source preservation.**
  - Each block keeps its original slice, and unchanged blocks are written back byte for byte.
  - Edited blocks follow the document's own conventions.
  - A property test checks parse → serialize = identity over every `.md` in the repository and
    the examples.
- **View.**
  - One `contenteditable` root, with blocks keyed by stable ids.
  - `beforeinput` events become transactions. IME composition is left to the browser, then
    reconciled. A MutationObserver re-renders a block that drifted.
  - Selection is mapped through data attributes.
  - The editor carries `role="textbox"` and `aria-multiline`.
- **Every file type.**
  - An item in a source comment is edited on its data view, without comment markers. `set text`
    writes it back with the comment's prefix, and the core handles doc-comment pairing and table
    fences.
  - The toolbar offers only what the file type renders.
- **Viewing files that are not Markdown.**
  - Items are rendered.
  - The code between them is **collapsed**, with "↑ Show 15 lines above", "↓ Show 15 lines below"
    and "Show all N lines", served by `source`.
  - Light colouring (comments, strings, the rest) comes from the comment lexer.
  - `end_line` (ADR 0017) gives item ranges.
- **WYSIWYG.**
  - A floating toolbar and the usual shortcuts.
  - Input rules: `# `, `- `, `1. `, `> `.
  - Pasting HTML (a sanitized subset) and Markdown.
  - **Ctrl+K**, or `@`, opens the fuzzy item picker and inserts a `<tyr-ref>`.
  - **`/`** opens a menu: heading, list, code, alert, table, Reference, List of items, Query,
    Table of items. The last three open builders with a CEL editor and a live preview.
- **Nordic layouts.**
  - No binding needs AltGr: avoid `@ [ ] { } \ | ~ $ £ €` and the dead keys (backtick, `´`).
  - Typing `@` works, but it is never the only way.
  - Browser-reserved keys are avoided (Ctrl+L/T/W/N/R).
  - A unit test checks every editor, web and **TUI** binding against the Swedish, Norwegian,
    Danish and Finnish layouts.
- **Plain mode.**
  - A textarea over a highlighted `<pre>` that knows tyr's tags, with tag autocomplete.
  - The toggle keeps the cursor, mapped through block spans.
  - **Plain mode ships in M4**, so all editing exists before WYSIWYG.
- **Diagnostics inline.**
  - Wording rules and `plain-key` (ADR 0018) are underlined in the text. A `plain-key` underline
    offers the quick action "Make a reference" (`ref`).
  - This needs diagnostics with spans the editor can map, which is checked in M1a.
- **Drafts and conflicts.** Ids are stable UUIDs, so an editor follows its item across files.
  - Clean: the editor updates live.
  - Dirty, and the external change is to another part (fields or links): the client rebases on
    its own and shows a notice.
  - Dirty, and the same text changed: a banner, "SW-12 changed outside the web UI (MCP · 14:03)",
    with **Compare** (three-way, using the core's word diff), **Keep mine** and **Use theirs**.
  - Deleted outside the UI: **Create again from my text** or **Discard**.
  - A 409 on save shows the same banner.
  - Drafts are kept in localStorage, keyed by project, id and base hash.

## UX (A + C, same words)

- **Shell.**
  - Top bar:
    - project switcher (↗ externals, `read-only`);
    - tabs `1 Browse · 2 Document · 3 Check (n) · 4 Review (n) · 5 Impact (n) · 6 Log`, absent when
      the feature is off;
    - Ctrl+K search and command palette (commands named as on the CLI);
    - the live check chip, the navigation requests button, the Live dot, and the theme toggle.
  - Body: navigator | perspective | Item inspector, resizable. Under 1100 px the inspector becomes
    a drawer; under 760 px the panes stack.
- **URLs for everything** (`/p/{project}/doc/{path}#SW-12`, `/p/{project}/item/SW-12`, …). Browser
  back and forward replace the TUI's Alt+←/→, and one focus is shared by all perspectives.
- **Navigator:** the tree by trace or by files, a CEL filter with the TUI's quick filters, and the
  marks ✗ ! ~.
- **Inspector:**
  - fields with widgets from the model;
  - ← Upstream / Downstream → rows read as `tyr show` reads them, with `(suspect)`,
    `(unreviewed)` and `! missing: …`;
  - References and Listed by;
  - **Actions** with the TUI's labels (also on right-click), including **open in your editor**
    (local only), **copy key / id**, and **open a link**.
- **Perspectives:**
  - **Document:** the margin, outline and **+** gutter; items only; show obsolete.
  - **Browse:** upstream and downstream lanes.
  - **Check:** problems and a Coverage tab, with **Fix (tyr check --fix)**.
  - **Review:** a triage queue with a rendered word diff and **Mark reviewed (R)**.
  - **Impact:** a base picker, Added / Modified / Removed, Affected downstream.
  - **Log:** marks and diff toggles.
- **Linking:** "Add link" offers only the link types the model allows, then fuzzy search. A tree
  row can be dragged onto an item.
- **Feedback:** toasts say what the CLI says, plus `findings`.
- **Theme:**
  - Tokens in CSS custom properties for light and dark. It follows `prefers-color-scheme`, and the
    View menu can override it.
  - The semantic colours are the TUI's.
  - Before M3, `crates/tyr-web/DESIGN.md` records the colours with their roles, the type scale,
    spacing, radius and shadows, for both modes.
- **Assets:**
  - Lucide icons: only the ones used, generated into inline SVG components that follow
    `currentColor`.
  - Fonts: IBM Plex Sans, IBM Plex Mono and Source Serif 4, as woff2 subset to Latin + Latin
    Extended (å ä ö æ ø), embedded, with a system fallback.
  - Licences go in `THIRD-PARTY.md`.
  - No CDN: it works offline and sends nothing out.
- **Vocabulary:** perspective and action names come from `tyr_types::vocab`, shared with the TUI.

## Sync with parallel work (checked 2026-12-06 against 29ec302)

**Re-synced 2026-12-06:** one more commit on `origin/main`, 3a3ebb8 (trial docs only); M0
branches from it.

**Committed since the plan:** phases 1–5 of `docs/agent-trials/findings-2026-12.md`, the MCP
file mode (145e859, ADR 0017), wording rules (4f15812) and plain keys (64a3dd1, ADR 0018).
**Also committed:** `move` (29ec302, finding 24, ADR 0019). The working tree is clean apart from
the untracked findings file, and `main` is pushed (`origin/main` = 29ec302), so M0 starts from `origin/main`. Before
each later milestone, check `git log` for new commits and re-sync this section.

- **ADR numbers:** 0017–0019 are taken. The new ADRs are **0020** (web UI architecture and
  layers), **0021** (own editor) and **0022** (concurrency: lock, `expected`, revisions).
  Renumber them if more land first.
- **`move` in the web UI** (op `move {items, before|after|to}`, and `edit_doc` with
  `move: HEADING` for sections; TUI `m` in the actions menu):
  - `move` takes `items` (one or a list), `before`/`after` (an item), and `to` (a file, created
    if missing). It returns `moved` (item summaries where they are now), `files_removed` and
    `findings`. `edit_doc` with `move: HEADING` (and `to`) returns the same `files_removed` and
    `findings`.
  - The Actions menu gets the TUI's label, **"move it before or after another item"**
    (SW-TUI-34). The result message is the TUI's: "moved KEY to file:line".
  - The web UI also offers what the TUI leaves out: **"Move to file…"** (`to`, at the end of a
    file or next to an item in it), with a picker of the files the model allows for the type,
    plus a new file.
  - **Drag and drop** in the Document perspective, the outline and the tree (by files):
    - dropping an item between items moves it (`before`/`after`);
    - dropping a heading in the outline moves its section;
    - dropping an item **onto** another item opens a small menu: **Move before**, **Move after**,
      **Link as…** (the link types the model allows).
    - So dragging never silently picks between moving and linking.
  - Drop targets the core will refuse are marked as not allowed while dragging, and a refusal
    shows the core's reason. Examples: only *after* an item in a source file, the model's files
    and paths for the type, an item sharing its comment.
  - The move result's `findings` (stale references after a move to another file) go in the toast
    with **Fix (tyr check --fix)**.
  - `move` changes several files at once and is all or nothing. The per-operation lock covers it,
    `expected` takes one hash per moved item, and the `Delta` shows the item as changed (same
    id, new file) rather than removed and added.
  - Ids are stable, so an editor open on a moved item follows it.
- **Writes return `findings`** (finding 5, done). Every write toast and inline result shows them.
  The web UI never needs a `check` after a write just to learn what it caused.
- **Log and Diff show model changes and external projects' commits** (findings 6, 7, done in
  26e5ae7 / 836e67c):
  - the web Log shows the "model" section;
  - a shared repository's commits appear once, and other projects' commits are marked with
    `[project]` and compared in their own repository, as in the TUI.
- **`doc --outline`** (finding 25) supplies the Document outline and headings. The core's
  outline is used, not one built in the web UI.
- **`link_text: true`** (ADR 0016): link tags carry their target's key as text tyr owns. The
  web UI never writes link tags (links go through `link`/`unlink`), and plain mode edits item
  text without the field and link tags, so nothing changes. The source viewer may show the key
  text.
- **Check hints** such as `` `tyr trace KEY --down` `` (finding 19) are copyable commands and
  also link to the Browse lanes for KEY.
- **`--files`** on every MCP transport (ADR 0017), and **`end_line`** in the viewer, as above.
- **Plain keys and wording rules** (`forbidden_words`, `required_paragraphs`,
  `one_requirement`) are shown inline in the editor and in the inspector. They need diagnostics
  with spans (M1a).
- **Future, not in scope:** finding 20 (a status that a text change resets) is kept as an idea.
  If it lands, the inspector shows the reset in the write result.

## Milestones (each its own branch and commits; `tyr-change` workflow: STK, then sw-reqs, then tests carrying tyr items, coverage 100 %)

- **M0: Decisions and spikes.**
  - ADRs 0020–0022; a STK for the web UI and one for agent navigation; update
    `docs/architecture.md`, replacing "Long-running frontends" and the REST mapping.
  - Spike 1: Leptos `contenteditable` with `beforeinput` and IME in Chrome, Firefox and WebKitGTK.
  - Spike 2: the Markdown round-trip over every `.md`.
  - Spike 3: the `tyr-types` cut, against compiling `tyr-core` to wasm.
  - Spike 4: workspace and CI layout with a hello-world `tyr-web` embedded.
- **M1a: Safe concurrent writes.** Ships on its own value to the CLI and MCP:
  - the lock per operation, `expected` and `hash`, atomic rollbacks, the link refresh fix, and
    the Windows rename retry;
  - `Delta::between`;
  - diagnostics with spans;
  - CLI `--expected`, MCP, README, sw-reqs.
- **M2: Server and MCP over HTTP.**
  - `tyr-server` (base + web) and the hub;
  - `tyr mcp --port/--host/--token` (with `--files`), which ships before the UI;
  - `tyr webui` with auth, ops, WebSocket events, the watcher and poll fallback, vcs watch,
    embedded assets, `xtask`, the discovery file, and the CI jobs.
- **M3: Read-only web UI at TUI parity.**
  - M1b: the core `views` move (tree, neighbours, rows), the `tree`, `search` and `source`
    operations, ratatui-free word-diff pairing, and `tyr-markdown` extracted. The TUI switches
    over, and its tests prove nothing changed.
  - Then the shell, theme, navigator, inspector, all six perspectives, diffs, search, filter,
    keys, help, the viewer (with collapsed code), and the copy and open actions.
- **M4: Editing without WYSIWYG.**
  - Fields, title, link and unlink, create (child, sibling, in document), obsolete, delete,
    review, the ref/list/query/table builders, `check --fix`.
  - **Plain-mode text editing** of items (every file type) and prose (`edit_doc` by part:
    file + line span + `expected`, CLI flags named).
  - Drafts and the conflict banner.
- **M5: WYSIWYG.** The `tyr-editor` model and the Leptos view, the Ctrl+K picker, the `/` menu,
  inline diagnostics, and the three-way compare.
- **M6: Agent navigation and polish.**
  - `navigate` (op, CLI, MCP, web, TUI), `tyr webui --mcp`, `tyr tui --mcp`;
  - the model shown, and `edit_model` with validation;
  - an accessibility audit;
  - performance against `tyr info` on a large project, adding a per-file refresh cache only if
    needed.

## Verification

- **Repository gates:**
  - `cargo fmt --check`;
  - clippy `-D warnings` and `cargo test` (workspace without `tyr-web`), each also with
    `--no-default-features`;
  - the feature matrix;
  - `cargo run -q -- check --strict` clean and `tyr coverage` at 100 %.
- **Core:**
  - two processes writing at once (a CLI plus a server), with a key collision attempted → one
    `Conflict`;
  - `expected` mismatch → `Conflict`;
  - after a rollback, the file bytes are unchanged;
  - `Delta` against a manual comparison.
- **Server:**
  - Host, Origin and CSRF tests: a foreign Origin is refused, as are a missing Content-Type and a
    reused auth code;
  - revision ordering;
  - the watcher sends no echo of tyr's own write;
  - an external file in a library raises both projects' revisions;
  - `tyr mcp --port 0` with tools listed and called, refused without the token, and `--files`
    instructions present.
- **tyr-editor (native):** round-trip identity; transaction and undo property tests; editing an
  item in `.c`, `.py` and `.rs` examples and comparing bytes.
- **tyr-web:** wasm-bindgen-test for typing, IME events, paste and selection mapping; the
  Nordic-key test.
- **End to end** (`TYR_E2E=1`, `crates/tyr/tests/webui.rs`, `example()` copies):
  - edit a field and some text, then check the bytes;
  - an external edit, a `tyr set` and a file-mode agent edit all show up live;
  - dirty draft + external change → banner → Compare → save;
  - a git-initialized copy for Log/Impact, and one without `vcs:` that shows why they are absent;
  - a navigate request goes through Go there, Later and Reject.
- **Manual:** Claude in Chrome at 1440, 1000 and 700 px, light and dark. The TUI in tmux for
  `tui --mcp` and the request list. A review agent per front-end change.

## Risks

- **The own editor (IME, WebKit, paste):** spike first; `Raw` blocks; plain mode ships first, in
  M4; a narrow Markdown scope; heavy native tests.
- **Leptos is pre-1.0:** pin the version, and keep our own component layer.
- **Bundle size:** wasm-opt, LTO, and a CI budget.
- **A large `tyr-types` refactor:** bounded by the M0 spike and grown per milestone.

---

# Handoff: what the implementing session needs

## Performance on a large project (measured 2026-12-07)

6000 items in 100 Markdown files (1.8 MB), release build: `tyr info` loads it in 32 ms
(scan 25 ms); over the server `list --full` takes 35 ms (2.3 MB), `check` 95 ms, `doc` of a
file 2 ms. In Chrome the tree showed all 6000 rows 0.6–0.9 s after load, but every change
(focus, a check result, a change on disk) built all rows again, a 1–1.3 s main-thread task
each, so a change on disk showed after about 4 s. Now the tree builds only the rows in view
(fixed row height, `in_view`), and the first connection of the event socket no longer loads
everything a second time: a change on disk shows after 0.45 s, with one 0.2 s task. No
per-file refresh cache is needed in the server.

## Next (M0–M6 committed on `webui-m4b` and `webui-m5`, 2026-12-07)

All milestones are built. Next are the known gaps above, and the user's review of the
branches (nothing is pushed).

Testing note: the browser profile keeps editor drafts in localStorage; clear it before a
scripted run, or an old draft is restored into the editor.

## Starting a new session

1. **Read first:**
   - `AGENTS.md`;
   - `.claude/skills/tyr-change/SKILL.md` and `.claude/skills/tyr-ux/SKILL.md`;
   - this plan;
   - `docs/architecture.md`;
   - ADRs 0001, 0003, 0005, 0007, 0013, 0016, 0017, 0018, 0019.
2. **Re-sync:** run `git fetch && git log --oneline 29ec302..origin/main`. If there are new
   commits, read them and update the "Sync with parallel work" section, ADR numbers included.
3. **Branch per milestone:**
   - `git switch --no-track -c webui-m0 origin/main`;
   - first push `git push -u origin webui-m0`.
   - Commit only when the user says "commit", push only when asked.
   - No co-author or session trailers.
   - Commit subject `<prefix>: <Subject>`, at most 60 characters, imperative. The body wraps at
     72 columns and says what and why.
4. **Ask the open questions below** before writing M0's ADRs.
5. **Use the mockups** (private canvas: https://claude.ai/artifact/8RCk6boU5NLu6GUhF3CCuq) as the
   visual reference:
   - "A · Ledger" (Document perspective, light): the shell, margin, item cards, `+` gutter and
     inspector;
   - "B · Console" (Review, dark): the dark palette, the navigation-request banner, and the
     collapsed source viewer;
   - "C · Editorial" (editing): the editor toolbar, the Rendered/Markdown toggle, the Ctrl+K
     picker, the conflict banner, and Save/Cancel.
   - The chosen direction is A + C, with B's palette for dark mode. Use the `frontend-design`
     skill when building the UI.

## Open questions (ask the user; a recommendation is given for each)

- **Default features.** Recommended: `webui` and `mcp-http` are default features, so the
  released binary has them. `--no-default-features` stays the slim CLI.
- **New command names.** Recommended: `tyr tree`, `tyr search TEXT`,
  `tyr source FILE --from N --to M` and `tyr navigate`. The alternative to `source` is `lines`.
- **Port.** Recommended: random by default, with a discovery file, and `webui.port` in
  `tyr-config.yml` for a fixed one.
- **TUI key for navigation requests.** It must be AltGr-free and unused. Check the help in
  `tui/ui.rs`.
- **Externals unavailable at start.** An external project that is unavailable when the program
  starts is found only after `r` (an open question in `AGENTS.md`). Recommended: the hub retries
  unavailable externals on every watcher or poll tick, and the TUI with `--mcp` gets the same.
- **Committing this plan.** Recommended: commit it as `docs/plans/web-ui.md` with M0, then keep
  it current.
- **Leptos version.** Recommended: the newest release whose MSRV is at most 1.93.1. Pin it.

## Toolchain and dependencies

- **Rust 1.93.1 is pinned in CI** (the maintainer's distro Rust; `rust-version = "1.93"`), and
  every cargo command runs with `--locked`.
  - Every new dependency needs an MSRV of 1.93 or lower. Check with `cargo +1.93.1 build --locked`.
  - Commit `Cargo.lock` changes.
- **New dependencies** (check versions and feature names when adding them):
  - `axum` (feature `ws`);
  - `tokio` (add `rt-multi-thread`, `net`, `sync`, `time`, `signal`);
  - `notify`;
  - `rmcp`'s Streamable HTTP server feature (`transport-streamable-http-server` in rmcp 3.x;
    confirm the name);
  - `leptos` and `leptos_router` (CSR);
  - `wasm-bindgen` and `web-sys`, with the features Selection, Range, InputEvent,
    MutationObserver, WebSocket, Storage, Clipboard and DataTransfer;
  - dev-dependencies: `wasm-bindgen-test`, `fantoccini`.
- **Tools:** `trunk` and `wasm-bindgen-cli`, pinned in CI. The `wasm-bindgen-cli` version must
  equal the `wasm-bindgen` version in `Cargo.lock`.
- **Few dependencies** (AGENTS.md): our own `include_bytes!` asset table, debounce, fuzzy search
  (moved from the TUI) and Markdown. No rust-embed, no tower-http, and no gloo unless a clear
  need appears.
- **CI layering checks.** Extend the existing "core has no frontend deps" step
  (`.github/workflows/ci.yml`):
  - tyr-core has none of: axum, notify, leptos, web-sys, wasm-bindgen;
  - tyr-types has only serde and schemars;
  - tyr-editor has no web-sys;
  - tyr-server has no leptos.
- **Existing CI commands** (`cargo clippy --workspace --all-targets --locked`,
  `cargo test --workspace --locked`) need `--exclude tyr-web`, or `default-members`, from Spike 4
  on.

## Repository rules that bite (from AGENTS.md and the skills)

- **Subcommand arguments.** Every new subcommand (`webui`, `tree`, `search`, `source`,
  `navigate`) has its own `#[derive(Args)]` struct: inline flags overflow Windows' 1 MB stack, and
  a test guards it. The new `mcp`/`tui` flags (`--port`, `--host`, `--allowed-host`, `--token`,
  `--mcp`, `--mcp-readonly`, `--mcp-files`) go in those commands' structs.
- **The registry means work in several places.** A new operation needs:
  - a CLI command (test `every_operation_has_a_command`) with the same argument names (test
    `arguments_have_the_same_names`);
  - text output in `render.rs`;
  - its MCP description from the registry;
  - a README command-table row that follows `--help` (a test checks this).
- **Requirements first, as tyr items.**
  - The next stakeholder key is **STK-36** (at 29ec302).
  - New sw-req files: `reqs/sw/webui.md` (key prefix `SW-WEB-`) and `reqs/sw/server.md`
    (`SW-SRV-`).
  - Existing areas to extend: `SW-MCP-` (`--port`, `navigate`), `SW-TUI-` (`--mcp`, the request
    list), `SW-EDIT-`/`SW-LINK-` (`expected`), `SW-ARCH-` (crates and layers), `SW-PLAT-` (lock,
    runtime dir), `SW-CLI-` (new commands).
  - Write them with `tyr create`/`link`/`set`. Add a stakeholder requirement in the same change as
    its feature, not ahead of it, or coverage fails.
  - Every test carries `` /// `<tyr-item type="unittest|integrationtest">` `` (no backticks in the
    real comment) and `verifies` its sw-req. Coverage stays at 100 %.
  - Check that `tyr-model.yaml`'s paths and the scan cover the new crates' tests, so tests in
    `crates/tyr-{server,editor,web,types,markdown}` count.
- **Tags in comments are parsed for real.** A tag written in a code comment or doc must be in
  backticks.
- **Test paths** come from `example()`, `top()` or `common::real_path`, never a raw tempdir.
  Example copies are not git repos: test vcs features both with `git init` and without `vcs:`.
- **Builds and strings.** `--no-default-features` builds overwrite `target/debug/tyr`, so rebuild
  before tmux or e2e checks. Multi-line strings use `concat!`. Prefer the Edit tool to perl or sed
  for code edits.
- **Editing an example** shifts line numbers and counts that tests assert, and can make
  `examples/brake/requirements/overview.md` stale.
- **New diagnostics** need `TYR_BLESS=1 cargo test -p tyr-core diagnostics_reference`.
- **CI runs:** `gh` is not installed; read CI runs with curl.
- **Done means:**
  - `cargo fmt --check`;
  - clippy `-D warnings` and `cargo test`, each also with `--no-default-features`, plus the
    feature matrix;
  - `cargo run -q -- check --strict` clean;
  - a review agent for each front-end change;
  - a tmux check for TUI changes, and a Claude in Chrome check (three widths, both themes) for web
    changes.

## Docs and skills to update with the work

- **README:** the commands table, the keys table (web and TUI), a "Web UI" section, "MCP over
  HTTP", and `navigate`.
- **`docs/architecture.md`:**
  - the layer diagram with the new crates;
  - "Long-running frontends" becomes "built";
  - the REST mapping changes to POST plus the WebSocket;
  - the error-kind table's HTTP column is kept.
- **`AGENTS.md`:**
  - the map gains the new crates;
  - pitfalls gain the wasm build, `cargo xtask web`, assets, and `TYR_REQUIRE_WEB`;
  - "Done" gains the web check.
- **`.claude/skills/tyr-ux`:** the web UI as the fourth front end (same words, rows, keys and
  opt-in absence as the TUI rules). The Nordic AltGr rule covers web and TUI.
- **`.claude/skills/tyr-change`:** the web verification steps (`cargo xtask web`,
  `tyr webui --no-open --port 0` on a copied example, Chrome at 1440/1000/700 px, light and dark).
- **`skills/tyr-requirements`** (served as `tyr guide`): `navigate`, `tyr mcp --port`, and the
  web UI for people.
- **`THIRD-PARTY.md`:** the licences of IBM Plex, Source Serif 4 and Lucide.
- **`docs/diagnostics.md`:** if new diagnostics are added.

## Code anchors (at 29ec302; line numbers drift, so search by name)

- **Core API, `crates/tyr-core/src/api/`:**
  - `mod.rs`: `Access`, `Snapshot` (immutable; externals, `world()`), `Workspace`
    (`open_with`, `at_root`, `refresh`, `require_write`, `findings_after_write`, `resolve`,
    `resolve_any`, `resolve_own`), and `ItemSummary::new`.
  - `ops.rs`: `Operation` (`name`, `title`, `description`, `kind`, schemas, `Runner::Project` or
    `Dir`), `run`, `run_in`, `allowed()`, `find`, `describe`, the `Output` enum. The write count
    test is `assert_eq!(writes, 13)`.
  - Writes:
    - `set.rs`: `SetArgs` with `text`, `title`, `replace`/`with`, `edits`; rollback via a saved
      bytes `fs::write`.
    - `document.rs`: `document()` returns parts `Text`, `Item`, `Listed`, `Found`, `Table`;
      `DocPart{line, …}`; `EditDocArgs`, which now has `move_section`/`to`; results with
      `files_removed` and `findings`.
    - `link.rs`: `link` and `unlink` write without a refresh.
    - `moving.rs`: `MoveArgs{items, before, after, to}`, `MoveResult{moved, files_removed, findings}`.
    - Also `create.rs`, `delete.rs`, `review.rs`, `obsolete.rs`, `reference.rs`,
      `edit_model.rs` (plain `fs::write`).
  - Reads: `history.rs` (`log`, `impact`, `reviewed_version`), `diff.rs`, `check.rs`
    (`diagnostics`, `suspect_hint`), `coverage.rs`, `list.rs`, `projects.rs` (`served`).
- **Core internals, `crates/tyr-core/src/`:**
  - `edit.rs`: `write_atomic` (temp file `.{name}.tyr-{pid}.tmp`, then rename), `Doc::save`,
    `replace_text`, `edit_prose`, `add_refs`, `set_obsolete`, `set_links_reviewed`, and the move
    helpers.
  - `scan.rs`: `disk_state(model)` (one walk plus a stat per entry; no externals), `scan_text`
    (a `FileScan` with `raw` spans).
  - `parse.rs`: `Parsed`, `RawItem`, `RawRef`, `RawList`, `RawQuery` with byte spans.
  - `graph.rs`: `key_or_short`, the query cache, `World`, `Cross`.
  - `refs.rs`: `grid`, `table_cells`, `display_in`, `referrers`, `listing_queries`, `compared`.
  - `review.rs`: fingerprints, `edge_word`.
  - `diff.rs`: `Words`.
  - `markdown.rs`: alert, fence, heading.
  - `vcs/mod.rs`: the `Vcs` trait (`name`, `head`, `changed`, `read_at`, `item_history`, `show`,
    `read_content`, `history`, `repository`). The git backend uses `RefCell` and is not Send, so
    open it per call inside `spawn_blocking`.
- **`crates/tyr/src/`:**
  - `mcp.rs`:
    - `TyrServer::new(dir, readonly, write_externals, files)`;
    - `tools()` (`tyr_<name>`, adds `project` when there are externals);
    - `call()` (`projects::served`, then `op.run_in`; `MAX_RESULT` 40 kB);
    - `for_tools` (rewrites hints);
    - stdio on a current-thread runtime.
  - `opener.rs`: `open_url` (`TYR_BROWSER`, `BROWSER`, OS default).
  - `config.rs`: `Config{editor, tui}`. Add `webui`.
  - `editor.rs`: the editor command.
- **`crates/tyr/src/tui/`:**
  - `app.rs`:
    - `Perspective` enum;
    - `neighbours` (with `edge_word`);
    - the actions menu "Actions for KEY";
    - `finish` (the write results and status messages);
    - `files_changed`/`disk_state` (the 2 s poll, only in `Mode::Browse`);
    - `reload()`;
    - `write_blocked`;
    - `NO_VCS`, `NO_LOG`, `NO_REVIEW`.
  - `ui.rs`: the header tabs, the help sections ("Everywhere" and one per perspective), the pane
    titles.
  - Portable now: `fuzzy.rs`, `tree.rs`, `check.rs`, `impact.rs`, `review.rs`, `log.rs` (rows).
  - Bound to ratatui: `markdown.rs`, `mddiff.rs`, and `worddiff.rs` (its pairing must be made
    generic first).
  - `mod.rs`: the event loop, `Start` (`--tui` entry points), most TUI tests.

## TUI parity inventory (the web UI must cover all of it)

**Perspectives** (header `1 Browse · 2 Document · 3 Check (n) · 4 Review (n) · 5 Impact (n) · 6 Log`;
Review only with a `review: true` link type, Impact and Log only with `vcs:`):

| Perspective | What it shows | Keys and labels |
|---|---|---|
| **Browse** | The tree "by trace" or "by files", externals as top rows; the Item pane; ` ← Upstream (n) ` and ` Downstream (n) → ` | fold/unfold, `enter` "to the item's links" |
| **Document** | The file as a document, with a margin (key, status, layout fields), an outline, and drawn lists, queries and tables | `↑↓` item, `z i` "items only", `s` "item beside or below", `t` outline |
| **Check** | "Errors", "Gaps: …", "Warnings: …"; `z c` switches to Coverage (covered/total per rule, uncovered items) | `enter` "to its links" |
| **Review** | " N links to review ", grouped by changed target, unreviewed last; the item; the diff since reviewed | `R` "mark reviewed" (then the next link), `d` log, `tab` panes, `n N s`, `t` |
| **Impact** | " Impact: changes since BASE (b) ": Added, Modified, Removed, then "Affected downstream" "via X (link)" | `d` diff, `b` "base from the log" ("Type a branch, tag or commit…") |
| **Log** | Commits ("uncommitted changes" first), the commit's items, the diff ("Uncommitted changes", "Commit", "Two versions"), model changes, external commits marked `[project]` | `m` mark ●, `J K` move the mark, `< > , .`, `n N`, `s` side by side, `z` diff options, `esc` remove the mark |

**Everywhere:**
- `space` actions, `z` view, `/` "fuzzy search all items", `esc` back, `q`, `?`;
- `e` "open in your editor", `u` "open a link or go to a reference", `y`/`Y` copy key/id;
- `r` rescan, `P` projects, `M` mouse, `f`/`F` filter;
- back and forward with Alt+←/→.

**Actions menu ("Actions for KEY"):**
- `s` "set a field";
- `a` "add a link", `x` "remove a link";
- `c` "new item downstream (child)", `n` "new item after this one (sibling)";
- `o` "mark obsolete" / "bring back (no longer obsolete)";
- `f` "refer to an item it mentions";
- `l` "list an item in its text (`<tyr-list>`)";
- `w` "list the items a query finds (`<tyr-query>`)";
- `t` "add a table of the items a query finds (`<tyr-table>`)";
- `r` "review links (n suspect, m unreviewed)";
- `m` "move it before or after another item";
- `e`, `u`, `y`, `Y`.

Writes are refused with a reason when the workspace is read-only or the item is in another project.

**Filter ("Filter the tree"):**
- "Write a query… (CEL, as in tyr list)", "Remove the filter";
- quick filters: "Items with a problem", "Links to review", "Changed since X", "Type: t",
  "status: v".
- Matches keep the items above them as dimmed context.

**View menu (`z`):**
- show the tree, outline, problems, changes, list or log;
- "tree by files (else by trace)";
- "coverage of each rule";
- "items only";
- "log of all items";
- "show obsolete items";
- "text rendered (else as written)";
- panes side by side or stacked;
- diff: side by side, fields, links, text, "compare the text by words (else by lines)",
  "ignore changes in whitespace".

**Marks:**
- ✗ error, ! gap or warning, ~ changed since Impact's base;
- link rows with `(suspect)` and `(unreviewed)`, and `! missing: …`;
- references: `ref → KEY: Title`, `ref ← file:line`, `query ← file:line`.
