# tyr architecture

This document describes how tyr is built, the rules that keep it portable and extensible,
and how to add a command, a frontend or a file format. Decisions are recorded in
[`docs/adr/`](adr/).

## Goals

| Goal | What it means for the code |
|---|---|
| Plain text is the database | Items live in the files people already edit. tyr never owns a hidden store; every edit is a minimal, verified text change. |
| Many ways in | CLI, TUI, MCP (stdio and HTTP) and a web UI; an editor plugin (LSP) or a desktop app later. All of them go through one library API. |
| Easy new file formats | A comment-based language is data (in code or in `tyr-model.yaml`); other formats implement one trait. |
| Multi-platform | Linux, macOS and Windows behave the same. The core has no terminal- or OS-specific code. |
| Fast enough to run on every save | A whole-project scan is parallel and skips files without tags; `tyr info` reports its time. |

## Layers

```mermaid
flowchart TB
  subgraph frontends["Frontends (crate tyr, and future crates)"]
    direction TB
    cli["CLI\ncli.rs, main.rs, render.rs"]
    comp["Completion\ncomplete.rs"]
    tui["TUI\ntui/ (feature tui)"]
    mcp["MCP server\nmcp.rs (feature mcp)"]
    web["Web UI + MCP over HTTP\ntyr-server, tyr-web (features webui, mcp-http)"]
  end
  subgraph api["API (tyr_core::api)"]
    direction TB
    ws["Workspace + Snapshot\nAccess, refresh"]
    ops["Operations registry\nops.rs: name, kind, schemas, run"]
    fns["Typed operations\ncheck, info, coverage, events, report, list, show, trace, doc,\nimpact, log, diff, review, create, set, edit_doc,\nlink, unlink, ref, obsolete, delete, move,\nedit_model, init, …"]
    err["Error + ErrorKind"]
  end
  subgraph domain["Domain"]
    direction TB
    model["model/\ntyr-model.yaml"]
    scan["scan.rs\nfiles to items"]
    parse["parse.rs\ntag parser"]
    graph_["graph.rs\nlinks, resolve"]
    check["check.rs\ndiagnostics"]
    query["query.rs\nCEL"]
    edit["edit.rs\nverified text edits"]
    tmpl["template.rs"]
    vcs["vcs/\nVcs trait, git backend\n(optional: vcs in the model)"]
  end
  subgraph formats["Formats (tyr_core::formats)"]
    direction TB
    reg["Registry"]
    md["MarkdownFormat"]
    cf["CommentFormat\n(CommentSpec table)"]
  end
  subgraph platform["Platform"]
    direction TB
    walk["ignore: parallel walk,\n.gitignore, .tyrignore"]
    fs["std::fs: atomic write"]
    gitp["git program\n(only with vcs: git)"]
  end
  frontends --> api
  api --> domain
  domain --> formats
  domain --> platform
```

Dependencies between the crates only point downward; inside the core a few modules of the
domain use helpers of `api` (such as `check.rs` the next free key). `tyr-core` depends on no
command-line, terminal, MCP or async crate; a unit test and a CI step enforce that. The
binary crate `tyr` holds the CLI, the TUI and the MCP server; the web UI is `tyr-server` and `tyr-web`
([ADR 0020](adr/0020-web-ui.md)), which `tyr webui` serves. Four cargo features are on by
default (`tui`, `mcp`, `mcp-http`, `webui`); `cargo build -p tyr --no-default-features`
gives a small CLI. On Linux the program allocates with mimalloc, the one dependency with C code
([ADR 0072](adr/0072-the-linux-program-brings-its-allocator.md)); the crates below it don't know of it.

## Crates and modules

| Path | Role |
|---|---|
| `crates/tyr-core/src/api/mod.rs` | `Workspace` (open with `Access`, `refresh`; `offer_parses` hands a scan's kept parses to the edits of an operation's run, `leaking` lets a one-shot command exit without freeing its snapshots), `Snapshot` (immutable `Project` + `Graph`), `ItemSummary`, `API_VERSION`. |
| `crates/tyr-core/src/api/shared.rs` | One copy of each project in a server: `Shared` (the copies by model file, held weakly) and `Round` (what one look found and read, and when it stands for a read) ([ADR 0056](adr/0056-one-copy-of-a-linked-project.md)). |
| `crates/tyr-core/src/api/version/named.rs`, `vcs/across.rs` | The `version` a model names of another project: what the copy found is against it, kept with the workspace; and which version of another project stands for a revision of this one, for `report`, `diff`, `impact` and taken definitions ([ADR 0058](adr/0058-the-version-of-a-project-this-one-needs.md)). |
| `crates/tyr-core/src/api/ops.rs` | The operations registry: every operation with its kind and JSON Schemas, run on JSON arguments. |
| `crates/tyr-core/src/api/{check,info,coverage,list,history,diff,review,document,create,set,link,reference,obsolete,delete,moving,edit_model,init,projects,pins}.rs` | The operations as typed functions: argument struct in, serializable result out. `history.rs` holds `log` and `impact` (`history/document.rs`: documents whose own fields changed), `document.rs` `doc` and `edit_doc`, `reference.rs` `ref`, `moving.rs` `move`. `scope.rs` limits them to paths; `list/sort.rs` is `list`'s `sort`, the comparator the web app shares ([ADR 0042](adr/0042-sorting-list.md)). |
| `crates/tyr-core/src/api/{wire,delta,point,activity}.rs` | What the web server and its clients share: the HTTP and event types (`wire`), the difference between two snapshots (`delta`), the activity both UIs keep (`activity`: one `Feed` of changes and items marked ●, what is new, `ago`), and the requests to point the user at places with the kinds of places, one list for every front end ([ADR 0023](adr/0023-point-requests.md)). |
| `crates/tyr-core/src/error.rs` | `Error { kind, message }`, `ErrorKind`, the `bail!`/`err!` macros and `Context`. |
| `crates/tyr-core/src/model/` | Loading and validating `tyr-model.yaml` (`raw`, `validate`), describing it (`describe`), the starter model; the definitions it takes from other projects' models, read live before it is validated (`shared`: `uses:`, `from:`; `shared/sources.rs`: finding and reading those models, now or at a revision; [ADR 0048](adr/0048-definitions-shared-between-projects.md)); finding it (`index`: walking up to a model file or to a `tyr-index.yaml` naming a project below, [ADR 0029](adr/0029-project-index.md)). |
| `crates/tyr-core/src/display.rs`, `model/shown.rs` | Field names and fixed values as reading views show them: decoded from identifiers into the model's `display:` style, with its words and labels (`styled`; `Model::field_name`, `value_shown`, `column_name`); never in files but table headings, JSON or queries ([ADR 0037](adr/0037-names-and-values-in-plain-words.md)). |
| `crates/tyr-core/src/formats/` | The `Format` trait, the `Registry`, Markdown, the table-driven comment lexer and its conformance tests. |
| `crates/tyr-core/src/scan.rs` | Walks the project, applies the format, parses tags, builds `Item`s; keeps a file's parse for a rescan or an edit (`Keep`, `Parsed`). `scan/unscanned.rs` searches the files it skips for `<tyr-item` (`check --unscanned`, [ADR 0036](adr/0036-files-the-scan-does-not-read.md)); what it cannot read is an `unreadable` diagnostic, in the long-running walk too ([ADR 0038](adr/0038-what-a-check-reads.md)). `alloc_count.rs` counts a scan's allocations in tests. |
| `crates/tyr-core/src/disk.rs` | What a long-running front end watches (`DiskState`): the files with tags looked at often, the whole tree walked rarely, on several threads ([ADR 0030](adr/0030-watching-known-files.md)). |
| `crates/tyr-core/src/stop.rs` | Ends a read whose flag a server set (its client is gone), by unwinding, so that nothing unfinished is kept in a snapshot; never a write ([ADR 0005](adr/0005-sync-core-with-snapshots.md)). |
| `crates/tyr-core/src/parse.rs` | The tag parser over a format's scan view. |
| `crates/tyr-core/src/graph.rs` | Link graph, item resolution by id, prefix or unique field; the item's key (`key_or_short`: its field `key`, else its first unique field, else its short id); the answers of `<tyr-query>` queries and what they share are kept by the snapshot (`query::Memo`). Ids are random UUIDs ([ADR 0010](adr/0010-item-ids.md)). |
| `crates/tyr-core/src/check.rs`, `diagnostic.rs` | Validation against the model; diagnostics with stable codes. |
| `crates/tyr-core/src/exceptions.rs` | Which items the exceptions of a required link excuse, decided once for `check`, `coverage`, `info`, `report`, both UIs and `events` ([ADR 0049](adr/0049-exceptions-to-a-required-link.md)). |
| `crates/tyr-core/src/users.rs` | Which links written in the projects that use the opened one meet its required links, decided once for the same readers ([ADR 0048](adr/0048-definitions-shared-between-projects.md)). |
| `crates/tyr-core/src/markdown.rs` | The Markdown rules the core and every front end share: blocks, headings, fences, comments, front matter, formulas, addresses, links and code in a line (`markdown/inline.rs`, looked up in linear time), footnotes (`markdown/footnotes.rs`), alerts (left out by the wording check), and the links between documents with the heading an anchor names. |
| `crates/tyr-core/src/query.rs` | CEL queries over items. Telling words from a query (`classify`) and matching words to a title, key, text or text fields, ranked (`words_rank`), for `list --search` and the Search perspectives ([ADR 0025](adr/0025-search-perspective.md)). |
| `crates/tyr-core/src/query_builder.rs` | The query builder both UIs show: the fields and comparisons the model offers, in sections; conditions in groups joined by and or or, negated or not, with the moves between groups; CEL written from them and read back from any query of their parts, the plain words, and the help on searching ([ADR 0028](adr/0028-search-builder-groups.md)). |
| `crates/tyr-core/src/derive.rs` | Derived fields: a field's `{CEL}` holes, computed once per scan into `fields`, never `raw_fields` ([ADR 0026](adr/0026-derived-fields.md)). |
| `crates/tyr-core/src/autolink.rs` | Autolinks: the model's rules (a regex and an http(s) url template) compiled once; matches in prose found and written as Markdown links for reading views (`refs::display_item`, `display_field`, the web UI's `ModelLinks`), never in files ([ADR 0031](adr/0031-autolinks.md)). |
| `crates/tyr-core/src/linktext.rs` | Links by key and the link text written beside them ([ADR 0016](adr/0016-link-text.md)). |
| `crates/tyr-core/src/store.rs` | The project's files: every read, write, look and walk the core makes in a project, its model, index, templates and projects file, each the one `std` or `ignore` call it wraps; `edit::write_atomic` and `edit::remove_file` record a write and call it; only `lock.rs` and `pins.rs` keep files of their own ([ADR 0035](adr/0035-project-files-through-one-module.md)). |
| `crates/tyr-core/src/shell.rs` | A word of a command that tyr shows, quoted for the shells of the computer with the project ([ADR 0075](adr/0075-one-form-of-a-word-for-every-windows-shell.md)). |
| `crates/tyr-core/src/lock.rs` | `WriteLock`: one writer at a time per project, in and across processes, in the order they came (a queue in the process, a blocking file lock on a thread of its own across processes), and the runtime directory its files live in ([ADR 0022](adr/0022-concurrent-writes.md)); the user's state directory (`state_dir`, per platform, apart from the runtime directory) and `root_key`, which names a project root in both. `lock/cut_off.rs`: the note of the files a write changes, there while it writes, by which the next command says that it was cut off. |
| `crates/tyr-core/src/pins.rs` | The user's pinned items of a project: the versioned JSON file in the state directory named by the root's key, written under its own lock file and atomically, and `Watch`, the 2 s look at it; `api/pins.rs` holds the personal operations `pins`, `pin`, `unpin`, which an external project opened through another (`--project`, a UI looking at it) run on the opened project's list, naming pins relative to itself (`Owner`) ([ADR 0032](adr/0032-pinned-items.md)). |
| `crates/tyr-core/src/edit.rs`, `template.rs` | Inserting items, adding and removing links, assigning ids, tag-style rewrites, writing references and query results. |
| `crates/tyr-core/src/refs.rs` | References in text, lists, queries and tables (`<tyr-ref>`, `<tyr-list>`, `<tyr-query>`, `<tyr-table>`): their targets, the items a query finds, a table's columns by the projects it asks (`refs/columns.rs`, [ADR 0071](adr/0071-a-tables-columns-are-those-of-the-projects-it-asks.md)), its rows (pipe table, ASCII grid or records), the text tyr writes in them, heading anchors, their checks and fixes ([ADR 0015](adr/0015-references-in-text.md)). |
| `crates/tyr-core/src/review.rs` | Fingerprints of link targets for suspect links ([ADR 0006](adr/0006-suspect-links.md)). |
| `crates/tyr-core/src/review/same.rs` | What changed in a link's target since its review, and whether it is only a small, proven change; `api/review/same.rs` makes the groups of it ([ADR 0057](adr/0057-one-confirmation-for-the-same-small-change.md)). |
| `crates/tyr-core/src/sort.rs` | Stable sorts through one copy of the standard library's, which would be copied for every type sorted: what also runs in the browser sorts with it. |
| `crates/tyr-core/src/diff.rs` | What changed in an item between two versions: fields, links, text. |
| `crates/tyr-core/src/api/report.rs`, `report/` | `tyr report`: a baseline's or a change's evidence; the base version read as the head's files with those that differ read at the base, checked by the same code (`version.rs`), and findings and gaps compared ([ADR 0041](adr/0041-one-report-for-a-baseline-and-a-change.md)). |
| `crates/tyr-core/src/written.rs`, `written/` | That report as a document for a reader, which any front end can hand out: built once as a tree of blocks without markup (`tree.rs`, the texts compared in `texts.rs` and `code.rs`), written as Markdown by `markdown.rs`, which escapes in one place and holds no tag it quotes (`no_tags.rs`), and as one page by `html.rs` with the style `page.css`; `file.rs` is the text of a file, its seal and its name ([ADR 0074](adr/0074-a-report-is-one-tree.md)). |
| `crates/tyr-core/src/events.rs`, `api/events.rs`, `api/events/` | `tyr events`: a run's event files read, matched to their targets and judged by the model's event types ([ADR 0044](adr/0044-events-records-of-a-run.md)), in each run a result is expected in (`api/events/runs.rs`, [ADR 0055](adr/0055-runs-a-result-is-expected-in.md)), and compared with the items as the run's commit holds them (`api/events/outdated.rs`, [ADR 0054](adr/0054-outdated-passes.md)). With `--head`, by the project at a version (`api/version/whole.rs`, [ADR 0059](adr/0059-a-run-judged-at-a-version.md)). `api/events/results.rs`: a run as a UI shows it, and when it has to be judged again ([ADR 0060](adr/0060-results-in-the-uis.md)). |
| `crates/tyr-core/src/known_gaps.rs`, `api/known_gaps.rs` | The gaps a project accepts for now (`tyr-known-gaps.yaml`): read, matched and counted in one place for `check`, `coverage`, `info` and `report`; accepted by people only, on the command line ([ADR 0065](adr/0065-known-gaps-are-listed.md)). |
| `crates/tyr-core/src/scan/broken_links.rs`, `check/broken_links.rs`, `markdown/anchors.rs` | Ordinary links and pictures that lead nowhere, read with the scan when the model sets `broken_links` ([ADR 0067](adr/0067-broken-links-are-told-where-asked.md)). |
| `crates/tyr-core/src/api/how_far.rs`, `model/done.rs` | How far a project is, in lines for every front end, and which values mean done ([ADR 0063](adr/0063-how-far-a-project-is.md)). |
| `crates/tyr-core/src/api/split.rs`, `api/split/` | An item split with the links to it, in one write of the UIs, and its undo ([ADR 0064](adr/0064-links-pointed-at-another-item.md)). |
| `crates/tyr-core/src/edit/places.rs`, `api/place.rs` | A document as the places an item can go to, and their words, for `create`, `move` and both UIs ([ADR 0051](adr/0051-items-under-a-heading.md)). |
| `crates/tyr-core/src/api/current.rs` | Current: the focused item's trace as rows, for both UIs. |
| `crates/tyr-core/src/resolver.rs` | Where external projects are found (`tyr-projects.yml`, `--project-path`). |
| `crates/tyr-core/src/vcs/` | Optional version control behind the `Vcs` trait; `git.rs` is the only backend. Used by `impact`, `log`, `diff`, `review` and `report`, for the commit a project is at by `events`, `projects` and `--stamp`, and by the reading of a project whose model names the `version` of another or sets `broken_links`, and of a list of known gaps that names an item not found; the server and the TUI watch the files that show a change of the history (`vcs::Watched`), and a command asks each question once (`vcs::once`). |
| `crates/tyr/src/main.rs`, `cli.rs`, `render.rs`, `render/`, `complete.rs` | CLI: argument parsing, text (in `render/`, files named as in `api/`) and JSON output, shell completion. |
| `crates/tyr/src/difftext.rs`, `logo.rs` | Text rendering of diffs; the logo. |
| `crates/tyr/src/config.rs`, `editor.rs`, `opener.rs` | The user's `tyr-config.yml` (found per platform), the editor command built from it, opening links in the browser; frontend settings, so not in the core. |
| `crates/tyr/src/tui/` | Terminal UI (ratatui): the event loop, the look at the known files after 2 s idle and the walk every `walk_every` (`mod.rs`, with `disk::DiskState`), most tests (`tests.rs`), app state and key dispatch (`app.rs`), with an `impl App` part per concern in `app/` (point requests in `app/requests.rs`), drawing and help (`ui.rs`), the tree (`tree.rs`), Search's query builder (`builder.rs`), one file per perspective (`document`, `search`, `check`, `review`, `impact`, `log`, `model`), diffs (`diff`, `mddiff`, `worddiff`), text views (`view.rs`, `markdown.rs`), find in what a view shows (`find.rs`, on the lines as drawn), the changes since it started (`activity.rs`), pinned items (`pins.rs`: `p` pins, `'` goes to one). |
| `crates/tyr/src/selftest.rs`, `build.rs` | `tyr self-test`: the validation cases and their index, embedded by `build.rs`, run through this binary as child processes, twice, after a control case; the cases it builds at run time (`selftest/built.rs`) and its report (`selftest/report.rs`, a tree for the writers of `tyr report`, [ADR 0074](adr/0074-a-report-is-one-tree.md)), with the known issues of its version (`selftest/known.rs`) ([ADR 0040](adr/0040-a-self-test-in-the-binary.md)). |
| `crates/tyr/src/mcp.rs`, `mcp/guide.rs`, `webui.rs` | MCP server (rmcp) built from the operations registry; `tyr webui`, `tyr mcp --port`, `tyr point` and the registrations (one file per serving UI) through which a command finds the running servers. `mcp/guide.rs` serves the shipped skill by section. |
| `crates/tyr-regex/src/lib.rs` | What the core calls of the `regex` crate, over one of its engines: `tyr-core` built for the browser takes it in that crate's place, with the same matches ([ADR 0020](adr/0020-web-ui.md), "One regex engine"). |
| `crates/tyr-server/src/` | The web server ([ADR 0020](adr/0020-web-ui.md)): the hub of workspaces (`hub.rs`), routes and the Host, Origin, cookie and token checks (`lib.rs`), `auth.rs`, the watcher (`watch.rs`), the address the server is reached at (`address.rs`), point requests kept in memory, checked and aged (`point.rs`), a run's results judged when a browser asks (`results.rs`), the projects that use one (`using.rs`), the gzip of the embedded assets (`gz.rs`). |
| `crates/tyr-web/src/` | The browser app (Leptos, built to wasm32 by `cargo xtask web`, its own workspace): the operations and events (`api.rs`), the store and routes (`state.rs`, `state/`), the frame, top bar, tree, item pane, palette and keys (`shell.rs`, `shell/`), the navigator's rows and folds (`tree.rs`), the perspectives (`views.rs`, one file each in `views/`; Search in `search.rs` with its query builder in `builder.rs`, Model in `model.rs`), three-way word diffs (`wdiff.rs`), a diff's text as rich text (`rdiff.rs`, over `md::leaves`), pinned items (`pins.rs`), icons (`icons.rs`), the panes' widths and whether they are open (`panes.rs`), find (`find.rs`), the top bar giving way (`topbar.rs`), forms and the editor (`edit.rs`, `build.rs`, `rich.rs`, `wysiwyg.rs`), an escaping Markdown renderer writing through a `Sink` (`md.rs`, its footnotes in `md/notes.rs`), formulas as MathML (`tex.rs`). Its design rules are in `crates/tyr-web/DESIGN.md`. Items made of text and the form of every new item are in `itemize.rs` and `itemize/`, Move… in `moving.rs`. |
| `xtask/` | Build tasks, their own workspace: `cargo xtask web`, `cargo xtask verify`, `cargo xtask bench locks` (writers of several front ends at once, `bench.rs`; [ADR 0022](adr/0022-concurrent-writes.md)) and `cargo xtask bench linked N` (a product and the N projects using it in one server, `bench/linked.rs`; [ADR 0056](adr/0056-one-copy-of-a-linked-project.md)), `cargo xtask release-check` (the changelog and the changed cases of a release, `release.rs`; [ADR 0043](adr/0043-releases-with-their-validation.md)). `cargo xtask test-events` writes tyr's own test results as events ([ADR 0045](adr/0045-own-tests-as-events.md)). |
| `.github/workflows/` | CI (`ci.yml`, `cargo deny` with `deny.toml`), the build of the four targets (`build.yml`), the development builds (`dev-release.yml`) and releases from signed tags (`release.yml`, [ADR 0043](adr/0043-releases-with-their-validation.md)). |

## Data flow: reading

```mermaid
flowchart LR
  A["walk files\n(ignore, parallel)"] --> B{"contains\n'tyr-' ?"}
  B -- no --> skip["skip"]
  B -- yes --> C["Format::views\nscan + data, byte-aligned"]
  C --> D["parse tags\non scan view"]
  D --> E["Items\n(fields typed by model)"]
  E --> F["Graph\nlinks both ways"]
  F --> G["check / coverage /\nquery / trace"]
```

0. `model::index::locate` walks up from the start directory to the first model file, or to
   a `tyr-index.yaml` naming a project below ([ADR 0029](adr/0029-project-index.md)); the
   model's directory is the root everything after follows (paths, git, the write lock,
   the UIs' key). A front end that keeps running looks upwards once: its refreshes, and each
   call of MCP over stdio, find the model in that root and nowhere else (`api::At::Again`,
   [ADR 0020](adr/0020-web-ui.md#a-front-end-stays-with-its-project)).
1. `Project::scan` walks the root in parallel, honouring `.gitignore` and `.tyrignore`, and
   only opens files whose extension belongs to a file type in use.
2. A cheap substring test skips files without tags.
3. The file type's `Format` produces two views with the same byte length as the file: the
   scan view, where tags are searched for, and the data view, where item text is read.
   Everything outside comments (for source code) or inside code spans and fences (for
   Markdown) is blanked, so offsets, lines and columns stay those of the file. The comment
   lexer passes over each byte that no opener, marker or string literal starts with
   (`comment::starts`) without trying its rules. Markdown
   fences with the info string `xml tyr` (tag blocks) are the exception: their content is
   scanned, and only their fence lines are blanked, in both views. See
   [ADR 0008](adr/0008-fenced-markdown-tags.md).
4. `parse` finds the tags; `scan_text` turns them into `Item`s, references, lists and
   queries, and file-level diagnostics. The comment holding a tag is looked up by its
   position among the file's comments, which are read once (`Doc::block_comment_at` in
   `edit.rs`), never by searching the text before each tag (SW-SCAN-3). A file with items,
   references, lists or a `<tyr-doc>` tag is a document: a `scan::Document` in
   `Project::docs` (path order), an item of the built-in type `tyr-doc` with its own fields
   (the attributes of its `<tyr-doc>`, typed by the model's `documents:`) and the range of
   `Project::items` it holds; each item names its document (`Item::doc`). Documents are kept
   apart from `Project::items`, which every check, edit and link assumes to be tags of their
   own (ADR 0024).
5. `Graph::new` resolves links; `check`, `coverage`, `query` and `trace` work on the graph.
   A `<tyr-query>` runs when first asked for (`refs::query_rows`) and its result is kept
   by the snapshot, so it runs once per snapshot.

The result is a `Snapshot`, which is immutable. A `Workspace` swaps it as a whole on
`refresh`. A snapshot also holds its check, computed on first use and shared by every
reader (`api::check::Checked`, ADR 0005).

## Data flow: editing

```mermaid
flowchart LR
  R["resolve\nreference"] --> L["re-read file"]
  L --> P["parse, or take a parse\nof the same bytes"]
  P --> E["compute text edit\n(Layout of the format)"]
  E --> V["parse result again:\nedit present?"]
  V -- yes --> W["atomic write\n(temp file + rename)"]
  V -- no --> X["Internal error,\nnothing written"]
```

Every edit re-reads the file it changes inside the write lock and works from a parse of
exactly those bytes, so it never works from stale offsets. It keeps the file's line
endings and comment style, checks that the result parses back to what was intended, and
writes atomically. That check's parse is handed to the read after the write
(`edit::take_handed`, `Workspace::refresh_written`), which takes it for the file while
the file holds the text checked, and to the next edit of the file on the thread. The edit
takes a parse made before when its text is the file's bytes, read with the same model:
the last edit's check, or one the workspace offers while the operation runs
(`Workspace::offer_parses`, `scan::Keep`, ADR 0030). A one-shot write (CLI, MCP over
stdio) keeps every file's parse whole with its text (`Workspace::open_for_write`), so
that it parses the file it writes twice, counting the scan that opens it, and the read
after it parses no other file; a long-running front end keeps the parses of the files
it wrote whole, so that a write to such a file parses it once, to check it.
Write operations first check the
workspace's `Access`, so a read-only workspace refuses them whichever frontend asks.

### The trace of the write lock

`TYR_LOCK_TRACE=FILE` finds out which writers wait for which, and for how long: every tyr
started with it appends to `FILE` lines `TIME PID THREAD FRONT-END EVENT VALUE…`. `TIME` is
in microseconds since 1970; the front end is `cli`, `stdio` (MCP on standard input),
`tui`, `web` or `http` (a write through the web UI or the MCP endpoint of a server), or
`server`. The events are `requested KEY`, `acquired MS KEY` (how long it waited),
`released MS KEY` (how long it held the lock) and `busy MS KEY` (it gave up), `KEY` naming
the project as its lock file does; the phases of a write with their milliseconds: `open`
(a scan of the whole project), `walk`, `read` (the files changed since), `op`,
`refresh_written`, `findings` and `publish`, and `look`, a read of MCP over HTTP that
waited for the server to read a change first; and `queue N`, the writes a server has
waiting for one another. `cargo xtask bench locks` reads it.

## Extending tyr

### Add an operation

1. Write the typed function in `crates/tyr-core/src/api/` with an argument struct
   (`Deserialize`, `JsonSchema`) and a result struct (`Serialize`, `JsonSchema`). Call
   `ws.require_write(...)` before changing files.
2. Register it in `api::ops::operations()` with name, title, description and kind. The MCP
   server lists it, `tyr schema` prints it and the web server routes to it, all from there.
   MCP leaves out what only people run (`Operation::by_people`) and the writes of the user's
   own state (`personal`).
   MCP's answer also needs the result's text: `text` in `crates/tyr/src/mcp.rs` names each
   kind of result (`ops::Output`), and does not compile without a new one. The tests in
   `crates/tyr/tests/mcp.rs` list the tools offered, and `tool_list_kept_small` limits the
   size of their descriptions and arguments. An operation that writes to the project needs a
   case in `writes()` in `api/ops/tests.rs`.
3. Add the CLI subcommand in `crates/tyr/src/cli.rs` and its text rendering in
   `render/<op>.rs`. In the tests of `crates/tyr/src/main.rs`,
   `every_operation_has_a_command` fails until the command and a requirement that names it
   exist, `commands_write_as_the_registry_says` until its table has a row, and
   `arguments_have_the_same_names` while an argument has no flag of its name.
4. Bring it to the terminal UI and the web UI, or say in the change why it has no place there.
5. Add its row to `docs/guide/commands.md`, the tool to the skill for assistants
   (`skills/tyr-requirements/SKILL.md`) where they need it, and, from
   the first release on, a line to `CHANGELOG.md`.
6. Add a requirement and tests, as tyr items.

### Add a frontend

To run the operations, a frontend depends on `tyr-core` alone. The words for their results
are not in the core: the program `tyr` writes them (`render/`), for the command line and MCP.

```rust
use tyr_core::api::{Access, Workspace, ops};

let mut ws = Workspace::open(dir, Access::ReadOnly)?.at_root();
let op = ops::find("list")?;
let out = op.run(&mut ws, serde_json::json!({"type": ["sw_req"], "full": true}))?;
let json = out.to_json();
```

Generic frontends (MCP, the HTTP API) iterate over `ops::operations()` and use the schemas; rich
frontends (CLI, TUI) call the typed functions. Errors carry an `ErrorKind` to map to the
frontend's conventions (see the table below).

### Add a text visualization (TUI)

The TUI's text pane shows an item's text plain or through the first visualization that
applies to it (`v` toggles). Implement `tui::view::Visualization` (`name`, `applies`,
`render` to styled lines for a width) and add it to `tui::view::visualizations()`, before
the more general ones. The Markdown renderer in `tui/markdown.rs` is the reference.

### Add a file format

| Kind of format | What to do |
|---|---|
| A comment-based language, for one project | Declare it in `tyr-model.yaml`: `files: - {name: vhdl, extensions: [.vhd], comments: {line: ["--"], block: [["/*", "*/"]], strings: ['"']}}`. No code change. |
| A comment-based language, built in | Add one `CommentSpec` entry to `formats::comment::builtin_specs()` and a row to the formats table in `docs/guide/items.md`. The conformance tests cover it automatically. |
| A language whose strings need special lexing | Add a `StringRule` variant and its lexer function in `formats/comment.rs`; for one that holds code, a table in `formats/comment/strings.rs`. |
| Anything else (a structured format) | Implement `formats::Format` (`name`, `default_extensions`, `views` and `layout`; the rest have defaults) and add it to `Registry::builtin()`. It must pass the conformance tests. |

## Error kinds

Operations return `tyr_core::Error { kind, message }`. Frontends map the kind:

| `ErrorKind` | JSON name | Meaning | CLI | MCP | HTTP |
|---|---|---|---|---|---|
| `NotFound` | `not-found` | No item, file or operation by that name | exit 2 | tool error with kind | 404 |
| `Ambiguous` | `ambiguous` | A reference matches several items | exit 2 | tool error with kind | 409 |
| `InvalidInput` | `invalid-input` | Malformed argument, unknown name, bad query | exit 2 | tool error with kind | 400 |
| `NotAllowed` | `not-allowed` | The model forbids it (file type, path, link) | exit 2 | tool error with kind | 422 |
| `Conflict` | `conflict` | Duplicate unique value, file changed underneath | exit 2 | tool error with kind | 409 |
| `ReadOnly` | `read-only` | Write requested on a read-only workspace | exit 2 | tool error with kind | 403 |
| `Busy` | `busy` | Another writer held the write lock past the time limit, or the server is stopping | exit 2 | tool error with kind | 503 |
| `Model` | `model` | The model file is missing or invalid | exit 2 | tool error with kind | 500 |
| `Unavailable` | `unavailable` | A project the model takes definitions from is not found or cannot be read; the model itself has no fault | exit 2 | tool error with kind | 503 |
| `Io` | `io` | Reading or writing a file failed | exit 2 | tool error with kind | 500 |
| `Internal` | `internal` | A bug in tyr | exit 2 | tool error with kind | 500 |

`tyr check` and `tyr events` exit with 1 when their result is not ok (with `--strict`, for
more reasons), `tyr edit` when the file it leaves has errors, `tyr coverage`, `tyr
known-gaps` and `tyr review --list` with `--strict` when something is left open, and `tyr
diff --exit-code` when something differs; that is a result, not an `Error`, and exists on
the command line only: an MCP tool answers with the result, which holds the same numbers.
The diagnostics it reports have stable codes, listed in [diagnostics.md](diagnostics.md).

## Platform rules

- The core has no terminal or OS-specific code; terminal width and colours live in the
  binary.
- Paths in items, diagnostics and JSON are project-relative with `/`.
- Line endings (LF or CRLF) and a BOM are kept on edit.
- Writes are atomic: a temporary file in the same directory, then a rename.
- tyr does not need git: it reads `.gitignore` files, and only `impact`, `log`, `diff`,
  `report`, `review` (the reviewed version: the commit that wrote the fingerprint, then the
  target's history in pages), what names the commit a project is at (`events`, `projects`,
  `--stamp`), the reading of a project whose model names the `version` of another ([ADR
  0058](adr/0058-the-version-of-a-project-this-one-needs.md)) or sets `broken_links` ([ADR
  0067](adr/0067-broken-links-are-told-where-asked.md)), the check of a list of known gaps that
  names an item not found (does the work tree hold every file?), and the server and the TUI, to
  notice a new commit, run git, when the model sets `vcs: git` (see [Version
  control](#version-control-optional)).
- CI builds and tests on Linux, macOS and Windows, and builds the slim CLI; on Linux it
  also tests the slim CLI and checks the repository's own requirements (`tyr check
  --strict --unscanned`, coverage at 100 %).

## Version control (optional)

tyr works on plain files and never needs version control. History features (`impact`,
`log`, `diff`, `report` against or at another version, `events --head`) use the model's `vcs:`
setting (`git` or `none`; absent means none) through `tyr_core::vcs`, and fail with
`NotAllowed` and a hint when it is not set; `review --list` then lists the links without the
version reviewed. Rules:

- Nothing outside `crates/tyr-core/src/vcs/` runs a VCS command or knows which VCS is used.
  Operations ask the `Vcs` trait for changed files with hunks, a file at a revision, and the
  commits that touched some files. What they ask of the work tree names what the project
  reads (`vcs::Reads`): in those files a change is seen that git was told not to look at, and a
  file left out of a sparse checkout is given as that ([ADR 0061](adr/0061-what-git-was-told-not-to-look-at.md)).
- `tyr init` writes `vcs: git` when the directory is inside a git repository (a `.git`
  directory or file above it), else `vcs: none`. Detection runs no program.
- The git backend runs `git` (`git.exe` on Windows, from `PATH`) with `-C <project root>`,
  paths relative to that directory (`diff --relative`, `show rev:./path`), its own diff
  prefixes and no colour, pager or external diff, so user configuration and the platform's
  path syntax do not matter. That makes Windows, macOS, Linux and WSL behave the same.
- An item is followed through history by its id, not by line numbers: in each commit that
  touched a file it was in, it is compared before and after (`api/history/item.rs`; `history/gone.rs` finds an item that is gone). For change detection, `Item` carries `line` and `end_line`.

### Add a version control system

Implement `vcs::Vcs` (`name`, `head`, `revision`, `describe`, `last_commit`, `changed`,
`differing`, `read_at`, `read_content`, `show`, `before`, `history_from`, `touching`,
`every`, `version_at`, `named`, `nested`, `naming_paths`, `repository`; the rest have
defaults) in a new file under `vcs/`, add a `VcsKind` variant with its name in
`VcsKind::NAMES`, open it in `vcs::open`, and detect it in `vcs::detect` if that is cheap.
No operation changes. See [ADR 0007](adr/0007-optional-vcs-layer.md).

### External projects

`resolver` finds the directory of each project a model lists under `externals`
([ADR 0009](adr/0009-external-projects.md)). `Snapshot::load_with` scans them into
`Snapshot::externals`, each with its own `Project` and `Graph`; the opened project's
`Project::items` holds local items only. Frontends pass `resolver::Locations` (overrides
and the user's file) to `Workspace::open_with`, and set them for the process
(`resolver::set_default`): a model that takes definitions from an external reads that
project's model file whenever it is read, `Model::load` included (ADR 0048).

Links between projects are `graph::Cross`, built once per snapshot. `Snapshot::world()`
gives a `graph::World`: every loaded project with the cross links, addressed by
`ItemRef { project, item }` (project 0 is the opened one). Code that only concerns the
opened project keeps using `Project` and `Graph`; `show`, `trace`, `check` and coverage
use the `World`. It also holds projects that only a listed one lists, such as another customer of
a product: what judges, counts or names asks `users::Listed` first, and what a report names asks
`users::rests_on`. `Workspace::resolve` finds local items, `resolve_any` also external
ones, and `resolve_own` refuses those for commands that change items.

An external is run in as its own project through `projects::served` (`--project`, MCP's
`project`, the hub's projects). `Served::readonly` says the opened project's model marks
it `readonly: true`; `Served::home_project` then hands `Workspace::with_home` the command
to name, and the workspace is read-only with `read_only_why`, the refusal every write
gives (`Operation::allowed`, `require_write`). `Workspace::tyr_in` gives the `tyr` words
that run a command there, for hints ([ADR 0013](adr/0013-one-server-for-several-projects.md)).

## Long-running frontends

The CLI rescans per command and the MCP server (stdio) per call: a fresh `Workspace`, nothing
kept but which project it is (`api::Opened`). MCP over HTTP runs its tools in the server's hub (below): reads on the
published snapshot after a look at the known files, writes under the gate, published as
the agent's. The TUI is long-running: after 2 s without a key it looks at the files with tags and the
directories (`disk::DiskState::look`, [ADR 0030](adr/0030-watching-known-files.md)), every
15 s (`watch.walk_every`) and when a directory changed it walks the whole tree with the
scan's walker, on several threads, and `r` rescans and walks at once; it rescans when any
file it reads changed. A write walks inside the lock before it runs, so that it sees a file
tagged in place since the last walk; after it, it reads only what the write wrote
(`Workspace::refresh_after_write`, shared with the server), without walking again. With `--mcp` it runs `tyr-server` (MCP only, no web
app) on a thread and rescans on its `changed` events instead, once it is back in browsing; the agents'
point requests reach it the same way (⚑ in its status line). At each rescan the TUI
compares the snapshots before and after (`Delta::between`, and `externals_changed` for the
projects it uses, only to say that its check got worse) and puts the difference in its
activity (`A`, `tui/activity.rs`): its own writes as yours, the items the server's events
name as an MCP write as the agent's, the rest as on disk. The web UI and MCP over HTTP run in one server, `tyr-server`
([ADR 0020](adr/0020-web-ui.md)):

- **Hub.** One `Workspace` per served project (the opened one and each external). Each
  request runs on a clone of the current snapshot (an `Arc`), so reads run in parallel;
  the sync core runs on `spawn_blocking` ([ADR 0005](adr/0005-sync-core-with-snapshots.md)).
  The workspaces share one copy of each project (`api/shared.rs`,
  [ADR 0056](adr/0056-one-copy-of-a-linked-project.md)): in one opening, look or walk (a
  `Round`) a project is looked at and read once, one that is missing is looked for
  by itself, and what a write read becomes the copy of all. While a write waits, a look lets
  the gate go between two projects and goes on behind it in a new round (`hub/look.rs`).
  A change is published under the hub's gate but outside the project's lock, which is
  held only to take the last snapshot and to swap in the new one: reads never wait for it.
- **Writes** take the lock of [ADR 0022](adr/0022-concurrent-writes.md), refresh inside
  it, check `expected` and run (`Operation::run_from`): a walk compared with the
  published disk state reads only the files that changed and those stamped within 2 s
  of the last look, and after the write only the files it wrote are read again
  (`Workspace::refresh_after_write`, from the journal `edit` keeps per thread; stamps
  taken before the read, a second walk only where the write changed what is walked).
  It returns
  the disk state to publish: no walk after the write, and only the files whose mark
  changed marked known again (`DiskState::know_since`). A changed snapshot raises the
  project's revision. A read of MCP over HTTP that looks first passes over the server's
  temporary files; a change found while a write holds the gate makes it wait only for
  that write to let it go (`Hub::look_before_read`).
- **Watching** ([ADR 0030](adr/0030-watching-known-files.md)). `notify` watches the
  directories the scan walks, non-recursively. The published disk state
  (`tyr_core::disk::DiskState`) keeps the files with tags apart: every 2 s, and at once
  for the files a watcher event names, the server **looks** (stats the model and ignore
  files, the directories, the known files and the named ones); every 15 s
  (`watch.walk_every`, passed in `Options::walk_every`), when a look finds a directory or
  an ignore file changed, after an MCP write it could not run itself and when events
  were lost it **walks** the
  whole tree. `TYR_WATCH=poll` turns the watcher off. Only a change wakes it: Linux's
  watcher also reports files and directories opened, and the rescan's own walk opens
  every watched directory, which would rescan in a loop. The watches are looked at again
  only when files or directories came or went (`Hub::listed`); a directory that cannot be
  watched yet is tried again at each trigger. Each trigger rescans, reading only the
  files that changed, reusing the others' parses (`Workspace::refresh_files`), and compares snapshots
  by item id and hash (`Delta::between`); only a non-empty delta is sent.
  The states are kept sorted by path and compared in one pass; a write's own files,
  and the directories it wrote them in when nothing else came or went there, are taken
  as read, so the rescan after it reads nothing.
- **HTTP.** `POST /api/v1/projects/{project}/ops/{name}` runs any registry operation with
  its JSON arguments; the operation's kind gates writes and the error kind gives the status
  (table above). `?there=FILE` or `?new=FILE` in the address says what a form saw of the file
  that a `move`, `create` or `edit_doc` goes into: refused, nothing written, when that one is
  gone, or is there by then (`wire::Saw`; asked with the write lock held; no argument, since
  for the command line and MCP the file is made when it is missing). `ops/places` answers likewise with a document's places for an item
  (`api::place::Outline`; for the web UI's forms, in no registry: [ADR 0051](adr/0051-items-under-a-heading.md)),
  with `new` also where such an item starts in a source file,
  `ops/files` with the files a new item may go in, the likeliest first (`api::downstream::offered`),
  `ops/like` with what a new item like another takes of it (`api::create::like::look`,
  [ADR 0064](adr/0064-links-pointed-at-another-item.md)), `ops/split_look` with what the form that
  splits an item shows (`api::split::form::shown`), which `ops/split`, a write of the UIs alone
  (`ops::of_uis`), then writes, `ops/may_undo_split` with whether that can still be taken back by
  `ops/undo_split` (`api::split::undo`),
  `ops/chapter` with what `edit_doc` would do to a chapter, nothing written
  (`api::chapter::look`, [ADR 0053](adr/0053-chapters-move-with-their-level.md)),
  `ops/downstream` with what a new item downstream of one may be, the likeliest first
  (`api::downstream`),
  `ops/shown` with what Check shows: what the check finds, apart from it what only the strict
  one does, and beside it what a write cut off left and what the last merge did not keep
  (`api::check::shown`; `api::merge`, [ADR 0068](adr/0068-what-a-merge-did-not-keep.md)),
  `ops/how_far` with the first page: `tyr info` and how far the project is in lines, the tested one of
  the asking window's files, never waiting for a judgement
  (`api::how_far`, [ADR 0063](adr/0063-how-far-a-project-is.md)),
  `ops/users` with the projects that use this one, ten at a time, each counted again
  only after a change of it or of a project its model lists,
  `ops/model_lines` with where an entry, or what an error says, stands in the text of a model
  file it is sent (`model::lines`),
  `ops/results` with a test run as Check's Results shows it, or what it says of one item
  ([ADR 0060](adr/0060-results-in-the-uis.md)),
  `ops/judged`, `ops/groups` and `ops/narrow` with what Review shows (`api::review`),
  `ops/links` with the links some items have and what pointing or removing them would do
  (`api::link::asking`), `ops/deleting` with what a delete would do (`api::delete::look`),
  `ops/still_lost` with the links a chapter's change broke that are not mended yet
  (`api::chapter::still_lost`),
  `ops/images` with the size of each image that texts name, or why it can't be shown, and
  `ops/find` with the items to choose one from, here and in the listed projects
  (`api::find`, [ADR 0020](adr/0020-web-ui.md)).
  `GET /api/v1/projects/{project}/images/{file}` hands out an image of the project, the only files
  of it that are served (`api::images`, ADR 0020 "Images").
  `GET /api/v1/projects/{project}/kept/{name}` gives the items held of a project whose folder went
  as a Markdown file, and `ops/let_go` forgets them (`api::kept`, ADR 0020 "Items of a folder that
  went").
  `GET /api/v1/events` is a WebSocket: `hello`, `changed` (the project's own files; the projects
  it uses that it reads otherwise now, `externals`, when only they changed the others are
  empty; whether its model says something else; source; actor:
  the name of the principal the request authenticated as, "you" for the browser and
  the web API, "the agent (MCP)" for the MCP endpoint, empty for the disk; items added,
  changed and removed, check counts), `vcs`, `projects` (the served projects again, when
  a model can't be read any more, or can again: `broken`), `point` (a request to point the user at
  places, sent again whenever its answer or marks change;
  [ADR 0023](adr/0023-point-requests.md)), `waiting`, `pins` (the user's pinned
  items, the opened project's list sent for every served project as it names them, when a
  window pinned or the 2 s look found the opened project's pins file changed; no revision: [ADR 0032](adr/0032-pinned-items.md)),
  `check` (the 2 s look found that what a write cut off left is told now, is another or is
  told no more: [ADR 0022](adr/0022-concurrent-writes.md)), and `results` (the result files
  that a window or the server's start named changed, or were judged anew; it names the
  windows that show them: [ADR 0060](adr/0060-results-in-the-uis.md)). Every response and
  `changed` carry the revision, which starts at the server's start time in milliseconds.
- **Assets.** `build.rs` embeds the browser app from `assets/`, its text files and wasm
  gzipped only (`src/gz.rs`, `miniz_oxide` at level 9; fonts and images as they are):
  sent so with `Content-Encoding: gzip` and `Vary: Accept-Encoding` to a client that
  takes gzip (every browser), else inflated once and kept. Each form has its own ETag;
  every file but the fonts is revalidated on each use (`no-cache`), so a page and its
  code are never of two builds.
- **Security.** Loopback by default, an exact `Host`, a same-origin `Origin` and a JSON
  content type on every non-GET request, a one-time code exchanged for a session cookie
  (browser) or a bearer token (API, MCP). Access is set per project when the server
  starts (`--readonly`; `Options::externals_writable`, set by `tyr webui`, and by
  `tyr mcp --port` with `--write-externals`), and narrowed by the opened project's model as
  it is at each write: an external it marks `readonly: true`, or no longer lists, is
  read-only (`hub/entries.rs`, ADR 0013); the MCP endpoint keeps its own `--write-externals`, and is
  read-only where the hub is (`mcp::http_router`). A second `tyr webui` learns the running one's flags
  with its login code (`webui/flags.rs`). The
  `Authenticator` says who asks: the guard puts the request's `Principal` into it (the
  local user for a session or the UI's token, the agent for the MCP token, each token
  refused on the other's routes), the handlers run and publish as that principal, and
  the authenticator's `access` may narrow a project to reading for it (ADR 0020, "Who
  asks, as built").
- **Storage abstraction only when needed.** A `Store` trait (list, read, write) in front
  of `ignore` and `std::fs` is added only when a non-filesystem backend becomes real. The
  core compiles to `wasm32` for its types and pure functions; it never reads files there.
  The browser checks a query's syntax with `query::check_syntax`, CEL's parser without the
  interpreter (`Env::stdlib`), which keeps the interpreter out of the wasm; it uses cel's
  hidden `PrattParser` (feature `parser_pratt`), so `cel` is pinned and a bump runs the
  test that it agrees with `Query::compile` (`crates/tyr-core/AGENTS.md`, Pitfalls).
