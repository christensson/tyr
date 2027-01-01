---
name: tyr-ux
description: tyr's conventions for how an operation looks on the command line, over MCP, in JSON and in the TUI. Use when adding or changing an operation, an argument, a command, a flag, a result, a message or a hint in the tyr repository, and when reviewing such a change.
---

# One operation, every front end

Every operation lives once in the core registry (`crates/tyr-core/src/api/ops.rs`,
ADR 0003). The CLI command, the MCP tool, `--format json`, `tyr schema` and the TUI are
views of it. A user who learnt one should be able to guess the other. Design a change in
all of them at once, and do not count it as done until each one has it.

## Names

- **The same words everywhere.** An argument is `snake_case` in JSON and MCP and
  `--kebab-case` on the command line, with the same words: `group_by` is `--group-by`,
  `require_externals` is `--require-externals`. No synonyms (`fields` here and
  `attributes` there), and no singular in one front end with a plural in the other, except
  that a repeatable flag is singular (`--field a=1 --field b=2` is `fields`).
- **The command is the operation's name.** Where it cannot be (`assign_ids` is
  `check --fix`, `edit_doc` is `doc --replace|--add`), the command's help names the
  operation, and the test in `main.rs` lists the mapping.
- **Nouns and verbs are shared** by help, tool descriptions, README and the guide, TUI
  labels and messages: item, key, field, link, document, project, model, obsolete, review, suspect.
  A document is an item of the built-in type `tyr-doc`, named by its path; its own fields
  are "the document's fields", and an item's document is `doc` (queries, JSON).
  The TUI shows the words the CLI uses ("review links", not "approve").

## Arguments

- **The main argument is positional** on the command line (the item, the file, the paths);
  every other argument is a flag named like the JSON argument. Positionals are named in the
  usage with the argument's name in capitals (`ITEM`, `FILE`, `PATH`).
- **Shapes map one way:**

  | JSON / MCP | Command line |
  |---|---|
  | string, number | `--name VALUE` |
  | bool | `--name` (a flag; `--no-name` when the default is true) |
  | list of strings | repeatable `--name` or `--name a,b` |
  | object of values | repeatable `--name key=value` |
  | list of objects (a batch) | `--from FILE` or `--from -` (JSON) |
  | long text | `--text TEXT` or `--text -` (standard input) |

- **One argument, one meaning.** An argument accepted in two shapes (an object, or
  `name=value` strings) keeps one name. Do not add a second name for the second shape.
- **Defaults are the same.** Where a front end cannot do what the other does (the CLI
  prints an item it was not told where to write; MCP has no standard output), the
  difference is refused with a message, not dropped silently.

## Results

- **One result type per operation**, serialised for JSON and MCP, and one text renderer
  (`crates/tyr/src/render/<op>.rs`) for the CLI and MCP's text content. Do not format a result
  in `mcp.rs` or `main.rs` beyond choosing the renderer.
- **Sized to the question.** Reads that can grow take `select`, `count`, `limit` or a
  summary flag, in both front ends, computed in the core.
- **A write says what it did**: what changed, the key and id of what it made, and anything
  `check` would now report about it.

## Messages

- **Errors carry a kind** (`ErrorKind`) and say what to do next.
- **Hints give the exact command in backticks**, `tyr check --fix` or
  `tyr review SW-1 --to SYS-2`, so that a command-line user can paste it. Over MCP,
  `for_tools` (`render/tools.rs`, applied by `mcp.rs`) rewrites a backticked `tyr …` command to
  its tool and arguments (`tyr_assign_ids`, `tyr_review (SW-1, to: SYS-2)`). So write
  hints as one command per backtick span, each name, path or text in it through
  `api::command_word` and the text through `hint!` (ADR 0075), with flags named as in
  the CLI, and check that the rewritten form reads well (a unit test in `mcp.rs` shows the pattern).
- **A title is shown as rendered, and changed as written.** Lists, reports and messages show
  the plain title; what tyr writes into Markdown goes through `formats::title_as_markdown`; a form
  that changes a title offers `Item::title_as_written` (`title_source` in `show`).
- **Name the item**: by key, else short id, in every message and diagnostic about one.
- **Text tyr owns** (a reference's text, a query's rows, a table's rows): `check` warns
  `stale-…` with what is wrong and `` `tyr check --fix` ``, `--fix` rewrites only that text
  and keeps every other byte, it stays out of fingerprints, and a model setting that turns
  it off (`write_results: false`) makes the text empty, not ignored. A model-wide setting
  is the default, a file type's overrides it (`line_width`, `write_results`). Source
  comments get ASCII only from tyr (no box drawing; the TUI may use it).

## Help and documentation

- A command's one-line summary is at most 60 characters and starts with a verb. The guide's
  Commands table (`docs/guide/commands.md`) follows the help (tests check the summary and that the row names every
  flag): the row's does-cell starts with the summary, and the command cell ends in `` ` | ``.
- A report command ends like `check` (`ok:`/`failed:` with counts; `coverage`:
  `covered:`/`gaps:`, or `not checked:` when no rule could be checked; `failed:` with why, when only
  `--strict` fails), red only when an error-level rule fails. Pointers to other
  commands in text output are backticked, so MCP rewrites them.
- The tool description and the command's long help say the same thing. Write it once in
  the operation's description and doc comments; the CLI help adds examples.
- `tools/list` has a budget (SW-MCP-6, test `tool_list_kept_small`): 450 bytes a tool and
  115 an argument, 35,000 in all. Say in an argument's text what its name does not; shorten
  before asking the maintainer for the reserve of 1,000 above that.
- The TUI layout follows the `frontend-design` skill when it is installed; its words, data
  and behaviour follow this one.

## The TUI is a third front end

- **Same operation.** A TUI write (the space actions menu with `m` move, `a` link, `c`
  `n` new, `R` review) calls the core operation (`api::create`, `link`, `set`, `move`,
  `obsolete`, `delete`, `review`), never an edit of its own. The status line
  says what the CLI would: what changed, by key. It refuses with the CLI's reason (read-only, another project, no version control).
- **Same words.** A perspective is named after its command: Document `doc`, Check
  `check`, Review `review`, Impact `impact`, Log `log`. Labels, footer and help use the
  CLI's nouns: `(suspect)`, `(unreviewed)`, obsolete, "uncommitted changes", "the last
  commit". A hint names the CLI command in backticks.
- **Same data.** A row shows what `tyr list` shows: key and title first, status at the
  right edge. A link row reads from the focused item as `tyr show` does: `refines → SYS-1`
  (→ written in the focused item, ← in the other); references read the same way:
  `ref → SW-1: Title`, `ref ← file:line`, `query ← file:line` (a list whose query finds
  the item; `tyr show` calls them "Listed by"). An item shown twice in a document (held
  and listed, in a list and a table) is one `↑` `↓` stop, at its first place, and the
  outline keeps the row selected. Views show the core's results (`check`,
  `impact`, `log`, `diff`, `review`); what counts as a problem or a change is decided
  there, not in the TUI.
- **Opened from the CLI.** A command with a view takes `--tui` (`list`, `show`, `doc`,
  `trace`, `check`, `coverage`, `events`, `review`, `impact`, `log`, `diff`, `model`; `tyr
  tui ITEM`) with the same arguments and defaults.
- **Keys stay put.** Perspective numbers are fixed (1–8 in both UIs: Browse, Document,
  Search, Check, Review, Impact, Log, Model); one the project cannot use leaves a gap. A key means the
  same in every perspective (SW-TUI-33): space actions, `z` view menu (settings, with
  `[x]`), Esc back (menu, Log mark, then the perspective left last), q quit, `g` `G`
  first/last, Ctrl+D/U page the active pane, PgUp/PgDn scroll the reading pane from any
  pane, `A` activity, `p` pin or unpin, `'` the pins. A new setting goes in the `z` menu,
  not on a key of its own. Only keys every terminal passes: no Ctrl+Tab, Ctrl+PgUp/PgDn, Ctrl+Shift, nor a Ctrl+arrow
  without another key; avoid `[ ] { } \ @` (AltGr on Nordic layouts). The footer shows
  the keys that fit, most used first, ending in `? help`; the help and the keys
  table in `docs/guide/terminal-ui.md` list every key (a test checks).
- **One focus.** All perspectives share the focused item; entering a list perspective
  selects its row; the highlighted row and the item shown always agree.
- **The keyboard is where the user looks.** In the web UI what closes, saves or is drawn again
  calls `keyboard::after`, a form carries `data-form`, and a new letter key goes through
  `keyboard::take` (one that edits or writes at once waits there).
- **Opt-in means absent.** Without `review: true` or `vcs`, the tab, keys and words are
  not shown; pressing the key says why.
- **Narrow terminals.** Keys are never cut, titles end in `…`, the right edge gives way
  first; under 120 columns the tree starts hidden, under 80 the panes stack. Try 160,
  100 and 70 columns.

## The web UI is a fourth

`tyr webui` (`crates/tyr-web`, design rules in `crates/tyr-web/DESIGN.md`) shows what the
TUI shows, with the same words, rows and keys where a browser allows:

- **Same perspectives and keys.** 1–8 (the TUI's), `j` `k` / ↑ ↓
  through the tree (in Search, Log, Impact and Review the list's rows), `f` filter, `y` `Y`, `e` edit, `R`
  mark reviewed, `U` take the last one back, `r`, `A` activity (`a` too), `p` pin, `'` the pins, `s` a diff inline or
  side by side, `v` its text as rich text or Markdown (in Model: Summary or Source), `?`, Ctrl+K or `/` Go to (the
  palette: items, documents, commands). `t` `i` `o` open or close the tree, the
  item pane and the Document outline (`t` as in the TUI). Every key is in the help
  (`shell/help.rs` `KEYS`), the keys table in `docs/guide/web-ui.md` (a test checks) and the palette where it is a command. No AltGr
  characters and none of Ctrl+L/T/W/N/R (a test checks).
- **A feature comes to both UIs.** Any Markdown file of the project reads in Document in
  each, and a relative link of its prose to another opens that one at its anchor (TUI:
  `u`'s "In the text" or a click, Esc back; web: the link, Back), never as a file the
  server serves. Find (Ctrl+F) works the same in each: in Browse and
  Document, on what the view shows as shown, never on what it hides, "k of n", Enter /
  Shift+Enter (TUI also ↓ ↑), Esc closes. Review has the same layout in each: the list,
  and beside it the item over the changed target's diff. Activity (`A`) keeps one `Feed`
  of `tyr_core::api::activity` in each: the same rows, words (`By`, `ago`), new rows and
  ● marks, and the same Mark all seen (`s`) and Clear (Delete).
  The exception: a file for others is no view. **Report…** saves one from the browser, whose user may have
  neither a shell nor the folder; the TUI's user has `tyr report --out` there (ADR 0041).
- **The item pane shows the focused item, the one the address names.** In a list
  perspective, choosing a row about one item focuses it (Review: the item being reviewed;
  Impact: the changed or affected item; Check: the problem's item); a row about no item (a
  Log commit, a file's problem) leaves the focus. Entering Review or Impact chooses the
  focused item's row, else the first row, which takes the focus (`views::row_for`). Rows chosen
  replace the history entry (`focus_row`), a chip clicked adds one (`focus`). Every link
  to an item carries its address (`href`). The TUI differs where it has no item pane:
  its Review shows the two items itself, and its Log follows the focused item.
- **Narrow windows.** Nothing is cut: the top bar gives way by measure (labels, then tab
  labels, then the project's name, then onto a second line), its status and settings kept together at its right
  end; panes close to rails on their own (item pane, then tree, then outline) and open
  as drawers; under 760 px they stack. Try 1440, 1150, 900 and 700 px.
- **Agents point, people decide.** A `tyr point` request shows once (a card, or ⚑ in the
  TUI's status line) and moves nothing until the user clicks or presses a key; every kind
  of place comes from `tyr_core::api::point::KINDS` (ADR 0023).
- **Theme only through tokens.** Colours are `var(--…)` from `tyr.css` (a test rejects
  others); text keeps 4.5:1 contrast in both themes.

## Checklist for a change

1. Its stakeholder requirement and sw requirement (see the repository's tyr items).
2. The operation and its argument and result types in the core.
3. The CLI flags, named and shaped as above, and the MCP tool, from the registry. The
   user's own state (pins) is read-only over MCP: the pin operations are `personal`
   (`api/pins.rs` `PERSONAL`) and `mcp.rs`'s `offered` drops the personal writes; an
   agent points instead (ADR 0023). What only a person may decide is `by_people`
   (`known_gaps`): no tool, and the server refuses the write.
4. The text renderer, the JSON, and the TUI if it shows the data or runs the operation:
   words, rows, keys, footer, help, the keys table in `docs/guide/terminal-ui.md` and
   `reqs/sw/tui.md`; the web UI likewise (help, palette, `docs/guide/web-ui.md`,
   `reqs/sw/webui.md`).
5. Tests: one through the CLI, one through MCP when the MCP shape differs (a batch, an
   object), and the argument-name test in `crates/tyr/src/main.rs` passes.
6. The guide, tool description and help use the same words. `tyr check --strict` is clean.
