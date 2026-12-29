# tyr: notes for coding agents

tyr ("Type Your Requirements") keeps requirements as `<tyr-item>` tags in Markdown and source
comments, checked against `tyr-model.yaml`. A UI-free core (`crates/tyr-core`) serves four
front ends: CLI, MCP server (stdio and HTTP) and terminal UI in `crates/tyr`, and the web UI
(`tyr webui`: server `crates/tyr-server`, browser app `crates/tyr-web`, ADR 0020). Linux, macOS and Windows; no
version control needed. Users read `README.md` and the user guide in `docs/guide/`; design
is in `docs/architecture.md` and `docs/adr/`.

## Principles (read the ADR before changing one)
- One operation, every front end (ADR 0003): an operation is its args and result types in
  `api/<op>.rs` plus an entry in `api/ops.rs`; MCP tools and `tyr schema` come from the
  registry, CLI flags are written in `cli.rs` with the same names (test
  `arguments_have_the_same_names`), text output in `render.rs`. The TUI and the web UI
  are front ends too: same words, writes through the core, a reading feature in both
  (skill `tyr-ux`).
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
- Files by command and view in every layer, a soft limit of ~1,500 lines of code (0033):
  a split keeps the path (`x.rs` plus `x/part.rs`, re-exported) and is a pure move.

## Map
- `tyr-core/src`: `api/` (Workspace, `ops.rs` registry, one file per operation; named
  otherwise: `downstream.rs` what a new item downstream most likely is, in order, for both
  UIs (`ops/downstream`), and the files it may go in (`ops/files`); `edited.rs` what an edit in the user's editor changed;
  `left.rs` what is left of a write's findings after `check --fix`;
  `history.rs` log and impact (`history/item.rs` an item's commits,
  by its id; `history/next.rs` where a log stopped; `history/document.rs` documents whose own
  fields changed; `history/reach.rs` what a change
  reaches; `history/recorded.rs` the commit that recorded a link's review), `document.rs` doc and edit_doc (`document/parts.rs` a long one in parts, `from_line`), `reference.rs` ref, `moving.rs` move, `delete.rs` delete (`look`: what a delete would do, for both UIs'
  question, `ops/deleting`; ADR 0062), `link/pointing.rs` links pointed at
  another item (`link --instead-of`, ADR 0064), `link/asking.rs` which links some items have and
  what pointing or removing them would do, in words and with the call, for both UIs (`ops/links`), `chapter.rs` a chapter's move and the look before it
  (`ops/chapter`; `chapter/links.rs` the ordinary links a changed heading loses, and which of
  them are not mended yet, `ops/still_lost`);
  `create/key.rs` the key a new item is offered, for every front end; `create/like.rs` what an
  item like another takes of it, and why not the rest (`taken`, for every front end; ADR 0064; `like/look.rs` what the UIs show
  before it, `ops/like`, and say after; `like/split.rs` a
  piece of its text split off: `find` what may be cut, `edit/cutting.rs` the cut in the file; `like/pieces.rs` a text cut into pieces and
  dealt out, also run by the browser; `split.rs` that and the links written in one, for the UIs, `split/form.rs` the form both UIs
  hold: its answers, words and arguments, `split/undo.rs` a split taken back, kept in the process only); `set/keys.rs` what a
  new key rewrites (ADR 0015);
  `diff/narrow.rs` a diff by a query, asked of both versions read whole, and what it leaves out
  (ADR 0066);
  `scope.rs` paths, `delta.rs` snapshot differences, `activity.rs`
  the activity both UIs keep, `current.rs` Current (the focused item's trace, its rows for
  both UIs), `events.rs` `tyr events`, `report.rs` `tyr report`
  (`report/weakened.rs` what a change of the model makes weaker), `find.rs` the items a
  web picker offers, here and in listed projects (`ops/find`, ranked by `fuzzy.rs`, as the
  TUI's `/`), `review/kept.rs` what a running front end remembers of reviewed versions, `review/narrow.rs` what a
  long list of links can be narrowed to, for both UIs; `from_text.rs` what diffs say of an item made from a
  document's text, `check.rs` `Checked`, a snapshot's check computed once
  (`check/shown.rs` what the UIs' Check shows: also what only `--strict` finds, `ops/shown`);
  `used.rs` what `obsolete` and `delete` say of those projects' links;
  `images.rs` the images a text names: which file, its size, its bytes, and all that is refused
  (`ops/images`, `GET …/images/FILE`; ADR 0020 "Images");
  `events/` parts of `events.rs`: `runs.rs` the runs a result is expected in (`expect_each`, ADR
  0055), `scope.rs` `out_of_scope`, `through.rs` items, `outdated.rs` (ADR 0054);
  `shared.rs` one copy of each project in a server: `Shared`, `Round` (ADR 0056);
  `known_gaps.rs` how many gaps are accepted and why, in words for every front end, and `tyr known-gaps`
  (`Operation::by_people`: no MCP tool, no UI writes the list);
  `how_far.rs` how far a project is, in lines for every front end, each number with the place that
  lists it (ADR 0063; `how_far/using.rs` a project in one row, for the page of one it uses; `model/done.rs` which values mean done and which fields count);
  `version.rs` a project at a revision (`version/whole.rs` one judged in place of the working
  tree, `--head` of events and report, ADR 0059; `version/named.rs` the `version` a model names of
  another project and what the copy is against it, ADR 0058);
  `review/card.rs` what Review shows beside its list, in which order, and its answers, for
  both UIs (`judged`: read at once with the hash that is marked, `ops/judged`), `review/shown.rs` the
  groups and choices of a browser, in the core's words (`ops/groups`, `ops/narrow`),
  `stamp.rs` the `--stamp` of reports, tyr's version from the front end;
  `events/results.rs` a run as a UI shows it, its words above the rows, what stands out, and when to judge it again; `Shown` is how it goes to the browser; `results/by_item.rs` what it says of one item, `results/naming.rs` the line that names files; ADR 0060),
  `model/` (`raw.rs` as written, `validate.rs` checked, `describe.rs` `tyr model`
  (`describe/events.rs` the words about events, from the model or its JSON, for both UIs),
  `changes.rs` for diff/log, `shared.rs` definitions taken from other projects' models
  (`uses:`, `from:`; ADR 0048; `shared/sources.rs` reads their models), `starter.rs` `init`'s model, `lines.rs` the line of
  each entry and those an error is about (`ops/model_lines`), `trace.rs` the trace schema
  and coverage rules in words for every front end; `index`: tyr-index.yaml, ADR
  0029), `formats/` (Markdown, comment lexer, `conformance.rs` tests every format passes),
  `error.rs` (Error, ErrorKind, `bail!`/`err!`), `lock.rs` (WriteLock: in order, timed,
  names its holder; runtime and state dirs; `TYR_LOCK_TRACE`; ADR 0022;
  `lock/cut_off.rs` the note by which a write cut off by a kill is told, and `edit::written()`
  after a change's last file, which ends it), `pins.rs` and
  `api/pins.rs` (the user's pins, one list for a project and its externals; ADR 0032),
  `review/same.rs` (what changed in a target since its review, and whether that is only a small
  change, proven both ways; `api/review/same.rs` the groups, their ids and `--group`; ADR 0057),
  `stop.rs` (a read that a server ends: `stop::here()` in every long loop of a read, the only
  file that unwinds; never a write),
  `store.rs` (project file I/O: reads, writes, looks, walks; `in_memory`, for
  `Workspace::all_or_nothing`; ADR 0035),
  `markdown.rs` (the Markdown rules the core shares: blocks, headings, front matter, a
  link's file and anchor between documents; `markdown/links.rs` the links a text writes and where,
  `markdown/anchors.rs` the anchors it has by any host's rule or writes itself, one list for the UIs,
  a rename and the check, in doubt there (ADR 0067); `markdown/inline.rs` what a formula, an
  address, a link and code in a line are, with the cases every reader of them runs, looked up
  through `Marks` in linear time; `markdown/footnotes.rs`), `scan.rs` `parse.rs` (files → items;
  `parse/unknown.rs` tags of tyr's form it does not know, ADR 0038;
  `scan::Document`, the built-in `tyr-doc` items, ADR 0024; `scan::Parsed`, a file's parse
  kept, ADR 0030; `scan/broken_links.rs` links between documents that lead nowhere, found with the
  scan where the model has `broken_links:`: what another copy may see otherwise is not judged, ADR
  0067; `scan/conflict.rs` merge conflicts, `conflict/sides.rs` what to do by what
  their sides hold), `alloc_count.rs` (tests count a scan's allocations),
  `growth.rs` (tests compare the steps and allocations of a small and a large run, never the time), `disk.rs` (what a
  long-running front end watches: known files looked at often, the tree walked rarely;
  racy stamps read again before a write; ADR 0030),
  `display.rs` (names and values in plain words; ADR 0037), `derive.rs` (derived fields, `{CEL}`
  holes, into `fields`, never `raw_fields`; ADR 0026), `graph.rs` (links, up/down, the trace trees' roots),
  `check.rs` (`check/messages.rs` what it says of links and what to do, `check/broken_links.rs` of
  ordinary ones, with the command that changes that one alone), `diagnostic.rs`,
  `exceptions.rs` (`except`: who needs no link, for every reader; ADR 0049),
  `known_gaps.rs` (the list beside the model of gaps a project accepts for now: read, matched, and
  what of it is none any more, for every reader; `known_gaps/write.rs` lines added and taken out,
  written by `edit::write_known_gaps` alone; ADR 0065),
  `users.rs` (links from the projects that use this one: which count; `Listed`: the
  projects the model lists, the only ones to say anything of; ADR 0048),
  `query.rs` (CEL; words or a query; `query/names.rs` what a query reads, and its unknown
  fields and enum values; `query/steps.rs` the limit on a query's steps;
  `query/selection.rs` `selected()`, ADR 0047), `query_builder.rs` (Search's builder; ADR 0025),
  `refs.rs` (`<tyr-ref>`, `<tyr-list>`, `<tyr-query>`, `<tyr-table>`; `grid`/`table_cells`
  serve every front end; ADR 0015),
  `linktext.rs` (links by key; ADR 0016), `autolink.rs` (shown where text is read, never
  written; ADR 0031), `edit.rs` (`Doc`, the parse handoff, pairing) with a part per
  concern in `edit/`: `places.rs` (a document as the places an item can go to, and their
  words, for every front end; `api/place.rs`, `start` where a new test goes, ADR 0051;
  `places/at_test.rs` whether an item still stands at a test, for `test_function`), `io.rs` (`write_atomic`, the write journal), `item.rs` (`Codes`: where the code of a line starts, one rule for every
  place above code), `declaration.rs` (the declarations of C and C++, read by their tokens), `prose.rs`,
  `many.rs` (fields, links and fingerprints of many items in one pass over a file, ADR 0052),
  `moving.rs`, `leaving.rs` (what an item takes with it out of a source file, and the proof, for every
  write (`Doc::may_become`), that
  no code goes; ADR 0019), `chapters.rs` (a chapter's move as a plan; `places/chapters.rs` its places and
  levels, ADR 0053), `links.rs`, `tags.rs` (tag style, long tags), `refs.rs`, `keys.rs` (plain
  keys), `itemize.rs` (a document's text into items),
  `fields.rs` (ids, obsolete, reviewed, fields, incl. values of several lines, ADR
  0027); `template.rs`, `review.rs` (fingerprints),
  `diff.rs`, `resolver.rs` (externals), `vcs/` (`Reads`: the files looked at past git's word, ADR
  0061; `vcs/once.rs` each question to git once per command, and what ends that, ADR 0007;
  `vcs/watched.rs` what the UIs look at to notice a commit or a moved tag, without git; `vcs/across.rs` which version of
  another project stands for a revision of this one). No clap/ratatui/rmcp/tokio (CI and
  `lib.rs`'s test check).
- `tyr-server/src`: `hub.rs` (a workspace per served project, revisions, `changed` events,
  rescans without echo; `reading` runs a read until nobody waits for it), `lib.rs` (routes, Host/Origin/cookie/token checks, assets),
  `results.rs` (a run's results for the web UI: judged when a browser asks; the files each window named, ADR 0060; the first page, `ops/how_far`, which never judges), `using.rs` (`ops/users`: the projects that use one, counted again only after a change that concerns it), `auth.rs`, `watch.rs` (notify, a 2 s look, a walk every `watch.walk_every`), `gz.rs`
  (assets gzipped), `address.rs` (where the server is reached), `point.rs` (point requests,
  ADR 0023), `tests.rs` (its tests; `tests/family.rs` a product and the projects using it);
  `build.rs` embeds the assets. Wire types in `tyr-core/src/api/wire.rs`.
- `tyr-web` (own workspace): the Leptos app (`main.rs`); `api.rs` (ops, events), `state.rs`
  (store, events; `state/route.rs` routes, `state/index.rs` the index, `state/notices.rs` which notices show and for how long), `shell.rs` (frame,
  helpers, keys, focus; in `shell/`: `top_bar.rs`, `navigator.rs`, `inspector.rs`,
  `palette.rs`, `help.rs` (`KEYS`), `feed.rs`, `requests.rs` with the toasts), `views.rs`
  (perspective switch, shared cards; one file per perspective in `views/`: `browse.rs`
  `overview.rs` (the first page: how far the project is; `overview/using.rs` the projects that use it) `document.rs` `check.rs` `results.rs` (Check's Results of a run: draws what the core's `Shown` says; `results/files.rs` the files this tab named, `results/item.rs` the item pane's part) `diff.rs` (the diff panel) `impact.rs`
  `review.rs` (`review/card.rs` its cards, `review/rows.rs` the list's rows, what is chosen, only those in sight drawn,
  `review/groups.rs` links with the same small change, `review/narrow.rs` Show only…,
  `review/no.rs` No…) `log.rs`; tests that read this code use `shell::SOURCE`, `views::SOURCE`),
  `model.rs` (Model: Summary | Source; `model/rows.rs` its data, `model/summary.rs` the
  Summary, `model/diagram.rs` its diagram, `model/both.rs` the text being edited when the file changes too,
  `model/caret.rs` its text box, `model/place.rs` line numbers and the way to a line), `wdiff.rs` (three-way word diffs), `rdiff.rs` (a diff's text as rich
  text, `v`), `icons.rs` (Lucide), `search.rs` (Search: paged grid, choosing, reading
  view), `builder.rs` (its query builder), `change.rs` (Change N items…: the chosen items
  together, looked at first; ADR 0052), `asked.rs` (what a new item is asked for),
  `panes.rs` (pane widths, rails, drawers),
  `keyboard.rs` (where the keyboard goes; only it calls `.focus()`; in `keyboard/`: `stray.rs`
  a key on the bare page goes to the open form, `letters.rs` a typed word is no command,
  `keep.rs` a form drawn again leaves the keyboard and the caret),
  `tree.rs` (the navigator's rows and folds), `current.rs` (Current), `choice.rs` (the
  combobox of fields and values), `drafts.rs` (what is typed and not saved; `drafts/window.rs` which draft is this window's, of all in the browser), `finder.rs` (items the server finds, also in other
  projects; `target_box` over them), `words.rs` (plain words), `effects.rs` `sort.rs` (one copy
  of effects, changing parts and sorts, for the wasm's size), `prelude.rs` (Leptos's, with
  `part` and `collect_view` of `effects.rs`), `pins.rs` (Pinned, `p`),
  `pointing.rs` (Point at another item…, in the item pane and in Review; `Looking`, what links
  would become, also for `change.rs`),
  `pictures.rs` (the images in a text: their sizes asked for before it is drawn), `find.rs` (Ctrl+F),
  `topbar.rs` (the bar giving way), `edit.rs` `build.rs` (forms), `itemize.rs` (items of a
  document's chosen text; `itemize/form.rs` the one form for these and every new item,
  `itemize/new_item.rs` New item, New after, New downstream and their places, from the
  server's `ops/places`, ADR 0051; `itemize/like.rs` the form filled in from another item), `moving.rs` (Move…), `splitting.rs` (Split…, over the core's form; ADR 0064), `chapters.rs` (a heading's ⋯ menu: New
  chapter, Rename, Write text and Move, one form, ADR 0053; in `chapters/`: `menu.rs`, `asking.rs` what is chosen, `form.rs`,
  `after.rs`), `rich.rs` `wysiwyg.rs`
  (the text editor, `rich/lines.rs` an edited block written like the text it came from, `rich/marks.rs` the markers of an edited list,
  `wysiwyg/chip.rs` the caret beside a formula or reference, `wysiwyg/height.rs` its height; a list is nested `rich::Item`s, an edited paragraph keeps its line
  breaks), `md.rs` (escaping Markdown renderer, through a `Sink`; `Resolve::reads`:
  only where a text is read are formulas drawn; `md/notes.rs` footnotes), `tex.rs` (formulas as
  MathML: all of one understood, or refused with the reason; a new character goes into the font
  too, `DESIGN.md`), `static/` (page, CSS);
  `latest.rs` (`Latest`: of the questions one place asks, only the last one's answer counts; the one before ends its request),
  `names.rs` (tests only: the result fields the app reads by name, held to the core's);
  `DESIGN.md` holds the tokens, layout and behaviour. Native tests: `cd crates/tyr-web &&
  cargo test`. `xtask` (own workspace too): `web`, `verify`, `bench locks` (`bench.rs`),
  `bench linked N` (`bench/linked.rs`: a product and N projects using it in one server),
  `release-check` (`release.rs`; its tests are items, run by CI and `verify`),
  `test-events` (`events.rs`: a lane's `cargo test` kept, then events per test item, the
  fn below it; verify's step "test events"; ADR 0045).
- `tyr/src`: `webui.rs` (`tyr webui`, `tyr mcp --port`, the registry of serving UIs),
  `cli.rs` `main.rs` (clap), `selftest.rs` (`tyr self-test`: the cases, which
  `build.rs` embeds, run through this binary; `selftest/built.rs` the cases built at run
  time, `selftest/report.rs` its Markdown, `selftest/known.rs` the known issues of its
  version, `selftest/events.rs` `--events`; ADR 0040), `render.rs` (text output: traits, `Styles`, shared helpers)
  with `render/<op>.rs` named as `api/` (`history` log and impact, `tools` MCP's
  `for_tools`, `release_notes` `diff --markdown`), `mcp.rs` (`mcp/guide.rs` `tyr_guide`; `mcp/answer.rs` how large an
  answer may be: parts, the text alone, what narrows each tool), `complete.rs`
  (dynamic completion), `config.rs` (tyr-config.yml), `editor.rs`, `opener.rs` (browser),
  `difftext.rs` (`tyr diff` as text), `logo.rs`, `tui/` (`app.rs` state, loading, key
  dispatch, focus, writes, with `impl App` per concern in `app/`: a perspective's keys in
  a file of its name (`app/log.rs` …; `#[path]`, since `super::log` names the view),
  `wizard.rs` `fields.rs` (wizards, long values), `links.rs` (links pointed at another item, or removed from the chosen items), `many.rs` (the items chosen in Search
  changed together, ADR 0052; its tests `tests/many.rs`), `groups.rs` (Review's groups of links: marking one, `x`, narrowing), `place.rs` (where `n` and
  Move put an item), `seen.rs` (`Seen`: what the user saw before a write; `locked` takes it), `requests.rs` (point requests), `results.rs` (Check's view of a test run: looked at and
  judged on a thread, `tui/results.rs`), `project.rs` (the project's row in Browse and its page, how
  far it is: `tui/project.rs`, `ui/project.rs`), `mouse.rs`, `find.rs` (Ctrl+F), `actions.rs` (space), `like.rs` (`N` there: an item like the focused one, shown before it is written), `split.rs` (`S` there: the split form; drawn by `ui/split.rs`), `view_menu.rs` (`z`); `ui.rs`
  drawing and help (`ui/header.rs` what of the top line's parts fits, `ui/check.rs` Check's, `ui/review.rs` Review's), `mod.rs` the loop, `tests.rs` most TUI tests, `builder.rs` (Search's
  query builder), `find.rs` (Ctrl+F), `activity.rs` (`A`),
  `pins.rs` (`p` pin, `'` go to), one file per view: tree, document
  (`lay_one` draws an item, also for Search), search, check, review, impact, log, diff, model;
  `view.rs` plain or rendered text, `markdown.rs` Markdown in the terminal, `mddiff.rs`
  `worddiff.rs` the Log's diffs).
  Keys: 1–8 Browse, Document, Search, Check, Review, Impact, Log, Model in both UIs.
- Tests: `#[cfg(test)]` at the end of each file (the server's are in
  `tyr-server/src/tests.rs`, most of the TUI's in `tui/tests.rs`);
  `crates/tyr/tests/cli/<topic>.rs` (one binary `cli`; a module per command or theme,
  shared helpers and the `mod` lines in `cli/main.rs`), `crates/tyr/tests/{mcp,webui}.rs`
  (webui: servers started as the user starts them), with `tests/common` (`example()`, `tyr()`).
  `examples/`: brake (+ brake-customer-reqs), tractor (+ tractor-regulations), markdown,
  wiper-vehicle (+ wiper-platform: a product line, ADR 0047).
  `validation/cases/<code or shape>/`: a tiny project per diagnostic code and coverage
  rule shape, its fault beside a near miss, and `expected.json` (`args` and `codes` by
  hand, the `check`/`coverage`/`info` reports compared whole, `review` for a reviewing
  model); run by `tyr-core`'s `api/cases.rs`. Each case is a `case` item in
  `validation/cases.md` (fault, near miss, expected, the malfunction it reveals) that
  `verifies` what it pins; every sw-req with `uses` (U2–U5, U7: the classified uses) needs
  one, and `validation/index.json` lists them by use (blessed with the cases), with the
  `known-issue` items of `docs/known-issues.md` (KI-n: kind, uses, `found_in`, `fixed_in`; one that
  no released version had is taken out when it is fixed, any other stays; no number is used twice).
  `tyr self-test` runs them through the binary, after `validation/control` (wrong in
  one line on purpose); `run-time/NAME` items are the cases it builds when it runs.
- `reqs/stakeholder` (STK-n), `reqs/sw/<area>.md` (sw-req), root `tyr-model.yaml`.
- `docs/guide/`: the user guide, a chapter per README section of old (`commands.md`,
  `terminal-ui.md`, `web-ui.md` checked against the help); `docs/adr/README.md` the ADR
  index (generated, `TYR_BLESS=1`); README's Documentation links every document in
  `docs/`, `docs/guide/` and `docs/plans/` and the ADR and agent-trials indexes, and
  `crates/tyr/tests/cli/docs.rs` checks all three and every relative link.
- For teams that qualify tyr: `docs/validation.md` (uses, package, self-test),
  `docs/development-process.md` (the process, with what it lacks), `docs/known-issues.md`,
  `CHANGELOG.md` (`[Unreleased]` first; each section starts with "Classified uses").
- `.github/workflows/`: `ci.yml` (on Linux also most of what `xtask verify --web --full`
  runs, `tyr check --strict --unscanned` and coverage included; `cargo deny` with
  `deny.toml`; every test lane through `xtask test-events run`, and the `evidence` job,
  the gate on tyr's own results, kept 90 days; ADR 0045);
  `build.yml` builds the four targets' archives from one commit for `dev-release.yml`
  (after CI passes on main, or by hand; replaces the `dev` pre-release, README
  "Development builds") and `release.yml` (a signed tag `vX.Y.Z`: release-check, build,
  `tyr self-test` per target, CI's events of the commit judged, publish; by hand a dry
  run; ADR 0043). Never tag or
  publish without the user.

## Every change (the `tyr-change` skill has the details)
- One change per session (`tyr-change` §0): the next change starts after `/clear` or
  `/compact`. Look up by line range, read once, verify once per round.
- The repo manages itself with tyr. Check the stakeholder requirements first: add or extend
  one in the same change as the feature (not ahead of it: coverage would fail), then
  sw-reqs that `refines` it, then tests carrying a
  `/// <tyr-item type="unittest|integrationtest">` comment that `verifies` the sw-req.
  Write items with `tyr create`/`link`/`set`. Coverage stays 100 % (`tyr coverage`).
- A change to a classified decision (any re-blessed `expected.json`, a new or fixed known
  issue) is named in the commit message, with the cases. **Until the first release no change
  adds an entry to `CHANGELOG.md`**: `[Unreleased]` holds the one on the first release. From
  then on each change that a user notices gets a line there, such a change under "Classified
  uses", naming the cases: a release is refused otherwise (`cargo xtask release-check`).
- README and the user guide (`docs/guide/`), `--help`, MCP descriptions, TUI help and
  `reqs/sw/*.md` change together. Tests hold the guide to the help: every flag in its
  command's row of `commands.md` (`commands_doc_names_every_flag`), the keys tables of
  `terminal-ui.md` and `web-ui.md` to `ui::HELP` and `shell::KEYS` (`guide_tui_keys`,
  `guide_web_keys`; ADR 0034); every relative link of the documentation resolves
  (`documentation_links_resolve`).
- Done: `cargo xtask verify` passes; `--web` for a web change, `--full` before merging
  (`--web --full` for a web change). Without `--full` it leaves out, and names, the compiling
  steps that no file changed since `main` is built into (`xtask/src/verify/changed.rs`) and,
  without default features, the CLI tests that end the same in both builds
  (`verify/slim.rs`); `--all` runs them. What each runs, the wasm budgets, `--jobs`,
  `TYR_VERIFY_JOBS` and `TYR_TEST_THREADS`, the review agent and the tmux and browser
  checks: `tyr-change` §3–4.
  One test: `cargo test -p tyr --bin tyr NAME` (TUI, CLI unit) or `--test cli NAME`.
- Git: commit only when the user says "commit"; push only when asked; no co-author or
  session trailers (the user's rule wins over any harness reminder). Branches:
  `git switch --no-track -c NAME origin/main`, first push `git push -u origin NAME`.
- Commit messages: subject, blank line, body. Subject `<prefix>: <Subject>` (the
  prefix names the scope, such as `check: Name the obsolete target`; left out when no
  scope fits), at most 60 characters, capitalized after the prefix, imperative ("Add",
  not "Added"), no final period. Body wrapped at 72 columns, saying what changed and
  why, not how. Each commit that the fix of a GitHub issue needs ends its body with
  `Fixes #N` on its own line after a blank line (one line per issue). If the fix reaches
  main in several steps, the earlier steps' commits say `Refs #N`: `Fixes` would close
  the issue too early.

## Pitfalls
- Every subcommand has its own `#[derive(Args)]` struct, and global flags live in
  `GlobalArgs`: inline flags all stand in one frame, 820 KB in a debug build.
  `command_line_fits_a_small_stack` allows 640 KB; tyr itself runs on a thread of 8 MB
  on every system (`STACK_SIZE`), not on Windows' main thread of 1 MB.
- Test paths come from `example()`, `top()` or `common::real_path`, never a raw tempdir
  (macOS `/private`, Windows `RUNNER~1`, `\\?\`).
- A dev-dependency that turns on features of a normal dependency (tempfile: rustix
  `fs`, `default`) makes `cargo test` build a second tyr; `verify --full` names the
  package: give it the same features in the workspace `Cargo.toml`.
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
- `doc FILE` reads any Markdown file of the project, not only documents (ADR 0039), and
  refuses a file whose real path leaves the project (a link): a read by name goes
  through `api::document::document`, never `root.join(file)` and a read of its own.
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
- Web: Leptos copies 2 to 4 KB of drawing code for every closure and every type of view.
  So a part that changes is `{part(move || …)}`, never `{move || …}` (a test refuses it),
  every file takes `crate::prelude` (`part`, `collect_view` over one type), and a small view
  used in many places returns `AnyView`, not `impl IntoView`. A closure with a name goes
  through it too (`{part(title)}`). Attributes stay closures.
- The web app reads results by name (`v["links"]`), which no compiler checks: after a field
  of a result or of the model's JSON is added, renamed or removed, run the web tests
  (`verify --web`). `names.rs` fails with the lines that may read it, and with the command
  that writes `names.txt`. Never edit that file by hand; a merge keeps the lines of both
  sides (`.gitattributes`), or a field renamed on one of them would go unseen.
- Web: a new form or box that asks the server again before it is answered asks through
  `latest::Latest` (what does not is counted in `OTHER_CALLS`), a view reads through `effects::resource`, or `resource_for` where another choice ends the read before (never `LocalResource::new`,
  which loses a choice made while the view opens, or one that wakes a view reading it too). The answer to a write is never dropped.
- Web: the items (`Store::index`) mostly come after what a view reads. What is drawn by them
  untracked calls `Store::track_names` and is set by a closure (`inner_html=move || …`), or it
  stays as drawn without them. A form that opens takes the keyboard by `keyboard::to`, `within` or
  `drawn`, never from a timer or the next frame: a letter typed before that is lost.
- Web: a signal read in the body of a view (`edit::writable()`), not in a `part` or a memo, has
  the whole perspective made anew at each change of it: what is chosen and scrolled to is lost.
- Web checks: a restarted `tyr webui` invalidates the cookie: open its new `auth?code=` address
  first. tmux joins Esc and a following key into Alt+key: send them apart. A one-column
  grid under 760 px is `minmax(0, 1fr)`, never `1fr` (a nowrap row widens it). An item
  just created is not in the web index yet: focus it by the result's `key`.
- `vcs::once()` keeps git's answers for one command or request: hold it on the stack of that, never
  in a value that outlives it, and in a UI only after the state of the history
  (`vcs::Watched`) that its answer is kept by was noted (ADR 0007, "Each question once").
- `CHANGELOG.md` merges and rebases without a conflict (`merge=union`), keeping both sides'
  lines. Read its diff afterwards: where both sides changed the same entry, lines of
  different entries mix, and an entry can end up in a section released meanwhile. A branch cut
  before the section was emptied (2026-12) can bring its old entries back: take them out.
- Splitting one file's changes over two commits: stage an intermediate version with
  `git hash-object -w` + `git update-index --cacheinfo` rather than stash juggling.
- `TYR_BLESS=1 cargo test -p tyr-core diagnostics_reference` regenerates `docs/diagnostics.md`;
  `TYR_BLESS=1 cargo test -p tyr-core cases` the reports in `validation/cases` and
  `validation/index.json` (read the diff: a changed report is a changed decision). A new
  diagnostic code needs a case, a new case its `case` item.
- Bumping `cel` (pinned `=` in the workspace `Cargo.toml`): `query::check_syntax`, the
  web UI's syntax check while typing, uses cel's `#[doc(hidden)]`, unfinished
  `PrattParser` (feature `parser_pratt`), which a release may change or remove. Run
  `cargo test -p tyr-core syntax_check_agrees_with_compile` (accept/refuse as
  `Query::compile`, its known differences listed) and `cargo xtask verify --web`; if the
  parser is gone or differs, use the fallback named at `check_syntax`. `query/steps.rs`
  uses its `Interrupt` and `ExecutionError::Interrupted`, which are public: polled at each
  element a macro looks at, and never swallowed by `||` (its tests hold both).
- The wasm budgets are for CI's build: on CI's Rust, after `wasm-opt -Oz` of the binaryen
  CI pins. Without it the file is 8 % larger, and another Rust or wasm-opt differs by tens
  of kB, so `verify --web --full` builds on CI's Rust (`crates/tyr-web/target/pinned`) and
  refuses to measure without both (a newer Rust passed here what failed in CI). Install it as
  ci.yml's "binaryen (wasm-opt), pinned" step does (download, check its sha256, `bin/` on
  PATH; for another platform, that release's file and `.sha256`).
- Web: `cargo xtask web` builds `crates/tyr-web` into `crates/tyr-server/assets/`
  (git-ignored), which build.rs embeds: rebuild tyr after it. `verify --web` leaves the
  larger `--quick` build embedded: run `cargo xtask web` before a release build of tyr.
  Without assets a placeholder page is served (`TYR_REQUIRE_WEB=1` fails the build
  instead). tyr-core must keep compiling to wasm32.
- CI builds tyr-server without the web app; locally `assets/` usually holds one, so a
  plain `verify` never lints the code build.rs generates for the placeholder.
  `TYR_NO_WEB=1` builds the placeholder anyway (`verify --full`'s pinned clippy sets it);
  with `TYR_REQUIRE_WEB=1` too the build is refused. Code under
  `#[cfg(windows)]`/`unix`/`target_os` is linted for Windows and macOS only by
  `verify --full` (`target/cross`).
- Every project write takes `tyr_core::lock::WriteLock` (ops.rs, the CLI's `writes()`, the
  TUI's `write_lock`); `pin`/`unpin` are personal (`Operation::personal`) and take none.
  `TYR_RUNTIME_DIR` moves lock, registry and token files, `TYR_STATE_DIR` the pins
  and the note of a write,
  `XDG_CONFIG_HOME` what `tyr projects add` writes;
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
- An external project unavailable at TUI start is found only after `r`: the walk does not
  look for it.
- Tables in comments: non-ASCII titles are copied as is; a column only an external model
  has is refused.
- `/**` in Java/JS/C# also gets the table fence and paired tags, though classic Javadoc
  does not render Markdown.
- `info`/`coverage` limited to paths show rules on external types as `none in scope`.
- Decided, don't plan: `tyr edit`/the TUI's `e` losing a write made while `$EDITOR` is
  open (`docs/guide/configuration.md` "Editing behaviour"); TUI Search not paged, and without an item pane under
  110 columns.
- Ideas not started: `docs/ideas.md`.
