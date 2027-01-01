# ADR 0033: Layout for changes made by agents

Status: accepted (2026-12). Keeps ADR 0001 (crates by layer) and ADR 0003 (one operation,
every front end). Since then `tui/tests.rs` and `tui/ui.rs` have parts too (`tui/tests/`,
`tui/ui/`), a new concern in a file of its own. Amended 2026-12: the map this
speaks of is split by crate, `crates/NAME/AGENTS.md` and `xtask/AGENTS.md`, the root's holding what every change needs;
and unit tests past about 300 lines get a file of their own.

## Context

Most changes to tyr are made by coding agents, and what a change costs is its turns times
the context each turn carries. A review of agent sessions (2026-12-09) found that 53 % of
the turns were lookups, and that nine files took 44 % of the lookup tokens, among them the CLI tests
(`tests/cli.rs`, ~12,800 lines), the TUI's state and keys (`tui/app.rs`, ~7,000), its tests
(then in `tui/mod.rs`, ~8,000), the core's edits (`edit.rs`, ~7,300), the text output
(`render.rs`, ~2,800) and the web UI's perspectives, frame and store (`views.rs`,
`shell.rs`, `state.rs`, ~2,500 to ~4,600 each). A lookup in one of them finds the line
range of the one concern it needs among many, and an edit there keeps the whole file in
context; several changes at once touch the same file and conflict.

These files grow fastest too: from 2026-12-09 to 2026-12-11 `views.rs` grew 81 % and
`shell.rs` 51 %. Each layer already names most things by command or view (`api/x.rs` per
operation, `tui/x.rs` per view), but the files that hold every command or view of a layer
do not. Moving the TUI tests out of `tui/mod.rs` into `tui/tests.rs` (2026-12-11) was the
first step.

## Decision

- **One name per command or perspective, in every layer.** A concern is found by its name
  in each layer it reaches: `api/x.rs` (the operation), `render/x.rs` (its text),
  `tests/cli/x.rs` (its CLI tests), later `cli/x.rs` (its flags); `tui/x.rs` (a view's
  drawing) and `tui/app/x.rs` (its keys); the web UI's `views/x.rs`. Closely related
  operations may share a name (`history.rs` holds `log` and `impact`). The layers of ADR
  0001 stay: the split is inside each crate, never across them.
- **Tests beside their concern**: the unit tests of `x.rs` stand at its end up to about 300
  lines; past that, in `x/tests.rs`, declared last in `x.rs` as `#[cfg(test)] mod tests;`
  (of `x/mod.rs`, `x/tests.rs` too). rustc does not read that file for the library, so a
  change to a test of the core builds 1 unit, not 9 with all that use the core (about 22 s of
  CPU, not 88). A short module is read with its tests in one call, so it keeps them. Which
  subject gets a file of its own under `x/tests/` is decided as for code. An old file past the
  limit is moved through the queue, not by a branch that changes it; a new file follows the
  rule at once. An integration test binary keeps one binary and splits into
  files by command (`tests/cli/main.rs` holds the helpers and declares the rest).
- **A soft limit of about 1,500 lines of code per file**, tests not counted. Past it, look
  for the next seam by command, view or step; a file just over it with one concern stays.
- **Several `impl` blocks over files rather than one.** `impl App` methods for one view's
  keys sit in `tui/app/<view>.rs`; the struct and its dispatch stay in `app.rs`.
- **A split file keeps its path**, as `x.rs` plus `x/part.rs` (Rust's form without
  `mod.rs`, allowed beside the existing `mod.rs` directories), so that every
  `include_str!` of it, `git log --follow x.rs` for what stays, and every document naming
  `x.rs` stay right. The parent declares `mod part;` and re-exports what other modules use
  (`pub use part::{…}`; a glob only for a file with many public items), so callers do not
  change; the `mod` and `pub use` lines follow the `use` block. A part starts with
  `use super::*;`. A web test that reads a split file's source reads it through one
  test-only `SOURCE` constant of that file (its parts joined), so its assertions keep
  their meaning through later moves.
- **Splits are pure moves.** A split commit changes no behaviour and keeps every test, its
  name and its tyr item id; whole items move with their doc comments, without
  re-indenting. The only other edits are the `mod`, `use` and `pub use` lines, `impl`
  wrappers, and visibility, the narrowest that compiles (`pub(super)` before
  `pub(in crate::tui)` before `pub(crate)`). Where rustfmt would reflow a moved line, the
  reflow is its own commit before the move; tests moved to a file of their own are reflowed
  in the commit after it, since only then their indent is gone. Each split commit is shown to be a move by
  the moved-lines diff (`git show --color-moved=zebra
  --color-moved-ws=allow-indentation-change`), by `git blame -w -C` (only the header
  lines blamed on the move), by the file's sorted lines against main's, and by the test
  list (`cargo test -- --list`) and `tyr info` counts, which stay the same.
- **One file at a time, through the merge queue.** A file being split is frozen from the
  start of its branch to its merge: other branches wait or redo their hunk in the new
  file. Each split updates the AGENTS.md map lines naming its files in its own branch,
  so main is never wrong between merges.

## Alternatives considered

- **A layout by feature** (all of `pins` in one directory: operation, text, TUI, web).
  Rejected: it cuts across ADR 0001's crates (core, binary, server, wasm app), which keep
  the core free of front-end dependencies and the wasm small.
- **A presenter crate** shared by the TUI and the web UI. Rejected: the wasm is near its
  budget, and the pure logic both UIs share already goes into `tyr-core`
  (`query_builder.rs`, `api/activity.rs`).
- **A `mod.rs` per directory** (`x/mod.rs` instead of `x.rs`). Rejected: it breaks the
  `include_str!` paths that tests read and the history of what stays in `x.rs`.
- **One test file per TUI view.** Rejected for now: the tests share helpers across views,
  and once they left `tui/mod.rs` the gain was small for an 8,000-line diff that freezes
  the file every TUI change touches. Revisit past about 12,000 lines.
- **Splitting all files on one day.** Rejected: every open branch would have to close at
  once; waves through the queue freeze one file at a time.

## Consequences

- A lookup names a file by its command or view and reads one concern; parallel changes
  to different commands touch different files.
- A new command or view adds a file in each layer it reaches, rather than a section in a
  shared one; the AGENTS.md map names files by layer.
- Tools without `git blame -C` attribute moved lines to the move commit; `git blame -w
  -C` and `git log -L` see past it, and each split's commit message says so.
- More `pub(super)` items and re-exports at the top of split files.
- Not decided here: splitting `cli.rs` per command (not a pure move), and `tui/ui.rs`
  (each view already draws in its own file).
