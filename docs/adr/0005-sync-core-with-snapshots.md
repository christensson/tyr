# ADR 0005: Synchronous core with immutable snapshots

Status: accepted (2026-12); the lock and optimistic concurrency are built (ADR 0022);
a long-running front end (the TUI, the web UI, MCP over HTTP in the server's hub, ADR 0020)
reads only the known and the changed files, also after its own writes (ADR 0030); the CLI
and MCP over stdio scan the whole project per call, a write reusing that scan's parses
(`Workspace::open_for_write`)

## Context

Each CLI command and each MCP call rescans the project. That is fast enough there; a
long-running server would want incremental updates and safe concurrent reads. Making the
core async would force a runtime on every frontend.

## Decision

The core stays synchronous. Scanned state is an immutable `Snapshot` (project and graph)
behind an `Arc`, which a `Workspace` replaces as a whole on `refresh()`. Async frontends
call the core through `spawn_blocking`. Incremental refresh (per-file fingerprints), a
single-writer lock and optimistic concurrency with content hashes are added when the first
long-running frontend is built (see "Long-running frontends" in `docs/architecture.md`).

## Consequences

- Readers can share a snapshot across threads while a refresh builds the next one.
- A snapshot also holds its check, computed on first use and shared by every reader (a
  write's findings before and after, the server's counts, the TUI's Check); it is still
  immutable to its readers. The check reads only the snapshot, but for the types'
  template files as they are when it runs (with `plain_keys`, the documents' prose as
  the scan read it, when it kept it): a template edited alone shows at the next
  snapshot, and a rescan that reads a template again makes one.
- Nothing unfinished is kept in a snapshot. A frontend may end a read that nobody waits for
  (`tyr_core::stop`): the read looks at a flag at each item, commit and version of a file,
  and unwinds. Not as an error: what a snapshot keeps for all its readers (its check, its
  queries' answers) keeps an error too, and `check` makes a finding of one. Only a read on
  one thread runs under a flag, never a write or a scan of a kept snapshot.
- No async runtime in `tyr-core`.
- Item indices (`usize`) are valid only within one snapshot. A stable `ItemId` type is
  deferred until a frontend keeps references across refreshes.
