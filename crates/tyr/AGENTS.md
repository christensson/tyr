# tyr: notes for coding agents

The program: command line, MCP server, terminal UI. The root's `AGENTS.md` comes first:
principles, what every change needs, common pitfalls. How a front end looks and is worded:
the skill `tyr-ux`.

## Map
- `src`: `webui.rs` (`tyr webui`, `tyr mcp --port`, the registry of serving UIs; `webui/flags.rs` what a
  running one lacks of the flags asked for),
  `cli.rs` `main.rs` (clap), `selftest.rs` (`tyr self-test`: the cases, which
  `build.rs` embeds, run through this binary; `selftest/built.rs` the cases built at run
  time, `selftest/report.rs` its report as a tree for the core's writers (ADR 0074), `selftest/known.rs` the known issues of its
  version, `selftest/events.rs` `--events`; ADR 0040), `out_file.rs` (`--out FILE` of `report` and `self-test`: what may be replaced; the text is the core's, `written/file.rs`; ADR 0041), `render.rs` (text output: traits, `Styles`, shared helpers)
  with `render/<op>.rs` named as `api/` (`history` log and impact, `tools` MCP's
  `for_tools`, `release_notes` `diff --markdown`; a report's Markdown is the core's `written.rs`), `mcp.rs` (`mcp/guide.rs` `tyr_guide`; `mcp/answer.rs` how large an
  answer may be: parts, the text alone, what narrows each tool), `complete.rs`
  (dynamic completion), `config.rs` (tyr-config.yml), `editor.rs`, `opener.rs` (browser),
  `difftext.rs` (`tyr diff` as text), `logo.rs`, `tui/` (`app.rs` state, loading, key
  dispatch, focus, writes, with `impl App` per concern in `app/`: a perspective's keys in
  a file of its name (`app/log.rs` …; `#[path]`, since `super::log` names the view),
  `wizard.rs` `fields.rs` (wizards, long values), `links.rs` (links pointed at another item, or removed from the chosen items), `many.rs` (the items chosen in Search
  changed together, ADR 0052; its tests `tests/many.rs`), `groups.rs` (Review's groups of links: marking one, `x`, narrowing), `place.rs` (where `n` and
  Move put an item), `seen.rs` (`Seen`: what the user saw before a write; `locked` takes it), `requests.rs` (point requests), `opener.rs` (the project that opened this one with `--project`, asked before each write), `results.rs` (Check's view of a test run: looked at and
  judged on a thread, `tui/results.rs`), `project.rs` (the project's row in Browse and its page, how
  far it is: `tui/project.rs`, `ui/project.rs`), `mouse.rs`, `find.rs` (Ctrl+F), `actions.rs` (space), `like.rs` (`N` there: an item like the focused one, shown before it is written), `split.rs` (`S` there: the split form; drawn by `ui/split.rs`), `view_menu.rs` (`z`); `ui.rs`
  drawing and help (`ui/header.rs` what of the top line's parts fits, `ui/check.rs` Check's, `ui/review.rs` Review's), `mod.rs` the loop, `tests.rs` most TUI tests, `builder.rs` (Search's
  query builder), `find.rs` (Ctrl+F), `activity.rs` (`A`),
  `pins.rs` (`p` pin, `'` go to), one file per view: tree, document
  (`lay_one` draws an item, also for Search), search, check, review, impact, log, diff, model;
  `view.rs` plain or rendered text, `markdown.rs` Markdown in the terminal, `mddiff.rs`
  `worddiff.rs` the Log's diffs).
  Keys: 1–8 Browse, Document, Search, Check, Review, Impact, Log, Model in both UIs.
- More of weight: in the terminal UI's `app/`: `heading.rs` (a new chapter, a heading's new name,
  text under it), `chapter.rs` (a chapter moved, ADR 0053), `itemize.rs` (items made of a
  document's text, ADR 0039), `item.rs` (an item's title, deleting it); `selftest/change.rs` (the
  cases with a base version).

## Pitfalls
- Every subcommand has its own `#[derive(Args)]` struct, and global flags live in
  `GlobalArgs`: inline flags all stand in one frame, 820 KB in a debug build.
  `command_line_fits_a_small_stack` allows 640 KB; tyr itself runs on a thread of 8 MB
  on every system (`STACK_SIZE`), not on Windows' main thread of 1 MB.
- Read the pitfalls of `crates/tyr-core/AGENTS.md` too: documents, reads by name, and when a
  UI may hold `vcs::once()`.
- In a tmux check, tmux joins Esc and a following key into Alt+key: send them apart. Rebuild tyr
  before one after a `--no-default-features` build.
