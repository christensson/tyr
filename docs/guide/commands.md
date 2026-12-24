# Commands

Every command and its flags, the options all commands take, and the query language of
`tyr list -q`.

`tyr --help` lists the commands under the same headings as below, and
`tyr <command> --help` tells everything about one; in the TUI, `?` shows its keys. Each
entry starts with the command's summary from the help.

**Start**

| Command | Does |
|---|---|
| `tyr init [--id ID] [--force] [--index PATH]` | Create a starter tyr-model.yaml here. Commented, with `vcs: git` when the directory is in a git repository; the project id is `--id` or made from the directory's name. `--force` overwrites an existing model file. `--index PATH` writes a [tyr-index.yaml](model.md) here instead, which opens the project in PATH, a directory below, with a starter model there when it has none (`--force` then overwrites the index); init beside an index, and `--index` inside a project, are refused. |
| `tyr config [--init]` | Show your tyr-config.yml and the settings in use: where it is, the editor tyr uses, whether the terminal UI starts with the mouse on, and how often the open UIs walk the whole tree. `--init` writes a commented one. |
| `tyr completions SHELL` | Print a shell script for tab completion. See [Tab completion](../../README.md#tab-completion). |

**Find and read**

| Command | Does |
|---|---|
| `tyr list [-q QUERY] [-t TYPE]… [-f NAME[=VALUE]]… [--linked-to ITEM] [--full] [--select NAME,…] [--count] [--group-by FIELD,…] [--limit N] [--offset N] [-s WORDS] [--sort [-]NAME,…] [--obsolete] [--project ID] [--tui] [--readonly] [--no-mouse] [PATH]…` | List items, by path, query or field. PATHs, flags and query are combined with AND. `-f NAME=` lists the items without the field. `-s WORDS` (`--search`) keeps the items whose title, key or text holds every word, in any case, those with every word in the title or key first. `--sort` orders the matches by properties or fields, `-NAME` descending (`--sort=-asil,key`; see [Queries](#queries)). With `--format json`, `--full` adds each item's fields, text and outgoing links. `--select`, `--count`, `--group-by`, `--limit` and `--offset` answer with less than whole items (see [Queries](#queries)). Obsolete items are left out unless `--obsolete` is given or the query uses `obsolete`. `--project ID` lists an external project's items instead. `-t tyr-doc` lists the [documents](model.md#documents) instead, with their fields. `--tui` opens the terminal UI with the tree filtered the same way: the query, `-t`, `-f` and `--linked-to` become one query shown in the header (a url field's value cannot be compared in a query), the paths limit the tree. |
| `tyr show ITEM\|PATH… [--plain\|--rendered] [--use-layout] [--tui] [--readonly] [--no-mouse]` | Show items: fields, text, and links upstream and downstream (with where each linked item is), and [references](items.md#references-in-text) both ways. Several items are shown in the order given, each headed by a rule naming it (with `--format json`: `{"items": […]}`); a file or directory stands for its items, in the order they are written. On a terminal the text is rendered as in the TUI (headings, lists, tables, clickable links; field names and values [in plain words](model.md#names-in-plain-words)), and when piped it is shown exactly as written; `--plain` and `--rendered` choose. `--use-layout` shows each item as the TUI's document view does, by its file's [layout](model.md#layouts): only the fields the layout names, in the margin and on the lines before and after the text, under a line naming each file and its layout; no links and no text outside items (`tyr show requirements/software --use-layout` reads a specification's requirements). `--tui` opens one item in the terminal UI instead. |
| `tyr doc [PATH\|--containing ITEM…] [--tree] [--all] [--outline] [--item-text] [--plain\|--rendered] [--replace OLD --with NEW [--line N]] [--add TEXT [--before\|--after ITEM]] [--move HEADING [--before\|--after ITEM\|HEADING] [--to FILE]] [--from FILE] [--tui] [--readonly] [--no-mouse]` | List documents, or show one by its layout. For a directory (or a pattern; without PATH the whole project): every document below it (a file with items, [references, lists](items.md#references-in-text) or a `<tyr-doc>` tag), with how many items each holds (obsolete ones named), its references and lists, and the totals; `--tree` shows them as a tree of their directories, and `--all` adds every other Markdown file of the project ("no items yet" where an item type may be, whose text `tyr create TYPE FILE --prose TEXT` makes items of; "no items" where none may). For a file: its items as `tyr show FILE --use-layout` shows them, without headings and prose (a last line names `--outline`); any Markdown file of the project without items shows its prose, rendered on a terminal as `tyr show` renders text (as written when piped or with `--plain`; `--outline` numbers its lines), and the command that makes an item of it where an item type may be; another file without items is refused, saying why. `--containing ITEM` (repeatable) lists the documents holding those items instead. `--outline` gives a file's prose and its items' keys and titles, and `--item-text` adds the items' text (and in JSON their ids and, as `placed`, the values their layout places). `--replace OLD --with NEW` changes the prose outside items (`--line N`: the place on or after line N, where the text stands several times), and `--add TEXT` adds a heading or paragraph at the end (creating the file) or `--before`/`--after` an item. `--move HEADING` moves a section (the heading up to the next heading of the same or a higher level, with its items) `--before`/`--after` an item or heading, in this file or in `--to FILE` (created if missing, the section at its end without `--before`/`--after`); the items keep their ids and fingerprints. `--from FILE` applies a JSON list of such edits, all or nothing. `--tui` opens the terminal UI in its Document perspective: at ITEM's document with ITEM focused, at a FILE, or at the first document of a directory or the project. |
| `tyr trace ITEM [--up\|--down] [--depth N] [--link TYPE]… [--obsolete] [--tui] [--readonly] [--no-mouse]` | Show the tree upstream and downstream of an item (obsolete ones only with `--obsolete`). Links are grouped and marked as in `tyr show`: → written in this item, ← in the other, broken links shown as `(missing)`. `--tui` opens the terminal UI on the item, the upstream or downstream list selected with `--up` or `--down` (not with `--depth` or `--link`). |
| `tyr tui [ITEM \| PATH…] [-q QUERY] [--id ITEM] [--readonly] [--no-mouse] [--mcp [--mcp-readonly\|--mcp-files] [--port N]]` | Browse and edit items in a terminal UI. With an item: started on it. With paths: the tree limited to them (`--id ITEM` names an item together with paths). `-q` filters the tree; `--readonly` changes no file; `--no-mouse` leaves the mouse to the terminal. `--mcp` also serves MCP over HTTP for an agent (`P` shows its address and token). Standard input and output must be a terminal. See [Terminal UI](terminal-ui.md). |
| `tyr webui [ITEM] [--port N] [--host ADDR] [--allowed-host HOST]… [--no-open] [--readonly] [--mcp [--write-externals] [--mcp-readonly\|--mcp-files]]` | Open the web UI: browse, review and edit in your browser. Serves the project on 127.0.0.1 and opens the browser logged in, on ITEM when given; `--no-open` prints the address instead. `--mcp` also serves MCP over HTTP at `/mcp` with its own token. See [Web UI](web-ui.md). |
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
| `tyr check [--fix] [--strict] [--require-externals] [--unscanned] [--summary] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…` | Validate items against the model. Diagnostics are `file:line:col: error[code]: KEY: message`; exit status 1 on errors, and with `--strict` on warnings too. With suspect links, a last line names the `tyr trace KEY --down` command that lists the items further down. When the project, or the PATHs given, hold no item, a `no-items` warning says so, so that `--strict` fails rather than passing over nothing. `--summary` counts them per code instead, with the first three of each and the keys of up to 20 items. `--fix` assigns ids to items without one, rewrites Markdown tags in the model's tag style, wraps long tags and rewrites stale [references](items.md#references-in-text), the items stale queries find and the rows of stale tables, and writes self-closing tags in documentation comments paired and reviewed links' fingerprints of an older form that still match in the current form (`old-fingerprint`), and with `plain_keys: fix` writes keys typed as plain text as references. `--strict` also requires a title on every item and applies the item types' wording rules: one of `required_words` in the text, none of `forbidden_words`, a paragraph starting with each of `required_paragraphs` and, with `one_requirement`, only one sentence holding a required word (the required paragraphs, and a list right after one ending in `:`, left out), not counting code or text inside alerts such as `> [!NOTE]`; and makes warnings fail too (such as suspect and unreviewed links, missing links of `warn` rules, an unavailable external project), so that CI can gate on them. With PATHs, only problems there are reported (and fixed). `--require-externals` makes an unavailable external project an error instead of a warning. `--unscanned` also searches the files the scan skips (an extension no item type's file type reads, a symbolic link to a file or directory outside the project (not to one holding it), a nested project whose model does not load; not hidden or ignored paths, nor binary files, and only a file's first MiB) and reports each that holds `<tyr-item` as an `unscanned-tag` error, for CI. `--stamp` names the report's source in a last line (`stamp` in JSON; see [Reports that name their source](review-and-history.md#reports-that-name-their-source)). `--tui` opens the terminal UI's Check perspective with the same paths and options (fix first: not with `--fix`). |
| `tyr coverage [--rule LINKTYPE]… [--type TYPE]… [--summary] [--strict] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…`, `tyr cov` | Show coverage per link rule, and the items that miss it: each `require_*` rule as a sentence (`Every sw_req needs a refines link to sys_req`) with its covered and total items (`none written yet` when it has none, and no `percent` in JSON), what its `except` excuses, with each reason and the excepted items that have the link all the same ([Coverage](model.md#coverage); `no item needs it` when that is all of them), then the items without the link, and a last line with the rules met and the items without their link, rules over no items counted apart (`no items yet`, never as met) (`--summary`: the numbers only). `--rule` keeps the rules of those link names (and those whose `any_of` lists one), `--type` the items of those types and the rules they are subject to. A rule on the item types of an external project that is not available reads `not checked` instead of a count, and items whose link goes into one are left out of the counts (`not checked: links into PROJECT (not available)`). Links written in [the projects that use this one](several-projects.md#coverage-in-the-project-that-others-use) count, each project named with the items it covers, and those not available as where a missing link may be. Exit status 0 whatever the coverage (`tyr check` fails on missing links), unless `--strict`, a gate for CI: exit status 1, the report printed all the same, unless every rule shown is met in full; no rule, a rule with no items (`none written yet`, `none in scope`) or none that needs the link, an item without its link (of a `warn` rule too) and a rule `not checked` in whole or in part fail it. `--stamp` names the report's source, as `check` does. `--tui` opens the terminal UI's Check perspective showing the same coverage (`z c` there switches to the problems). |
| `tyr events [--type TYPE]… [--strict] [--summary] [-q QUERY] [--group-by FIELD,…] PATH…` | Show what a run's events say of the items they annotate: the `<tyr-event>` and `<tyr-event-source>` tags of the files given (a log, JUnit or other XML, any text, escaped tags too; globs allowed), which the scan never reads, checked against the model's `events:` and `event_sources:` ([Events](events.md)). Per event type, under its label: the sources with their fields, each target with its outcome (`fail` when one of its events fails, `pass` when one passes and none fails, else `not concluded`) and its events with their places, and through the outcome's links each item's status (`fail`, `not concluded`, `partly`, `none`, `no link`, `no link needed` where the link's own rules except the item, `out of scope` where the model's `out_of_scope` rules excuse a missing result, or `pass` when every target linking to it passed), the worst first, then the counts, with each rule and its reason ([Out of scope of a run](events.md#out-of-scope-of-a-run)); then each problem as `check` writes them, and a last line `ok:` or `failed:` with the events, files, errors and warnings. `--type` keeps those event types; `--summary` lists only the targets and items that do not pass (nor are out of scope or need no link), with the counts of all; `-q`/`--query` lists only the items a [query](#queries) matches and the targets linking to them, says that it is filtered and counts what is not shown, the run still judged as a whole ([Looking at part of a run](events.md#looking-at-part-of-a-run)); `--group-by` gives a table of the statuses per value of a field in place of the lists ([Counts per value of a field](events.md#counts-per-value-of-a-field)). Exit status 1 on an error in the events, and with `--strict`, a gate for CI, also on a warning or an outcome or status that is not `pass` (or `out of scope`, `no link needed`), or when no event type has events; 0 otherwise. JSON gives each file read with its SHA-256. |
| `tyr report [--since REV \| --base REV [--head REV]] [--strict] [--summary] [--limit N] [--section SECTION]… [--field FIELD]… [--diff-marks html\|markdown] [--diff-limit N] [--events PATH]… [--group-by FIELD,…] [PATH]…` | Report a baseline's or a change's evidence in Markdown: the first line `<!-- tyr-report -->`, then the verdict, the manifest (tyr's version and build, the model's SHA-256, the commit; the stamp of `--stamp`) and each section folded (`<details>`) with its counts, or the same as JSON. Without `--base`, a baseline: every item with its key, type, title, `status` (or the fields `--field` names), place and hash (what `impact` and `expected` compare), a trace matrix per coverage rule both ways (the items each covers and is covered by) with its gaps first, and every open finding and suspect or unreviewed link with why (`none open` when there is none); `--since REV` adds the items added, changed, retired and removed since then, those affected, and the model's changes. With `--base REV` (as in `impact`; CI passes the merge base), a change against the working tree or `--head REV`: the changed items with their field and link changes and their text as a word diff (`--diff-marks markdown` writes `~~old~~ **new**`; an item changed in more than `--diff-limit` words, 300, is named with its counts and the `tyr diff` command), the items affected, the links made suspect, the check findings and coverage gaps introduced and closed (the base is checked too, read as it wrote its files and model; a finding is the same when its code, item and message without places are, leaving out what a missing incoming link's message says of other projects; a note names each project not available whose links at the base are not known), the reviews done, the model's changes with the rules made weaker (those tyr detects: a rule or review turned off, a rule set to warn, met by more link names or over fewer types, a field no longer required, unique or suspect, a type or file type removed), and the external projects whose version moved with what here must answer their changes. `--events PATH` (a baseline; repeatable, globs allowed) adds what a run's events say, as `tyr events` gives it: their verdict with each event type's counts, a section per event type headed by its label, and each file with its SHA-256 in the manifest; `--group-by` adds the table of `tyr events --group-by` to each. `--summary` gives the counts only (and that table), `--limit N` at most N rows per list, `--section` only those sections. Exit status 0: `tyr check --strict` is the gate. Without `vcs: git` only the baseline without `--since`. |

**Change**

| Command | Does |
|---|---|
| `tyr create TYPE [FILE] [--title T] [--text T] [-f NAME=VALUE]… [--after\|--before ITEM] [--under HEADING [--first]] [--line N] [-l [LINKTYPE=]ITEM]… [--heading T] [--doc-title T] [--intro T] [--prose TEXT [--expected HASH]] [--edit] [--from FILE]` | Create an item from its type's template, appended to FILE (created if missing), inserted after or before ITEM (in a source file, in its comment, about the same code), with `--under HEADING` last in the text of that heading of a Markdown FILE, or with `--first` right below it ([where a new item goes](items.md#where-a-new-item-goes); `--line N` when several headings read the same), or with `--line N` above the code at line N of a source FILE and above the attributes or decorators over it, joining a doc comment there after its description (the answer names that code: "above `fn name`"). Without FILE, `--after` or `--before`, the item is printed for pasting. `--text` gives the text below the title, or with a heading first (`#### Title`) the title too, at that heading's level (`-` reads standard input). A value ending in `#` takes the next free number (`-f key=SW-ARCH-#`); an item written without the key its type leaves optional gets the command that adds one. `--heading` writes a new section heading before the item; for a new FILE, `--doc-title` and `--intro` start the document. `--edit` then opens it in your editor. `--prose TEXT` makes the item of that text of the Markdown FILE where it stands, byte for byte ([items of an existing document](items.md#items-of-an-existing-document); `--line N` where it stands twice, `--expected HASH` its part's hash from `tyr doc FILE --outline --format json`). `--from` creates several items from a JSON list (`-`: standard input), each with its own title, text, fields and links; later ones may link to earlier ones. |
| `tyr set ITEM [NAME=VALUE…] [-f NAME=VALUE]… [--title T] [--replace OLD --with NEW] [--from FILE\|-] [--text TEXT\|-]` | Change fields of an item: NAME=VALUE, and its title or text. An empty value removes the field; `key=SW-ARCH-#` takes the [next free number](model.md#templates); a field of [several lines](model.md#several-lines) also takes NAME=@FILE, or NAME=@- for standard input (`@@` writes a literal `@`); a [multiple field](model.md#several-values) also takes `NAME+=VALUE` to add values and `NAME-=VALUE` to remove them; `--title` and `--replace OLD --with NEW` change the words, `--from FILE\|-` applies a JSON list of such replacements (all or nothing), `--text TEXT\|-` replaces the text (in Markdown a title written as a heading stays unless TEXT starts with a heading; with `--title`, the text below the new title); the changed lines are shown. `-f NAME=VALUE` is the same as NAME=VALUE. Values are checked against the model first, and the field keeps the way it is written. ITEM may also be a document's path, to set the [document's fields](model.md#documents). All or nothing: when a later part fails, the file is put back as it was. |
| `tyr link FROM [LINKTYPE] TO [--unreviewed]` | Add a link: FROM [LINKTYPE] TO. The link is written into FROM. For a link type with `review: true` it records the target as reviewed; `--unreviewed` leaves that out, for a link brought in from another tool where it needed a review (no effect for other types, nor on an existing link). A link to an obsolete item records no fingerprint, as `tyr review` does not review one. |
| `tyr ref FROM [TO…] [--show key\|key-title] [--mention TEXT] [--list] [-q QUERY [--sort file\|key] [--limit N] [--query-project ID]] [--table] [--columns C,…] [--before\|--after ITEM\|HEADING] [--remove] [--line N]` | Refer to items in text: FROM TO…. Writes a `<tyr-ref>` into the text of FROM, an item or a Markdown document's file (its text outside items), with the reference's text as `tyr check --fix` writes it. By default TO's key (or `--mention TEXT`), where it stands once in the text as a word of its own, becomes the reference. With `--list`, the items are added to the last `<tyr-list>` in FROM, or a new one at the end of its text, where documents show them as blocks. With `--query`, a `<tyr-query>` shows the items a CEL query finds, kept up to date by `tyr check --fix` (over an external project with `--query-project ID`); with `--table` or `--columns`, the items and the query go into a `<tyr-table>`, a row each. A new list or table in a document goes at its end, or `--before`/`--after` an item or a heading. `--remove` takes references out again: those to TO (only in the list or table on line N with `--line N`), or that list or table whole. A reference is not a link: it counts for no coverage rule. |
| `tyr unlink FROM [LINKTYPE] TO` | Remove a link: FROM [LINKTYPE] TO. Without LINKTYPE, links of every type are removed. |
| `tyr obsolete ITEM [--undo]` | Retire an item, or bring it back. Lists the active items that still link to it. |
| `tyr delete ITEM… [--force] [--keep-text]` | Delete items that nothing else links to: samples or drafts that were never released. Markdown items only: an item in a source file is deleted by editing its comment. Several go all or nothing, in any order; refused, naming them, while other items link in, and naming the places while a reference, list or table names one (`--force` deletes anyway, leaving those dangling), and while its tags share a line with other tags or text. `--keep-text` keeps each item's text in its place as the document's prose: only its tags, fields and links go (it turns an item made with `--prose` back into text). |
| `tyr move ITEM… (--before ITEM\|--after ITEM\|--under HEADING [--first] [--line N]\|--to FILE)` | Move items next to an item, under a heading or into a file: next to an item in the same file or another, with `--under` last in the text of that heading of their document (or of FILE with `--to`), with `--first` right below it, by `--line N` when several headings read the same ([where a new item goes](items.md#where-a-new-item-goes)), or at the end of FILE (created if missing). Several keep the order given; items there already are left, saying so. Ids, fields, links and text stay, the title's level too, so links to them and review fingerprints stay current; into or out of a source file an item is written in that file's comment style; in a source file it goes after an item or at the end, not before one. Refused where the item type's files or paths forbid the destination; all or nothing; a file left empty is removed. References now out of date are reported (`tyr check --fix` rewrites them). In the TUI: `m` in the actions menu. |
| `tyr review [ITEM\|PATH…] [--link TYPE] [--to ITEM] [--list] [--no-reviewed-version] [--stamp] [--strict] [--tui] [--readonly] [--no-mouse]` | Mark links reviewed after their targets changed: writes each target's current fingerprint on the links of reviewed types (`review: true` in the model). Without ITEM\|PATH, or with `--list`, it lists the suspect and unreviewed links and changes nothing, then counts those external projects write to items here, reviewed there; with version control a suspect link names the version it was reviewed against, which `--no-reviewed-version` leaves out, reading no history; `--stamp` names a list's source, as `check` does; `--strict` makes a list a gate for CI: exit status 1 when it holds any link, to review or not reviewed (those external projects write here not counted; with no reviewed link type in the model, nothing is listed and it passes). A link the model does not allow, or one to an obsolete item, is not reviewed: it is listed under `not reviewed:`, to be removed or retargeted. `--tui` opens them in the terminal UI's Review perspective: all, or with `--list ITEM\|PATH` an item focused or the tree limited to the paths. All or nothing: when an item's links cannot be marked after another's were, every file written is put back. |
| `tyr edit ITEM` | Open an item in your editor, then check its file. |

Every write ends with what it changed in the report of `check --strict` about the items it
touched, a line each: a missing required link, a placeholder, a wording rule not met, links
that turned suspect. References, lists and tables out of date are counted in one line
(`findings` in JSON holds them all). `obsolete` and `delete` look at the
items and documents around too (links either way, references to the item), `doc` edits at
the document. A new item's missing incoming link is left out: the item that links to it
may come next. The terminal UI's status line shows the first of them.

**History (needs vcs: git in the model)**

| Command | Does |
|---|---|
| `tyr log [ITEM \| PATH…] [-n N] [--depth N\|all] [--next NEXT] [-p] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--tui]` | Show the commits that changed items: for an item, newest first, and whether it has uncommitted changes; without an item, or with paths, each commit with the items it changed there, after uncommitted changes. Without an argument, also the commits that changed the model (`model  links[satisfies].review: (none) → true`) or a definition it takes from another project, and those of the external projects, read through their own version control (an external project without `vcs:` through this project's) and marked `[PROJECT]`; a commit of a repository they share is listed once. `-p` shows under each commit what it changed, as `tyr diff` does; the options of `tyr diff` (`--only`, `--field`, `--style`, `-U`, `-w`) apply and imply it, and `--only`/`--field` leave out commits that changed nothing in those parts. It looks back `--depth` commits of the history (for an item, of those that changed its lines; default 1000, `all` to its beginning, 0 for the uncommitted changes only) and lists at most `-n` (default 20); when the history goes on, the last line says how far back it read and gives the command that continues: the same arguments with `--next`. `--tui` opens the log in the terminal UI's Log perspective. |
| `tyr diff [ITEM \| PATH…] [--base REV] [--head REV] [-c REV] [--summary] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--exit-code] [--tui]` | Show what changed in items: fields, links, text. Between two versions (default: the last commit and the working tree; `-c` for one commit): fields with old and new value (a multiple field as the values gained and lost: `~ market: +uk -eu`), links added and removed, and the text with changed words marked. Without an item: every item that changed in the project or under the paths; without paths also what changed in the model, a line each, and the external projects' items that changed, marked `[PROJECT]`: their uncommitted changes, and for versions given those of a repository the project shares (another repository is named in a note; `--project ID` compares there). An external project's item named as ITEM is compared the same way, through its project's version control (an external project without `vcs:` through this project's), the versions named by revisions of that project's history (as `tyr review` gives them). `--only fields,links,text` and `--field NAME` limit it, `--style unified\|side-by-side\|words` lays the text out, `-U N` sets the context lines, `-w` ignores whitespace, `--summary` gives one row per item (field names, links, whether the text changed), `--exit-code` exits 1 when something differs, and `--tui` opens it in the terminal UI's Log perspective, the versions given selected in the log. |
| `tyr impact [--base REV] [--head REV] [--tui] [--readonly] [--no-mouse] [PATH…]` | Show changed items and the items they affect: the items added, modified or removed between two versions (default: the last commit and the working tree) and every item downstream of them, nearest first; changes in external projects count, with the items here that link to them (for versions given, those of a repository the project shares; another repository is named in a note, `--project ID` compares there). The items a change may affect. `--tui` opens the terminal UI's Impact perspective compared with `--base`, the tree limited to the paths (not with `--head`). |

**Project**

| Command | Does |
|---|---|
| `tyr info [--stamp] [PATH]…` | Show what the project holds, at a glance: the project (id, root, model file, version control), the check's result in numbers, documents per file type (with items, and with only [references](items.md#references-in-text), lists or tables), items and links per type, suspect and unreviewed links (with `review: true`), references, lists, tables and queries with the stale and invalid ones, external projects with the links and references written into them, each coverage rule as a sentence with its numbers, and the load time per phase (model, scan, index) with the bytes scanned. `--stamp` names the report's source, as `check` does. |
| `tyr projects [--all]` | Show this project and the projects it links into, with where each was found or why it is unavailable. `tyr projects add [[ID] PATH] [--local] [--force]` and `tyr projects remove ID [--local]` record where projects are on this machine. See [Several projects](several-projects.md). |

**For tools**

| Command | Does |
|---|---|
| `tyr model [--schema\|--raw] [--tui] [--readonly] [--no-mouse]` | Print the model as tyr understands it (its coverage rules as sentences, as `tyr coverage` says them, each with its exceptions and their reasons), with `--schema` the JSON Schema of `tyr-model.yaml`, or with `--raw` the file as written. `--replace OLD --with NEW`, `--from FILE\|-` (a JSON list of such replacements) or `--content TEXT\|-` change the file, written only when the result is a valid model (`--check` validates without writing). `--tui` opens the terminal UI's Model perspective. |
| `tyr schema [OPERATION]` | Print the JSON Schemas of tyr's operations: what `--format json`, the MCP tools and other frontends exchange. |
| `tyr mcp [--readonly \| [--write-externals] [--files]] [--port N [--host ADDR] [--allowed-host HOST]… [--token TOKEN]]` | Serve tyr's commands as MCP tools on stdin/stdout. With `--port`, MCP over HTTP at `/mcp` behind a bearer token. See [MCP server](mcp-server.md). |
| `tyr guide` | Print the guide for AI assistants working with tyr. |
| `tyr self-test [--out DIR] [--work DIR] [--cases DIR [--bless]] [--events FILE]` | Test this tyr binary against the cases it carries. Not your project (that is `tyr check`): the binary as installed, run on tyr's validation cases (`check`, `coverage`, `info`, and `report`, `review --list` and `events` where the case expects them) with a verdict per classified use (U2–U5 and U7, U5 the reports); run it as an ordinary user; `--out DIR` also writes the report as Markdown and JSON, `--events FILE` the results as events for `tyr events`; `--cases DIR` runs your own cases too, and `--bless` writes the expected report of a new one. See [Running the self-test](../validation.md#running-the-self-test). |

**Paths.** `list`, `show`, `doc`, `info`, `coverage`, `check`, `report`, `review`, `tui`,
`log`, `diff` and `impact` take PATHs: files or directories relative to the current
directory (`tyr list .` lists what is below it), or globs such as `'reqs/**/*.md'`, which
tyr matches itself (Windows shells do not expand them). The whole project is always read,
so links to items elsewhere resolve and count. Without PATH, a command covers the whole
project. `events` takes the run's files instead, which the scan does not read.

**Refusing a change made meanwhile.** Commands that change an item, a document or the model
take `--expected HASH`: the change is refused when it changed since you read it (see
[Editing behaviour](configuration.md#editing-behaviour)).

Global options: `-C DIR` (run as if started in DIR; a relative path argument not found
there is looked up where tyr was started, and a new file goes where its folder exists in
the project), `--format text|json` (every read
command and every change can print JSON), `--color auto|always|never` (`NO_COLOR` is
honoured), `--project-path ID=PATH` (where an external project is, for this run),
`--no-externals` (do not load external projects) and `--project ID` (run in that external
project, as if tyr had been started there, writing included, as `-C` would, unless this
project's model marks it `readonly: true`; a write there
also reports what this project's links to the items it changed now give: suspect, to an
obsolete item, or to one that is gone; over MCP writing there needs `tyr mcp
--write-externals`: `tyr --project regs init` starts a library
beside this project, with the id this project expects; with `list`, list that project's
items as seen from here).

**JSON output.** Every JSON result is an object, the same from `--format json` and from the
MCP tools, and described by `tyr schema`. `tyr list --format json` returns
`{"items": [...]}`.

**Link type inference.** LINKTYPE can be left out of `link` and `create -l` when only one
link type is allowed between the two item types, or when exactly one of the allowed types
names those item types in its rule (so a catch-all such as `relates` does not get in the way
of `refines`).

## Queries

`tyr list -q` (and `f` in the TUI) takes a [CEL](https://cel.dev) expression. Per item:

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
| `reaches(item[, link])` | a path of outgoing links leads to item |
| `reached_by(item[, link])` | item has a path of outgoing links to this one |
| `related(item)` | a direct link to or from item |
| `links_to(link)`, `linked_from(link)` | has an outgoing / incoming link of this type |
| `selected("TYPE")` | in the selection of an item of TYPE, an item type marked `selection: true`: the items the lists and tables written in it name, of any loaded project ([selections](items.md#selections)) |
| `s.contains(x)`, `startsWith`, `endsWith`, `s.matches(re)` | string tests; `matches` takes a regular expression, `(?i)` ignores case |

```sh
tyr list -q 'type == "sw_req" && asil in ["C", "D"]'
tyr list -q 'has(fields.priority) && priority >= 3'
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

A query that can never match is refused too, since its empty answer (or, with a negation,
every item) would look like a result: a misspelt field, a value its enum does not have, an
item type the model does not define. A value is written as the model defines it, not as a
label shows it, and a field of another project is queried there:

```text
$ tyr list -q '"ASIL B" in safety'
error: 'ASIL B' is no value of safety: use 'asil_b' (shown as ASIL B)
$ tyr list -q 'type == "prd_req"'
error: unknown item type 'prd_req' (the model defines: veh_req); another project has it: `tyr list --project acme/platform`
```

The same holds for `--field`, over MCP and in Search of both UIs; `tyr check` reports such a
`<tyr-query>` in a document (`invalid-query`).

With `--project`, `linked_from` also counts the links this project writes into the other
one, so this lists the obligations of a regulations library that nothing here takes on:

```sh
tyr list --project regulations -q 'type == "reg_req" && !linked_from("complies_with")'
```

`reaches`, `reached_by` and `related` also take an item of another loaded project, by key
or as `PROJECT:REF`, and follow the links between the two; the paths stay inside the listed
project. `tyr list -q 'reaches("CUS-BRK-1")'` lists everything here that leads to that
customer requirement.

An item that lacks a field used in the query does not match; a multiple field it lacks is an
empty list, so `"uk" in market` is false for it. A name that is neither a built-in variable
nor a field of the model is an error, so typos are caught.

A list can answer with less than whole items, which keeps an answer short for a script or an
assistant: `--select key,title,priority` gives only those columns (`links` gives the
outgoing links as `type KEY`, `link_ids` the same with the target's whole id, `linked_from`
the incoming ones as `KEY type`, "SYS-1 satisfies", from other projects too; `hash` is the
fingerprint `tyr set --expected` takes, `end_line` where the item ends, `laid` the values
its document's layout places, as `tyr doc --item-text` gives them), `--count` only the
number, `--group-by stakeholder,priority` the number per combination of values, `--limit N`
the first N items together with how many there are in all, and `--offset N` skips N first,
so that `--offset 200 --limit 200` is the second page of 200.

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
