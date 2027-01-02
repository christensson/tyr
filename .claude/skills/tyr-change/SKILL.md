---
name: tyr-change
description: How to make a change in the tyr repository from plan to report — requirements as tyr items, tests, verification (also of the TUI in tmux and the web UI in a browser), the review agent and the report. Use for any feature, fix or wording change to tyr itself.
---

# Making a change to tyr

## 0. One change per session
- A session makes one change, from plan to report; the user commits. The next change
  starts in a new session (`/clear`), or after `/compact` at the boundary: everything
  an earlier change read is re-read on every later turn, and costs more than reading
  the files again.
- Look things up cheaply: find the line range first (`grep -n`), then read the whole
  function or section once (Read with `offset`/`limit`), not many small `sed -n`
  windows. Give a search with an open end to a sub-agent that answers with file:line.
- Verify once per round of edits (`cargo xtask verify`), not after each edit.
- Edit with the Edit tool; a script only for many identical replacements, then read
  its `git diff`.

## 1. Plan
- Read the `AGENTS.md` of each crate the change touches (`crates/tyr-core`, `crates/tyr`,
  `crates/tyr-server`, `crates/tyr-web`, `xtask`) first: the map of its files and its
  pitfalls are there, not in the root's.
- Name the stakeholder requirement (`reqs/stakeholder`) the wish serves. List in the plan
  which STK is added or extended and which sw-reqs (`reqs/sw/<area>.md`) change.
- Ask real choices with AskUserQuestion: previews for layouts, the first option marked
  "(Recommended)". Rewrite the plan file for each new task; never reuse the last one.
- Design the CLI, MCP, JSON and TUI at once (`tyr-ux` skill).

## 2. Requirements and tests
- Items through tyr: `tyr create`, `tyr link`, `tyr set`; sw-reqs `refines` an STK.
- Every new test has a `///` doc comment:
  `/// <tyr-item id="…" type="unittest">` (in `src`) or `"integrationtest"` (in `tests/`),
  one sentence saying what it shows,
  `/// <tyr-link type="verifies" target="UUID"></tyr-link>` (paired in doc comments, or
  check warns `self-closing-tag`), `/// </tyr-item>`. Get a fresh id with `tyr create` or `uuidgen`.
- Changing a test's assertions: update its sentence too.
- No entry in `CHANGELOG.md` until the first release; README or the guide tells of a feature.
  From then on, one for each change a user notices (AGENTS.md, "Every change").
- Where: TUI → `crates/tyr/src/tui/tests.rs` (`example()`, `screen(&app, w, h)`, `key()`);
  CLI → `crates/tyr/tests/cli/<topic>.rs`, the module of the command the test runs
  first (shared helpers and the `mod` lines in `cli/main.rs`); MCP →
  `crates/tyr/tests/mcp.rs` (`feature = "mcp"`); server → `crates/tyr-server/src/tests.rs`;
  web → native tests in the module itself
  (pure functions: layout decisions, matching; a CSS rule read from `tyr.css`).
  Unit tests stand at the end of `x.rs` up to about 300 lines, past that in `x/tests.rs`
  (`#[cfg(test)] mod tests;` last in `x.rs`), so that a changed test builds no library again;
  older files that are longer move through the queue, not in your branch (ADR 0033).
- After a rescan in a TUI test call `app.load()` before pressing keys.

## 3. Verify
```sh
cargo xtask verify          # add --web for a web change; before a merge --full, --web --full for a web change
```
One command, one line per step: `cargo fmt --check`; clippy (`-D warnings`) and test with
default features, and in parallel without them (`target/slim`, so `target/debug/tyr`
stays the full build). With default features the libraries' tests run beside the program's
(`TEST_CALLS` in `xtask/src/verify.rs`). Then `tyr check --strict
--unscanned` and coverage at 100 %.
`--web` then also runs the browser tests (`crates/tyr/tests/browser`, on Linux): saving and
removing in a headless Chrome of their own, left out and named where there is no Chrome
(`TYR_CHROME` names one). A renamed button breaks them: they find a control by the name a screen
reader gets. By hand, after `cargo xtask web --quick`: `cargo test -p tyr --test browser -- --ignored`.
Two things are left out, and named; `--all` runs them:
- Without `--full`: **steps the change cannot touch**, by the files changed since `main`, committed or not
  (`xtask/src/verify/changed.rs`): only documents leave out clippy, the lane without default
  features and the app's clippy and build; only the app (and documents) clippy and that lane;
  only `crates/tyr/src` and `tests` (and documents) the app's clippy and build. Any other file,
  a removed one, or nothing changed: every step. The tests of the default lane, xtask and the
  app always run, since they read the whole repository.
- With `--full` too: **tests that end the same without the front ends**, which the default lane
  ran. The libraries' (no features; a release's workflow runs them again), and the CLI's but for
  those `verify/slim.rs` finds (CI runs them all again): only those with
  `tui`, `mcp`, `webui`, `rendered` or `"point` in their code, or `feature = `, run a second
  time. A new `#[cfg(feature = …)]` inside code both builds have goes into its `GATES`, which
  a test asks for. clippy looks at `tyr` alone there, as CI's, and with `--full` at every crate.

`--web` adds the browser app (fmt, test, clippy native and wasm32, its quick build, `xtask
web --quick`, in seconds after a change, with its size shown; tyr rebuilt with it); `--full`
CI's feature matrix, tyr-core for wasm32, its dependency rule and clippy on CI's pinned Rust
when rustup has it (`rustup toolchain install 1.93.1 --profile minimal -c clippy`; an older
clippy flags what a newer one may not), as CI's clippy step runs it: without the web app
(`TYR_NO_WEB=1`, so build.rs's placeholder code is linted), and for Windows and macOS too
(`--target`, in `target/cross`: `cfg` code Linux never compiles; it needs `rustup target add
--toolchain 1.93.1 x86_64-pc-windows-gnu x86_64-apple-darwin`), and with `--web` the app's
clippy on that Rust, native and wasm32 (`rustup target add --toolchain 1.93.1
wasm32-unknown-unknown`), and its merge build (`xtask web --merge`: the release build in 16
units, a third of the time, about 1 % larger) held to the release build's budgets (6 MB, 2.4 MB gzipped)
instead of the quick build (sizes raw and gzip shown, and the growth since `main`; the budgets need a build on
that Rust and wasm-opt of binaryen as CI pins it, `crates/tyr-web/AGENTS.md`). `--web --full
--all` makes the release build itself, as CI does: for a release. A failing
step shows the end of its output; all of it is in `target/verify/`. Its last step, "test
events", writes the tests' results as events per test item in `target/tyr-events/` and
judges them with `tyr events` (`--strict` with `--web`; the self-test's are those its test kept): a test without an item or an item
whose test never reported fails it (`cargo xtask test-events --check` lists them). Leave
`--jobs` at its default (70 % of the cores, split over the lanes, half of them to the web
lane with `--web`); when several agents verify at once, the orchestrator gives each
`TYR_VERIFY_JOBS` = cores ÷ agents. It limits cargo's build jobs; each lane's tests run on 8
threads (or its jobs, if more), since most tests wait rather than compute;
`TYR_TEST_THREADS` sets that count. Rerun one test with `cargo test -p tyr --bin tyr NAME`
or `--test cli NAME`, one of a library with `cargo test -p tyr-core -p tyr --lib NAME` (with
`-p tyr`, so that cargo reuses the dependencies the workspace's tests are built with). Never verify inside `git rebase --exec` or with
`GIT_DIR`/`GIT_WORK_TREE` exported (AGENTS.md Pitfalls): rebase first, then verify the
result; spawn git or tyr in a test through `tyr_core::vcs::command_outside_repository`. A
change to writes, the lock or the hub: compare `cargo xtask bench locks` before and after;
to what the hub reads or looks at, `cargo xtask bench linked 20` too. For a write or a TUI
change, try it on a copy, never on `examples/`, with the runtime and state directories in
scratch too (else a pin made while trying lands in the user's list):
```sh
S=/path/to/scratch/ex; mkdir -p $S; cp -r examples/brake examples/brake-customer-reqs $S/
# vcs features: cd $S/brake && git init -q && git add -A && git commit -qm base
export TYR_RUNTIME_DIR=$S/rt TYR_STATE_DIR=$S/state XDG_CONFIG_HOME=$S/cfg
T=$PWD/target/debug/tyr; cd $S/brake
X="tmux -L tyrcheck"   # a server of its own: never touch the user's sessions
$X new-session -d -s v -x 160 -y 40 "$T tui SW-BRK-1"; sleep 1.5
$X send-keys -t v 3; $X capture-pane -p -t v; $X resize-window -t v -x 100 -y 30
$X kill-server
```
Look at 160, 100 and 70 columns: keys whole, titles cut with `…`, footer ends `? help`.

For a web UI change, `cargo xtask verify --web` builds the app into tyr, unless it left that step
out (nothing of the app changed): then run `cargo xtask web` and build tyr. Then serve a
git copy (`tyr webui --no-open --port N` in it, with `TYR_RUNTIME_DIR` and
`TYR_STATE_DIR` set to scratch directories, `XDG_CONFIG_HOME` too) and open the one-time
address it prints, in a headless Chrome driven over CDP or the Chrome extension; after a restart, open its new address (the old cookie
is gone). Stop the server by the PID `ss -ltnp` names, not `$!` of `cd … && tyr … &` (a
subshell): a second `tyr webui` on a project still served says "already serving" and
exits, and the old assets stay served (compare the served `tyr-web_bg.wasm` with
`crates/tyr-server/assets/`). Try the flows end to end (create, link, delete, review), not only the view. Check the change at 1440, 1150, 900 and 700 px: no
label clipped (`scrollWidth` > `clientWidth`), panes open, closed and as drawers, a
reload keeps what is saved; take screenshots and look at them.

## 4. Review
Spawn one review agent (fresh context, not a fork) with the diff and the `tyr-ux` skill:
"Read-only: do not edit files. Under 500 words. Findings ranked, each with file:line and a
concrete fix." It checks drift between CLI help, MCP description and INSTRUCTIONS, README,
the guide (`docs/guide/`), TUI help, `reqs/sw`, `skills/tyr-requirements`, and plain bugs at narrow widths. Name
the risky parts (read-backs, offsets, heuristics, performance) and let it run a scratch
copy (`examples/brake` without `vcs:`): such reviews found real bugs, not only style. Fix every
finding (or say why not), rerun step 3.

## 5. Report
Short bullets: what changed and why, the review's findings and fixes, what is left open.
Plain English, one word per meaning, items named by key. End: say "commit" to commit;
start the next change in a new session (`/clear`).
Commit messages follow AGENTS.md (subject `<prefix>: <Subject>`, ≤ 60 characters,
imperative, no period; body wrapped at 72, what and why; `Fixes #N` or `Refs #N` last
for a GitHub issue).
