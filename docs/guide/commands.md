# Commands

Every command and its flags, the options all commands take, and the query language of
`tyr list -q`.

`tyr --help` lists the commands under the same headings as below, and `tyr <command> --help`
tells everything about one; in the terminal UI, `?` shows its keys. Each entry starts with
the command's summary from the help.

**Start**

| Command | Does |
|---|---|
| `tyr init [--id ID] [--force] [--index PATH]` | Create a starter tyr-model.yaml here. With `--index PATH`, a [tyr-index.yaml](model.md#a-project-below-the-top-of-the-repository) that opens the project in PATH, a directory below ([more](#tyr-init)). |
| `tyr config [--init]` | Show your tyr-config.yml and the settings in use: where it is, the editor tyr uses, whether the terminal UI starts with the mouse on, and how often the open UIs walk the whole tree. `--init` writes a commented one. |
| `tyr completions SHELL` | Print a shell script for tab completion. See [Tab completion](../../README.md#tab-completion). |

**Find and read**

| Command | Does |
|---|---|
| `tyr list [-q QUERY] [-t TYPE]… [-f NAME[=VALUE]]… [--linked-to ITEM] [--full] [--select NAME,…] [--count] [--group-by FIELD,…] [--limit N] [--offset N] [-s WORDS] [--sort [-]NAME,…] [--obsolete] [--project ID] [--tui] [--readonly] [--no-mouse] [PATH]…` | List items, by path, query or field. PATHs, flags and query are combined with AND ([more](#tyr-list), [Queries](#queries)). |
| `tyr show ITEM\|PATH… [--plain\|--rendered] [--use-layout] [--tui] [--readonly] [--no-mouse]` | Show items: fields, text, and links upstream and downstream (with where each linked item is), and [references](items.md#references-in-text) both ways ([more](#tyr-show)). |
| `tyr doc [PATH\|--containing ITEM…] [--tree] [--all] [--outline] [--item-text] [--from-line N] [--plain\|--rendered] [--replace OLD --with NEW] [--add TEXT [--before\|--after ITEM\|HEADING \| --under HEADING]] [--move HEADING [--before\|--after ITEM\|HEADING \| --under HEADING] [--to FILE]] [--line N] [--from FILE] [--tui] [--readonly] [--no-mouse]` | List documents, or show one by its layout. It also edits the prose between the items: `--replace`, `--add`, `--move`, `--from` ([more](#tyr-doc)). |
| `tyr trace ITEM [--up\|--down] [--depth N] [--link TYPE]… [--obsolete] [--tui] [--readonly] [--no-mouse]` | Show the tree upstream and downstream of an item (obsolete ones only with `--obsolete`). Links are grouped and marked as in `tyr show`: → written in this item, ← in the other, broken links shown as `(missing)`. `--tui` opens the terminal UI on the item, the upstream or downstream list selected with `--up` or `--down` (not with `--depth` or `--link`). |
| `tyr tui [ITEM \| PATH…] [-q QUERY] [--id ITEM] [--events PATH]… [--readonly] [--no-mouse] [--mcp [--mcp-readonly\|--mcp-files] [--port N]]` | Browse and edit items in a terminal UI. With an item: started on it. With paths: the tree limited to them (`--id ITEM` names an item together with paths). `-q` filters the tree; `--events` names a test run's files for `z e` in Check ([Events](events.md#in-the-terminal-ui)); `--readonly` changes no file; `--no-mouse` leaves the mouse to the terminal. `--mcp` also serves MCP over HTTP for an agent (`P` shows its address and token). Standard input and output must be a terminal. See [Terminal UI](terminal-ui.md). |
| `tyr webui [ITEM] [--events PATH]… [--head REV] [--port N] [--host ADDR] [--allowed-host HOST]… [--no-open] [--readonly] [--mcp [--write-externals] [--mcp-readonly\|--mcp-files]]` | Open the web UI: browse, review and edit in your browser. Serves the project on 127.0.0.1 and opens the browser logged in, on ITEM when given; `--no-open` prints the address instead. `--events` shows the [results of a test run](web-ui.md#results-of-a-test-run) in Check, judged at the version `--head` names. `--mcp` also serves MCP over HTTP at `/mcp` with its own token. See [Web UI](web-ui.md). |
| `tyr point [ITEM] [--file PATH [--line N]] [--perspective NAME] [--targets JSON] [--message TEXT] [--project ID] [--status REQUEST] [--withdraw REQUEST]` | Point the user at places to look at, in every open UI (the web UI and the terminal UI started as `tyr tui --mcp`), with a message in Markdown: for an assistant showing what it did. `--targets` lists several places in order, of the kinds item, document, perspective, link (one to review), change (an item's diff) and problems (`tyr point --help` lists them). The user goes through them, keeps them for later or dismisses them, in any of the UIs: an answer in one counts in all; nothing moves without them. `--status` tells later what the user did with a request, `--withdraw` takes it back from every UI. The MCP tool is `tyr_point`. |

**Your pinned items (not the project's)**

| Command | Does |
|---|---|
| `tyr pins` | List your pins in this project and its external projects: numbered in your order, with key, type, title and place as `tyr list` shows them, and a count; a pin no longer in the project says so, with the `tyr unpin` command that takes it off. The MCP tool is `tyr_pins`. See [Pinned items](configuration.md#pinned-items). |
| `tyr pin ITEM… [--at N]` | Pin items to your list in every UI: an id, key, `PROJECT:KEY`, a document's path (with `--project`, that project's) or `PROJECT:path`. New pins go last, or at `--at N` (1 the first), which also moves one already pinned. Changes no project file; works on a read-only project too. |
| `tyr unpin ITEM…\|--all` | Take items off your pinned list: by what names them, a pin no longer in the project by the key it had, or every one with `--all`. |

**Check**

| Command | Does |
|---|---|
| `tyr check [--fix] [--strict] [--require-externals] [--unscanned] [--summary] [--errors] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…` | Validate items against the model. Exit status 1 on errors, and with `--strict` on warnings too; `--fix` rewrites what tyr keeps up to date ([more](#tyr-check)). |
| `tyr coverage [--rule LINKTYPE]… [--type TYPE]… [--summary] [--strict] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…`, `tyr cov` | Show coverage per link rule, and the items that miss it. Exit status 0 whatever the coverage, unless `--strict` makes it a gate ([more](#tyr-coverage)). |
| `tyr known-gaps [--rule LINKTYPE]… [--field FIELD]… [--strict] [--add --reason TEXT [--check]] [ITEM\|PATH]…` | List the gaps a project accepts, or accept today's: by reason, of the rules, fields, items and paths named ([more](#tyr-known-gaps)). |
| `tyr events [--type TYPE]… [--strict] [--summary] [-q QUERY] [--group-by FIELD,…] [--head REV] [--tui] [--readonly] [--no-mouse] PATH…` | Show what a run's events say of the items they annotate: which tests passed, and which requirements they verify. PATHs are the run's files, which the scan never reads; `--head` judges them at a version ([Events](events.md)). `--tui` opens the terminal UI on them, kept up to date ([more](events.md#in-the-terminal-ui)). |
| `tyr report [--since REV \| --base REV] [--head REV] [--strict] [--summary] [--limit N] [--section SECTION]… [--field FIELD]… [--diff-marks html\|markdown] [--diff-limit N] [--events PATH]… [--group-by FIELD,…] [--out FILE] [PATH]…` | Report a baseline's or a change's evidence in Markdown (or JSON, or as one HTML page), to archive, to post on a merge request or to hand on; `--out` writes it to a file, `.md`, `.html` or `.json`; `--head` names the version reported on. Exit status 0: `tyr check --strict` is the gate ([Evidence reports](review-and-history.md#evidence-reports)). |

**Change**

| Command | Does |
|---|---|
| `tyr create [TYPE] [FILE] [--like ITEM] [--title T] [--text T] [-f NAME=VALUE]… [--after\|--before ITEM] [--under HEADING [--first]] [--line N [--expected CODE]] [-l [LINKTYPE=]ITEM]… [--heading T] [--doc-title T] [--intro T] [--prose TEXT [--expected HASH]] [--check] [--edit] [--from FILE]` | Create an item from its type's template, at the end of FILE (created if missing) or [where you say](items.md#where-a-new-item-goes). `--prose` makes it of text that stands there already ([more](#tyr-create)). `--like` takes the type, fields and upstream links of an item ([more](items.md#an-item-like-another-one)). |
| `tyr set ITEM…\|-q QUERY [NAME=VALUE…] [--check] [-f NAME=VALUE]… [--title T] [--replace OLD --with NEW] [--from FILE\|-] [--text TEXT\|-]` | Change fields of items: NAME=VALUE, and one's title or text. An empty value removes the field; ITEM may also be a document's path; several items, or all that `-q` finds, change together, and `--check` shows first what would change ([more](#tyr-set)). |
| `tyr link FROM\|-q QUERY [LINKTYPE] TO… [--instead-of OLD] [--unreviewed]` | Add links: FROM [LINKTYPE] TO…. The link is written into FROM; with several TO, or with `-q` for the sources, every source is linked to every TO, all or nothing, and links that exist are counted. With `--instead-of OLD`, the links of FROM… to OLD point at the one TO instead ([more](items.md#pointing-a-link-at-another-item)). For a link type with `review: true` one link, from FROM to one TO, records the target as reviewed, and several, or those of `-q`, wait for a [review](items.md#linking-a-test-to-a-requirement); `--unreviewed` leaves the record out of one too, for a link brought in from another tool where it needed a review (no effect for other types, nor on an existing link). A link to an obsolete item records no fingerprint, as `tyr review` does not review one. |
| `tyr ref FROM [TO…] [--show key\|key-title] [--mention TEXT] [--list] [-q QUERY [--sort file\|key] [--limit N] [--query-project ID]] [--table] [--columns C,…] [--before\|--after ITEM\|HEADING] [--remove] [--line N] [--all [--check]]` | Refer to items in text: FROM TO…. Writes a [reference, a list, a query or a table](items.md#references-in-text) into the text of FROM, an item or a Markdown document's file, and takes it out again with `--remove` ([more](#tyr-ref)). |
| `tyr unlink FROM\|-q QUERY [LINKTYPE] TO…` | Remove links: FROM [LINKTYPE] TO…. Without LINKTYPE, links of every type are removed. FROM is one item, also with several TO: `tyr unlink T-1 T-2 SW-1` asks for T-1's links to T-2 and SW-1. When one of them is not there, nothing is written and the refusal names it, with the right command where T-2 is the one that links to SW-1. With `-q`, the links of every item the query finds go, and those without one are counted. |
| `tyr obsolete ITEM [--undo]` | Retire an item, or bring it back. Lists the active items that still link to it, also those of projects that use this one ([more](several-projects.md#what-a-change-reaches-in-the-projects-that-use-this-one)). |
| `tyr delete ITEM… [--force] [--keep-text]` | Delete items that nothing else links to: samples or drafts that were never released, or the item of a test that goes (in a source file only its comment); one of two with the same id by `FILE:LINE`. Refused for one in a Markdown file that a tag holds (`vcs: git`; `--force` deletes it): retire that with `tyr obsolete` ([more](#tyr-delete)). |
| `tyr move ITEM…\|-q QUERY (--before ITEM\|--after ITEM\|--under HEADING [--first] [--line N]\|--line N [--expected-line CODE]\|--to FILE)` | Move items next to an item, under a heading or into a file. In a source file also above the code on a line. Ids, fields, links and text stay ([more](#tyr-move)). |
| `tyr review [ITEM\|PATH…] [--link TYPE] [--to ITEM [--expected HASH]] [--list [--all]] [-q\|--query CEL] [--limit N] [--group ID] [--undo] [--no-reviewed-version] [--stamp] [--strict] [--tui] [--readonly] [--no-mouse]` | Mark links reviewed after their targets changed: see [Reviewed links](review-and-history.md#reviewed-links). Without ITEM\|PATH, or with `--list`, it lists the links to review and changes nothing; `ITEM --undo` takes reviews back ([more](#tyr-review)). |
| `tyr edit ITEM` | Open an item in your editor, then check its file. Says first when the changed item is [still decided as before](review-and-history.md#when-a-decided-item-changes). |

Every write ends with what it changed in the report of `check --strict` about the items it
touched, a line each: a missing required link, a placeholder, a wording rule not met, links
that turned suspect. References, lists and tables out of date are counted, a line for each
of `stale-ref`, `stale-query` and `stale-table` (`findings` in JSON holds them all). `obsolete` and `delete` look at the
items and documents around too (links either way, references to the item), `doc` edits at
the document. A new item's missing incoming link is left out: the item that links to it
may come next. The terminal UI's status line shows the first of them.

**History (needs vcs: git in the model)**

| Command | Does |
|---|---|
| `tyr log [ITEM \| PATH…] [-n N] [--depth N\|all] [--since DATE\|REV] [--next NEXT] [-p] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--tui]` | Show the commits that changed items: for an item, newest first, and whether it has uncommitted changes; without an item, or with paths, each commit with the items it changed there ([more](#tyr-log)). |
| `tyr diff [ITEM \| PATH…] [--base REV] [--head REV] [-c REV] [-q QUERY] [--markdown] [--summary] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--exit-code] [--tui]` | Show what changed in items: fields, links, text. Between two versions (default: the last commit and the working tree; `-c` for one commit), for an item or for every item that changed ([more](#tyr-diff)). |
| `tyr impact [--base REV] [--head REV] [--tui] [--readonly] [--no-mouse] [PATH…]` | Show changed items and the items they affect: those added, modified or removed between two versions, and every item downstream of them, nearest first ([more](#tyr-impact)). |

**Project**

| Command | Does |
|---|---|
| `tyr info [--events PATH]… [--stamp] [PATH]…` | Show how far the project is, then what it holds: how many items are decided and linked, what is left to review and to repair, and with `--events` what a run says; its documents, items, links, coverage and load time ([more](#tyr-info)). |
| `tyr projects [--all]` | Show this project and the projects it links into, with where each was found, at which version (its tag or commit), or why it is unavailable; also where this project cannot be read without one that is missing. `tyr projects add [[ID] PATH] [--local] [--force]` and `tyr projects remove ID [--local]` record where projects are on this machine. See [Several projects](several-projects.md). |

**For tools**

| Command | Does |
|---|---|
| `tyr model [--schema\|--raw] [--replace OLD --with NEW\|--from FILE\|-\|--content TEXT\|-] [--check] [--tui] [--readonly] [--no-mouse]` | Print the model as tyr understands it, or as written with `--raw`. `--replace`, `--from` and `--content` change it ([more](#tyr-model)). |
| `tyr schema [OPERATION]` | Print the JSON Schemas of tyr's operations: what `--format json`, the MCP tools and other frontends exchange. |
| `tyr mcp [--readonly \| [--write-externals] [--files]] [--port N [--host ADDR] [--allowed-host HOST]… [--token TOKEN]]` | Serve tyr's commands as MCP tools on stdin/stdout. With `--port`, MCP over HTTP at `/mcp` behind a bearer token. See [MCP server](mcp-server.md). |
| `tyr guide` | Print the guide for AI assistants working with tyr. |
| `tyr self-test [--out PATH] [--work DIR] [--cases DIR [--bless]] [--events FILE]` | Test this tyr binary against the cases it carries. Not your project (that is `tyr check`): the binary as installed, run on tyr's validation cases (`check`, `coverage`, `info`, and `report`, `review --list` and `events` where the case expects them) with a verdict per classified use (U2–U5 and U7, U5 the reports); it says first and last which requirements it could not test and why, such as without git; run it as an ordinary user; `--out PATH` also writes the report: to one file when PATH ends in `.md`, `.html` (one page for a browser) or `.json`, else as Markdown and JSON into that directory; `--events FILE` the results as events for `tyr events`; `--cases DIR` runs your own cases too, and `--bless` writes the expected report of a new one. See [Running the self-test](../validation.md#running-the-self-test). |

**Paths.** `list`, `show`, `doc`, `info`, `coverage`, `check`, `known-gaps`, `report`, `review`, `tui`,
`log`, `diff` and `impact` take PATHs: files or directories relative to the current
directory (`tyr list .` lists what is below it), or globs such as `'reqs/**/*.md'`, which
tyr matches itself (Windows shells do not expand them). The whole project is always read,
so links to items elsewhere resolve and count. Without PATH, a command covers the whole
project. `events` takes the run's files (or globs) instead, which the scan does not read.

**Commands that tyr shows.** You can paste a command from a hint, the web UI or a report into your
shell: a name, path or text that the shell would read otherwise is in quotes. On Windows it is
written so that `cmd.exe`, Windows PowerShell and PowerShell 7 all read it: words in double quotes, with
a character that one of them would read in those between two quoted parts
(`tyr set SW-1 --title="costs "$"5"`), and the strings of a query in single quotes. Some words can't be
written for all three: one with a line break, a double or curly quote, a backtick or `$$`, one with a
space that ends in `\`, and some that begin with a sign and stand by themselves. A sentence then stands in the place of the command (in JSON `null`). Use the
terminal UI or the web UI there.

**Refusing a change made meanwhile.** Commands that change an item, a document or the model
take `--expected HASH`: the change is refused when it changed since you read it (see
[Editing behaviour](configuration.md#editing-behaviour)).

Global options: `-C DIR` (run as if started in DIR; a relative path argument not found there
is looked up where tyr was started, and a new file goes where its folder exists in the
project), `--format text|json|html` (every read command and every change can print JSON, only `tyr report` and `tyr self-test` HTML),
`--color auto|always|never` (`NO_COLOR` is honoured), `--project-path ID=PATH` (where an
external project is, for this run), `--no-externals` (do not load external projects) and
`--project ID` (run in that external project, as if tyr had been started there, writing
included, as `-C` would, unless this project's model marks it `readonly: true`; a write
there also reports what this project's links to the items it changed now give: suspect, to
an obsolete item, or to one that is gone; over MCP writing there needs
`tyr mcp --write-externals`: `tyr --project regs init` starts a library beside this project,
with the id this project expects; with `list`, list that project's items as seen from here).

**JSON output.** Every JSON result is an object, the same from `--format json` and from the
MCP tools, and described by `tyr schema`. `tyr list --format json` returns
`{"items": [...]}`.

**Link type inference.** LINKTYPE can be left out of `link` and `create -l` when only one
link type is allowed between the two item types, or when exactly one of the allowed types
names those item types in its rule (so a catch-all such as `relates` does not get in the way
of `refines`).

## Details by command

What the tables above leave out. `tyr <command> --help` says the same with examples.

### `tyr init`

The model it writes is commented, with `vcs: git` when the directory is in a git
repository; the project id is `--id` or made from the directory's name. `--force` overwrites
an existing model file. With `--index PATH`, PATH gets a starter model when it has none, and
`--force` then overwrites the index; an assistant over MCP and the web UI cannot. Init beside an index, and `--index` inside a project,
are refused.

### `tyr list`

- `-f NAME=VALUE` keeps the items with that value, `-f NAME=` those without the field, and
  `--linked-to ITEM` those directly linked to or from it. The value is read as the field's type
  has it: `10`, `10.0` and `1e1` are the same number, and `ten` is refused.
- `-s WORDS` (`--search`) keeps the items whose title, key, text or text fields (string,
  text and markdown) hold every word, in any case: those with every word in the title or key
  first, then in the text, then in fields. Such a row ends with the fields that alone hold a
  word, such as `in acceptance`. Values of a fixed set (`enum`), numbers and derived fields are not
  searched: filter by them with `-f` or a query. When nothing here has the words but a
  project the model lists does, a note gives the command that lists them there. A query
  (`-q`, `<tyr-query>`, a rule of the model) is never read as words.
- `--sort` orders the matches by properties or fields, `-NAME` descending
  (`--sort=-asil,key`); `--select`, `--count`, `--group-by`, `--limit` and `--offset` answer
  with less than whole items: see [Queries](#queries).
- `--format json` gives each item's id, key, type, title and place; `--full` adds its
  fields, text and outgoing links.
- Obsolete items are left out unless `--obsolete` is given or the query uses `obsolete`.
- `--project ID` lists an external project's items instead, `-t tyr-doc` the
  [documents](model.md#documents) with their fields.
- `--tui` opens the terminal UI with the tree filtered the same way: the query, `-t`, `-f`
  and `--linked-to` become one query shown in the header (a url field's value cannot be
  compared in a query), the paths limit the tree.

### `tyr show`

- Several items are shown in the order given, each headed by a rule naming it (with
  `--format json`: `{"items": […]}`); a file or directory stands for its items, in the order
  they are written.
- On a terminal the text is rendered as in the terminal UI (headings, lists, tables,
  clickable links; field names and values [in plain words](model.md#names-in-plain-words)),
  and when piped it is shown exactly as written; `--plain` and `--rendered` choose.
- `--use-layout` shows each item as the terminal UI's document view does, by its file's
  [layout](model.md#layouts): only the fields the layout names, in the margin and on the
  lines before and after the text, under a line naming each file and its layout; no links
  and no text outside items (`tyr show requirements/software --use-layout` reads a
  specification's requirements).
- `--tui` opens one item in the terminal UI instead.

### `tyr doc`

**To list documents**, give a directory or a pattern, or no PATH for the whole project. It
lists every document below it (a file with items, [references,
lists](items.md#references-in-text) or a `<tyr-doc>` tag), with how many items each holds
(obsolete ones named), its references and lists, and the totals.

- `--tree` shows them as a tree of their directories.
- `--all` adds every other Markdown file of the project: "no items yet" where an item type
  may be, whose text `tyr create TYPE FILE --prose TEXT` makes items of; "no items" where
  none may, as a README.
- `--containing ITEM` (repeatable) lists the documents holding those items instead.

**To read one**, give its file: its items as `tyr show FILE --use-layout` shows them,
without headings and prose (a last line names `--outline`).

- `--outline` gives a file's prose, its lines numbered, and its items' keys and titles;
  `--item-text` adds the items' text (and in JSON their ids, files and, as `placed`, the values
  their layout places). `--from-line N` gives either from line N on.
- Any Markdown file of the project without items shows its prose, rendered on a terminal as
  `tyr show` renders text (`tyr doc README.md --rendered | less -R` pages it), as written
  when piped or with `--plain`, and the command that makes an item of it where an item type
  may be.
- Another file without items is refused, saying why, and so is a file whose real path leaves
  the project (a link). A file of an external project is refused with the command that reads
  it there.
- `--tui` opens the terminal UI in its Document perspective: at ITEM's document with ITEM
  focused, at a FILE, or at the first document of a directory or the project.

**To edit the prose** outside items:

- `--replace OLD --with NEW` changes it (`--line N`: the place on or after line N, where the
  text stands several times). As every write of a Markdown file, it is refused where it would
  leave a comment or a code fence open over a heading or an item below;
- `--add TEXT` adds a heading or paragraph at the end (creating the file) or
  `--before`/`--after` an item or heading, or `--under` a heading: after its own text and
  items, a heading as its last subchapter. A heading in TEXT of the same or a higher level
  than the one it goes under ends that chapter; it is written, and the answer says so (the
  forms of both UIs refuse it);
- `--move HEADING` moves a chapter (the heading up to the next heading of the same or a
  higher level, with its items and subchapters) `--before`/`--after` an item or heading, or
  `--under` a heading as its last subchapter, in this file or in `--to FILE` (created if
  missing; the chapter goes to its end without a place). The items keep their text, ids and
  fingerprints. The chapter's headings take the level of the place: a chapter of level 2
  under one of level 2 becomes level 3, and in a new file it is the title. A place where an
  item would then stand under another heading is refused, with one that works; the answer
  says what went along, what stayed behind and where the chapter was, which is the way back;
- a heading added, removed or given another level can put items and headings below it under
  another one: that is written, and the answer names them (`R-2 and R-3 stand under Limits
  now`), as does that of `tyr create --heading`;
- a chapter moved, or a heading renamed, added or removed, can leave ordinary links to a
  heading (`other.md#limits`) without it: the answer names each with its file and line.
  Nothing rewrites them. With `broken_links: warn` in the model, `tyr check` goes on naming those
  that lead nowhere [in documents with items](items.md#ordinary-links-that-lead-nowhere);
- `--line N` with a heading takes the first such one on or after line N, where several read
  the same (with `--move`, of the chapter to move, else of the heading beside it);
- `HEADING:LINE`, such as `Tests:38`, names the heading on that line, in `--move`, `--before`,
  `--after` and `--under` alike, so that both can be one of several;
- `--expected HASH` refuses the edit when what it changes is another since you read it: with
  `--replace` the `hash` of its part in `tyr doc FILE --outline --format json`, with `--move`
  that of the heading in `headings` there, which covers its whole chapter;
- `--from FILE` applies a JSON list of such edits, all or nothing. A file they name that is
  there but cannot be read as text (not UTF-8, a folder, no right to read it) is refused
  before anything is written.

### `tyr check`

Diagnostics are `file:line:col: error[code]: KEY: message`; the [diagnostics
reference](../diagnostics.md) explains each code. With suspect links, a last line names the
`tyr trace KEY --down` command that lists the items further down. When the project, or the
PATHs given, hold no item, a `no-items` warning says so, so that `--strict` fails rather
than passing over nothing. With PATHs, only problems there are reported (and fixed),
and besides them those of the model and the mistakes in the list of [known
gaps](model.md#a-rule-that-starts-softly), which decide what those files must hold. An outdated
entry of that list (`stale-known-gap`) is reported only for an item in the PATHs: the check of the
whole project tells the others. While a
git merge waits for its commit, and as long as one is the last commit, a line on standard error
names the items of which it [did not keep](review-and-history.md#after-a-merge) what a branch
changed, and others those it has agreed with a text that no branch had agreed, and the reviews of items
another branch changed; it changes neither the report nor the exit status. After a write that was cut off
(tyr killed between two files), a line there says [what it
left](configuration.md#editing-behaviour).

With `broken_links: warn` in the model it also warns about [ordinary
links](items.md#ordinary-links-that-lead-nowhere) whose file or heading is not there, in Markdown
files that hold items and in no other.

**`--fix`** writes what tyr keeps up to date:

- ids for items without one, or with a blank one (`id=""`);
- Markdown tags in the model's tag style, long tags wrapped, and self-closing tags in
  documentation comments paired;
- stale [references](items.md#references-in-text), the items stale queries find and the rows
  of stale tables;
- reviewed links' fingerprints of an older form that still match in the current form
  (`old-fingerprint`);
- with `plain_keys: fix`, keys typed as plain text, as references;
- a value written under the name of a [derived field](model.md#derived-fields): it is removed, since
  tyr computes the field and ignores what is written there (`written-derived-field`);
- the list of [known gaps](model.md#a-rule-that-starts-softly): the lines whose gap is closed go
  (`stale-known-gap`). It never adds one.

It writes an item's id into a link or reference only where the id stands for that item alone.
Of two items with one id (`duplicate-id`) it leaves the links as they are, and so every link and
reference to them; `tyr check` says what to settle first.

A file that is read-only is left as it is: a note at the end names it (`not fixed: 'a.md' is
read-only …`), and the other files are repaired. So it is with a file that cannot be fixed for
another reason: one file never stops the others. A fix that would write two
tags with code between them anew is left out, with such a note ([in source files](items.md#in-source-files)).

**`--strict`** is the gate for CI:

- Warnings fail too, such as suspect and unreviewed links, missing links of `warn` rules, an
  unavailable external project.
- Every item needs a title, and the item types' wording rules apply: one of `required_words`
  in the text, none of `forbidden_words`, a paragraph starting with each of
  `required_paragraphs` and, with `one_requirement`, only one sentence holding a required
  word (the required paragraphs, and a list right after one ending in `:`, left out). Code,
  in a block or within a line, HTML comments and text inside alerts such as `> [!NOTE]` do not
  count: a `shall` that stands only there is reported as missing. A sentence ends at `.`, `!` or `?`,
  also inside closing emphasis, brackets or quotes and after a number (`below 0.5. The pump shall …`);
  not after an abbreviation (`e.g.`), nor, where it is less sure, unless a word
  with a capital first follows (`The`, not `and`, `3` or `ASCII`).

Check in the [terminal UI](terminal-ui.md#check) and the [web UI](web-ui.md#check) lists what
`--strict` reports beyond `tyr check` in a group of its own, **Only with --strict**. Without
`--strict` the last line of `tyr check` counts those findings, so that an `ok` hides no gate that
fails (`only_strict` in JSON; nothing at 0). So do `tyr report` and `tyr info`:

```text
ok: 16 items, 7 links in 3 files; 0 errors, 0 warnings, 1 only with --strict
```

The other options:

- `--summary` counts the diagnostics per code instead, with the first three of each and the
  keys of up to 20 items.
- `--errors` lists the errors only and counts the warnings in the last line, such as for a
  [commit hook](../ci-check-setup.md#a-hook-before-each-commit) in a project with known gaps. The
  exit status stays the same.
- `--require-externals` makes an unavailable external project an error instead of a warning, and
  so a copy that is not the `version` the model names of it
  ([which version of it](several-projects.md#which-version-of-it)).
- `--unscanned` also searches the files the scan skips and reports each that holds
  `<tyr-item` (in capitals too) as an `unscanned-tag` error, for CI. These are files with an extension no item
  type's file type reads, a symbolic link to a file or directory outside the project (not to
  one holding it), and a nested project whose model does not load. Hidden or ignored paths
  and binary files are not searched, and only a file's first MiB is.
- `--stamp` names the report's source in a last line (`stamp` in JSON; see [Reports that
  name their source](review-and-history.md#reports-that-name-their-source)).
- `--tui` opens the terminal UI's Check perspective with the same paths and options (fix
  first: not with `--fix`).

### `tyr coverage`

Each `require_*` rule reads as a sentence (`Every sw_req needs a refines link to sys_req`)
with its covered and total items, and their share, which is never rounded up to 100 %: with 1999 of
2000 it is 99 %. In place of a count it can say:

- `none written yet`: the rule has no items (no `percent` in JSON);
- `no item needs it`: its `except` excuses them all;
- `not checked`: it is on the item types of an external project that is not available. Items
  whose link goes into such a project are left out of the counts (`not checked: links into
  PROJECT (not available)`).

Below the sentence stand what the rule's `except` excuses, with each reason and the excepted
items that have the link all the same ([Coverage](model.md#coverage)), and the items without
the link. A last line gives the rules met and the items without their link; rules over no
items are counted apart (`no items yet`), never as met. When `--strict` fails and no item
lacks its link, the last line says why (`failed: 1 rule holds for no item yet, and --strict
asks for at least one`). Links written in [the projects that
use this one](several-projects.md#coverage-in-the-project-that-others-use) count, each
project named with the items it covers, and those not available as where a missing link may
be.

- `--rule` keeps the rules of those link names (and those whose `any_of` lists one), `--type`
  the items of those types and the rules they are subject to; `--summary` gives the numbers
  only.
- `--strict` is a gate for CI. The report is printed all the same, and the exit status is 1
  unless every rule shown is met in full, known gaps apart. These fail it: no rule, a rule with
  no items (`none written yet`, `none in scope`) or none that needs the link, an item without
  its link (of a `warn` rule too) that is no known gap, a rule `not checked` in whole or in part, and
  each reason to doubt the numbers, below. Without `--strict`, `tyr check` is what fails on missing links.
- With `review: true`, a line below the rules counts those of the links they count that somebody
  should look at: `2 of the links counted here are suspect or have no review recorded`
  (`to_review` in JSON). They cover all the same, and `--strict` accepts them here: `tyr check
  --strict` fails on each.
- `--stamp` names the report's source, as `check` does.
- `--tui` opens the terminal UI's Check perspective showing the same coverage (`z c` there
  switches to the problems).

The numbers can be full and promise too much all the same. The last line then says why, with or
without `--strict` (`doubts` in JSON), and so do `tyr info`, `tyr report` and the first pages of
both UIs:

- **Items may be missing**: `1 place could not be read, so items may be missing here`. A file
  that cannot be read, is not UTF-8 or has old Mac line ends, a misspelt or unclosed tag, an item without a type the
  model has: no rule counts such an item, so nothing misses it. `tyr check` names each place. They
  are those of the whole project, also with PATHs. Of [another
  project](several-projects.md#a-file-that-is-broken-there) you link into or have a rule about,
  the line says how many it has.
- **The copy of another project is another version** than [the model
  names](several-projects.md#which-version-of-it), or can't be compared with it: `the copy of acme/lib here is
  not version v2.0, which the model names`. It stands below each rule that counts items of it, or counts
  an item here only for a link into or from it.
- **A test isn't there**: `1 item is covered only through a test that isn't there`. Every test item
  that links to it has the warning [`no-test-function`](items.md#a-test-that-is-gone): its
  test was deleted, never written, or is switched off by `#if 0`. The item is named below the rule.
  One other test that is there is enough. The tests of another project are for its own check.
- **Two items have one id**: `1 item is not counted: its id is another item's`. Nobody knows which
  of them the links to the id mean: they count for the first, and the later one is neither
  covered nor missing a link. It is named below the rule, and `tyr check` reports it
  (`duplicate-id`), for an item of another project in that one, which the line names. With an id of its own it is counted.

[Known gaps](model.md#a-rule-that-starts-softly) are among the total and never covered. They stand
under their rule by reason, `missing:` lists the others, and the last line says how many of the
missing links they are:

```
  Every req needs a verifies link from test: 38/41 (93%), 2 known gaps
    missing: LAMP-40 91c4d0aa req  Fade in  lamp.md:88
    known gaps, 2 items: The rule came with 1.2; tests follow.
      LAMP-12, LAMP-15
gaps: 1 rule, 0 met; 3 missing links, 2 of them known
```

With no other left it reads `known gaps: 1 rule, 0 met; 2 missing links, all known`.

### `tyr known-gaps`

Lists the links and required fields that items still lack and that the project accepts for now,
with a reason, in `tyr-known-gaps.yaml` ([A rule that starts
softly](model.md#a-rule-that-starts-softly)); items, paths, `--rule` and `--field` narrow it.

- `--strict` exits with 1 while the list names any of them, for a release that may have none. A
  line whose item has no open gap here counts too.
- `--add` with `--reason TEXT` accepts today's gaps of the `--rule` and `--field` named; without
  one it lists the gaps there are. Those on the list already stay as they are, and the same reason
  joins its entry. `--check` only tells what would be added. An item without an id is refused:
  `tyr check --fix` gives it one.
- `tyr check --fix` takes the closed ones out. No MCP tool accepts a gap: an assistant proposes
  the command.

### `tyr create`

The place:

- `--after ITEM` or `--before ITEM` puts it next to an item (in a source file, in its
  comment, about the same code);
- `--under HEADING` puts it last in the text of that heading of a Markdown FILE, with
  `--first` right below the heading; `--line N` tells apart headings that read the same;
- `--line N` in a source FILE puts it above the code at line N and above the attributes or
  decorators over it, joining a doc comment there after its description (the answer names
  that code: "above `fn name`"); `--expected CODE`, that line as you read it, refuses it
  where other code stands there by now, naming the line CODE is on; of several lines that read
  the same it is told by the lines it stands in, which CODE then starts with, the outermost
  first (`class TestLamp:`, then the function's). In C and C++ any line of
  a declaration or statement of several lines stands for all of it, and the item goes above
  its first one, a template's head and attributes included; where an `#if` hides which that
  is, the line is refused, and a macro right above that may be a part of it is named;
- next to an item too, nothing goes where a comment would change the file: between a line that
  ends in `\` and the next, as in a macro; in a text of a YAML file (`run: |`, open quotes, a
  value over several lines). The message says why, and for a macro which line to give. An item
  you wrote into such a text yourself is read, and can be changed and linked;
- without FILE, `--after` or `--before`, the item is printed for pasting; with `--like` it
  goes right after that item in its Markdown document.

What it holds:

- `--text` gives the text below the title, or with a heading first (`#### Title`) the title
  too, at that heading's level (`-` reads standard input);
- `-f NAME=VALUE` sets a field. A value ending in `#` takes the next free number (`-f
  key=SW-ARCH-#`); an item written without the key its type leaves optional gets the command
  that adds one;
- `-l [LINKTYPE=]ITEM` links it;
- `--like ITEM` takes the type, fields and upstream links of ITEM, and says what it took and what
  not ([an item like another one](items.md#an-item-like-another-one));
- `--prose TEXT` makes the item of that text of the Markdown FILE where it stands, byte for
  byte ([items of an existing document](items.md#items-of-an-existing-document); `--line N`
  where it stands twice, `--expected HASH` its part's hash from `tyr doc FILE --outline
  --format json`). With `--like ITEM` it is a piece of ITEM's text instead, taken out of it
  ([splitting a requirement](items.md#splitting-a-requirement)); `--expected` is then ITEM's hash;
- `--check`, with `--prose` or a `--from` list of texts, writes nothing and says what would be
  made and [what is left out](items.md#items-of-an-existing-document).

Around it: `--heading` writes a new section heading before the item; for a new FILE,
`--doc-title` and `--intro` start the document; `--edit` then opens the item in your editor.
`--from` creates several items from a JSON list (`-`: standard input), each with its own
`title`, `text`, `fields` and `link` (`tyr schema create` lists the keys); later ones may
link to earlier ones; items that name the same `after`, `before` or `like` stand there in the
order of the list. TYPE may be left out where each names its own `type`. All are created or, on an error, none. Every `line` means the file as it
is before the command, and a key the list may not hold is refused.

### `tyr set`

- `NAME=VALUE`, or `-f NAME=VALUE`, sets a field: the value is checked against the model
  first, and the field keeps the way it is written. `key=SW-ARCH-#` takes the [next free
  number](model.md#keys).
- A field of [several lines](model.md#several-lines) also takes NAME=@FILE, or NAME=@- for
  standard input (`@@` writes a literal `@`).
- A [multiple field](model.md#several-values) also takes `NAME+=VALUE` to add values and
  `NAME-=VALUE` to remove them.
- `--title` and `--replace OLD --with NEW` change the words, `--from FILE|-` applies a JSON
  list of such replacements (all or nothing).
- `--text TEXT|-` replaces the text. In Markdown a title written as a heading stays unless
  TEXT starts with a heading; with `--title`, it is the text below the new title.
- With a document's path as ITEM, it sets the [document's fields](model.md#documents).
- Several ITEMs, or all that `-q QUERY` finds (as `tyr list -q`, in this project), take the
  same fields in one go:

  ```sh
  tyr set -q 'type == "sw_req" && status == "review"' status=approved --check   # look first
  tyr set -q 'type == "sw_req" && status == "review"' status=approved
  ```

  If one of the items cannot take the change nothing is written, and each one in the way is
  named. Obsolete items a query finds are left out and counted, unless it uses `obsolete`.
  `key=PREFIX-#` counts up from item to item. Titles, texts and fields of several lines are
  changed one item at a time.
- `--check` writes nothing and says what would change, in how many files, and how many
  reviewed links would turn suspect; of a new title or text also what `tyr check` would then
  report. There is no undo, so look before a change of many.
- An item that is decided (`done:` in the model) and stays so with another text or field is named in a line
  of its own (`still` in JSON; [When a decided item
  changes](review-and-history.md#when-a-decided-item-changes)); so do `unlink`, `link --instead-of`,
  `ref` and a split.
- When a key changes, the references that show it change with it, and the answer says where
  the old one stays ([Changing a key](items.md#changing-a-key)).

The changed lines are shown. All or nothing: when a later part fails, every file is as it was.

### `tyr ref`

The reference's text is written as `tyr check --fix` writes it. FROM may be a document's
file: then its text outside items. A reference is not a link: it counts for no coverage rule.

- By default TO's key (or `--mention TEXT`), where it stands once in the text as a word of
  its own, becomes the reference.
- `--list` adds the items to the last `<tyr-list>` in FROM, or a new one at the end of its
  text, where documents show them as blocks.
- `--query` writes a `<tyr-query>`, which shows the items a CEL query finds, kept up to date
  by `tyr check --fix` (over an external project with `--query-project ID`).
- `--table` or `--columns` puts the items and the query into a `<tyr-table>`, a row each. The
  columns are built-in names and fields of the projects whose items it lists.
- `--before`/`--after` an item or a heading places a new list or table in a document; else it
  goes at the end. `--line N` tells equal
  headings apart.
- `--remove` takes references out again: those to TO (only in the list or table on line N
  with `--line N`), or that list or table whole.
- `--all`, without TO, writes every key typed as plain text in FROM as a reference: in an item's
  text, or in a file's text and the texts of its items. What it leaves and what becomes of
  reviewed links: [Keys as plain text](items.md#keys-as-plain-text). `--check` only shows it.

### `tyr delete`

For samples and drafts, and for the item of a test that goes. Several go all or nothing, in any
order. It is refused:

- while other items link in, naming them (another project's as `PROJECT:KEY`), also with
  `--force`: unlink those first;
- while a reference, list or table names one, naming the places (`--force` deletes anyway,
  leaving those dangling);
- when one is released: with `vcs: git`, when its id is in a tag, on any branch, whatever its key and
  file were then ([below](#a-released-item-stays); `--force` deletes it all the same);
- while its tags share a line with other tags or text, or in a source file with code (below).

#### A released item stays

```
$ tyr delete R-3
error: R-3 is in v2.0: retire it (`tyr obsolete R-3`), so that its key is not given again, or delete all the same (`tyr delete R-3 --force`)
```

An obsolete item keeps its key. After `--force` the key is free: where R-3 had the highest number,
the next requirement becomes R-3, and v2.0 has another R-3. The same holds with `--keep-text`. An
item in a source file is never refused for this: it goes with its test. Only tags count, not
branches. Without `vcs: git` in the model nothing is looked up. Where tyr can't tell, the item is
deleted and the answer says why it isn't known: in a shallow clone, as many CI jobs have, whose tags
don't show the item (`git fetch --unshallow --tags` gets the rest), or where git can't be asked.

#### What the answer says

The answer says for each link of the item how many other items still link so to the same one: a
requirement that lost its last test is named there.

In a source file only the item's own comment lines go, never code. The test function stays, and the
answer names it with its line now; delete it yourself where the test goes too:

```
$ tyr delete 11111111
deleted: 11111111 unittest  Warns above the limit.
  its comment is gone, lines 3-6; void test_alarm_high stays, now on line 3, without a test item
  verifies → SW-ALARM-1 went with it; 1 other item still verifies SW-ALARM-1
```

What goes, and when it is refused, naming the line, is as for [`tyr move`](#tyr-move) out of a
source file; the message ends with the lines to edit. A file left empty stays.

Of two items with the same id, an id or a key names neither: give the place of the one to
delete, `tyr delete FILE:LINE`, by any line of it. `tyr check` says in what the two differ and
prints the command for both places (`duplicate-id`), with the file as seen from the project's
root. Links and references
then lead to the one that stays, so they do not refuse it.

While a project the model lists is not available, the items are deleted, and a finding says
that links to them may be there.

`--keep-text` keeps each item's text in its place as the document's prose: only its tags,
fields and links go (it turns an item made with `--prose` back into text). It is for Markdown.

### `tyr move`

- `--before` or `--after ITEM` moves next to an item, in the same file or another.
- `--under HEADING` moves last in the text of that heading of their document (or of FILE with
  `--to`), with `--first` right below it, by `--line N` when several headings read the same
  ([where a new item goes](items.md#where-a-new-item-goes)).
- `--line N` without a heading moves a test's item above the function on line N of its own
  source file (or of FILE with `--to`), as `tyr create --line` places one: above its
  attributes, in C and C++ above the whole declaration, after the items in the comment
  there. N is the line before the move; `--expected-line CODE`, that line as you read it,
  refuses the move where other code stands there by now, equal lines told apart as `create`
  does (`--expected` takes the items' hashes).
- `--to FILE` alone moves to the end of FILE (created if missing).
- `-q QUERY` in place of ITEM moves all that the query finds, in the order `tyr list -q`
  gives them; obsolete items are left out and counted, unless it uses `obsolete`.

Several keep the order given; items there already are left, saying so. The title's level
stays too, so links to them and review fingerprints stay current. Into or out of a source
file an item is written in that file's comment style, with all that its tags hold, also
attributes tyr does not know (another tool's). What the file's comments cannot hold, such as a
value of several lines in `//` comments, is named and the move refused. In a source file an item
goes after another, above code or at the end, not before one, and the answer names the code
(`above fn a`). A
comment left with nothing in it goes too: moved back, a file laid out as tyr does is as it was (another may differ in blank lines or in the comment's style). It is refused where the item type's files or paths forbid the
destination; all or nothing. A document left empty is removed; a source file stays, empty, since a
build may name it. References now out of date are reported (`tyr check --fix` rewrites them). In
the terminal UI: `m` in the actions menu.

Out of a source file only comment lines and blank lines go, never code. Where more than the item
stands on its lines (code or other text beside its tags or between them, another item), below a
line that ends in `\`, and in a text of a YAML file (`run: |`, or quotes over several lines), the move (or `tyr delete`) is refused, and the message
names the line and the lines to edit. A comment that a tool reads (`eslint-disable-next-line`)
above the item stays, and then stands above the code. What is a comment is read by the language's
format: for a YAML-like file, set `syntax: yaml`, since `comments:` of your own knows no such texts.

### `tyr review`

With ITEM or PATH it writes each target's current fingerprint on the links of reviewed types
(`review: true` in the model). All or nothing: when an item's links cannot be marked after
another's were, every file written is put back.

`--expected HASH`, with one ITEM and `--to`, confirms only what you read: HASH is the target's
`hash` from `tyr show TARGET --format json`, read before you judged the change. If the target
changed since, nothing is marked (exit status 2): read it again. An empty HASH counts as none,
as in the other commands.

The list has the suspect and unreviewed links, then counts those external projects write to
items here, reviewed there. A link the model does not allow, or one to an obsolete item, is
not reviewed: it is listed under `not reviewed:`, to be linked to the item meant or removed. So
is, when marking a file's or a directory's links, one to an item whose file holds an unresolved
merge conflict; a review of ITEM itself is then refused (exit status 2).

While the copy of another project isn't the version the model names, a link into it says to get
that version first, with no command: what changed may only be the wrong copy. Review in both UIs asks
for it too. Marking a file's or a directory's links leaves such a link under `not reviewed:`, and a review
of ITEM itself is refused. `--to TARGET` marks it all the same, and says which copy the text was from.

With version control, links whose targets have only the same small change since their review (a
value renamed in the model, the key, the heading level, line breaks) are listed as a group, and
`--group ID` confirms the group, or nothing if anything in it changed since it was listed
([more](review-and-history.md#many-links-at-once)). After each suspect link the list says what
changed in the target: `(suspect: grade, text)`.

It confirms the links written in ITEM at once, and says what was confirmed: with version control
`(was suspect: text)` with the `tyr diff` command that shows what changed since the review before.
That is looked up for the items you name, not for those of a path or a query. When those are all current and links *to* ITEM wait, it
says so with the command that lists them.

`ITEM --undo` takes the reviews of ITEM's links back, all of them or those `--to` and `--link`
name, and the links wait for review again. A link gets the mark it had before, so that Review shows
what changed since then: the one in the last commit, or where that has the review too, the one before
the commit that recorded it. Without version control, where the history doesn't tell, and where the
mark before is of the target's text of now, the link gets none and is unreviewed. Of a link that waits
already it says so and changes nothing (exit status 0). It takes items, not paths, `-q` or `--group`.

- With version control a suspect link names the version it was reviewed against, which
  `--no-reviewed-version` leaves out, reading no history; so does the answer of a review with it.
- `--all` lists the reviewed links too, after the others, each with the commit that recorded its
  review and what of its own item changed since
  ([when a link was reviewed](review-and-history.md#when-a-link-was-reviewed)). The counts
  of what waits and `--strict` stay as they are.
- `-q`/`--query CEL` narrows it to the links written in the items `tyr list -q CEL` finds, also with
  ITEM|PATH; those of other projects are left out then.
- `--limit N` lists at most N links, those to judge one by one first; groups are always whole, and
  the counts and `--strict` are of all links (`count` in JSON). `--limit 0` lists the groups alone.
- `--stamp` names a list's source, as `check` does.
- `--strict` makes a list a gate for CI: exit status 1 when it holds any link, to review or
  not reviewed (those external projects write here not counted; with no reviewed link type in
  the model, nothing is listed and it passes).
- `--tui` opens them in the terminal UI's Review perspective: all, or with `--list ITEM|PATH`
  an item focused or the tree limited to the paths.

### `tyr log`

Without an argument it also lists the commits that changed the model (`model
links[satisfies].review: (none) → true`) or a definition it takes from another project, and
those of the external projects, read through their own version control (an external project
without `vcs:` through this project's) and marked `[PROJECT]`; a commit of a repository they
share is listed once. Uncommitted changes come first. A merge is listed with the items that
differ in it from every branch it joined, if any ([more](review-and-history.md#after-a-merge)).

- Of one item it also lists a merge that did not keep a change of it, or that joined an agreement
  or a review with another text, and says what is gone or joined. For
  an item that is not here any more, it searches the history for its key or id, for at most 2 s,
  and says how the item went ([more](review-and-history.md)).
- `-p` shows under each commit what it changed, as `tyr diff` does; the options of `tyr diff`
  (`--only`, `--field`, `--style`, `-U`, `-w`) apply and imply it, and `--only`/`--field`
  leave out commits that changed nothing in those parts.
- `--depth` says how many commits of the history it looks back over (for an item, of those
  that changed it; default 1000, `all` to its beginning, 0 for the uncommitted changes
  only), `-n` how many it lists at most (1 or more, default 20).
- `--since` lists only the commits since a date or a version: "what changed last week?" is
  `tyr log --since "1 week ago"`. A date is a day (`2026-12-19`, its beginning), a day with a
  time (`2026-12-19 14:00`), `today`, `yesterday`, or `3 days ago` in minutes to years; a
  version is a commit, branch or tag. The first line names the commit the date became, the
  last one made by then; `tyr diff`, `tyr impact` and `tyr report` take that commit. A branch
  merged since is listed whole, commits made before the date too. A date before the history
  begins is refused, naming its first day.
- When the history goes on, the last line says how far back it read and gives the command
  that continues: the same arguments with `--next`.
- Commits that changed no item are not listed, but counted at the end: `3 of the commits looked
  at changed no item and are not listed.` Merges and the other projects' commits are left out of
  that number. Commits that change only files outside of the project's folder are not listed, and not
  counted in that number either.
- `--tui` opens the log in the terminal UI's Log perspective.

### `tyr diff`

It shows fields with old and new value (a multiple field as the values gained and lost: `~
market: +uk -eu`), links added and removed, and the text with changed words marked. A long
value, one with a line break or more than 40 characters in either version, has its change
below its name instead, compared and laid out as the text is:

```text
fields
~ priority: should → must
~ acceptance:
  @@ -1,2 +1,3 @@
  -- The lamp goes out within 200 ms.
  +- The lamp goes out within 300 ms.
   - The relay opens before the motor stops.
  +- A second press has no effect.
```

- **After a split**: a new item says `its text stood in R-2`, or `part of its text stood in R-2`, when a
  whole sentence of it (30 characters or more) stood word for word in R-2 and its words stand in no
  other item of the newer version, not in a table or code either (`stood_in` in JSON). A copy, a
  reworded sentence and one that several items had say nothing.
- **A merge** (`-c MERGE`): below what changed, `Not kept by this merge` lists by branch what it
  dropped of the branches it joined, and `Now obsolete here` the items one branch made
  obsolete and another changed; `Decided on a branch, with another content here` and
  `Reviewed on a branch, …` those that no branch had decided or reviewed as they are now (`not_kept` in JSON); [After a merge](review-and-history.md#after-a-merge) says what it
  cannot see.
- **Without an item**: every item that changed in the project or under the paths; without
  paths also what changed in the model, a line each, and the external projects' items that
  changed, marked `[PROJECT]`: their uncommitted changes, and for versions given those of a
  repository the project shares, or of the
  [versions named](several-projects.md#which-version-of-it) in the model then (else a note names
  the project; `--project ID` compares there).
- **An external project's item** named as ITEM is compared the same way, through its
  project's version control (an external project without `vcs:` through this project's), the
  versions named by revisions of that project's history (as `tyr review` gives them).
- **A document** named by its path has every changed item under it; the document itself is
  listed when its own fields changed ([what is
  listed](review-and-history.md#version-control)). `PROJECT:PATH` shows an external
  project's document.
- `--only fields,links,text` and `--field NAME` (an item's field or a document's) limit it, `--summary` gives one row per item
  (field names, links, whether the text changed).
  What changed in a part you didn't ask for is said, not shown: `No link of SW-1 changed from
  1a2b3c4d to working tree (its text did).`, and of several items `Not shown: 2 items, changed only
  in status or text`. So it is with `-w` (`its white space did`). In JSON that is `not_shown`; an
  item stays `unchanged` there, and `--exit-code` answers for what you asked.
- `-q QUERY` lists what changed for the items the query finds in the old version or the new
  one, as `tyr list -q` finds them in a checkout of each: the requirements of one variant,
  or of one project ([example](product-lines.md#what-a-release-changes-for-one-project)). An item that `came in` or `went out` is
  listed too, also when only its document, a link or a selection changed, with the reason.
  - The last lines always say how many items the query finds in each version and what is
    not shown: what `--only` and `--field` leave out, the changed items it doesn't find, by
    type, and the models' changes.
  - Where something could not be asked (a project whose version the model doesn't name, a
    field that one version's model lacks), the first and the last line say `Incomplete:` and
    why; nothing is then said to have come in or gone out by it.
  - Without `--base`, another project is compared from the version that the last commit names.
  - It hides no links or reviews by itself: `--only text --field NAME` does. Not with an ITEM or
    `--tui`.
- `--markdown` writes a draft of release notes, to be edited: `New`, `Changed` with the changed words
  marked, `Now applies` and `No longer applies`, of all items or those of `-q`. It compares texts, and with `--field`
  also fields. A new item that took its text from another one says so. Two comments, which no reader of the notes sees, hold the command and what is
  left out; `Incomplete:` stands in the text. It is no evidence: that is
  [`tyr report`](review-and-history.md#evidence-reports).
- `--style unified|side-by-side|words` lays the text out, `-U N` sets the context lines, `-w`
  ignores whitespace.
- `--exit-code` exits 1 when something differs. A query doesn't change that: it exits 1 also when
  it finds none of what differs, or could not be asked of everything.
- `--tui` opens it in the terminal UI's Log perspective, the versions given selected in the
  log.

### `tyr impact`

The versions are the last commit and the working tree unless `--base` and `--head` say
otherwise. An affected item whose link is reviewed says `(suspect)` or `(unreviewed)` while it
waits for a review, and `(reviewed since)` once it had one ([Version
control](review-and-history.md#version-control)). A document whose own fields changed is listed
with the new values and affects nothing. An item made obsolete is `now obsolete`, one that no longer
is `in force again`; these come first. In a project that others use, the items affected in those it lists under
`externals` are named too, and a line says how many in each ([Several
projects](several-projects.md#what-a-change-reaches-in-the-projects-that-use-this-one)).
Changes in external projects count, with the items here that link to them (for versions
given, those of a repository the project shares, or of the
[versions named](several-projects.md#which-version-of-it) in the model then; else a note names the
project, `--project ID` compares there); an item here with a link down to such a change is listed
under "Upstream, linked to a change", and what names a modified item in its text under "Refer
to a change". Below, `Outside of items, …` says which files with items or events changed in what
no item holds ([more](review-and-history.md#what-no-item-holds)); changes in files without any, such as
code, tyr doesn't mention: `git status` and `git diff` show them. Before that stands ``The model
changed: `tyr diff` shows how`` when it did, whatever paths are given: a changed rule can affect every
item. `--tui` opens the terminal UI's Impact perspective
compared with `--base`, the tree limited to the paths (not with `--head`).

### `tyr info`

It starts with how far the project is, each line with the command that lists what it counts:

```text
$ tyr info
Project     demo/brake  ~/brake, model tyr-model.yaml, vcs git
Decided     sw_req: 41, 25 review, 12 approved, 4 without a status
Linked      38 of 41 sw_req have a test  (`tyr coverage`)
To review   3 links changed since their review, 2 with no review recorded  (`tyr review`)
To repair   2 errors, 3 warnings  (`tyr check`)
```

- **Not read**: only when a file or a tag could not be read, so that the numbers below may lack
  items (`tyr check` names the places).
- **Decided**: the items per value of each field whose type says with `done` which values mean that
  an item is decided ([Which values mean done](model.md#which-values-mean-done)); no line without
  one. An item without a value, or with one the model doesn't have, stands apart.
- **Linked**: each coverage rule, in numbers. A link is no test result: `38 of 41 have a test` says
  that somebody wrote one. Of more than four rules, those every item meets share a line.
- **Tested**: only with `--events PATH`, a run's files or globs, in quotes. How many requirements
  pass and how many don't, counted as [`tyr events`](events.md) judges them, an outdated pass and
  one without a result apart, with the run's commit, and how many of those that pass do so over a
  [link with no review recorded, or else one made after the run](events.md#outdated-passes). A
  failing test that links to no requirement reads `1 fail outside these items`, and an outdated pass
  under a requirement that another test fails `1 outdated pass below these items`:

  ```text
  $ tyr info --events 'build/logs/*.log'
  Tested      41 sw_req: 35 pass, 4 fail, 2 not run  (`tyr events "build/logs/*.log" --strict`)
              commit 3f9a1c2, made on another commit, 1 warning in the events
  ```

  It is the whole run, also with paths, and ends with status 0 whatever the run says: the gate is
  `tyr events --strict`.
- **To review**: with `review: true`, the links whose target changed since their review (suspect),
  and those with no review recorded.
- **To repair**: what `tyr check` finds for the same paths; there also with nothing to repair. What
  fails only `tyr check --strict` stands apart (`1 only with --strict`).

Below that stands what the project holds: its id, root, model file and version control,
documents per file type (with items, and with only
[references](items.md#references-in-text), lists or tables), items and links per type, references, lists, tables and queries with the
stale and invalid ones, external projects with the links and references written into them,
each coverage rule as a sentence with its numbers, and the load time per phase (model, scan,
index) with the bytes scanned. `--stamp` names the report's source, as `check` does.

### `tyr model`

The model as tyr understands it has its coverage rules as sentences, as `tyr coverage` says
them, each with its exceptions and their reasons. `--schema` prints the JSON Schema of
`tyr-model.yaml` instead, `--raw` the file as written.

`--replace OLD --with NEW`, `--from FILE|-` (a JSON list of such replacements) or `--content
TEXT|-` change the file, written only when the result is a valid model (`--check` validates
without writing). `--content` replaces the whole file, with what somebody else changed in it
since you read it: `--expected HASH`, the `hash` that `tyr model --raw --format json` gives,
refuses that, and `--replace` changes only its piece. The answer says how many lines were added
and removed (`changed: tyr-model.yaml, 1 line added, 4 removed (…)`). `--tui` opens the terminal UI's Model perspective.

## Queries

`tyr list -q` (and `f` in the terminal UI) takes a [CEL](https://cel.dev) expression. Per item:

| Name | Value |
|---|---|
| `id`, `type`, `file`, `title`, `text`, `key` | strings (`key` is the item's field `key`, else its first unique field, else its short id; `text` reads as the reader sees it: a reference as its text, without tags, ids or link addresses; `data` is the text as written) |
| `line` | int |
| `obsolete` | bool; a query that uses it also sees obsolete items |
| `fields` | map of all fields; each field is also a variable of its own, typed by the model |
| `links` | list of `{type, target}` |
| `doc` | the item's document: `doc.key` (its path), `doc.name`, `doc.dir`, `doc.title` and its fields (`doc.owner`) |
| a multiple field | list of its values, `[]` when not set |
| `x in l`, `size(l)`, `l.exists(m, …)`, `l.all(m, …)`, `filter`, `map` | list tests, for multiple fields and `links`: `size(links.filter(l, l.type == "verifies")) > 1` counts the links of one type |
| `<`, `<=`, `>`, `>=` | numbers by value, text by its letters, an enum's values by the model's list, as `--sort`: `asil >= "B"` finds B, C and D of `[QM, A, B, C, D]` |
| `reaches(item[, link])` | a path of outgoing links leads to item |
| `reached_by(item[, link])` | item has a path of outgoing links to this one |
| `related(item)` | a direct link to or from item |
| `links_to(link)`, `linked_from(link)` | has an outgoing / incoming link of this type; an incoming one counts only from an item that is not obsolete |
| `selected("TYPE")` | in the selection of an item of TYPE, an item type marked `selection: true`: the items the lists and tables written in it name, here or in a project the model lists ([selections](items.md#selections)) |
| `s.contains(x)`, `startsWith`, `endsWith`, `s.matches(re)` | string tests; `matches` takes a regular expression, `(?i)` ignores case |

The fields and types below are examples; `tyr model` lists yours.

```sh
tyr list -q 'type == "sw_req" && asil in ["C", "D"]'
tyr list -q 'has(fields.priority) && priority >= 3'
tyr list -q 'asil >= "B"'                                    # B or higher, in the order of the model
tyr list -q 'data.contains("brake")'
tyr list -q 'type == "sw_req" && !linked_from("verifies")'   # unverified requirements
tyr list -q 'reaches("SYS-BRK-1", "refines")'                # everything refining SYS-BRK-1
tyr list -q 'status == "draft"' requirements/software       # only below that directory
tyr list -q 'doc.doc_status == "released"'                   # items of released documents
tyr list --type tyr-doc -q 'dir.startsWith("requirements")' # documents, by their fields
tyr list -q 'standard.url.contains("ISO_26262")'            # a part of a link field
tyr list -q '"uk" in market && asil == "D"'                 # a value of a multiple field
tyr list -q 'market.exists(m, m.startsWith("e"))'           # any value starting with e
```

A multiple field is a list, so `market == "uk"` would match nothing: tyr refuses it, and
`!=`, `<`, `market in [...]` and string functions called on the list, and names the form to
use (`"uk" in market`).

An enum's values are compared by their places in the list of the item's own type, never by
their letters, also in the rules of the model, for `doc.doc_status` and in
`market.exists(m, m > "eu")`. So the list's order carries meaning: put the values from low to
high, or from first to last, and a value added later between the two it belongs between. An item
without a value, or with one that the list lacks, matches neither `asil < "B"` nor
`!(asil < "B")`. A value that no type's list has is refused, also one the model dropped though
items still have it (`==` finds those). So are two fields whose lists differ, and a field whose
order tyr cannot know, as its name is computed (`fields[x]`). Text made of a value
(`asil + ""`) is compared by its letters.

A query that can never match is refused too, since its empty answer (or, with a negation,
every item) would look like a result: a misspelt field, a value its enum does not have, an
item type the model does not define, a value of a kind the field never holds, a link type
that neither this project nor one its model lists has, and a function that answers yes or no
used as a list, a number or an item. A value is written as the model defines it, not as a
label shows it, and a field of another project is queried there:

```text
$ tyr list -q '"ASIL B" in safety'
error: 'ASIL B' is no value of safety: use 'asil_b' (shown as ASIL B)
$ tyr list -q 'type == "prd_req"'
error: unknown item type 'prd_req' (the model defines: veh_req); another project has it: `tyr list --project acme/platform`
$ tyr list -q 'latency_ms != "10"'
error: latency_ms is a number, never "10"; write 10.0
$ tyr list -q '!linked_from("verifes")'
error: unknown link type 'verifes' (there are: refines, verifies); did you mean 'verifies'?
$ tyr list -q 'linked_from("verifies").size() > 1'
error: linked_from("verifies") is true or false, not a list or an item: write it alone, or !linked_from("verifies"); the column linked_from names the items that link here
```

The same holds for `--field`, over MCP and in Search of both UIs; `tyr check` reports such a
`<tyr-query>` in a document (`invalid-query`). Not found, so look at what the query gives: a
misspelt value of a free text (`lane != "wbe"`), a part of a value (`!rig.startsWith("hill")`),
and the type of a link in `links` (`links.exists(l, l.type == "verifes")`). While a project the
model lists is not available, a link type may be its own and is not refused.

`linked_from` leaves out the links that obsolete items write, as `tyr coverage` does: a
requirement whose only test is obsolete is among those found by `!linked_from("verifies")`. The
column `linked_from` of `--select` and of tables names every link, so it may show one from an
obsolete item there. `links_to`, `reaches`, `reached_by` and `related` follow every link that is
written, also to or from an obsolete item, so that they find what still hangs on one.

With `--project`, `linked_from` also counts the links that this project and the others its model
lists write into the other one, never those of a project it doesn't list
([other customers](several-projects.md#other-customers-of-a-product)). So this lists the
obligations of a regulations library that nothing here takes on:

```sh
tyr list --project regulations -q 'type == "reg_req" && !linked_from("complies_with")'
```

`reaches`, `reached_by` and `related` also take an item of another project, by key
or as `PROJECT:REF`, and follow the links between the two; the paths stay inside the listed
project. `tyr list -q 'reaches("CUS-BRK-1")'` lists everything here that leads to that
customer requirement.

An item that lacks a field used in the query does not match, also with `!=` (`!has(fields.status) ||
status != "rejected"` takes those without a status in); a multiple field it lacks is an
empty list, so `"uk" in market` is false for it. `has(fields.market)` and `"market" in fields` ask
whether there is a value, for a field of one value or several: they are false for it, and for a list
written empty. A name that is neither a built-in variable
nor a field of the model is an error, so typos are caught. `selected("TYPE")` is refused while
a query of that selection can't be answered ([selections](items.md#selections)).

Lists inside lists multiply: `links.exists(a, links.exists(b, …))` looks at every pair. A query
that takes too many steps (each element that `exists`, `all`, `filter` or `map` looks at is
one) is refused instead of keeping tyr busy for minutes. The limit is 10 million steps and
1,000 more for each item asked, the same on every machine, so `tyr check` says the same
everywhere; a query over a list of the item itself stays far below it.

A list can answer with less than whole items, which keeps an answer short for a script or an
assistant: `--select key,title,priority` gives only those columns (`links` gives the
outgoing links as `type KEY`, `link_ids` the same with the target's whole id, `linked_from`
the incoming ones as `KEY type`, "SYS-1 satisfies", from other projects too; `hash` is the
fingerprint `tyr set --expected` takes, `end_line` where the item ends, `laid` the values
its document's layout places, as `tyr doc --item-text` gives them, `tyr-found-in` with
`--search` the fields that alone hold a word), `--count` only the
number, `--group-by stakeholder,priority` the number per combination of values, `--limit N`
the first N items together with how many there are in all, and `--offset N` skips N first,
so that `--offset 200 --limit 200` is the second page of 200; past the last item a note says so.

```sh
tyr list -q 'type == "stk_req"' --group-by priority       # how many musts, shoulds, mays
tyr list -q '!linked_from("verifies")' --select key,title # what is unverified, briefly
```

`--sort` orders the matches before `--offset` and `--limit` page them, by `key`, `id`,
`short_id`, `type`, `title`, `file`, `line`, `obsolete` or a field, several separated by
commas, each `-NAME` for descending: numbers by value, `false` before `true`, an enum's
values in the model's order (`QM` before `A`), other text with its digits read as numbers
and case aside (`SW-2` before `SW-10`), a url by its title, a multiple field by its values,
`file` by path then line. Items without the value come last either way, and items alike
keep the order the list has without `--sort` (project order; with `-s`, the title and key
matches first). Write `--sort=-NAME` when the first name is descending, so that the shell
does not read it as a flag.

```sh
tyr list -t sw_req --sort=-asil,key --select key,asil,title   # highest ASIL first
```
