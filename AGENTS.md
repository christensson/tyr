# tyr: notes for coding agents

tyr ("Type Your Requirements") keeps requirements as `<tyr-item>` tags in Markdown and source
comments, checked against `tyr-model.yaml`. A UI-free core (`crates/tyr-core`) serves four
front ends: CLI, MCP server (stdio and HTTP) and terminal UI in `crates/tyr`, and the web UI
(`tyr webui`: server `crates/tyr-server`, browser app `crates/tyr-web`, ADR 0020). Linux, macOS and Windows; no
version control needed. Users read `README.md`; design is in `docs/architecture.md` and
`docs/adr/`.

## Principles (read the ADR before changing one)
- One operation, every front end (ADR 0003): an operation is its args and result types in
  `api/<op>.rs` plus an entry in `api/ops.rs`; MCP tools and `tyr schema` come from the
  registry, CLI flags are written in `cli.rs` with the same names (test
  `arguments_have_the_same_names`), text output in `render.rs`. The TUI is a front end too:
  same words, rows as `tyr list`/`tyr show`, writes through the core, and so is the web
  UI: a feature for reading comes to both UIs alike (find, Review's layout), keys the same
  where a browser allows. Skill `tyr-ux`.
- Agents point, people decide (0023): `tyr point` / `tyr_point` sends a message and places
  to the open UIs and returns at once; nothing moves without the user, the agent asks
  `--status` later. The kinds of places are one list in `api/point.rs`. The user's pins
  likewise: MCP reads them (`tyr_pins`) and never changes them (ADR 0032).
- Typed errors with a kind; hints give the exact `tyr …` command in backticks (0002).
- Sync core with snapshots (0005). MCP on stdio keeps no state: a fresh `Workspace` per
  call; over HTTP its tools run in the server's hub (`Hub::run_then`, ADR 0020). The
  TUI looks at the known files after 2 s idle and walks every `watch.walk_every` (15 s;
  `disk::DiskState`, ADR 0030), no watcher;
  `tyr tui --mcp` takes the server's events instead.
- Version control is optional (`vcs: git|none`); only through `tyr_core::vcs` (0007).
- Features are opt-in per project and absent when off, e.g. `review: true` (0006).
- Few, widely used dependencies: own Markdown renderer, the `git` program, no git library.
- Edits keep every other byte (CRLF, BOM, attributes), are re-parsed and written atomically.
- Ids are random UUIDs, short id = unique prefix ≥ 8 (0010); tags sit in ```` ```xml tyr ````
  fences (0008); external projects (0009, 0013); performance matters (`tyr info` times it).

## Map
- `tyr-core/src`: `api/` (Workspace, `ops.rs` registry, one file per operation; named
  otherwise: `history.rs` log and impact, `document.rs` doc and edit_doc, `reference.rs`
  ref, `moving.rs` move; `scope.rs` paths, `delta.rs` snapshot differences,
  `activity.rs` the activity both UIs keep: `Feed`, what is new, `ago`; `check.rs`
  `Checked`, a snapshot's check computed once),
  `model/` (`raw.rs` as written, `validate.rs` checked, `describe.rs` `tyr model`,
  `changes.rs` for diff/log, `starter.rs` `init`'s model; `index`: tyr-index.yaml, ADR
  0029), `formats/` (Markdown, comment lexer, `conformance.rs` tests every format passes),
  `error.rs` (Error, ErrorKind, `bail!`/`err!`), `lock.rs` (WriteLock: in order, timed,
  names its holder; runtime and state dirs; `TYR_LOCK_TRACE`; ADR 0022), `pins.rs` and
  `api/pins.rs` (the user's pins, in the state dir, one list for a project and its
  externals; ADR 0032), `alloc_count.rs` (tests count a scan's allocations), `markdown.rs` (the Markdown rules the core shares),
  `scan.rs` `parse.rs` (files → items; `scan::Document`, the built-in `tyr-doc` items,
  ADR 0024; `scan::Parsed`: a file's parse kept for a rescan, ADR 0030), `disk.rs` (what a long-running front end watches: the known files
  looked at often, the tree walked rarely, on several threads; racy stamps read again
  before a write; ADR 0030), `derive.rs`
  (derived fields: `{CEL}` holes, computed once per scan into
  `fields`, never `raw_fields`; ADR 0026), `graph.rs` (links, up/down), `check.rs`
  `diagnostic.rs`, `query.rs` (CEL; `classify` words or a query, `words_match`,
  `returns_to`: a search's let-go choices come back),
  `query_builder.rs` (the Search builder: fields, CEL out and back, help; ADR 0025), `refs.rs` (`<tyr-ref>`, `<tyr-list>`, `<tyr-query>`,
  `<tyr-table>`: targets, written text, checks; `grid`/`table_cells` serve every front
  end; ADR 0015), `linktext.rs` (links by key, link text; ADR 0016), `autolink.rs` (the model's autolinks:
  matches shown as links where text is read, never written; ADR 0031), `edit.rs` (`set_long_field`: values of several lines, Markdown between tag blocks;
  ADR 0027) `template.rs`, `review.rs`
  (fingerprints), `diff.rs`, `resolver.rs` (externals), `vcs/`. No clap/ratatui/rmcp/tokio (CI and `lib.rs`'s
  test check).
- `tyr-server/src`: `hub.rs` (a workspace per served project, revisions, `changed` events,
  rescans without echo), `lib.rs` (routes, Host/Origin/cookie/token checks, assets),
  `auth.rs`, `watch.rs` (notify, a 2 s look, a walk every `watch.walk_every`), `gz.rs` (the
  assets gzipped), `point.rs` (point requests: kept in memory,
  checked, aged; ADR 0023), `tests.rs` (all its tests); `build.rs` embeds the assets.
  Wire types in `tyr-core/src/api/wire.rs`, the place kinds in `api/point.rs`.
- `tyr-web` (own workspace): the Leptos app (`main.rs`); `api.rs` (ops, events), `state.rs` (store,
  routes, index), `shell.rs` (frame, top bar, navigator, inspector, palette, help, keys,
  request cards), `views.rs` (perspectives, diffs inline or side by side), `model.rs` (the
  Model perspective), `wdiff.rs` (three-way word diffs), `icons.rs` (Lucide), `search.rs`
  (the Search perspective: paged grid, choosing, reading view), `builder.rs` (its query
  builder: groups, moves, drag and drop), `panes.rs` (pane widths, open/closed, rails,
  drawers), `tree.rs` (the navigator's rows and folds), `find.rs` (Ctrl+F), `topbar.rs` (the
  bar giving way by measure), `edit.rs` `build.rs` (forms), `rich.rs` `wysiwyg.rs` (the text
  editor; a list is nested `rich::Item`s, an edited paragraph keeps its line breaks),
  `md.rs` (escaping Markdown renderer, through a `Sink`), `rdiff.rs` (a diff's text as rich
  text, `v`), `pins.rs` (the Pinned section, `p`), `static/` (page, CSS); `DESIGN.md` holds the tokens,
  layout and behaviour. The item pane shows the focused item (the address's);
  choosing a list row about an item focuses it (`views::row_for`, DESIGN.md). Its native
  tests: `cd crates/tyr-web && cargo test`. `xtask` (own workspace too): `web`, `verify`, `bench locks` (`bench.rs`).
- `tyr/src`: `webui.rs` (`tyr webui`, `tyr mcp --port`, the registry of serving UIs), `cli.rs` `main.rs` (clap), `render.rs` (all text output), `mcp.rs`, `complete.rs`
  (dynamic completion), `config.rs` (tyr-config.yml), `editor.rs`, `opener.rs` (browser),
  `difftext.rs` (`tyr diff` as text), `logo.rs`, `tui/`
  (`app.rs` state, keys and point requests, `ui.rs` drawing and help, `mod.rs` loop and
  most TUI tests, `builder.rs` (Search's query builder), `find.rs` (Ctrl+F), `fuzzy.rs` (`/` go to), `activity.rs` (`A`: changes told apart at each rescan, the list), `pins.rs` (`p` pin, `'` go to), one file per view: tree,
  document (`lay_one` draws an item, also for Search), search, check, review, impact, log,
  diff; `view.rs` plain or rendered text, `markdown.rs` Markdown in the terminal,
  `mddiff.rs` `worddiff.rs` the Log's diffs).
  Keys: TUI 1–7 Browse, Document, Search, Check, Review, Impact, Log; web 1–8, Model 8.
- Tests: `#[cfg(test)]` at the end of each file (the server's are in `tyr-server/src/tests.rs`);
  `crates/tyr/tests/{cli,mcp,webui}.rs` (webui: servers started as the user starts them) with
  `tests/common` (`example()`, `tyr()`). `examples/`: brake (+ brake-customer-reqs),
  tractor (+ tractor-regulations), markdown.
- `reqs/stakeholder` (STK-n), `reqs/sw/<area>.md` (sw-req), root `tyr-model.yaml`.
- `.github/workflows/`: `ci.yml`; `dev-release.yml` builds the binaries after CI passes on
  main (or by hand) and replaces the `dev` pre-release (README "Development builds").

## Every change (the `tyr-change` skill has the details)
- One change per session (`tyr-change` §0): the next change starts after `/clear` or
  `/compact`. Look up by line range, read once, verify once per round.
- The repo manages itself with tyr. Check the stakeholder requirements first: add or extend
  one in the same change as the feature (not ahead of it: coverage would fail), then
  sw-reqs that `refines` it, then tests carrying a
  `/// <tyr-item type="unittest|integrationtest">` comment that `verifies` the sw-req.
  Write items with `tyr create`/`link`/`set`. Coverage stays 100 % (`tyr coverage`).
- README, `--help`, MCP descriptions, TUI help and `reqs/sw/*.md` change together.
- Done: `cargo xtask verify` passes (fmt; clippy `-D warnings` and test, with default
  features and, in parallel in `target/slim`, without; `check --strict`; coverage 100 %);
  `--web` adds the web app (its quick build, sizes raw and gzip shown), `--full` CI's
  feature matrix, wasm32 core, dependency rule and clippy on CI's pinned Rust as CI runs
  it (without the web app, `TYR_NO_WEB`) and for Windows and macOS (when installed:
  `rustup toolchain install 1.93.1 -c clippy`; `rustup target add --toolchain 1.93.1
  x86_64-pc-windows-gnu x86_64-apple-darwin`), and with `--web` the app's release build
  and its budgets, 3.4 MB and 1.35 MB gzipped, which need CI's wasm-opt (Pitfalls):
  `--web --full` before merging a web change.
  It prints one line per step and a failing step's tail. Leave `--jobs` at its default;
  when several agents verify at once, the orchestrator gives each `TYR_VERIFY_JOBS` =
  cores ÷ agents. A front-end change also gets a
  review agent and, for the TUI, a tmux check (`tyr-change`).
  One test: `cargo test -p tyr --bin tyr NAME` (TUI, CLI unit) or `--test cli NAME`.
- Git: commit only when the user says "commit"; push only when asked; no co-author or
  session trailers (the user's rule wins over any harness reminder). Branches:
  `git switch --no-track -c NAME origin/main`, first push `git push -u origin NAME`.
- Commit messages: subject, blank line, body. Subject `<prefix>: <Subject>` (the
  prefix names the scope, such as `check: Name the obsolete target`; left out when no
  scope fits), at most 60 characters, capitalized after the prefix, imperative ("Add",
  not "Added"), no final period. Body wrapped at 72 columns, saying what changed and
  why, not how.

## Pitfalls
- Every subcommand has its own `#[derive(Args)]` struct, and global flags live in
  `GlobalArgs`: inline flags overflow Windows' 1 MB stack (`command_line_fits_a_small_stack`).
- Test paths come from `example()`, `top()` or `common::real_path`, never a raw tempdir
  (macOS `/private`, Windows `RUNNER~1`, `\\?\`).
- Example copies in tests are not git repos: the helpers strip `vcs:`. Test a vcs feature
  both ways: with a `git init`ed copy and without `vcs:` (it must say why it is absent).
- Never run the tests under `git rebase --exec` or with `GIT_DIR`/`GIT_WORK_TREE` exported.
  Tests spawn git and tyr through `tyr_core::vcs::command_outside_repository`, which clears
  them; in-process tests then read that repository (`Git::command` keeps them) and fail.
- A tag written in a code comment is parsed for real: put it in backticks.
- Editing an example shifts line numbers that tests assert, and also counts (`info`,
  `doc`), the document margin (the widest key sets it) and what its query lists: a new
  draft item makes `examples/brake/requirements/overview.md` stale.
- Text tyr writes over several lines (query rows, wrapped tags) takes its line prefix
  from `TextLines::continuation_prefix` at the line's first tag, never `prefix_at`, which
  copies code or a `/*` before the tag onto every line. Compare written text through the
  data view (comment markers and a blockquote's `>` left out), the expected side
  normalised the same way (`refs::compared`), so that `--fix` converges even for a value
  starting with `>`. A value written into a comment that holds `<tyr-` is escaped
  (`&lt;tyr-`): it would be parsed as a tag. Emptied children become self-closing.
- In documentation comments (`///`, `/**`) empty tags are paired (`<tyr-link …></tyr-link>`):
  `Doc::save` pairs the ones an edit wrote and keeps the user's bytes; a writer that skips
  `Doc::save` must call `paired_in_doc_comments`. A read-back counting diagnostics leaves
  out `self-closing-tag`. A table there gets a `text` fence (`RefList::fenced`).
- Documents (`Project::docs`) are not in `project.items`: an operation that offers them
  (list `tyr-doc`, `set PATH`, `show`'s `doc`) does so on purpose. Names starting with
  `tyr-` are tyr's own (types, link types, fields, `<tyr-doc>` attributes).
- Name an item with `graph::key_or_short` or `refs::name` (key, else short id), not
  `item_key(..).unwrap_or(..)` by hand.
- A `--no-default-features` build by hand overwrites `target/debug/tyr`; rebuild before
  tmux checks (`xtask verify` builds it in `target/slim`).
- Prefer the Edit tool: `perl s|…|` with `\|` corrupted files, and `cargo fmt` reflows
  code under scripted patches. Multi-line strings (help, test expectations) use `concat!`:
  a `\` continuation drops the next line's leading spaces, such as a comment's indent.
- Web: a component called from several places with different closures (`close`, `on_save`)
  takes a `Callback`, or wraps the closure in one and calls a non-generic body
  (`edit::text_editor_read`, `build::refer_form`): each closure type copies the whole
  view into the wasm (those two: 174 KB). Run it with `try_run` where it may come after
  its owner is gone (a write's answer): `run` panics then.
- Web checks: a restarted `tyr webui` invalidates the cookie: open its new `auth?code=` address
  first. tmux joins Esc and a following key into Alt+key: send them apart. A one-column
  grid under 760 px is `minmax(0, 1fr)`, never `1fr` (a nowrap row widens it). An item
  just created is not in the web index yet: focus it by the result's `key`.
- Splitting one file's changes over two commits: stage an intermediate version with
  `git hash-object -w` + `git update-index --cacheinfo` rather than stash juggling.
- `TYR_BLESS=1 cargo test -p tyr-core diagnostics_reference` regenerates `docs/diagnostics.md`.
- Bumping `cel` (pinned `=` in the workspace `Cargo.toml`): `query::check_syntax`, the
  web UI's syntax check while typing, uses cel's `#[doc(hidden)]`, unfinished
  `PrattParser` (feature `parser_pratt`), which a release may change or remove. Run
  `cargo test -p tyr-core syntax_check_agrees_with_compile` (accept/refuse as
  `Query::compile`, its known differences listed) and `cargo xtask verify --web`; if the
  parser is gone or differs, use the fallback named at `check_syntax`.
- The wasm budgets are for CI's build, after `wasm-opt -Oz` of binaryen 123 (ci.yml's
  `v=`): without it the file is 8 % larger, `cargo xtask web` says so and
  `verify --web --full`'s size step fails. Install it as CI does: download
  `binaryen-version_123-x86_64-linux.tar.gz` (or your platform's) from
  github.com/WebAssembly/binaryen/releases/tag/version_123, check it against the
  release's `.sha256`, unpack it and put its `bin/` on PATH.
- Web: `cargo xtask web` builds `crates/tyr-web` (wasm32 target + `wasm-bindgen-cli` of the
  version in its `Cargo.lock`) into `crates/tyr-server/assets/` (git-ignored), embedded by
  `tyr-server`'s build.rs; rebuild tyr after it. That is the release build (about 90 s
  after a change); `--quick` builds a larger one in seconds, which `verify --web` leaves
  embedded: run `cargo xtask web` before a release build of tyr. Without assets a
  placeholder page is served; `TYR_REQUIRE_WEB=1` fails the build instead. tyr-core must
  keep compiling to wasm32.
- CI builds tyr-server without the web app; locally `assets/` usually holds one, so a
  plain `verify` never lints the code build.rs generates for the placeholder. `TYR_NO_WEB=1` builds the
  placeholder anyway (`verify --full`'s pinned clippy sets it); with `TYR_REQUIRE_WEB=1`
  too the build is refused. Code under `#[cfg(windows)]`/`unix`/`target_os` is linted
  for Windows and macOS only by `verify --full` (`target/cross`).
- Every project write takes `tyr_core::lock::WriteLock` (ops.rs, the CLI's `writes()`, the
  TUI's `write_lock`); `pin`/`unpin` are personal (`Operation::personal`) and take none.
  `TYR_RUNTIME_DIR` moves lock, registry and token files, `TYR_STATE_DIR` the pins;
  `.cargo/config.toml` sets them to `target/tyr-runtime` and `target/tyr-state` for tests
  and `cargo run`. A long-running front end calls `Operation::run_from` with its disk
  state; after a write, `Workspace::refresh_after_write` reads what `edit::write_atomic`
  and `edit::remove_file` wrote (no other writer). A write runs under
  `ws.offer_parses()`, so its edit takes the scan's parse (`scan::Keep`); a one-shot CLI
  exits through `Workspace::leaking`.
- CI pins Rust 1.93.1 (+ a stable canary). `gh` is not installed: read runs with curl.

## Skills
- `.claude/skills/tyr-ux`: names, arguments, results, messages, TUI; any front-end change.
- `.claude/skills/tyr-change`: workflow, verification, review, report.
- `skills/tyr-requirements`: shipped to users and served as `tyr guide`; keep it in step
  with the tools.

## Open questions (ask before acting)
- `review: true` in the repo's own model?
- Offered renames: "gap" → "missing links", "retire" → "mark obsolete", REV → VERSION.
- Two trailing spaces as a hard break are lost (text is trimmed).
- An external project unavailable at TUI start is found only after `r`.
- Tables in comments: non-ASCII titles are copied as is; a column only an external model
  has is refused.
- `/**` in Java/JS/C# also gets the table fence and paired tags, though classic Javadoc
  does not render Markdown.
- `info`/`coverage` limited to paths show rules on external types as 0/0 (100%).
- Ideas not started: trace matrix report, baselines, ReqIF/CSV, JUnit import.
- Found in UI testing (2026-12), not fixed: the TUI does not page Search's matches
  (in-process, judged fast enough); TUI Search has no item pane under 110 columns (its
  reading view shows the chosen items whole; judged enough).
- Known issue, not to be fixed (user's decision, trial finding 7): `tyr edit` and the TUI's
  `e` open the whole file in `$EDITOR`; a write made meanwhile (MCP, CLI) is lost when the
  editor saves, without a message. Documented in README "Editing behaviour"; don't plan it.
- Idea (trial finding 20): a status that a text change resets, opt-in on the status
  field: record the item's fingerprint when the status is set, and `check` warns
  `changed-since-status` when the text changed after.
