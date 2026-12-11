# ADR 0020: A web UI, and a server for it and for MCP over HTTP

Status: accepted (2026-12).

## Context

tyr has three front ends: the CLI, the MCP server (stdio) and the TUI. People who review
and maintain requirements, often written or changed by an AI assistant, want to read a
specification as a document, see what changed while an assistant works, review suspect
links and edit text without a terminal. Assistants that are not started by the client
(a shared agent, a second editor) want to reach the same project over the network.
The plan is in `docs/plans/web-ui.md`.

## Decision

- **`tyr webui`** serves a browser front end from the same binary (cargo feature `webui`,
  on by default). The browser app is written in Rust with **Leptos (client-side
  rendering)**, compiled to WebAssembly and embedded in the binary. It is a front end like
  the TUI: the same operations, words, rows and opt-in absence (ADR 0003, `tyr-ux`).
- **`tyr mcp --port N`** serves MCP over Streamable HTTP (feature `mcp-http`, on by
  default). `tyr webui --mcp` and `tyr tui --mcp` serve the same endpoint beside the UI.
  Its tools run in the server's hub, as the web API's operations do (added 2026-12): a
  read on the published snapshot, after a look at the known files and those the watcher
  named since its last rescan, so that it sees an edit made a moment before (the
  agent's own, in file mode; where no watcher works, a file's first tag shows at the
  next walk, as in ADR 0030); a write under the hub's
  gate (`Hub::run_then`), published once with the source MCP and the actor "the agent
  (MCP)". A call the hub cannot run (a project it does not serve or could not load, a
  write it serves read-only) runs on its own as on stdio, and the hub walks after it.
  Before, every call scanned the project as on stdio and every write was followed by a
  walk of the hub: a write held the lock about twice as long as a web write, the web's
  writes queued behind those walks, and a walk that came first credited the agent's
  write to the disk. MCP over stdio still scans per call (ADR 0005).
- **Crates, dependencies pointing down:**

  | Crate | Role |
  |---|---|
  | `tyr-core` | Domain and operations, unchanged in role. Compiles to `wasm32` as well, so the web app shares the wire types (`api::wire`: answers, events) and can reuse the core's types and pure functions. The app reads operation results as JSON values first and adopts typed results where it pays; it renders Markdown with its own escaping renderer. |
  | `tyr-server` (lib) | The hub of workspaces, authentication, Host and Origin checks, the HTTP API, events, the file watcher, the embedded assets, the MCP HTTP endpoint. No UI knowledge, no Leptos. |
  | `tyr-web` (wasm) | The Leptos app: all UI knowledge. Not a default workspace member; built by `cargo xtask web`. |
  | `tyr` | Subcommands; `webui` and `mcp-http` are features that pull in `tyr-server`. |

- **One HTTP route per operation:** `POST /api/v1/projects/{project}/ops/{name}` with the
  JSON arguments of the registry. The kind gates writes, status codes come from the error
  kinds. What the web needs beyond today's operations becomes a registry read operation
  (with a CLI command and an MCP tool), not a private endpoint.
- **Live updates** over a WebSocket (`/api/v1/events`): `changed` (with the source: web,
  MCP or disk, and the items added, changed and removed, with the check's counts, taken
  from the check the published snapshot keeps: a write's own findings computed it
  already), `vcs`, `waiting` when a write waits for another writer's lock (ADR
  0022), `point` (a request to point the user at places, ADR 0023) and `pins` (the
  user's pinned items, ADR 0032). `changed` and every response carry the project's
  revision; the client drops anything older than what it has.
- **Local security:** loopback only by default, an exact `Host` check, a same-origin
  `Origin` and a JSON content type on every write, a one-time code exchanged for an
  HttpOnly, SameSite=Strict session cookie; API clients use a bearer token. An
  `Authenticator` trait gives a `Principal` with access per project, so a multi-user
  service can come later without a new API.
- **Build without new tools beyond the wasm target:** `cargo xtask web` runs `cargo build
  --target wasm32-unknown-unknown` and `wasm-bindgen` (the version in `Cargo.lock`), and
  writes the files into `crates/tyr-server/assets/`. A build without them serves a page
  that says how to build them; `TYR_REQUIRE_WEB=1` fails such a build instead (release CI).
  The release build also runs `wasm-opt -Oz` when binaryen is on `PATH` (8 % smaller; the
  size budgets assume the version CI pins); `--quick` builds without LTO in seconds for
  checks. `build.rs` embeds the text files and the wasm gzipped (`src/gz.rs`),
  served as they are to a client that takes gzip.
- **No git writes**: the web UI reads history through `tyr_core::vcs` only (ADR 0007).

## Alternatives considered

- **A JavaScript front end (TypeScript, React).** Rejected: a second toolchain and a
  second copy of every result type; the maintainers work in Rust.
- **Dioxus.** Its desktop mode runs Rust outside the WebView, so the editor's selection
  handling would cross a process boundary.
- **A separate wire-types crate (`tyr-types`)** with the types the web needs moved out of
  the core. Measured in the M0 spike: the core compiles to `wasm32` once uuid gets its
  `js` randomness on that target, and link-time optimisation leaves only what the web
  uses. Moving 120 types would have churned every operation for no gain in size. The
  CI checks that the core keeps compiling to wasm32.
- **Trunk** as the bundler. Rejected: one more tool to pin; two commands do the job.

## Consequences

- Four front ends share one registry; a new operation reaches the web without a route.
- The binary grows by the embedded app (budgeted in CI).
- Long-running servers need the write lock, hashes and revisions of ADR 0022.
- The web UI writes the external projects chosen in the top bar too; MCP keeps
  `--write-externals` (ADR 0013's addendum).
