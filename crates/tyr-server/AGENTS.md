# tyr-server: notes for coding agents

The web UI's server, also serving MCP over HTTP (ADR 0020). The root's `AGENTS.md` comes first:
principles, what every change needs, common pitfalls.

## Map
- `src`: `hub.rs` (a workspace per served project, revisions, `changed`
  events, rescans without echo; `reading` runs a read until nobody waits for it;
  `hub/entries.rs` what the opened project's model says of the others, asked before a write;
  `hub/look.rs` the look at all projects, which lets waiting writes go first), `lib.rs`
  (routes, Host/Origin/cookie/token checks, assets), `results.rs` (a run's results for the
  web UI: judged when a browser asks; the files each window named, ADR 0060; the first page,
  `ops/how_far`, which never judges), `using.rs` (`ops/users`: the projects that use one,
  counted again only after a change that concerns it), `report.rs` (`ops/save_report`: a report as the text of
  a file, of the files as they are, and the command that writes the same), `auth.rs`, `watch.rs` (notify, a 2 s
  look, a walk every `watch.walk_every`), `gz.rs` (assets gzipped), `address.rs` (where the
  server is reached), `point.rs` (point requests, ADR 0023), `tests.rs` (its tests;
  `tests/family.rs` a product and the projects using it, `tests/family/turns.rs` writes during a look, `tests/entries.rs` its model changed); `build.rs` embeds the assets. Wire types in `crates/tyr-core/src/api/wire.rs`.

## Pitfalls
- Read the pitfalls of `crates/tyr-core/AGENTS.md` too: documents, reads by name, `vcs::once()`.
- How the browser app gets into `assets/`, and the placeholder that build.rs generates without it
  (`TYR_NO_WEB`, `TYR_REQUIRE_WEB`), with what lints that code: `xtask/AGENTS.md`, Pitfalls.
