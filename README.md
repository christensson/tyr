# tyr: Type Your Requirements

```
    ╱│╲
   ╱ │ ╲    tyr
     │      Type Your Requirements
```

`tyr` manages requirements as plain text. Requirements, tests and other items are
`<tyr-item>` nodes in Markdown files and in source-code comments, next to the code
they describe. A model file at the project root says which item types, fields and links
are allowed, and `tyr` checks, lists, traces and edits the items against it.

tyr needs no version control. With `vcs: git` in the model it reads the history for
change impact, logs and diffs, and never commits. It runs on Linux, macOS and Windows.

**What tyr does**

- **Requirements next to the code:** items in Markdown and in the comments of
  [16 languages and any you declare](#items), checked against
  [your model](#the-model-tyr-modelyaml).
- **Traceability:** [`trace`](#commands), coverage of the links your rules require
  (`check`, `info`, `coverage`), [queries](#queries), the next free key for new items.
- **Change impact and history** (with git): [`impact`, `log -p` and `diff`](#version-control),
  by field, link and word.
- **A terminal UI:** [Browse, Document, Search, Check, Review, Impact and Log](#terminal-ui) perspectives, an actions menu,
  links that open in your browser, mouse and keyboard.
- **Several projects:** [link into another tyr project](#several-projects), in the same
  repository or another one, with git worktrees and several agents at once.
- **Scriptable:** JSON from every command, described by `tyr schema`; an
  [MCP server](#mcp-server) for AI assistants; [tab completion](#tab-completion).
- **Careful edits:** a change rewrites only what it changes, and checks it
  ([Editing behaviour](#editing-behaviour)).

(Týr is the Norse god of law, justice and oaths.)

```console
$ tyr check
ok: 8 items, 10 links in 6 files; 0 errors, 0 warnings

$ tyr trace SYS-BRK-1 --down
SYS-BRK-1 7712bd70 sys_req  Brake on pedal press  requirements/system/brake.md:7
Downstream
├─ refines ← SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency
│  └─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
└─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
```

## Install

With a [Rust toolchain](https://rustup.rs), 1.93 or newer:

```sh
cargo install --path crates/tyr
```

Then enable tab completion (see [Tab completion](#tab-completion)). The history commands
also need `git` on `PATH`. `cargo install --path crates/tyr --no-default-features` builds
the command line alone, without the terminal UI, the MCP server (over stdio and HTTP) and
the web UI.

### Releases

Releases are prepared, but none is published yet; until the first, install from source as
above or use a development build (below). A release `vX.Y.Z` will be on the
[releases page](https://github.com/christensson/tyr/releases) with archives for the same
systems as the development builds, `SHA256SUMS`, the `tyr self-test` report of each target
and their digests (`RESULTS`), the validation bundle and a build provenance attestation;
its notes are its section of [CHANGELOG.md](CHANGELOG.md). Check a download with
`sha256sum -c SHA256SUMS --ignore-missing` (macOS: `shasum -a 256 -c`) and
`gh attestation verify FILE --repo christensson/tyr`, then run `tyr self-test` with it (see
[Validating tyr](#validating-tyr)). The binaries are not code-signed: see below for opening
them on macOS and Windows.

### Development builds

Ready-made binaries of the latest commit on main are on the
[`dev` pre-release](https://github.com/christensson/tyr/releases/tag/dev): Linux (static,
x86_64 and aarch64), Windows (x86_64) and macOS (universal). They are built automatically
from main after CI passes, and each build replaces the one before. They are not official
releases and may be broken. Each includes the web UI (`tyr webui`). Unpack the archive and
put `tyr` on `PATH`. To check a download, compare `sha256sum FILE` (macOS:
`shasum -a 256 FILE`) with its line in `SHA256SUMS`.

The binaries are not signed:

- macOS quarantines a file downloaded in a browser. Run `xattr -d com.apple.quarantine tyr`,
  or try to open it once and then allow it in System Settings → Privacy & Security →
  "Open Anyway". A file downloaded with `curl` is not quarantined.
- Windows SmartScreen may warn when `tyr.exe` starts: choose "More info" → "Run anyway",
  or before unpacking open the zip's Properties and tick "Unblock".

## Quick start

```sh
tyr init                     # writes a commented tyr-model.yaml; edit it
                             # (tyr init --index reqs: the project in reqs/, opened from here)
tyr create sys_req requirements/system.md --title "Brake on pedal press" -f key=REQ-SYS-1
tyr create sw_req requirements/software.md --title "Pedal latency" -f key=REQ-SW-1 -l REQ-SYS-1
tyr check                    # reports that REQ-SW-1 has no test verifying it yet
tyr tui
```

`examples/brake` is a small complete project to try the commands on, and
`examples/markdown` a specification of how tyr shows Markdown, each requirement written in
the syntax it describes. `examples/tractor` is the top of a larger requirements set, a model
and 47 stakeholder requirements that an AI assistant wrote through `tyr mcp`, linking into a
regulations library, `examples/tractor-regulations`.

tyr's own requirements are managed with tyr: the [model](tyr-model.yaml) at the repository
root, stakeholder requirements in [reqs/stakeholder](reqs/stakeholder/), software
requirements in [reqs/sw](reqs/sw/), and a `unittest` or `integrationtest` item in a `///`
comment above every test. Run `tyr info`, `tyr coverage` or `tyr trace STK-4 --down` in a checkout.

## Items

````markdown
```xml tyr
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req" asil="D" status="approved">
```

### Pedal to actuator latency

When the pedal sensor reports a press, the brake software shall command the actuator
within 10 ms.

```xml tyr
<tyr-field name="key">SW-BRK-1</tyr-field>
<tyr-link type="refines" target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6"/>
</tyr-item>
```
````

- `id` is a UUID, assigned by `tyr create` (or by `tyr check --fix` for items written by hand).
- `type` is an item type from the model.
- `obsolete="true"` retires an item without deleting it (`tyr obsolete ITEM`, undone with
  `--undo`). It keeps its id, key and links, so references and history stay valid and the key
  is never handed out again. `list`, `trace`, `info`, `coverage`, the TUI and completion leave obsolete
  items out unless asked (`--obsolete`, a query using `obsolete`, or `o` in the TUI). `check`
  still validates them, but they neither need nor give coverage, and a link to one from an
  active item is a `link-to-obsolete` warning.
- **Fields** are any other attribute on the tag (`asil="D"`), or `<tyr-field name="…">value</tyr-field>`
  (or `<tyr-field name="…" value="…"/>`) inside the item. Use the node form for values that
  readers of the rendered Markdown should see.
- **Links** are `<tyr-link type="…" target="ID"/>` inside the source item. A link may also
  have a body (`<tyr-link …>text</tyr-link>`), for example a readable Markdown link. With
  `link_text: true` in the model, the body is the target's key, written and kept current by
  tyr (`stale-link-text`, fixed by `tyr check --fix`), so that raw files and diffs show what
  each link points to; the id alone decides the target (ADR 0016).
- Writing a link by hand, `target` may name the target by key (`target="SYS-BRK-1"`), unique
  field value or short id: `tyr check` reports it (`link-by-key`, an error: the link counts
  for nothing yet) and `tyr check --fix` writes the id, with `project="…"` for an item of
  another project.
- The item's **text** is everything else inside it. Its **title** is its first Markdown
  heading (`### …`, or a line underlined with `===`/`---`), else its first line; this holds
  in source comments too. A model can take titles from elsewhere with `title:` (below).
- In Markdown, tags are written in **tag blocks**: fenced code blocks whose info string is
  `xml tyr`. GitLab, GitHub and other renderers show them as highlighted XML, with all of an
  item's fields and links together in one block; a plain tag would be dropped as unknown
  HTML. tyr writes one block with the opening tag above the item's text and one with the
  fields, links and closing tag below it. The fence lines are not part of the item's text,
  and only tags belong inside a block (`text-in-tag-block` warns otherwise).
- Any other fenced code block, and `inline code`, is an example, in Markdown files and in
  source comments alike, so documentation can show tags without making items. An `xml tyr`
  block only holds tags in Markdown files, not in source comments.
- Tags written as `inline code` alone on their line, as tyr did before tag blocks, are still
  read; `tyr check` reports them (`tag-style`) and `tyr check --fix` moves them into blocks.

#### Long opening tags

An opening tag may span lines. With `line_width: N` on a file type (or at the top of the
model, for every file type that sets none), tyr writes an opening
tag that would be longer than N characters with id and type on the first line and every
other attribute on a line of its own:

```xml
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req"
  asil="D"
  status="approved"
  latency_ms="10">
```

The width counts the whole line, comment marker included (a tab counts as one character).
In source comments, each continuation line takes the comment's prefix: `//   asil="D"`
for line comments (also after code on the tag's line), ` *   asil="D"` in a `/* */` or
`/** */` comment, and the indentation alone in other block comments. In Markdown list
items, the continuation lines keep the item's indentation. `tyr check` warns (`long-tag`)
about existing tags with a longer line, and `tyr check --fix` wraps them, copying every
attribute as written. Marking an item obsolete keeps the layout. A first line of about 60
characters (the id and type) is unavoidable, so useful widths start at 80.

#### Plain tags in Markdown

Plain tags (`<tyr-item …>` without a tag block) are always read. To have tyr write them, and
have the item tags hidden when the Markdown is rendered, set `tags: hidden` on the markdown
file type:

```yaml
files:
  - name: markdown
    tags: hidden      # default: fenced
```

`tyr check` warns (`tag-style`) about items not written in the model's style (the other
style, code spans, or a mix), and about a document's `<tyr-doc>` likewise, and
`tyr check --fix` rewrites them; ids, fields, links, text and any attributes tyr does not
know stay as they are. In plain
form, keep a blank line after the opening tag and before `</tyr-item>`, or the text inside
will not render as Markdown.

In source files, items are only recognised inside comments. Comment markers are stripped
from the text:

```cpp
// <tyr-item id="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" type="test">
// Measures the time from a simulated pedal press to the actuator command.
// <tyr-link type="verifies" target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8"/>
// </tyr-item>
void test_pedal_latency() { … }
```

Built-in formats (the `syntax` of a file type, and the name of its built-in file type):

| Format | Extensions | Comments |
|---|---|---|
| `markdown` | .md | the whole file is text; code blocks and code spans are examples, except `xml tyr` blocks |
| `cpp` | .cpp .cc .cxx .h .hpp .hh .hxx .ipp .inl .tcc .tpp .ixx .cppm .cu .cuh | `//`, `/* */` |
| `c` | .c | `//`, `/* */` |
| `py` | .py | `#` |
| `js`, `ts` | .js .mjs, .ts .tsx | `//`, `/* */` |
| `rust` | .rs | `//`, `///`, `//!`, nested `/* */` |
| `java`, `csharp`, `go` | .java, .cs, .go | `//`, `/* */` |
| `kotlin`, `swift` | .kt .kts, .swift | `//`, nested `/* */` |
| `shell`, `yaml`, `toml` | .sh .bash, .yaml .yml, .toml | `#` |
| `sql`, `lua` | .sql, .lua | `--`, and `/* */` or `--[[ ]]` |

String literals are skipped (including raw, template and triple-quoted strings), so a
comment marker inside a string does not start a comment. Any other comment-based language
is declared in the model with `comments:` (see below).
Files of other extensions are not read: add an extension to a file type in the model
(`files:`, see [the model](#the-model-tyr-modelyaml)).

New items in source files are written in line comments (`// …` on each line) or in one
block comment (`/*`, ` * …` lines, ` */`). A file type can set the style with `comment:`
(`//`, `///`, `/*`, `/**`, `#`, …). Otherwise tyr uses the style of the items already in
the file, and in a new file the language's first line comment.

In a documentation comment (`///`, `//!`, `/**`, `/*!`) tyr writes tags without content
paired, `<tyr-link …></tyr-link>`: rustdoc warns about a self-closing tag it does not know
(`invalid_html_tags`). `tyr check` warns about a self-closing tag there
(`self-closing-tag`) and `tyr check --fix` writes it paired. Doxygen shows tyr's tags as
text.

### Items of an existing document

A specification that exists already (a customer's document converted to Markdown, a
design document) becomes items where its text stands, its wording unchanged:

```sh
tyr doc --all                                        # the documents, and every other Markdown file
tyr doc specs/legacy.md --outline --format json      # the prose, each part with its line and hash
tyr create sys_req specs/legacy.md --prose "The brake shall engage within 100 ms." -f key=SYS-BRK-# -f asil=QM
```

`--prose` takes whole blocks of the text outside every item (paragraphs, headings, lists,
tables, code, quotes), as `tyr doc FILE --outline` shows them: a text starting or ending
inside a paragraph is refused, and so is a heading alone or one with a heading after its
first line (headings stay the document's structure: make one item per section, its heading
first). The item's text is that text byte for byte, without the type's template; the tags
go around it, so a diff shows only added lines. A heading it starts with is the title,
else its first line; `--title` adds a heading one level below the section's. `--line N`
picks the place on or after line N where the text stands twice, `--expected HASH` refuses
a text changed since it was read. `--from FILE` makes several items of one file's text in
one write, all or nothing, keys counting up down the document.
A file without items is not a document yet: `tyr doc --all` lists every Markdown file of the
project ("no items yet" where an item type's paths allow one, "no items" where none may, as
a README), and `tyr doc FILE` (`--tui` too) opens any Markdown file of the project:
`tyr doc README.md` shows its text rendered on a terminal as `tyr show` renders text
(`tyr doc README.md --rendered | less -R` pages it; `--plain` and a pipe give it as
written), and a file whose real path leaves the project (a link) is refused. Both UIs
follow a relative link of its text to another Markdown file of the project. Until its first
item, the terminal UI sees a change to it while it shows it (within 2 s) and otherwise at
its next walk of the files (15 s), and the web UI when the server's watch sees it (a
hidden or ignored file, which no walk visits: after `r`).
`tyr delete ITEM --keep-text` turns an item back into text: its tags, fields and links go,
its text stays byte for byte (a heading `--title` added stays, and the answer says so).
`tyr diff`, `tyr log`, `tyr impact` and `tyr report --base` mark an item made from the
text that stood in the same file in the version compared with ("made from the text,
wording unchanged", or how many words changed, and "title added"; `prose` in JSON) and
compare its text with that prose, so a reviewer sees only the words that changed; an item
turned back into text likewise ("turned back into text"). A text counts when its words,
whitespace aside, are the same, or keep two thirds of the words of both; items made from
one paragraph split by hand count together. Both UIs say the same.

In the terminal UI, `V` in Document chooses blocks of the text (`↑` `↓` move, `Shift+↑`
`↓` extend, a click chooses, Shift+click extends) and `c` makes items of them: the type, one
item, one per section or one per paragraph (a paragraph without the type's
`required_words` joins the requirement before it as its note), a title, the required fields
(a choice has nothing chosen until you choose one), the links, then one write. `space` `b`
turns an item back into text.

### References in text

A `<tyr-ref>` names another item in an item's text, or in a document's text outside items:

```markdown
The pedal signal is filtered as <tyr-ref target="8454cb39-8c77-495a-a5b4-a4a71848f773" show="key-title">[SW-BRK-3: Debounce pedal input](../software/brake-sw.md#debounce-pedal-input)</tyr-ref> requires.
```

`tyr ref ITEM SW-BRK-3` turns the item's mention of `SW-BRK-3` into such a reference, and
`tyr ref FILE SW-BRK-1 SW-BRK-2 --list` lists items in a document; `--query` and
`--columns` write the [queries and tables](#references-in-text) below; `--after HEADING`
places a new list or table at the end of that heading's section. Elsewhere in a text, write
a list or table as its tags (`tyr set ITEM --replace`, `tyr doc FILE --replace`) and
`tyr check --fix` writes its content where it stands. `tyr ref FROM SW-BRK-3
--remove` takes the references to `SW-BRK-3` out again (a mention keeps its text, a list
entry goes, a list left empty too; a target no item has is given by the id the reference
writes; with `--line N` only from the list or table on line N,
which `tyr doc FILE --outline` gives), and `tyr ref FILE --remove --line N` removes that
list or table. Or write it with the
target alone, by id, key or short id (`<tyr-ref target="SW-BRK-3"/>`):
`tyr check --fix` writes the target's id and the text. The text is tyr's: the target's key
(else its short id), with `show="key-title"` also its title. In a Markdown file it is a link
to where the target is written, relative to the file: with the anchor of the target's first
heading, or `#L12` (the line of its opening tag) for an item in a source file. Code hosts
drop the unknown tag and keep the link, so keep a reference on one line, inside a
paragraph. In a source comment the text is plain (`SW-BRK-3`). Add `project="…"` for an
item of an [external project](#several-projects); it is linked when the model gives the
project's `path`. Anchors are named as GitHub names them; set `anchors: gitlab` on the
markdown file type for GitLab's (runs of `-` made one).

Keys typed as plain text are not kept current. With `plain_keys: warn` in the model,
`tyr check` warns (`plain-key`) about each key of this project's items written as a word of
its own in an item's text or a document's prose (not in code, links, headings or tags, nor
an item's own key, an obsolete item's key or a key in an obsolete item; nor a word in a
path, address, HTML or front matter), naming the `tyr ref` that makes it a reference; with
`plain_keys: fix`, `tyr check --fix` writes them all as references, and records again the
fingerprint of each reviewed link to an item whose text it changed that was current
before, also in files outside the PATHs given (ADR 0018).

A `<tyr-list>` holds references whose items are shown as a list:

```markdown
<tyr-list>

- <tyr-ref target="SW-BRK-1" show="key-title"/>
- <tyr-ref target="SW-BRK-2" show="key-title"/>

</tyr-list>
```

A `<tyr-query>` in a list adds the items a [query](#queries) finds, after and among the
list's references in file order: `q` is the query as `tyr list -q` takes it, `sort="key"`
orders them by key (numbers as numbers; else by file and line), `limit="N"` keeps the
first N, `project="…"` queries an external project and `show` says how they read
(`key-title` by default). Obsolete items are left out unless the query uses `obsolete`.
`tyr check --fix` writes the items between the tags, one per line, so that the code host
shows them and a change shows in the diff:

```markdown
<tyr-list>

<tyr-query q='has(fields.status) && status != "approved"' sort="key">

- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)
- [SYS-BRK-2: Brake light](system/brake.md#brake-light)

</tyr-query>

</tyr-list>
```

In a source comment the items are plain lines (`- SYS-BRK-2`) with the comment's prefix.
`tyr check` warns when the text is not what the query finds now (`stale-query`), and
reports a query that fails as an error (`invalid-query`). With `write_results: false` in
the model, or on the file type (which wins), the text stays empty and tyr shows the items
only in its own views. The text is left out of the item's fingerprint; the query itself
counts.

A `<tyr-table columns="…">` shows the items its references name and its queries find, in
file order, one row each, with the columns it names: those `tyr list --select` takes
(`key`, the key or else the short id; `title`, `type`, `file`, `links`, …) and the model's
fields. References and queries in a table hold no text; `tyr check --fix` writes the rows
after them. In a Markdown file they are a pipe table, the key a link to the item:

```markdown
<tyr-table columns="key, title, asil">
<tyr-query q='type == "sys_req"' sort="key"/>

| Key                                               | Title                | Asil |
| ------------------------------------------------- | -------------------- | ---- |
| [SYS-BRK-1](system/brake.md#brake-on-pedal-press) | Brake on pedal press | D    |
| [SYS-BRK-2](system/brake.md#brake-light)          | Brake light          | B    |

</tyr-table>
```

In a source comment they are plain ASCII: a grid, columns two spaces apart, when it fits
the file type's `line_width` (100 when it has none), else one record per row, the values
aligned and wrapped, `---` between records. In a documentation comment (`///`, `//!`,
`/**`, `/*!`) the rows go in a text fence, so that rustdoc and Doxygen show them as
written; the comment style decides, and other comments get no fence:

```rust
/// <tyr-table columns="key, title, status">
/// <tyr-query q='type == "sys_req"'/>
///
/// ```text
/// Key        Title                 Status
/// ---------  --------------------  --------
/// SYS-BRK-1  Brake on pedal press  approved
/// SYS-BRK-2  Brake light           review
/// ```
///
/// </tyr-table>
```

For C and C++ documented with Doxygen, prefer `///` comments: Doxygen renders their
Markdown, the fence included.

```rust
/// Key:    SYS-BRK-1
/// Title:  Brake on pedal press
/// Status: approved
/// ---
/// Key:    SYS-BRK-2
```

`tyr check` warns when the rows are not as tyr writes them now (`stale-table`), and
`write_results` keeps them out of files as it does a query's items. The rows are left out
of the item's fingerprint; the columns and children count.

`tyr check` reports a reference to an item that does not exist (`dangling-ref`), and warns
about one whose text is empty or out of date (the target's key, title, file, anchor or
line changed) or that names its target by key or short id (`stale-ref`), about one to an
obsolete item (`ref-to-obsolete`), and about one in an `xml tyr` block or over several
lines, where it does not render (`misplaced-ref`). `tyr check --fix` rewrites stale
references and leaves every other byte alone. A reference is not a link: it counts for no
coverage rule, and its text is left out of the item's fingerprint, so a reviewed link to
the item does not become suspect when the reference's target changes. A file with
references or lists is a document even without items: `tyr doc` lists it and `tyr check`
checks it.

`tyr show` lists an item's references (`ref →`), those that name it (`ref ←`) and the
queries that find it (`query ←`), and its rendered text shows each reference as its
target's label as it is now and each query as the items it finds. `tyr doc FILE` shows
the items a list names and its queries find where the list stands, with a dashed bar `╎` and where each
is held, by the list's `layout="…"` or else the document's, and a table's rows as they are
now; `tyr doc --containing ITEM`
also lists the documents that only refer to ITEM.

### Referring to items

Commands accept, in this order: a full id, the value of a **unique** field (a requirement
key such as `SW-BRK-1`), or a unique id prefix (`8b8e724f`). Displayed short ids are the
shortest unique prefix, at least 8 characters. An item of
[another project](#several-projects) is found the same way; `PROJECT:REF` names its
project when several match.

## The model: `tyr-model.yaml`

tyr walks up from the current directory to the first `tyr-model.yaml` (or
`.tyr-model.yaml`, or a `tyr-index.yaml` naming one below, see below). The model's
directory is the project root: everything below it is scanned, except hidden files, paths
in `.gitignore` and `.tyrignore` files, and subdirectories that contain their own model (a
separate project). Only files whose extension belongs to a file type an item type may live
in are read (every file type when some item type lists no `files`); a `<tyr-item>` in any
other file is ignored, without a word. To have such files read, add their extension to a
file type (`files:`, below), or list the file type in the item type's `files`.
`tyr check --unscanned` names the files tyr skipped that hold a `<tyr-item` (hidden and
ignored paths are never searched), also behind a symbolic link (which tyr does not follow)
to a file or directory outside the project, and in a subdirectory skipped as a nested
project whose model does not load. A file or a directory tyr cannot read is an
`unreadable` error of `tyr check`, so that no item goes missing without a word; an ignore
file's line that is not a pattern is a warning. A file that is not UTF-8 is skipped with a
`not-utf8` warning at its first bad byte, an error when it holds `<tyr-` (its items are not
read; save it as UTF-8). A code fence or a string literal of several lines that is never
closed hides the items after it: an `unclosed-code` error at its opener.

When the project lies in a sub-directory of the repository, a `tyr-index.yaml` at the
repository's top names it, so that tyr, `tyr tui`, `tyr webui` and `tyr mcp` started there,
or anywhere below with no nearer model, open it as `tyr -C software/reqs` would
(`tyr init --index software/reqs` writes it, and a starter model there if it has none):

```yaml
projects:
  - software/reqs
```

The path is relative, below the index (no `..`, no absolute path, no symbolic link out),
and holds a model; one project for now. Walking up, a directory's model file wins over its
index, and a directory holds one or the other, not both. Path arguments are looked up under
the project root, then where tyr was started; output paths stay relative to the project
root, and `tyr info` names the index ("via tyr-index.yaml (DIR)"). Restart tyr after
editing the index. Where tyr finds no model, its error names projects it finds up to three
directories below, with the `tyr -C` and `tyr init --index` commands for them.

`tyr model --schema` prints the JSON Schema of this file, with a description of every key:
the reference an editor or an assistant can read in one go. `tyr model --replace OLD --with NEW`
changes the file as text, keeping its comments, and writes it only when the result is a
valid model; otherwise it lists every problem and changes nothing. `tyr model --from FILE|-`
applies several such replacements, a JSON list of `{"replace": …, "with": …}`, all or nothing.

```yaml
name: Brake controller
version: 1
# Also optional: `id` and `externals` (see Several projects below), `description`, `author`.
vcs: git              # optional: git or none (default); `tyr impact`, `tyr log` and `tyr diff` need git
write_results: true   # optional: tyr check --fix writes what a <tyr-query> finds and a <tyr-table>'s rows (default true)
line_width: 100       # optional: the default line_width of every file type that sets none
link_text: true       # optional: each link carries its target's key between its tags (default false)
plain_keys: fix       # optional: warn | fix: keys typed as plain text in texts (see References in text)
autolinks:            # optional: mentions of other tools' items shown as links (see Autolinks)
  - name: tracker
    match: 'BUG-(\d+)'
    url: https://issues.example.com/browse/BUG-$1
display:              # optional: how views show field names and enum and bool values (see Names in plain words)
  names: sentence     # sentence (default) | title | lower | off
  values: off         # off (default) | sentence | title | lower
  words: [ASIL, EU]   # spelled so wherever they appear (ID and URL are built in)

# File types. Every built-in format has a built-in file type of the same name (see the
# table above). List one here only to change a built-in one (same name; unlisted keys are
# inherited) or to add a new one (new name) with a built-in `syntax` or declared `comments`.
# An extension listed here is taken from a built-in file type not listed here.
files:
  - name: cpp
    syntax: cpp
    extensions: [.cpp, .cc, .h, .cu]
    comment: "///"        # comment style of new items (optional; see above)
  - name: vhdl            # a language tyr does not know: declare its comments
    extensions: [.vhd]
    comments:
      line: ["--"]        # line comment markers; the first is the default for new items
      block: [["/*", "*/"]]   # optional [open, close] pairs
      strings: ['"']      # optional quote characters ('"', "'", '"""') of string literals
  - name: markdown
    tags: hidden         # markdown only: plain tags instead of `xml tyr` blocks (fenced, the default)
    line_width: 100      # any file type: wrap longer opening tags (see "Long opening tags"), fit tables
    write_results: false # any file type: overrides the model's write_results for these files
    anchors: gitlab      # markdown only: heading anchors in reference links (github, the default)

# Reusable field types.
field_types:
  - name: asil
    type: enum
    values: [QM, A, B, C, D]
  - name: status
    type: enum
    values: [draft, in_review, approved]
    display: sentence    # optional, enum and bool: how its values read (wins over display.values)
    labels: {in_review: Under review}   # optional: the exact text shown for some values
  - name: priority
    type: int            # int and float take optional min and max
    min: 1
    max: 5
  - name: sw_key
    type: pattern        # the value must match the whole regex
    regex: 'SW-[A-Z]+-\d+'

items:
  - name: sw_req
    files: [markdown]                     # file types it may live in (default: any)
    paths: [requirements/software/**]     # optional globs, relative to the model file
    template: templates/sw_req.md.j2      # optional, relative to the model file
    title: {regex: '^Summary:\s*(.+)$'}   # optional: where titles come from (see below)
    required_words: [shall, should, must] # optional: `tyr check --strict` wants one in the text
    forbidden_words: [easily, quickly, as appropriate] # optional: --strict refuses them
    required_paragraphs: ["Acceptance:"]  # optional: --strict wants a paragraph starting so
    one_requirement: true                 # optional: --strict wants one sentence with a required word
                                          # (`tyr model` shows each type's rules; check --strict
                                          #  notes the types with none)
    fields:
      - name: key
        type: sw_key
        required: true                    # default false; an empty or blank value is none
        unique: true                      # no two items share a value; usable as a reference
        show: true                        # `tyr create` writes it as a visible <tyr-field>
      - name: asil
        type: asil
      - name: status
        type: {type: enum, values: [draft, approved]}
        suspect: false                    # left out of review fingerprints (see "Reviewed links")
      - name: latency_ms
        type: {type: float, min: 0}       # one-off type, defined inline
        label: "Latency (ms)"             # optional: the text views show for the name
      - name: notes
        type: string                      # string, int, float, bool or url need no definition
      - name: standard
        type: url                         # a link: title <https://…> (see "Links" below)
      - name: market
        type: {type: enum, values: [eu, uk, us]}
        multiple: true                    # several values: market="eu, uk" (see below)
      - name: rationale
        type: markdown                    # several lines, formatted; or text (see "Several lines")
        autolinks: [tracker]              # optional: the autolinks shown here ([] for none)
      - name: sequence
        type: int
      - name: ref                         # computed, never written (see "Derived fields")
        derive: 'BRK-{doc.domain}-{pad(sequence, 3)}'
        unique: true
  - name: sys_req
    files: [markdown]
  - name: test
    files: [cpp, py, rust]

links:
  - name: refines
    from: sw_req           # one type or a list; omitted means any
    to: sys_req
    direction: up          # the target is upstream of the source (default); or `down`
    require_outgoing: true # every sw_req needs at least one outgoing refines link
    review: true           # links record their target as reviewed (see "Reviewed links")
  - name: verifies
    from: test
    to: [sw_req, sys_req]
    require_incoming: true # every sw_req and sys_req needs at least one incoming verifies link
                           # `warn`: a warning instead of an error, while a level is written
                           # {any_of: [verifies, inspects], severity: warn}: either link will do
  - name: relates          # no from/to: allowed between any two items
    direction: down

layouts:                   # optional: how the Document perspective (2) shows items
  - name: sw-spec
    paths: [requirements/software/**]  # the default for documents here
    items:                 # by item type; "*" for any other type
      sw_req:
        left: [key]        # left margin, first line
        right: [status]    # right edge, first line
        before: []         # a line above the item's text
        after: [priority]  # a line below it
```

**Coverage.** Several rules may share a link name, and a `require_*` requirement counts a
link of its name under any of them; it applies to the items of its own rule (`to` for
`require_incoming`, `from` for `require_outgoing`). With `any_of`, links of other names
count too (ADR 0012). An item type may not be called `any`: coverage says `any` for a
rule over every type.

**Several values.** A field with `multiple: true` holds several values of its type, written
separated by commas: `market="eu, uk"`. Only `enum`, `pattern` and `string` fields can be
multiple, and not a `unique` one (ADR 0014). Values are kept without duplicates in one order
(the enum's, otherwise sorted), so reordering them changes nothing, not even a review
fingerprint. `tyr set ITEM market=eu,uk` gives all the values, `market+=us` adds one and
`market-=eu` removes one; adding a value it has, or removing one it lacks, changes nothing.
In JSON the value is a list (`["eu", "uk"]`), and so it is in [queries](#queries).
`tyr list -f market=uk` finds the items whose list holds `uk`, `-f market=eu,uk` those that
hold both; `--group-by market` counts an item once for each of its values. In the TUI a
multiple enum field is set with a checklist: space ticks a value, enter sets them.

**Derived fields.** A field with `derive:` is computed from the item's other fields and
its document's, never written in a file (ADR 0026). Its template is text with `{…}` holes,
each a [query](#queries) expression: `{sequence}` reads a field, `{doc.domain}` one of the
document's fields (or `name`, `key`, `dir`, `title`), `{pad(sequence, 3)}` adds zeros on
the left (`007`), and `{weight * 2 + margin}` computes. An item's `id`, `type`, `file`,
`line` and `title` and its other derived fields can be read too; `{{` and `}}` write
braces. A template that is one hole keeps the hole's type, so `derive: '{weight * 2}'`
gives a number; any other gives text. A hole that reads a `float` field or writes a
decimal (`0.5`) computes in decimals; otherwise whole numbers are kept, and `7 / 2` is
`3`. A `type:`, optional, checks the value; `unique: true` makes a derived key. Documents'
fields can be derived as well, from the document's own:

```yaml
documents:
  fields:
    - {name: domain, type: string}
    - {name: code, derive: 'D-{domain}'}
```

Derived values are computed once each time tyr reads the project (`tyr info` shows how
long it took) and read wherever a field is: queries (`ref.startsWith("BRK-")`), `list
--select`, layouts and tables. An item that lacks a value its template reads has none
itself. `tyr show` marks them `ref = BRK-CHS-007`, where a written field reads `name:`,
and its JSON names them under `derived`. `tyr set` refuses them, naming what to set
instead, and `tyr check` reports one written in a file (`written-derived-field`; `tyr check
--fix` removes it) and one that cannot be computed (`derive-failed`, such as a division by
zero). They are not part of review fingerprints: a change to a document's `domain` changes
every key derived from it, but makes no link suspect.

**Several lines.** A field of type `text` holds plain text of several lines, one of type
`markdown` formatted text, such as a rationale with a list (ADR 0027). Neither can be
`unique`, `multiple`, a document's field, or placed `left` or `right` in a layout. `tyr set
ITEM rationale=@why.md` reads the value from a file, `rationale=@-` from standard input; over
MCP and in JSON the value holds its line breaks (`\n`). In a Markdown file, a `markdown`
value is written between two tag blocks, below the item's text, so that code hosts render it:

````markdown
```xml tyr
<tyr-field name="rationale">
```

Follow the **actuator**:

- drivers behind react

```xml tyr
</tyr-field>
<tyr-field name="key">SW-BRK-2</tyr-field>
</tyr-item>
```
````

A `text` value, and either kind in a source comment, is written inside the tag, line by
line. A heading in a Markdown value would read as a heading of the document, so `tyr check`
warns about it (`heading-in-field`): use bold text instead. `tyr show` prints the value as
a block under its name, as the Document perspective does under the item's text when a
layout places it `before` or `after`; a table cell holds its first 80 characters.

**Links.** A field of type `url` points to a web page, such as the standard an item follows.
Write it as `title <address>`, as a Markdown link `[title](address)`, or as the address
alone:

```xml
<tyr-field name="standard">ISO 26262 functional safety <https://en.wikipedia.org/wiki/ISO_26262></tyr-field>
```

Only `http://` and `https://` addresses are accepted. `tyr show` prints `title <address>`,
`--format json` gives `{"title": …, "url": …}`, and queries reach both parts
(`standard.url.contains("iso")`). The TUI shows only the underlined title (the address
when there is no title) and opens the address in your browser with `u` or a click: `$TYR_BROWSER` or `$BROWSER` when set, else `xdg-open`
(Linux), `open` (macOS) or the system's URL handler (Windows).

**Titles.** `title:` on an item type or a file type takes titles from a regex over the
item's text (multi-line mode; group `title`, else the first group) or, on item types, from
a field: `title: {regex: '@brief\s+(.+)'}`, `title: {field: name}`. The item type's
setting wins; when it finds nothing, the first heading is used, else the first line (in a
comment, the first sentence, which may wrap over lines).

**Layouts.** The document view (the Document perspective of the terminal and web UIs, and
`tyr show --use-layout`) shows a file as a document, each item with its own heading and with
the fields beside it that its layout names, and no others: the item type only where a
layout names `type` (`right: [type, status]` puts it at the right edge, clear of the
heading). A document names its layout with a `<tyr-doc>` tag, in a
block of its own outside every item:

````markdown
```xml tyr
<tyr-doc tyr-layout="sw-spec"/>
```
````

Besides the item type's fields, a layout may name the built-in `key` (the item's key, else
its short id), `id`, `type`, `file` and `line`. Without a tag, the first layout whose
`paths` match the file applies, else a built-in one: the item's key on the left and its status on the right. An item with nothing
in the left margin shows its short id there, unless its layout shows the id elsewhere. `tyr check` reports a layout the
model does not define (`unknown-layout`) and a misplaced tag (`misplaced-doc-tag`).

**Documents.** Every document (a file with items, references, lists or a `<tyr-doc>` tag) is
an item of the built-in type `tyr-doc`: its `key` is its path in the project, `name` its file
name and `dir` its directory. The model gives documents fields of their own under
`documents:`, declared as an item type's are; `paths` limits the documents whose required
fields are checked:

```yaml
documents:
  fields:
    - {name: owner, type: string, required: true}
    - {name: doc_status, type: {type: enum, values: [draft, released]}}
  paths: ["requirements/**"]
```

A document's fields are attributes of its `<tyr-doc>` tag, beside `tyr-layout` (names that
start with `tyr-` are tyr's own, so they never meet a field), and the tag may give the
document an `id` (a UUID); without one, a document is known by its path:

````markdown
```xml tyr
<tyr-doc tyr-layout="sw-spec" owner="ana" doc_status="draft"/>
```
````

`tyr set requirements/system/brake.md owner=ana` sets them (and writes the tag below the
first heading, or in a source file in a comment at its top). In Markdown the tag follows
the `tags` style as item tags do: in a block of its own, or plain with `tags: hidden`. `tyr list --type tyr-doc` lists
documents (with `--select key,owner`, `--field`, a query and `--count` as for items), a
query of items sees each item's document as `doc` (`tyr list -q 'doc.owner == "ana"'`),
`tyr show` names the document with its fields, and `tyr doc` shows them. Documents are not
link targets, and coverage does not count them. Item types, link types and fields may not
be named `tyr-…`, and `doc`, `parent` and `children` are reserved field names.

**Reviewed links.** Safety standards want a trace link reviewed again when the item it
points to changes. This is opt-in per link type: `review: true` turns it on, and without
it nothing is checked, shown or written. A link of a reviewed type records its target as
reviewed, with a fingerprint of the target's text and fields:

```xml
<tyr-link type="refines" target="7712bd70-…" reviewed="v2:sha256:ddcaac33df16733a"/>
```

Reformatting does not change the fingerprint, and a field with `suspect: false` (a
status, say) is left out of it, so approving an item does not flag everything below it;
a change of the target's item type does change it. The fingerprint starts with the
version of its calculation (`v2:`): one written by an earlier tyr (`sha256:…` alone, which
did not count the item type) is still compared as it was made. If it still matches, the
link stays reviewed and `tyr check` warns `old-fingerprint`; `tyr check --fix` writes it
in the current form. If it no longer matches, the link is suspect as any other.
`tyr check` warns about a link whose target changed since (`suspect-link`) and one without
a fingerprint (`unreviewed-link`); `--strict` makes CI fail on them. `tyr show`, `tyr
trace` and the TUI mark such links `(suspect)` and `(unreviewed)`. A link the model does
not allow, or one to an obsolete item, gets neither: `check` reports it on its own, and
`tyr review` leaves it out (`not reviewed:`), since it is to be removed or retargeted. `tyr link` and `tyr
create` write the fingerprint, except to an obsolete item (`tyr link --unreviewed` does not: for a link brought in from
another tool where it needed a review, which then shows as unreviewed); after reviewing,
`tyr review ITEM` (or `space` in the TUI)
writes the current one, and `tyr review` alone lists what needs review: with version
control, each suspect link with the commit it was reviewed against, and the `tyr diff
TARGET --base COMMIT` that shows what changed since (in JSON, `history` says whether the
target's history can be read at all). A link an external project writes to an item here
is reviewed there; the list ends with a line per such project, ``1 link from ID waits for
review there (`tyr --project ID review --list`)`` (`elsewhere` in JSON), also in a project
that reviews no link type of its own. There nothing else can wait for review: the list
says so and how to turn review on (`note` in JSON), and `--strict` passes, while marking
links reviewed, and `--link`, are refused. The TUI's
[Review perspective](#terminal-ui) (`5`) goes through them one link at a time, each beside
that diff. `check --fix` never writes one: a fingerprint says that someone looked. To
adopt it in a project:

1. add `review: true` to the link types to review (and `suspect: false` to fields that
   should not count); `tyr check` now lists every such link as unreviewed;
2. run `tyr review .` once to record the targets as they are, and commit.

Field names `id`, `type`, `file`, `line`, `title`, `data`, `fields`, `links` and `obsolete` are
reserved, and a field name cannot end in `-` (`NAME-=VALUE` removes a value). A field named
`key` must be `unique`: it is then the item's key, ahead of any other unique field.
YAML 1.2 booleans are used, so `yes`, `no` and `on` in enum values stay strings.

### Autolinks

Requirements mention items other tools keep: a bug in the issue tracker, a wiki page. The
model's `autolinks:` shows such mentions as links where tyr renders text, without changing
the files (ADR 0031):

```yaml
autolinks:
  - name: tracker
    match: 'BUG-(\d+)'                              # a regular expression (Rust syntax)
    url: https://issues.example.com/browse/BUG-$1   # $1 ${1} $name ${name}; $0 the match; $$ a dollar
    text: 'Bug $1'                                  # optional: what the link shows (default: the match)
```

A group's value is percent-encoded in the address. The address must start, written out,
with `https://` or `http://` and a host, before any group, and hold no blank, quote,
bracket or backslash of its own; `tyr model` refuses a rule that breaks this, whose
expression matches empty text, or that names a group the expression lacks (`$1a` names the
group `1a`: write `${1}a`).

Where links appear: an item's text, its `markdown` fields and a document's prose, rendered
(the TUI's text pane, Document and reader, `tyr show` on a terminal or with `--rendered`
and the items' text in `tyr doc FILE`, the web UI's reading views). A mention in code, a link, an address, HTML or a tyr
tag, one that starts or ends inside a word (a hyphen between letters or digits joins one:
`12-BUG-3` and `BUG-3-V2` hold no `BUG-3`), and one that names an item tyr knows (a key or
another unique field's value, an id or a short id, also an external project's) or lies
inside one, in its run of letters, digits, `-` and `_` (`REF-24` in `SW-REF-24`), stay as
written; a longer match that holds a
key as a part (`157-TC-12`) is still a link. An item type or a `text` or `markdown` field picks rules with `autolinks:
[tracker, wiki]` (in order of precedence where two match at the same place) or none with
`[]`; without a list every rule applies to texts and `markdown` fields, none to `text`
fields; one-line fields take none; a `text` field shows the rule's `text`. An external
project's items show with its own rules in the TUI and `tyr show`, as written in the web UI.
`--plain`, JSON, MCP, diffs and `check` see the text as written. In the TUI `u` offers the
focused item's autolinks; in `tyr show` and the web UI they are clicked (the web UI opens
a new tab).

### Names in plain words

Field names such as `latency_ms`, `latencyMs` or `latency-ms` read "Latency ms" where tyr
shows them to be read, and with `display: {values: sentence}` an enum value `in_review`
reads "In review" (ADR 0037). Only what is shown changes: files, JSON, MCP results,
queries, `tyr set` and completion keep names and values as written.

- **Styles**: `sentence` ("Latency ms"), `title` ("Latency Ms"), `lower` ("latency ms") or
  `off`. Names default to `sentence`, values to `off`; a field type's `display:` sets its
  values' style, its `labels:` the exact text of some values (a bool type's too: `{true:
  "Yes", false: "No"}`), a field's `label:` the exact text of its name.
- **Decoding**: names split at `_`, `-` and changes of case (`parseHTTPResponse` →
  "Parse HTTP response"), digits staying with their word (`sw_req2` → "Sw req2"); all
  capitals in several words read as lower case (`SNAKE_CASE` → "Snake case"); an all-caps
  word of two letters or more in mixed input, a `words` entry and the built-in `ID` and
  `URL` keep their spelling; a single letter after the first word is a capital (`plan_b`
  → "Plan B"). Text that is readable already stays as written: one with a space or another
  character (`brake pedal`, `B(D)`), one all-caps word or digits (`QM`, `ISO26262`), and
  names starting with `tyr-`.
- **Where**: `tyr show` and `tyr doc` rendered (on a terminal or with `--rendered`), the
  TUI with text rendered (`v` shows names and values as written), and the web UI's
  reading views, with the written text as a tooltip. A `<tyr-table>`'s headings follow the
  names' style in the file too once the model sets `display.names` or `display.words`
  (before, they stay as tyr wrote them: `short_id` "Short id"); its cells stay as written. Item and link type names, diffs
  (the change made to the file), `--plain`, piped output and JSON show them as written.
- **Choosing**: the TUI's pickers (Space s, the create wizards, `f`, Search's `z c` and the
  query builder) and the web UI's forms, Search's columns menu and query builder show
  names and values in plain words with the written text faint beside one that reads
  otherwise; typing finds either, and what is written to the file and every query keep the
  written value. In the TUI, `v` shows the written text only.
- Two values of a type, or two fields of an item type, that would read the same are a
  model error: give one a label. Without `display.names` and `display.words` such fields
  show their names as written instead, so that an older model still loads.

## Commands

`tyr --help` lists the commands under the same headings as below, and
`tyr <command> --help` tells everything about one; in the TUI, `?` shows its keys. Each
entry starts with the command's summary from the help.

**Start**

| Command | Does |
|---|---|
| `tyr init [--id ID] [--force] [--index PATH]` | Create a starter tyr-model.yaml here. Commented, with `vcs: git` when the directory is in a git repository; the project id is `--id` or made from the directory's name. `--force` overwrites an existing model file. `--index PATH` writes a [tyr-index.yaml](#the-model-tyr-modelyaml) here instead, which opens the project in PATH, a directory below, with a starter model there when it has none (`--force` then overwrites the index); init beside an index, and `--index` inside a project, are refused. |
| `tyr config [--init]` | Show your tyr-config.yml and the settings in use: where it is, the editor tyr uses, and whether the TUI starts with the mouse on. `--init` writes a commented one. |
| `tyr completions SHELL` | Print a shell script for tab completion. See [Tab completion](#tab-completion). |

**Find and read**

| Command | Does |
|---|---|
| `tyr list [-q QUERY] [-t TYPE]… [-f NAME[=VALUE]]… [--linked-to ITEM] [--full] [--select NAME,…] [--count] [--group-by FIELD,…] [--limit N] [--offset N] [-s WORDS] [--sort [-]NAME,…] [--obsolete] [--project ID] [--tui] [--readonly] [--no-mouse] [PATH]…` | List items, by path, query or field. PATHs, flags and query are combined with AND. `-f NAME=` lists the items without the field. `-s WORDS` (`--search`) keeps the items whose title, key or text holds every word, in any case, those with every word in the title or key first. `--sort` orders the matches by properties or fields, `-NAME` descending (`--sort=-asil,key`; see [Queries](#queries)). With `--format json`, `--full` adds each item's fields, text and outgoing links. `--select`, `--count`, `--group-by`, `--limit` and `--offset` answer with less than whole items (see [Queries](#queries)). Obsolete items are left out unless `--obsolete` is given or the query uses `obsolete`. `--project ID` lists an external project's items instead. `-t tyr-doc` lists the [documents](#the-model-tyr-modelyaml) instead, with their fields. `--tui` opens the terminal UI with the tree filtered the same way: the query, `-t`, `-f` and `--linked-to` become one query shown in the header (a url field's value cannot be compared in a query), the paths limit the tree. |
| `tyr show ITEM\|PATH… [--plain\|--rendered] [--use-layout] [--tui] [--readonly] [--no-mouse]` | Show items: fields, text, and links upstream and downstream (with where each linked item is), and [references](#references-in-text) both ways. Several items are shown in the order given, each headed by a rule naming it (with `--format json`: `{"items": […]}`); a file or directory stands for its items, in the order they are written. On a terminal the text is rendered as in the TUI (headings, lists, tables, clickable links; field names and values [in plain words](#names-in-plain-words)), and when piped it is shown exactly as written; `--plain` and `--rendered` choose. `--use-layout` shows each item as the TUI's document view does, by its file's [layout](#the-model-tyr-modelyaml): only the fields the layout names, in the margin and on the lines before and after the text, under a line naming each file and its layout; no links and no text outside items (`tyr show requirements/software --use-layout` reads a specification's requirements). `--tui` opens one item in the terminal UI instead. |
| `tyr doc [PATH\|--containing ITEM…] [--tree] [--all] [--outline] [--item-text] [--plain\|--rendered] [--replace OLD --with NEW [--line N]] [--add TEXT [--before\|--after ITEM]] [--move HEADING [--before\|--after ITEM\|HEADING] [--to FILE]] [--from FILE] [--tui] [--readonly] [--no-mouse]` | List documents, or show one by its layout. For a directory (or a pattern; without PATH the whole project): every document below it (a file with items, [references, lists](#references-in-text) or a `<tyr-doc>` tag), with how many items each holds (obsolete ones named), its references and lists, and the totals; `--tree` shows them as a tree of their directories, and `--all` adds every other Markdown file of the project ("no items yet" where an item type may be, whose text `tyr create TYPE FILE --prose TEXT` makes items of; "no items" where none may). For a file: its items as `tyr show FILE --use-layout` shows them, without headings and prose (a last line names `--outline`); any Markdown file of the project without items shows its prose, rendered on a terminal as `tyr show` renders text (as written when piped or with `--plain`; `--outline` numbers its lines), and the command that makes an item of it where an item type may be; another file without items is refused, saying why. `--containing ITEM` (repeatable) lists the documents holding those items instead. `--outline` gives a file's prose and its items' keys and titles, and `--item-text` adds the items' text (and in JSON their ids and, as `placed`, the values their layout places). `--replace OLD --with NEW` changes the prose outside items (`--line N`: the place on or after line N, where the text stands several times), and `--add TEXT` adds a heading or paragraph at the end (creating the file) or `--before`/`--after` an item. `--move HEADING` moves a section (the heading up to the next heading of the same or a higher level, with its items) `--before`/`--after` an item or heading, in this file or in `--to FILE` (created if missing, the section at its end without `--before`/`--after`); the items keep their ids and fingerprints. `--from FILE` applies a JSON list of such edits, all or nothing. `--tui` opens the terminal UI in its Document perspective: at ITEM's document with ITEM focused, at a FILE, or at the first document of a directory or the project. |
| `tyr trace ITEM [--up\|--down] [--depth N] [--link TYPE]… [--obsolete] [--tui] [--readonly] [--no-mouse]` | Show the tree upstream and downstream of an item (obsolete ones only with `--obsolete`). Links are grouped and marked as in `tyr show`: → written in this item, ← in the other, broken links shown as `(missing)`. `--tui` opens the terminal UI on the item, the upstream or downstream list selected with `--up` or `--down` (not with `--depth` or `--link`). |
| `tyr tui [ITEM \| PATH…] [-q QUERY] [--id ITEM] [--readonly] [--no-mouse] [--mcp [--mcp-readonly\|--mcp-files] [--port N]]` | Browse and edit items in a terminal UI. With an item: started on it. With paths: the tree limited to them (`--id ITEM` names an item together with paths). `-q` filters the tree; `--readonly` changes no file; `--no-mouse` leaves the mouse to the terminal. `--mcp` also serves MCP over HTTP for an agent (`P` shows its address and token). Standard input and output must be a terminal. See [Terminal UI](#terminal-ui). |
| `tyr webui [ITEM] [--port N] [--host ADDR] [--allowed-host HOST]… [--no-open] [--readonly] [--mcp [--write-externals] [--mcp-readonly\|--mcp-files]]` | Open the web UI: browse, review and edit in your browser. Serves the project on 127.0.0.1 and opens the browser logged in, on ITEM when given; `--no-open` prints the address instead. `--mcp` also serves MCP over HTTP at `/mcp` with its own token. See [Web UI](#web-ui). |
| `tyr point [ITEM] [--file PATH [--line N]] [--perspective NAME] [--targets JSON] [--message TEXT] [--project ID] [--status REQUEST] [--withdraw REQUEST]` | Point the user at places to look at, in every open UI (the web UI and the terminal UI started as `tyr tui --mcp`), with a message in Markdown: for an assistant showing what it did. `--targets` lists several places in order, of the kinds item, document, perspective, link (one to review), change (an item's diff) and problems (`tyr point --help` lists them). The user goes through them, keeps them for later or dismisses them, in any of the UIs: an answer in one counts in all; nothing moves without them. `--status` tells later what the user did with a request, `--withdraw` takes it back from every UI. The MCP tool is `tyr_point`. |

**Your pinned items (not the project's)**

| Command | Does |
|---|---|
| `tyr pins` | List your pins in this project and its external projects: numbered in your order, with key, type, title and place as `tyr list` shows them, and a count; a pin no longer in the project says so, with the `tyr unpin` command that takes it off. The MCP tool is `tyr_pins`. See [Pinned items](#pinned-items). |
| `tyr pin ITEM… [--at N]` | Pin items to your list in every UI: an id, key, `PROJECT:KEY`, a document's path (with `--project`, that project's) or `PROJECT:path`. New pins go last, or at `--at N` (1 the first), which also moves one already pinned. Changes no project file; works on a read-only project too. |
| `tyr unpin ITEM…\|--all` | Take items off your pinned list: by what names them, a pin no longer in the project by the key it had, or every one with `--all`. |

**Check**

| Command | Does |
|---|---|
| `tyr check [--fix] [--strict] [--require-externals] [--unscanned] [--summary] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…` | Validate items against the model. Diagnostics are `file:line:col: error[code]: KEY: message`; exit status 1 on errors, and with `--strict` on warnings too. With suspect links, a last line names the `tyr trace KEY --down` command that lists the items further down. When the project, or the PATHs given, hold no item, a `no-items` warning says so, so that `--strict` fails rather than passing over nothing. `--summary` counts them per code instead, with the first three of each and the keys of up to 20 items. `--fix` assigns ids to items without one, rewrites Markdown tags in the model's tag style, wraps long tags and rewrites stale [references](#references-in-text), the items stale queries find and the rows of stale tables, and writes self-closing tags in documentation comments paired and reviewed links' fingerprints of an older form that still match in the current form (`old-fingerprint`), and with `plain_keys: fix` writes keys typed as plain text as references. `--strict` also requires a title on every item and applies the item types' wording rules: one of `required_words` in the text, none of `forbidden_words`, a paragraph starting with each of `required_paragraphs` and, with `one_requirement`, only one sentence holding a required word (the required paragraphs, and a list right after one ending in `:`, left out), not counting code or text inside alerts such as `> [!NOTE]`; and makes warnings fail too (such as suspect and unreviewed links, missing links of `warn` rules, an unavailable external project), so that CI can gate on them. With PATHs, only problems there are reported (and fixed). `--require-externals` makes an unavailable external project an error instead of a warning. `--unscanned` also searches the files the scan skips (an extension no item type's file type reads, a symbolic link to a file or directory outside the project (not to one holding it), a nested project whose model does not load; not hidden or ignored paths, nor binary files, and only a file's first MiB) and reports each that holds `<tyr-item` as an `unscanned-tag` error, for CI. `--stamp` names the report's source in a last line (`stamp` in JSON; see [Reports that name their source](#reports-that-name-their-source)). `--tui` opens the terminal UI's Check perspective with the same paths and options (fix first: not with `--fix`). |
| `tyr coverage [--rule LINKTYPE]… [--type TYPE]… [--summary] [--strict] [--stamp] [--tui] [--readonly] [--no-mouse] [PATH]…`, `tyr cov` | Show coverage per link rule, and the items that miss it: each `require_*` rule as a sentence (`Every sw_req needs a refines link to sys_req`) with its covered and total items (`none written yet` when it has none, and no `percent` in JSON), then the items without the link, and a last line with the rules met and the items without their link, rules over no items counted apart (`no items yet`, never as met) (`--summary`: the numbers only). `--rule` keeps the rules of those link names (and those whose `any_of` lists one), `--type` the items of those types and the rules they are subject to. A rule on the item types of an external project that is not available reads `not checked` instead of a count, and items whose link goes into one are left out of the counts (`not checked: links into PROJECT (not available)`). Exit status 0 whatever the coverage (`tyr check` fails on missing links), unless `--strict`, a gate for CI: exit status 1, the report printed all the same, unless every rule shown is met in full; no rule, a rule with no items (`none written yet`, `none in scope`), an item without its link (of a `warn` rule too) and a rule `not checked` in whole or in part fail it. `--stamp` names the report's source, as `check` does. `--tui` opens the terminal UI's Check perspective showing the same coverage (`C` there switches to the problems). |
| `tyr report [--since REV \| --base REV [--head REV]] [--strict] [--summary] [--limit N] [--section SECTION]… [--field FIELD]… [--diff-marks html\|markdown] [--diff-limit N] [PATH]…` | Report a baseline's or a change's evidence in Markdown: the first line `<!-- tyr-report -->`, then the verdict, the manifest (tyr's version and build, the model's SHA-256, the commit; the stamp of `--stamp`) and each section folded (`<details>`) with its counts, or the same as JSON. Without `--base`, a baseline: every item with its key, type, title, `status` (or the fields `--field` names), place and hash (what `impact` and `expected` compare), a trace matrix per coverage rule both ways (the items each covers and is covered by) with its gaps first, and every open finding and suspect or unreviewed link with why (`none open` when there is none); `--since REV` adds the items added, changed, retired and removed since then, those affected, and the model's changes. With `--base REV` (as in `impact`; CI passes the merge base), a change against the working tree or `--head REV`: the changed items with their field and link changes and their text as a word diff (`--diff-marks markdown` writes `~~old~~ **new**`; an item changed in more than `--diff-limit` words, 300, is named with its counts and the `tyr diff` command), the items affected, the links made suspect, the check findings and coverage gaps introduced and closed (the base is checked too, read as it wrote its files and model; a finding is the same when its code, item and message without places are), the reviews done, the model's changes with the rules made weaker (those tyr detects: a rule or review turned off, a rule set to warn, met by more link names or over fewer types, a field no longer required, unique or suspect, a type or file type removed), and the external projects whose version moved with what here must answer their changes. `--summary` gives the counts only, `--limit N` at most N rows per list, `--section` only those sections. Exit status 0: `tyr check --strict` is the gate. Without `vcs: git` only the baseline without `--since`. |

**Change**

| Command | Does |
|---|---|
| `tyr create TYPE [FILE] [--title T] [--text T] [-f NAME=VALUE]… [--after\|--before ITEM] [--line N] [-l [LINKTYPE=]ITEM]… [--heading T] [--doc-title T] [--intro T] [--prose TEXT [--expected HASH]] [--edit] [--from FILE]` | Create an item from its type's template, appended to FILE (created if missing), inserted after or before ITEM (in a source file, in its comment, about the same code), or with `--line N` above the code at line N of a source FILE and above the attributes or decorators over it, joining a doc comment there after its description (the answer names that code: "above `fn name`"). Without FILE, `--after` or `--before`, the item is printed for pasting. `--text` gives the text below the title, or with a heading first (`#### Title`) the title too, at that heading's level (`-` reads standard input). A value ending in `#` takes the next free number (`-f key=SW-ARCH-#`). `--heading` writes a section heading before the item; for a new FILE, `--doc-title` and `--intro` start the document. `--edit` then opens it in your editor. `--prose TEXT` makes the item of that text of the Markdown FILE where it stands, byte for byte ([items of an existing document](#items-of-an-existing-document); `--line N` where it stands twice, `--expected HASH` its part's hash from `tyr doc FILE --outline --format json`). `--from` creates several items from a JSON list (`-`: standard input), each with its own title, text, fields and links; later ones may link to earlier ones. |
| `tyr set ITEM [NAME=VALUE…] [-f NAME=VALUE]… [--title T] [--replace OLD --with NEW] [--from FILE\|-] [--text TEXT\|-]` | Change fields of an item: NAME=VALUE, and its title or text. An empty value removes the field; a field of [several lines](#the-model-tyr-modelyaml) also takes NAME=@FILE, or NAME=@- for standard input (`@@` writes a literal `@`); a [multiple field](#the-model-tyr-modelyaml) also takes `NAME+=VALUE` to add values and `NAME-=VALUE` to remove them; `--title` and `--replace OLD --with NEW` change the words, `--from FILE\|-` applies a JSON list of such replacements (all or nothing), `--text TEXT\|-` replaces the text (in Markdown a title written as a heading stays unless TEXT starts with a heading; with `--title`, the text below the new title); the changed lines are shown. `-f NAME=VALUE` is the same as NAME=VALUE. Values are checked against the model first, and the field keeps the way it is written. ITEM may also be a document's path, to set the [document's fields](#the-model-tyr-modelyaml). All or nothing: when a later part fails, the file is put back as it was. |
| `tyr link FROM [LINKTYPE] TO [--unreviewed]` | Add a link: FROM [LINKTYPE] TO. The link is written into FROM. For a link type with `review: true` it records the target as reviewed; `--unreviewed` leaves that out, for a link brought in from another tool where it needed a review (no effect for other types, nor on an existing link). A link to an obsolete item records no fingerprint, as `tyr review` does not review one. |
| `tyr ref FROM [TO…] [--show key\|key-title] [--mention TEXT] [--list] [-q QUERY [--sort file\|key] [--limit N]] [--table] [--columns C,…] [--before\|--after ITEM\|HEADING] [--remove] [--line N]` | Refer to items in text: FROM TO…. Writes a `<tyr-ref>` into the text of FROM, an item or a Markdown document's file (its text outside items), with the reference's text as `tyr check --fix` writes it. By default TO's key (or `--mention TEXT`), where it stands once in the text as a word of its own, becomes the reference. With `--list`, the items are added to the last `<tyr-list>` in FROM, or a new one at the end of its text, where documents show them as blocks. With `--query`, a `<tyr-query>` shows the items a CEL query finds, kept up to date by `tyr check --fix`; with `--table` or `--columns`, the items and the query go into a `<tyr-table>`, a row each. A new list or table in a document goes at its end, or `--before`/`--after` an item or a heading. `--remove` takes references out again: those to TO (only in the list or table on line N with `--line N`), or that list or table whole. A reference is not a link: it counts for no coverage rule. |
| `tyr unlink FROM [LINKTYPE] TO` | Remove a link: FROM [LINKTYPE] TO. Without LINKTYPE, links of every type are removed. |
| `tyr obsolete ITEM [--undo]` | Retire an item, or bring it back. Lists the active items that still link to it. |
| `tyr delete ITEM… [--force] [--keep-text]` | Delete items that nothing else links to: samples or drafts that were never released. Several go all or nothing, in any order; refused, naming them, while other items link in, and naming the places while a reference, list or table names one (`--force` deletes anyway, leaving those dangling). `--keep-text` keeps each item's text in its place as the document's prose: only its tags, fields and links go (it turns an item made with `--prose` back into text). |
| `tyr move ITEM… (--before ITEM\|--after ITEM\|--to FILE)` | Move items next to another item or into a file: next to an item in the same file or another, or at the end of FILE (created if missing). Several keep the order given. Ids, fields, links and text stay, so links to them and review fingerprints stay current; into or out of a source file an item is written in that file's comment style; in a source file it goes after an item or at the end, not before one. Refused where the item type's files or paths forbid the destination; all or nothing; a file left empty is removed. References now out of date are reported (`tyr check --fix` rewrites them). In the TUI: `m` in the actions menu. |
| `tyr review [ITEM\|PATH…] [--link TYPE] [--to ITEM] [--list] [--no-reviewed-version] [--stamp] [--strict] [--tui] [--readonly] [--no-mouse]` | Mark links reviewed after their targets changed: writes each target's current fingerprint on the links of reviewed types (`review: true` in the model). Without ITEM\|PATH, or with `--list`, it lists the suspect and unreviewed links and changes nothing, then counts those external projects write to items here, reviewed there; with version control a suspect link names the version it was reviewed against, which `--no-reviewed-version` leaves out, reading no history; `--stamp` names a list's source, as `check` does; `--strict` makes a list a gate for CI: exit status 1 when it holds any link, to review or not reviewed (those external projects write here not counted; with no reviewed link type in the model, nothing is listed and it passes). A link the model does not allow, or one to an obsolete item, is not reviewed: it is listed under `not reviewed:`, to be removed or retargeted. `--tui` opens them in the terminal UI's Review perspective: all, or with `--list ITEM\|PATH` an item focused or the tree limited to the paths. All or nothing: when an item's links cannot be marked after another's were, every file written is put back. |
| `tyr edit ITEM` | Open an item in your editor, then check its file. |

Every write ends with what it changed in `check`'s report about the items it touched, one
line each as `check` prints it: a missing required link, a placeholder, links that turned
suspect, references out of date (`findings` in JSON). `obsolete` and `delete` look at the
items and documents around too (links either way, references to the item), `doc` edits at
the document. A new item's missing incoming link is left out: the item that links to it
may come next. The terminal UI's status line shows the first of them.

**History (needs vcs: git in the model)**

| Command | Does |
|---|---|
| `tyr log [ITEM \| PATH…] [-n N] [--depth N\|all] [--next NEXT] [-p] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--tui]` | Show the commits that changed items: for an item, newest first, and whether it has uncommitted changes; without an item, or with paths, each commit with the items it changed there, after uncommitted changes. Without an argument, also the commits that changed the model (`model  links[satisfies].review: (none) → true`) and those of the external projects, read through their own version control (an external project without `vcs:` through this project's) and marked `[PROJECT]`; a commit of a repository they share is listed once. `-p` shows under each commit what it changed, as `tyr diff` does; the options of `tyr diff` (`--only`, `--field`, `--style`, `-U`, `-w`) apply and imply it, and `--only`/`--field` leave out commits that changed nothing in those parts. It looks back `--depth` commits of the history (for an item, of those that changed its lines; default 1000, `all` to its beginning, 0 for the uncommitted changes only) and lists at most `-n` (default 20); when the history goes on, the last line says how far back it read and gives the command that continues: the same arguments with `--next`. `--tui` opens the log in the terminal UI's Log perspective. |
| `tyr diff [ITEM \| PATH…] [--base REV] [--head REV] [-c REV] [--summary] [--only PART] [--field NAME]… [--style STYLE] [-U N] [-w] [--exit-code] [--tui]` | Show what changed in items: fields, links, text. Between two versions (default: the last commit and the working tree; `-c` for one commit): fields with old and new value (a multiple field as the values gained and lost: `~ market: +uk -eu`), links added and removed, and the text with changed words marked. Without an item: every item that changed in the project or under the paths; without paths also what changed in the model, a line each, and the external projects' items that changed, marked `[PROJECT]`: their uncommitted changes, and for versions given those of a repository the project shares (another repository is named in a note; `--project ID` compares there). An external project's item named as ITEM is compared the same way, through its project's version control (an external project without `vcs:` through this project's), the versions named by revisions of that project's history (as `tyr review` gives them). `--only fields,links,text` and `--field NAME` limit it, `--style unified\|side-by-side\|words` lays the text out, `-U N` sets the context lines, `-w` ignores whitespace, `--summary` gives one row per item (field names, links, whether the text changed), `--exit-code` exits 1 when something differs, and `--tui` opens it in the terminal UI's Log perspective, the versions given selected in the log. |
| `tyr impact [--base REV] [--head REV] [--tui] [--readonly] [--no-mouse] [PATH…]` | Show changed items and the items they affect: the items added, modified or removed between two versions (default: the last commit and the working tree) and every item downstream of them, nearest first; changes in external projects count, with the items here that link to them (for versions given, those of a repository the project shares; another repository is named in a note, `--project ID` compares there). The items a change may affect. `--tui` opens the terminal UI's Impact perspective compared with `--base`, the tree limited to the paths (not with `--head`). |

**Project**

| Command | Does |
|---|---|
| `tyr info [--stamp] [PATH]…` | Show what the project holds, at a glance: the project (id, root, model file, version control), the check's result in numbers, documents per file type (with items, and with only [references](#references-in-text), lists or tables), items and links per type, suspect and unreviewed links (with `review: true`), references, lists, tables and queries with the stale and invalid ones, external projects with the links and references written into them, each coverage rule as a sentence with its numbers, and the load time per phase (model, scan, index) with the bytes scanned. `--stamp` names the report's source, as `check` does. |
| `tyr projects [--all]` | Show this project and the projects it links into, with where each was found or why it is unavailable. `tyr projects add [[ID] PATH] [--local] [--force]` and `tyr projects remove ID [--local]` record where projects are on this machine. See [Several projects](#several-projects). |

**For tools**

| Command | Does |
|---|---|
| `tyr model [--schema\|--raw] [--tui] [--readonly] [--no-mouse]` | Print the model as tyr understands it (its coverage rules as sentences, as `tyr coverage` says them), with `--schema` the JSON Schema of `tyr-model.yaml`, or with `--raw` the file as written. `--replace OLD --with NEW`, `--from FILE\|-` (a JSON list of such replacements) or `--content TEXT\|-` change the file, written only when the result is a valid model (`--check` validates without writing). `--tui` opens the terminal UI's Model perspective. |
| `tyr schema [OPERATION]` | Print the JSON Schemas of tyr's operations: what `--format json`, the MCP tools and other frontends exchange. |
| `tyr mcp [--readonly \| [--write-externals] [--files]] [--port N [--host ADDR] [--allowed-host HOST]… [--token TOKEN]]` | Serve tyr's commands as MCP tools on stdin/stdout. With `--port`, MCP over HTTP at `/mcp` behind a bearer token. See [MCP server](#mcp-server). |
| `tyr guide` | Print the guide for AI assistants working with tyr. |
| `tyr self-test [--out DIR] [--work DIR] [--cases DIR [--bless]]` | Test this tyr binary against the cases it carries. Not your project (that is `tyr check`): the binary as installed, run on tyr's validation cases (`check`, `coverage`, `info`, and `report` and `review --list` where the case expects them) with a verdict per classified use (U2–U5, U5 the reports); run it as an ordinary user; `--out DIR` also writes the report as Markdown and JSON; `--cases DIR` runs your own cases too, and `--bless` writes the expected report of a new one. See [Self-test of the installed binary](#self-test-of-the-installed-binary). |

**Paths.** `list`, `show`, `doc`, `info`, `coverage`, `check`, `review`, `tui`, `log`, `diff` and `impact` take PATHs: files or directories relative
to the current directory (`tyr list .` lists what is below it), or globs such as
`'reqs/**/*.md'`, which tyr matches itself (Windows shells do not expand them). The whole
project is always read, so links to items elsewhere resolve and count. Without PATH, a
command covers the whole project. Before version 0.2, `tyr list` took its query as a
positional argument; it is now `-q QUERY`.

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
`{"items": [...]}`; before version 0.2 it printed a bare array.

**Link type inference.** LINKTYPE can be left out of `link` and `create -l` when only one
link type is allowed between the two item types, or when exactly one of the allowed types
names those item types in its rule (so a catch-all such as `relates` does not get in the way
of `refines`).

### Reports that name their source

A report kept as evidence (a CI artifact, a baseline's record) should say which tyr, model
and commit made it. `--stamp` on `check`, `coverage`, `info` and `review --list` (`stamp`
over MCP) adds this, and changes nothing else:

```text
stamp: tyr 0.2.0 (4f2c9a1e07b3), model tyr-model.yaml sha256 3c1f0a2b4c5d, commit 9b0d7e2a1c3f (clean); external acme/regs: model tyr-model.yaml sha256 77e0c1d2a3b4, commit 5a6b7c8d9e0f (clean)
```

In JSON it is `stamp`, with the hashes whole: `tyr` (the version), `build` (the commit tyr
was built from, for the binaries of this repository's workflows; a local build has none),
`model` (`file` and the `sha256` of its bytes), with `vcs: git` `vcs` (`commit`, and
`dirty`: true when the files under the project's root differ from it, files not added
yet and nested projects included, ignored files not; `(uncommitted changes)` in text) or
the `problem` that kept git from being read (the report is made all the same), and
`externals` (each project's `id`, `model` and `vcs` or `problem`). Without `vcs:` there
is no commit, and nothing says so. A stamp holds no date: the same binary, files and commit give the same report.
`tyr --version` names the build commit too, as `tyr 0.2.0 (4f2c9a1e07b3)`.

### Self-test of the installed binary

A team that relies on tyr's reports in a safety-related project validates the tool where
it is used: `tyr self-test` runs the binary it is on the validation cases it carries
(`validation/cases`, each a small project with a fault, a near miss and the reports
expected of it), in a directory of its own outside any project, in your CI image or on
your machine. Nothing else is needed: no project, no source, no other program but git for
the change cases.

Each case is run as `check`, `coverage`, `info`, and `report` and `review --list` where
the case expects them, as separate processes with `--format json` and tyr's environment
variables cleared, so that your configuration cannot change a report (a case's `--strict`
goes to `check`, `coverage` and `review --list`, the gates, and to `report` for its
verdict); the whole JSON and
the exit status are compared with the case's, and every case runs twice and must give the
same reports twice. A case that `check --fix` fixes is also fixed on a copy, which must
leave nothing else changed. First a control case whose expected report is wrong in one
line must be found to differ in that line, or the run proves nothing and fails. Three
cases are built when it runs: 1,000 files in a tree 40 directories deep, symbolic links
(not on Windows) and paths it cannot read (not on Windows, not as root); and each change
case's history (`report-change-*`: its base committed in a new git repository, the head
laid over it, then `report --base HEAD` and `--since HEAD`). One a system cannot build
(without git, the change cases) is listed as not run, with the reason, never as passed.
Run it as an ordinary user, as the release's results were made: as root, permissions
deny nothing, so the case of paths it cannot read is not run, and `results_sha256` then
differs from the release's.

The report, Markdown (`--format json` for JSON), names tyr's version and build, the
target, the binary and its SHA-256, the system, the date, the SHA-256 of the cases, the
control's difference, each classified use (U2 structure and fields, U3 coverage, U4
suspect links, U5 reports) with its requirements, their cases and a verdict, and every
case with its title, the requirements it verifies and its verdict (the descriptions are in
`validation/cases.md`), and the known issues of its version as known when it was built
(from [docs/known-issues.md](docs/known-issues.md), which holds the current list). Its
`results_sha256` leaves out the date, duration, paths and system: two runs of one binary
give the same value. The exit status is 0 when it passed,
1 when it did not.

Your own acceptance cases, for the way your model uses tyr, run the same way with
`--cases DIR`: each directory in DIR is a case, a project (its `tyr-model.yaml` and
files) with its `expected.json`, reported apart as team cases; one that fails fails the
run. `expected.json` holds `args`, written by hand (`--strict`, `--unscanned` and
`--require-externals` for `check`, `--type T` and `--rule R` for `coverage`, and paths),
optionally `codes` (diagnostic codes its check must give), and the reports. Write a new
case's project and, if it needs them, `{"args": [...]}`; `--bless` then writes its
reports from the run, and the run does not pass: read them before committing (they are
what the case will hold tyr to), then run without `--bless`. A case that already holds
reports is never changed; an `args` entry no command of a case takes fails the case.

```sh
tyr self-test --out reports     # reports/tyr-self-test-0.2.0-x86_64-unknown-linux-musl.md, .json
tyr self-test --cases acceptance --bless
```

### Queries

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

A list can answer with less than whole items, which keeps an answer short for a script or
an assistant: `--select key,title,priority` gives only those columns (`links` gives the outgoing links
as `type KEY`, `link_ids` the same with the target's whole id, `linked_from` the incoming ones as `KEY type`, "SYS-1 satisfies", from other projects too;
`hash` is the fingerprint `tyr set --expected` takes, `end_line` where the item ends, `laid` the
values its document's layout places, as `tyr doc --item-text` gives them), `--count` only the
number, `--group-by stakeholder,priority` the number per combination of values,
`--limit N` the first N items together with how many there are in all, and `--offset N`
skips N first, so that `--offset 200 --limit 200` is the second page of 200.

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

### Templates

Templates use [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax) and
render the item's text only; tyr adds the tags, id, fields, links and comment markers.
Variables: `id`, `type`, `title`, `fields` (map of the values given), `file`, `text`
(from `tyr create --text`, else empty), and `level`: the level of the heading that started
the text (`--text "#### Title\n\n…"`), else undefined. The title keeps that level: a
template that does not use `level` gets its title heading set to it, and one that does
places it itself, for example `{{ "#" * (level or 3) }} {{ title }}` (the built-in
template, `###` without a level).

```jinja
### {{ title }}

{% if text %}{{ text }}{% else %}When [trigger], the brake software shall [response]{% if fields.latency_ms %} within {{ fields.latency_ms }} ms{% endif %}.{% endif %}
```

A template that does not use `text` is kept up to its title line, and the text follows it.
Item types without a template get a heading (`###`, or the level given) and a placeholder line; `tyr check` warns
(`placeholder`) while `TODO: title` or that line is left in, and `--strict` makes it an error.
It warns too while an item's text below its title is still what its type's own template
writes when no text is given (`When [trigger], …` above, with the item's fields).

**Next free key.** A field value ending in `#` becomes the prefix plus the next number after
the highest in use with that prefix, over all items, keeping zero padding (`-f key=SW-ARCH-#`
gives `SW-ARCH-8`; `REQ-007` is followed by `REQ-008`). A required unique field whose pattern
is a fixed prefix and a number (`STK-\d+`) is filled this way when left out. tyr prints the
values it chose. In the TUI, the key prompt of a new item is pre-filled the same way: after
the focused item's prefix for a sibling, else after the prefix most items of the type use.

## Terminal UI

`tyr tui` shows the focused item between its upstream and downstream items, with its text in
a pane below (or beside it: press `s`). Upstream and downstream follow each link type's
`direction`. Every row shows the item's key and title, with its status at the right edge. In
the two link lists a row reads from the focused item, as in `tyr show`: it starts with the
link type and an arrow telling which item the link is written in, so `refines → SYS-BRK-1`
means the focused item refines SYS-BRK-1, and `verifies ← Measures the time …` that the test
verifies the focused item. `tyr tui ITEM` starts on an item; `tyr show ITEM --tui` does the
same, and `tyr doc --tui --containing ITEM` starts on it in the Document perspective. Other
commands open their own view with `--tui` and the same arguments: `tyr list -t sw-req --tui`
(the tree filtered), `tyr trace ITEM --down --tui`, `tyr check reqs/sw --tui` and
`tyr coverage --tui` (Check), `tyr review --tui`, `tyr impact --base main --tui`, besides
`tyr log` and `tyr diff` (Log), and `tyr model --tui` (Model).

The terminal UI needs a terminal: when standard input or output is not one (a script, an
agent, a pipe) it refuses to start, and an agent shows the user places with `tyr point`
instead. It stops when its terminal goes away (the window closed, the tmux session killed),
also where SIGHUP is ignored.

The left pane shows one of eight **perspectives**; the focused item, its links and every key
stay the same in each, except in the Review, the Log and the Model, which have panes and keys
of their own. `3` to `6` (Search, Check, Review, Impact) select the focused item's row when it has
one; else the row selected there last stays, and its item is focused. The numbers are the
same in every project; a perspective the project cannot use leaves its number unused:

- **`1` Browse:** the tree of every item, by trace (items without upstream links at the top,
  their downstream items below) or by files, or as current: the focused item's trace (`z m`
  goes round the three, `.` shows current). The rest of the screen follows the tree's
  selection. The tree starts folded, unfolded to the focused item (what only the
  focus unfolded folds again when the focus moves on from elsewhere, a search or a link;
  what you unfold stays); `z R` unfolds all of it, `z M` folds it but the rows leading
  to the focused item, the others of each group behind a row "N more" that `Enter`, `→`
  or a click shows (by files only in the focused item's file: no directory or file is
  put behind "N more"). By files, every document shows, also one without items; on a
  file row the item pane shows the document (its id, layout and fields), `Space` `s` sets one of its fields and `2` reads
  it. An item's pane names its document, with the document's fields.
- **`2` Document:** the focused item's file read as a document: its headings and text, and
  each item marked with a bar in the margin, the fields of the document's
  [layout](#the-model-tyr-modelyaml) beside it, and no tyr tag; the document's own fields
  are in its title. The left pane outlines the
  files and the open one's headings and items; a pane beside the document (below it under
  100 columns; `s` switches) shows the selected item's fields and its upstream and
  downstream items. `↑` `↓` go from item to item, `PgUp` `PgDn` scroll a page and
  `Ctrl+E` `Ctrl+Y` a line, `←` `→` walk to a linked item, opening its document, and `z i`
  hides the text outside items. The items a `<tyr-list>` names or its `<tyr-query>` finds
  stand where the list is, with a dashed bar `╎` and the place each is held (a query that
  finds nothing says so), and a `<tyr-table>` is drawn as a table whose rows `↑` `↓` reach
like items; a file with only references is in the outline with their count,
  and opens on the first item it lists. References in text show as links to their
  targets. `u` goes from a listed item to the document that holds it, and from any item to
  what it refers to, what refers to it and the lists whose query finds it. The item
  selected in the document is the focused item when you switch back.
- **`3` Search:** items found by words or a query, several chosen and read together. The
  search box on top reads words (each must occur in the title, key or text, matched as you type; the text's matches after the others)
  or a CEL query (run with `Enter`); its chip says Words or CEL and `Ctrl+T` switches it,
  `↑` recalls earlier queries. Below are the matches, Key and Title and the columns `z c`
  adds, in the order ticked; `z S` sorts them by Key, Title or a field as `tyr list --sort`
  does (the heading marked ↑ or ↓; again: the other way): `↑` `↓` move and focus the row's item, `m` chooses a row, `Shift+↑` `↓` (`J` `K`)
  choose the rows on the way, `*` every match, `Enter` that row alone; a click chooses one,
  with `Ctrl` one more, with `Shift` a range. Below a line that `+` `-` or a drag move, the
  chosen items are laid out as Document lays them out, in the order of the matches. `b`
  builds a query from the model's fields, in groups as in the web UI, by keys; `f` and `Tab` move between the box, the matches
  and the items read, and `Esc` leaves the box (keys typed there go into it). A new search
  keeps chosen what it still finds; the tree is hidden in Search (`t` shows it).
- **`4` Check:** what `tyr check` finds, grouped: errors, gaps (a link a rule requires and an
  item lacks), warnings. `↑` `↓` go from problem to problem with the item beside it, and
  `Enter` goes on to its links to fix it. `z c` shows the coverage of each rule instead, as
  `tyr coverage` does: each rule as a sentence, covered/total, ✓ when every item has its link (`none written yet` when it has no items, `not checked` when
  it lies in an external project that is not available), and the items without it below; `z c` again shows the problems. With paths, Check and Review show only
  what the paths hold.
- **`5` Review** (only with `review: true` on a link type, see
  [Reviewed links](#the-model-tyr-modelyaml)): the links to review, one decision at a time.
  The left pane groups the suspect links under the target that changed, the unreviewed ones
  last; top right is the item the selected link is written in; below it, what changed in
  the target since the link was reviewed (with `vcs:`; else the target as it is now, with a
  note saying why). `R` marks the selected link reviewed, as `tyr review ITEM --to TARGET
  --link TYPE` does, and moves to the next one. `Enter` goes to the item, `d` opens the
  target's log with the reviewed version marked (for an item of another project, says
  where its log is, or that it has none), and the diff takes the Log's keys. `Space`
  opens the actions for the item, as everywhere. Links an external project writes to
  items here are reviewed there: a line below the list (or below "Nothing to review.")
  counts them, with `tyr --project ID review --list --tui`.
- **`6` Impact** (only with `vcs:` in the model): the items added, modified and removed since
  a version, then those only reviewed (`b` picks it from a list of commits, or lets you type one; by default the last
  commit), then the items affected downstream of them, as `tyr impact` lists them. `d` shows
  what changed in the selected item, in the Log.
- **`7` Log** (only with `vcs:` in the model): the history and what changed, in
  three panes:

  ```
  ╭ Log of SYS-BRK-1 · z a: all items╮╭ Commit ─────────────────────────────────╮
  │    Uncommitted changes           ││Sooner braking                           │
  │▶   2026-12-01  a1b2c3d4  Sooner… ││a1b2c3d4  ana  2026-12-01 10:15          │
  │    2026-11-28  4d5e6f70  First   ││1 item changed:                          │
  │                                  ││  modified   SYS-BRK-1  Brake on pedal…  │
  │                                  │╰─────────────────────────────────────────╯
  │                                  │╭ Diff: commit a1b2c3d4  side by side (s) ╮
  │                                  ││modified  SYS-BRK-1  …                   │
  ╰──────────────────────────────────╯╰─────────────────────────────────────────╯
  ```

  The log on the left lists the commits that changed the focused item (`z a`: all items, each
  with how many it changed). It reads the history a page at a time: moving past the last
  row, "↓ older history (read back to DATE)", reads the next page, also when the page
  before found no commit. Top right, the selected commit; below it, what that commit
  changed. `m` marks a version (`●`): the diff then compares the marked and the
  selected versions, the older as the old one, as you move either (`↑` `↓` the selection,
  `J` `K` or `Shift+↑` `Shift+↓` the mark). `<` `>` step to an older or newer version from
  any pane, `Tab` moves between the panes, and `t` hides the log for a wider diff. The
  commit pane lists the items compared: `↑` `↓` there scroll the diff to one, `Enter` goes
  to it, and in the log of all items `d` opens that item's own log. `Esc` removes a mark
  you set, else goes back to where you opened the Log. `d` elsewhere opens the Log on the
  focused item's uncommitted changes, else on its last commit. The diff compares the text
  as the item pane shows it: rendered, so a heading or a list item looks as it does there and
  a changed word is marked however the paragraph wraps. `v` switches the item pane and the
  diff between rendered and plain text. `z W` compares by words instead of lines, side by side
  or inline: in plain text a paragraph only re-wrapped is unchanged, and inline shows one
  running text with the removed words struck through.
- **`8` Model:** the model, read-only, in the words of `tyr model` and `tyr coverage`: the
  trace of the item types, the most upstream first, each with the links into it (required
  or wanted, reviewed) and the types no rule traces; each coverage rule as its sentence with
  how many items have the link, a gauge, `none written yet` or `not checked`, and how many
  are not covered; each item type with its number of items, where it is written, its links
  and its fields in columns (marks such as `several` after the values, under them when the
  row does not fit); then the link types, external projects, documents, layouts and
  autolinks. `↑` `↓` move from rule to type, and `Enter` opens Search with a rule's items
  that lack the link (`Esc` comes back) or with a type's items. `v` shows `tyr-model.yaml`
  as written. An outline of the sections sits at the left from 120 columns (`t` shows or
  hides it, `Tab` goes to it, `Enter` shows a section). The model is changed with
  `tyr model --replace` or in the web UI.

The header counts errors, gaps and warnings. Wherever items are listed, `✗` marks one with an
error, `!` one with a gap or warning and `~` one changed since Impact's base; a
required link an item lacks is named in the pane where it would be.

`f` filters the tree: by type, by status, items with a problem, items changed, links to
review, or a CEL query you write (the query language of `tyr list`). The TUI notices files
changed on disk (by your editor, a pull, an agent) and rescans within a few seconds: the
model, a file with items changed, and any file a scan would read added, removed or renamed,
in this project and in the external projects it links into. A file without items that gains
its first one in place is found at the next walk through the whole tree, every 15 s
(`watch.walk_every` in [your configuration](#your-configuration-tyr-configyml)), at once
on `r`, and before every write, so that a key written there is not given again. With
version control it notices a commit, checkout or pull too, and reads the Log, Impact and
Review again.

**Activity** (`A`) lists the last 100 changes since `tyr tui` started, newest first, as the
web UI's activity does and by the same rules: who made each (you, an agent, or on disk), how
long ago, and which items it added, changed or removed. A change by an agent or on disk is
said in the status line, marks its added and changed items `●` in the tree and the link lists
until you move to them, and is counted in the header (`● 2`); its row stays new (bold, `●`)
until you open it (`Enter` focuses its first item), look at its items, or mark all seen
(`s`). `Delete` empties the list and keeps the marks. Without `--mcp` the TUI cannot tell an
agent's write from any other: everything not done in the TUI counts as on disk.

**`space`** opens the actions for the focused item: set a field (from its allowed values,
ticked in a checklist for a multiple field; a field of [several lines](#the-model-tyr-modelyaml)
in your editor, in a file of its own, `.md` for Markdown, which an emptied file removes; a
[derived field](#the-model-tyr-modelyaml) is not set, and choosing one says what to set
instead), read its fields of several lines whole (`space` `v`),
add or remove a link, new child or sibling, mark obsolete or bring back, move it before or
after another item (as `tyr move` does), refer to an item
its text mentions, list one in it, list the items a query finds or add a table of them (as
`tyr ref` does), in Document take an item out of the list or table that names it, or,
after asking, remove the list or table whose query finds it (`space` `d`, as
`tyr ref --remove` does), review its links
(see [Reviewed links](#the-model-tyr-modelyaml)), open in your editor, copy its key or id. What cannot be done says why. `tyr tui --readonly` changes no file.

The item pane shows a derived value as `ref = BRK-CHS-007` and a value of several lines by
its first 4 lines, then how many more there are; Document shows one the layout places before
or after the text as a block under its name.

Linked items of [external projects](#several-projects) appear marked `↗` and with their
project id. You can walk to them, find them in the search, link to them where the model
allows, and open them in your editor; they are not changed from here. With external
projects, the tree's top rows are the projects: this one unfolded, each other one marked
`↗` with its number of items, or why it is not available. The tree follows the focused item
into its project, and the header names that project. A query filter runs in each project,
as `tyr list --project ID -q` does, with a note where it cannot; the quick filters and the
paths given to `tyr tui` are this project's, so other projects then show whole, or not at
all under a quick filter. In Document, the outline of another project's document lists that
project's files. `P` shows the projects in the tree, the focused item's project selected.

On a terminal under 120 columns the tree starts hidden (`t` shows it); under 80 the panes
stack. The footer shows the keys of the current view, and `?` all of them.

The mouse works too: click a row to select it (a selected link-list row: to walk there), a
tab to switch the perspective, a link to open it; the wheel scrolls the pane under the
pointer. While the TUI has the mouse, hold Shift (Option on macOS) to select text, or press
`M` to give the mouse back to the terminal. `tyr tui --no-mouse`, or `tui: {mouse: false}`
in [your configuration](#your-configuration-tyr-configyml), starts without it.

The text pane shows an item's text as Markdown, as `tyr show` does: CommonMark (headings,
emphasis, code, lists, quotes, links, rules) and the extensions GitHub and GitLab both
support: tables, task lists, strikethrough, alerts (`> [!NOTE]`, `[!TIP]`,
`[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`, in any case and with an optional title) and
footnotes (`[^1]`, listed at the end of the text) and bare web addresses
(`https://…`, `www.…`) as links. Math (`$…$`, `$$`, ```` ```math ````) and Mermaid or
PlantUML diagrams, which the forges draw, are shown as their source, labelled.
What has no terminal form is shown as written, and `v` shows the text exactly as written.
`examples/markdown` shows each feature.

One key does the same thing in every perspective, and every key reaches tyr in the usual
terminals on Linux, macOS and Windows: arrows, `Enter`, `Esc`, `Home` `End` and the page
keys are enough, the vim letters work too, and the few `Ctrl` keys are ones no terminal or
window manager takes for itself.

| Key | Action |
|---|---|
| `1` … `8` | perspective: Browse, Document, Search, Check, Review (needs `review: true`), Impact and Log (these two need `vcs:`), Model |
| `space` | actions for the focused item, in every perspective |
| `z` | view: the settings of the perspective, each with its key and `[x]` when on (below) |
| `Esc` | back: closes a menu, removes a mark you set in the Log, returns to the document a link of its text left (Document), else to the perspective you came from |
| `q` / `Ctrl+C` | quit |
| `?` | help, starting with the keys of the current view; `↑` `↓` `j` `k` `g` `G` scroll it, `Esc` `q` `?` close it |
| `↑` `↓` / `k` `j` | select in the active pane |
| `Home` `End` / `g` `G` | first / last row, in every list, outline, document and diff |
| `Ctrl+D` `Ctrl+U` | page down / up in the active pane |
| `PgDn` `PgUp` | scroll the text (item text, document, diff) from any pane; `Ctrl+E` `Ctrl+Y` (or `Ctrl+↓` `Ctrl+↑`) a line |
| `V` / `c` | in Document: choose blocks of a Markdown document's text, `↑` `↓` or `k` `j` the previous or next alone, `Shift+↑` `↓` or `J` `K` the range (never past an item), `g` `G` the first or last, `Esc` lets go / with text chosen (or `Enter`), make [items of it](#items-of-an-existing-document) |
| `space` `b` | turn the focused item back into text (`tyr delete --keep-text`) |
| `L` | in Document: the selected item back into view, from any pane; while it is out of view the footer names it (`L back to SW-12 ↑`) |
| `Tab` / `Shift+Tab` | next / previous pane: left pane, upstream list, downstream list |
| `←` `→` / `h` `l` | walk to the selected upstream / downstream item (the footer names them; the inactive list marks its selection with `›`); in the tree: fold / unfold |
| `Enter` | walk to the selected item of the active list; in the left pane (tree, Check, Impact): go to the item's links |
| `Backspace` / `Ctrl+O` / `Alt+←` | back to the previous item; `Alt+→` forward again |
| `/` | go to an item: fuzzy search over keys, titles and text, and documents by path (opened in Document; also every other Markdown file of the project), your pinned items first while nothing is typed; from the Log or Review the item found opens in Browse |
| `Ctrl+F` | find in what is shown: the item's text (Browse) or the document (Document), its items, titles and the text between them, but not what `z i` hides; `Enter` or `↓` next match, `↑` previous, `Esc` closes |
| `a` `c` `n` | add a link; new item downstream; new sibling with the same upstream links |
| `e` / `u` | open the item in your editor at its line (see [Your configuration](#your-configuration-tyr-configyml)) / open a web link of the focused item in your browser (a url field, or an [autolink](#autolinks) in its text), or go to a [reference](#references-in-text): an item it refers to, one that refers to it, the document a reference to it stands in, or a list whose query finds it; in Document, also the document that holds a listed item, and the links of the document's text ("In the text": a Markdown file of the project opens in Document at the heading its `#anchor` names, `Esc` comes back; a link leaving the project says why) (several: pick one); a click on a link or a `ref` line does the same |
| `y` / `Y` | copy the focused item's key / its id |
| `t` / `s` / `v` | show or hide the left pane / the layout: split horizontal or vertical, in Document the item beside or below, in a diff side by side or inline / text rendered or plain (rendered, also [field names and values](#names-in-plain-words) as the model shows them) |
| `f` `F` | filter the tree (quick filters or a query) / remove the filter |
| `.` | in Browse and Search (in the Log: a newer version), the tree as current: the focused item's trace, its upstream items with the roots at the top, the item (`◉`), its downstream items, each row naming its link and another project's item as `PROJECT:KEY`; a row chosen in it keeps the trace, an item focused elsewhere (a search, a link) is traced, `.` traces from the focused one; `z R` unfolds a level, `z M` folds it as first shown, `z m` goes on to by trace |
| `d` | the Log perspective on the focused item's uncommitted changes, else its last commit (needs `vcs:`); in Impact the selected item, in Review the target |
| `z o` / `z m` / `z R` `z M` / `z c` / `z i` / `z t` `z s` `z v` | show obsolete items / tree by trace, by files or current / unfold the whole tree, fold it around the focused item / in Check: coverage of each rule or the problems / in Document: items only / the left pane, the layout, rendered text, as `t` `s` `v` |
| in the Log | `m` mark a version, `J` `K` move the mark, `<` `>` (or `,` `.`) older and newer, `z a` this item or all items, `Tab` next pane, `Enter` from the log to the diff, `t` hide the log, `Esc` remove your mark, else back; in the diff `n` `N` next and previous change, `s` inline or side by side, `v` text rendered or plain, `z f` `z l` `z x` hide fields, links, text, `z w` ignore whitespace, `z W` compare by words |
| `space` `v` | read the focused item's fields of several lines whole: `j` `k`, `PgUp` `PgDn` scroll, `Esc` closes |
| `space` `r` | review the focused item's suspect and unreviewed links (with `review: true` in the model); `f` offers the items with links to review |
| in Search | typing in the box (`Esc` leaves it), `Enter` runs a query, `Ctrl+T` words or query, `↑` earlier queries; in the matches `m` choose, `Shift+↑` `↓` or `J` `K` choose more, `*` all or none, `Enter` only this row, `Esc` let every chosen row go (again: back), `f` the box, `b` build a query (in it: `Enter` change a cell, `+` a condition, `g` a group, `Tab` the group's All of / Any of / None of / Not all of, `n` not, `J` `K` move a row, `>` into the group above, `v` into the group below, `<` out of its group, `w` into a new group, `d` delete), `Tab` the box, matches and items read in turn, `+` `-` resize, `z c` columns (in the order ticked), `z S` sort the matches by Key, Title or a field (again: the other way), `z a` read every chosen item |
| in Review | `↑` `↓` the link, `R` mark it reviewed and go to the next, `Enter` go to the item, `d` the target's log (of another project's item: where it is), `Tab` next pane, `t` hide the list, `Esc` back; in the diff the Log's keys |
| `r` / `P` / `M` | rescan / the projects in the tree, the focused item's project selected / mouse on or off |
| `A` | activity: the last 100 changes since `tyr tui` started, by you, an agent (with `--mcp`) or on disk, newest first; those by an agent or on disk new (bold, `●`) and their items marked `●` until you move to them; `Enter` opens a change (its first item), `s` marks all seen, `Delete` empties the list (the marks stay), `Esc` closes |
| `p` | pin the focused item (on a file row of the tree, its document, of any project), or unpin it: your [pinned items](#pinned-items); the item pane says `(pinned)` |
| `'` | your pinned items, in your order: `Enter` goes to one, `p` or `Delete` unpins, `J` `K` move it down or up, `Esc` closes; a pin made in another UI or with `tyr pin` shows within 2 s |
| `!` | with `--mcp`: what agents point you at (the header counts them), or back to the one you are going through: its message and places; `Enter` goes to a place, `n` to the next not seen, `p` pins it, `d` done, `l` later, `Delete` dismisses, `Esc` closes; a web UI open beside it gets them too, and an answer in either counts in both |

In a list of choices (search, pickers, the base of Impact) type to filter; `↑` `↓` or
`Ctrl+P` `Ctrl+N` select, `Enter` takes it, `Esc` cancels, `Ctrl+W` deletes a word and
`Ctrl+U` the whole input.

## Pinned items

Pin the items and documents you work on, and every front end keeps them at hand: the
web UI shows them above the tree, the terminal UI lists them with `'`, and both offer
them first in Go to (`/`); `p` pins or unpins the focused item in either, `tyr pins` lists
them. The list is yours, in the order you choose: it is kept
in your state directory, one file per project root, not in the project, so pinning
changes no project file, needs no write lock and works on a read-only project too. A pin
keeps the item's id, and the key and title it last had: a pin whose item was deleted stays
until you unpin it, named by that key. Items of external projects and documents can be
pinned too.

Pins are kept per project opened: the items and documents of its external projects pinned
there, or while looking at one of them (a UI navigated to it, `--project`), are in the
same list, which every project of that session shows, each pin named from the project
looked at (`PROJECT:KEY` for another project's). An external project opened on its own
(`tyr -C DIR`, a UI started in it) has its own list. Pins made while looking at an
external project before this was so are in that project's own list: `tyr -C DIR pins`
shows them, and `tyr pin PROJECT:KEY` in the project opened pins them there.

Where they are kept: `$TYR_STATE_DIR` when set; else `$XDG_STATE_HOME/tyr` or
`~/.local/state/tyr` on Linux, `~/Library/Application Support/tyr` on macOS, and
`%LOCALAPPDATA%\tyr-state` on Windows; in it `pins/KEY.json`, KEY a hash of the project's
root (`tyr pins --format json` names the file). The same project reached by another path
(a link, another case of its letters on macOS and Windows) is the same file; a project
moved to another directory starts with no pins. Every UI open on the project shows a pin
made in another within 2 s.

In the web UI the pins are a section at the top of the tree, there from the first pin:
the same list in every project of the session, another project's pins named `PROJECT:KEY`
or `PROJECT:path`; a click goes where the item's row in the tree goes (another project's
item or document in that project), the grip or `J` `K` reorders them, ×
or Delete unpins one, the header folds them and its ⋯ unpins them all. A separator under
them sets how much of the tree's height they may take. Where the tree is closed, its rail
shows how many are pinned and opens the tree. The palette (`/`) offers your pins first
while nothing is typed.
The item pane's pin button pins or unpins its item, **Pin chosen** in Search pins the
chosen items, and **Pin these** on an assistant's request pins the places it points at
(each place has its own pin too). **Read together in Search** (the ⋯ of the pinned items)
shows all your pins one under the other in Search.

An assistant reads your pins (`tyr_pins`) but does not pin: it shows you places with
`tyr point`, and you pin what you want to keep.

## Version control

tyr reads and writes plain files and works without version control. Set `vcs: git` in the
model (`tyr init` does when it finds a git repository) for the history commands:

```sh
tyr impact                   # what my uncommitted changes touch, and what depends on it
tyr impact --base main       # the same for the whole branch, e.g. in a merge request
tyr impact --base main reqs/ # only changes under reqs/
tyr log SW-FMT-1             # when SW-FMT-1 changed
tyr log reqs/sw -n 5         # the last 5 commits that changed items under reqs/sw
tyr log SW-FMT-1 -p          # the same history with what each commit changed in it
tyr log SW-FMT-1 --field status  # only the commits that changed its status
tyr log --depth all          # look through the whole history, however long
tyr diff SW-FMT-1            # what my uncommitted changes did to SW-FMT-1
tyr diff SW-FMT-1 -c 1a2b3c4 # what that commit changed in it
tyr diff --base v1.0         # every item changed since v1.0, part by part
tyr diff reqs/ --base v1.0 --only text --style words
tyr diff SW-FMT-1 --tui      # the same in the terminal UI's Log perspective
tyr log reqs/sw --tui        # browse the commits under reqs/sw and what each changed
```

An item is modified when a changed line is inside it or it moved to another file; one whose
lines differ only in the review fingerprints `tyr review` wrote is listed as `reviewed` and
affects nothing. Affected
items are everything downstream of the changed ones (the direction `tyr trace` shows), plus
items that link to a removed one. tyr runs the `git` program found on `PATH` (`git.exe` on
Windows) and never commits. Other version control systems can be added behind the same
interface (see `docs/architecture.md`).

## Several projects

A project can name other tyr projects, each with its own model, by id:

```yaml
id: acme/brake-controller        # this project's id
externals:
  - id: acme/customer-reqs
    path: ../customer-reqs       # optional: a project in the same repository
  - id: acme/hw-reqs             # in another repository: found as described below
    readonly: true               # maintained elsewhere: not changed from here
```

An id is lower-case parts joined by `/`. The model never says where another repository is
cloned, since that differs per person and per checkout. tyr takes a project's directory
from the first of these that names its id:

1. `--project-path ID=PATH` or the `TYR_PROJECTS` environment variable (`ID=PATH` entries
   separated like `PATH`): for one run or one session, such as CI or an agent.
2. A `tyr-projects.yml` in the project's directory or any directory above it, nearest
   first: for one checkout, or for a folder holding the checkouts that belong together.
3. `path:` in the model: a project in the same repository (or a git submodule, which also
   pins its version).
4. `tyr-projects.yml` beside your `tyr-config.yml`: the usual place of each project on
   this machine.

```sh
tyr projects                          # this project and its externals, and where they are
tyr projects add                      # record the project here in your tyr-projects.yml
tyr projects add ../customer-reqs     # record the project in that directory
tyr projects add --local ../hw-reqs   # in ./tyr-projects.yml: this checkout only
```

The directory must hold a model with the expected id. A project that is not found is
listed as unavailable, and everything else still works.

`readonly: true` on an entry says the project is maintained elsewhere: from this project
tyr changes nothing in it, in any front end (`tyr --project ID`, the terminal and web UIs,
MCP even with `--write-externals`), and a write there is refused with the command that
makes it in the project's own directory, `tyr -C DIR COMMAND`. Only the opened project's
model counts: run in its own directory, or reached as an external of an external, the
project is written as usual; a server started there with `--project` serves it
read-only. `tyr projects`, `tyr info` and `tyr model` mark such an external "read-only
from here"; a running `tyr webui` or `tyr mcp --port` takes a change of the key at its
next start. It guards against a change by mistake; it is not access control.

### Links into another project

A link names its target's project by id. The other project is never changed from here:

```xml
<tyr-link type="satisfies" target="b87445d4-…" project="acme/customer-reqs"/>
```

Link rules name the other project's item types as `<project id>:<type>`, or
`<project id>:*` for any of them, as targets:

```yaml
links:
  - name: satisfies
    from: sys_req
    to: acme/customer-reqs:customer_req
    direction: up
    require_incoming: true     # every customer requirement there is satisfied here
```

```sh
tyr list --project customer-reqs       # what can be linked to (the id's last part is enough)
tyr link SYS-BRK-1 CUS-BRK-1           # found in the other project; writes project="…"
tyr link SYS-BRK-1 customer-reqs:REQ-7 # PROJECT:REF when several projects match
tyr trace SW-BRK-1 --up                # crosses into the other project
tyr show CUS-BRK-1                     # its text, and what links to it from here
```

`show`, `trace` and `list --linked-to` follow links across projects in both directions;
an item of another project is marked with its project id. `list`, `coverage` and `check`
are about this project, with two exceptions that the rules ask for: `check` verifies
every link into an available project (the target exists, is not obsolete, and the link is
allowed), and a `require_incoming` rule on an external type counts that project's items,
so `check` and `coverage` report those that nothing here links to.

When a project is not available, `check` gives one `external-unavailable` warning with the
number of links it could not check (`--strict` fails on it). `coverage` and `info` do not
count what lies there as covered: a rule on that project's item types reads `not checked`,
items whose link goes into it are left out of the counts, and each such rule and the last
line say `not checked: links into PROJECT (not available)`. Use `tyr check
--require-externals` in CI and for releases, where every link must have been checked.

`examples/brake` and `examples/brake-customer-reqs` show this: two projects with different
models side by side, the first linking into the second.

**Git worktrees and several agents.** In one repository, `path:` is relative, so every
worktree sees its own copy and nothing needs configuring. With separate repositories, put
the worktrees that belong together in one folder with a `tyr-projects.yml` (or run
`tyr projects add --local` in each), or set `TYR_PROJECTS` for the session. Both win over
your machine-wide file, so several agents can work on different branches of the same
projects at once. Keep `tyr-projects.yml` out of version control unless every checkout
has the same layout.

## MCP server

`tyr mcp` serves tyr's commands as MCP tools over stdio, for AI assistants. The read tools
are `tyr_model`, `tyr_check`, `tyr_info`, `tyr_coverage`, `tyr_projects`, `tyr_list`,
`tyr_show`, `tyr_doc`, `tyr_trace`, `tyr_impact`, `tyr_report`, `tyr_log`, `tyr_diff` and
`tyr_pins`; the
write tools are `tyr_init`, `tyr_edit_model`, `tyr_create`, `tyr_set`, `tyr_edit_doc`,
`tyr_link`, `tyr_unlink`, `tyr_ref`, `tyr_obsolete`, `tyr_delete`, `tyr_move`, `tyr_review`
and `tyr_assign_ids`, so an assistant writes the model, the items and the prose around them
without editing a file by hand. The tools are generated from tyr's operations registry, with
the schemas `tyr schema` prints; `tyr_point`, in a tyr built with the web UI, is the
server's own: it points the user at places in the open UIs, as `tyr point` does. With
`--readonly` only the read tools are offered and write calls fail; a call that only
reads (`tyr_review` with `list`, `tyr_edit_model` with `check`) still runs.

Started in a directory without a model, the server offers `tyr_init` and the model
reference (`tyr_model` with `schema`); the other tools answer that there is no project yet.
With `--readonly` the server does not start there.
Hints in messages name tools rather than commands (`tyr_assign_ids`, not `tyr check --fix`);
one for another directory names the tool on a server started there (`tyr_check` on
`tyr -C sw/reqs mcp`).

The server's instructions tell an assistant the order of work and how to keep answers
small. The longer guide, on choosing item types and fields, phrasing requirements and
coverage queries, is a skill: copy `skills/tyr-requirements` into a project's
`.claude/skills/` for Claude Code; the server also offers it as the prompt `tyr-guide`, and
`tyr guide` prints the same text.

**Several projects, one server.** When the project has externals, every tool takes
`project`, an external's id (or the id's last part), and runs in that project with its own
model (ADR 0013). An external is read-only from here unless the server is started with
`--write-externals`; then `tyr_init {project}` starts a library where its location says,
and the write tools change it, but not an external the model marks `readonly: true`. `tyr_list {project}` keeps its own meaning: that project's
items seen from here, so its queries see the links this project writes into them.

**File mode.** For an assistant with its own file tools, `tyr mcp --files` recommends
editing the files instead (ADR 0017): its text answers give each item of the project as
`file:line-end`, the lines of its tags, relative to the project root the instructions
name, and they say to edit those lines, then call
`tyr_assign_ids` (new ids, links and references written by key, the text tyr writes) and
`tyr_check`. The tools stay offered; `tyr_review` still confirms links, `tyr_edit_model`
writes the model. The guide's section "Editing files by hand" describes the format. Every
item in JSON answers carries `end_line`, in every mode.

Every call rescans the project; write tools refuse paths outside the project root. A
failed call is a tool error whose structured content is `{"error": {"kind": "not-found", "message": "..."}}`.

For Claude Code:

```sh
claude mcp add tyr -- tyr -C /path/to/project mcp
claude mcp add tyr-ro -- tyr -C /path/to/project mcp --readonly
claude mcp add tyr -- tyr -C /path/to/product mcp --write-externals   # and its libraries
claude mcp add tyr -- tyr -C /path/to/project mcp --files             # edit files, tyr checks
```

**MCP over HTTP.** `tyr mcp --port N` serves the same tools over Streamable HTTP at
`http://127.0.0.1:N/mcp` (`--port 0` takes a free port), with every flag above, for an
assistant the client does not start itself. Clients send a bearer token: `--token`, else
`$TYR_MCP_TOKEN`, else one tyr keeps per project in your runtime directory, so a client's
setting survives restarts. It prints a ready line:

```sh
claude mcp add --transport http tyr http://127.0.0.1:7979/mcp --header "Authorization: Bearer …"
```

It listens on loopback only, unless `--host ADDR` and `--allowed-host HOST` name another
address and the name clients use. `tyr webui --mcp` serves the same endpoint beside the
web UI, so you watch and review what the agent writes as it writes it; `--mcp-readonly`
keeps the agent to reading while you edit, `--mcp-files` gives it file mode. `tyr tui
--mcp` does the same beside the terminal UI: what the agent writes shows at once, named as
the agent's in the activity (`A`), its requests to look at something wait under `!`, and `P` shows the address and the token
(use `--port N` to keep the address the same between runs).

Over HTTP the server keeps the project read: a tool that reads answers from what it
holds, after a look at the files known to hold tags and those the file watcher just
reported (so an edit made a moment before is seen; with `TYR_WATCH=poll`, a file's first
tag only at the next walk), instead of reading the whole project as `tyr mcp` on stdio does for every call,
and a write reads only what changed and shows in every open UI at once as the agent's.

## Web UI

`tyr webui` serves the project on `127.0.0.1` and opens your browser on it, logged in by a
one-time address it prints (`--no-open` only prints it; opened again in a browser still
logged in, it goes straight to the page). It shows the project as the
[Terminal UI](#terminal-ui) does, with the same perspectives, words and checks, and changes
made by an assistant, the command line or an editor appear as they happen, marked with who
made them. While it reads or writes for more than a moment, tyr's mark and name in the
top bar turn, and the place that waits says what it reads. The server looks at the files
with tags every 2 s and walks the whole tree every 15 s (`watch.walk_every` in
[your configuration](#your-configuration-tyr-configyml)): a file without tags that gains
its first one in place shows at that walk, unless the file watcher
reports it at once (it does on local disks). The browser reads only what its tree and lists show, an item's text when it is
shown, and after a change only the files it touched, so a large project opens at once;
`?perf` in the address logs timings to the browser console. A second `tyr webui` for the
same project opens the running server. [Autolinks](#autolinks) are links where text is read,
opening in a new tab; the editors show the text as written. Field names, and enum and bool
values where the model asks, read [in plain words](#names-in-plain-words), the text as
written as their tooltip; forms, the query builder and diffs keep them as written.

| Key | Does |
|---|---|
| Ctrl+K, `/` | Go to an item, a document (by path) or a command (**Go to…** in the top bar) |
| Ctrl+F | Find in the item (Browse) or the document (Document); `Enter` next, `Shift+Enter` previous, `Esc` closes |
| `1` – `8` | Browse, Document, Search, Check, Review, Impact, Log, Model |
| ↑ ↓, `j` `k` | The previous or next item in the tree; in Search, the next match alone (`Shift`: more); in Log, Impact and Review, the previous or next row of the list, as a click on it |
| `f` | Filter the tree: text, or a query as in `tyr list`; in Search, the search box |
| Space or `m`, Ctrl+A or `*`, Esc, `b` | In Search: add or take away the row, choose every match (`*` again: none), let every chosen row go (**Clear selection**), build a query; rows a narrower search let go come back when its words are deleted again |
| `s` | A diff inline or side by side (Log, Impact, Review); wide panels start side by side |
| `v` | A diff's text as rich text, as it reads with the changed words marked inside it, or as Markdown, as written (Log, Impact, Review); rich text at first. In Model, the summary or the source |
| `t`, `i`, `o` | Open or close the tree, the item pane, the outline (Document) |
| `L` | Show the selected item again in Document: scrolled back into view, a third down, when you read elsewhere |
| `V` | Choose a block of a document's text to make items of (Document; or its handle in the margin, or select text): ↑ ↓ or j k the next block alone, Shift+↑ ↓ more, `c` or Enter make items, Esc let go |
| `y`, `Y` | Copy the item's key, its id |
| `p` | Pin the focused item (in Document without one, the document), or unpin it: your [pinned items](#pinned-items), at the top of the tree |
| `'` | Go to a pinned item (the palette with your pins alone) |
| `.` | Trace from the focused item: **Current**, above the tree, shows its trace |
| ↑ ↓ or `j` `k`, Home, End, PgUp PgDn, ← →, Enter, Space | On the **tree** (one Tab stop): the next or previous row (an item row focuses its item), the first or last, a page on, fold or unfold (or go to the first row below, the row above), focus the item or open the file or show the rows of **N more**, fold or unfold |
| ↑ ↓ or `j` `k`, Home, End, ← →, Enter, `.` | On **Current**: the next or previous row, the first or last, fold or unfold (or go to the row above), focus its item, trace from it |
| ↑ ↓ or `j` `k`, Home, End, Enter, Delete or `p`, `J` `K` | On a pinned row: the next or previous row, the first or last, go to it, unpin it, move it down or up |
| `A` (or `a`) | Activity: the last 100 changes by you, agents and on disk since the page opened, newest first, with how long ago; those by an agent or on disk in bold until opened, their items looked at, or marked seen; Clear empties it and keeps the marks |
| `e` | Edit the focused item's text as written, in every perspective: in place in Browse, Document and Search, else in Browse; Ctrl+Enter saves |
| `R` | Mark the link reviewed (Review) |
| `r` | Read the project again |
| Alt+← →, Esc | Back and forward (the browser's); close what is open (find, the palette, help, activity, a drawer) |
| `?` | Keys and help |

**Search** (`3`) finds items by words from their titles, keys or text (the text's matches after the others), matched as you type, or
by a query as in `tyr list -q`, run with Enter; a chip says which it took and switches it.
**Build** puts a query together from conditions, and `?` beside it
explains the query language with examples from your model. The builder's fields come in
sections (this item, counts, its document, other items by links); each row is joined to
the one before by and or or (and binds tighter, as in CEL, shown by a bracket), takes a
`not`, and moves by its ⋯ menu or by dragging its handle, into and out of groups whose
quantifier is All of, Any of, None of or Not all of, four levels deep at most. It shows
the query in plain words and as CEL, and opens on a query typed by hand when it is made
of its conditions, `&&`, `||`, `!( )` and parentheses, saying when applying would write
it otherwise. The matches are listed with
the columns you add; choose several (a click one alone, Ctrl or Space adds, Shift a range,
Ctrl+A all) and read them below as their documents show them. A click on one shows it in
the item pane, and the other perspectives open on it. A new search keeps chosen the items
it still finds. A click on a heading (Key, Title or an added column but Links and Linked
from) sorts the matches by it, as `tyr list --sort` does, again the other way, a third time back to the list's order;
the chosen items are then read in that order. Drag a heading by its name to move its
column, or use the arrows beside each shown column in the columns menu; drag the edge of
Key or a column (or press ← → on it) to resize it, double-click it to fit the cells, `Home`
for the first width. Order and widths are kept per project in the browser. The address
keeps the search and its sort, so it can be bookmarked or shared.

Unless started with `--readonly`, it edits as the command line does: fields and title
(**Edit** beside Fields), the text as written (**Edit text**, at the top right of the item
in Browse, above its title and fields, and in the item pane beside **Key** and
**Id** in every perspective, opening the editor where the item is shown, else in Browse),
links (**Add link**, and ×, which asks first), new items after or downstream of an item (asking for the title, the text and the fields
its type requires, the key offered as the next free number), obsolete, delete (the confirm
lists the references, lists and tables that name the item, which then dangle), review, and
**Fix what tyr can** (`tyr check --fix`). A notice names what each write did, as a warning
when the check now finds something about the item. Each write sends the item's hash as read, so a change an agent made meanwhile is
never overwritten. A change to other lines than yours (their new title while you edit the
body) is merged into your text, with a notice saying so; a change that left the text as it
was is taken in silently. Where both changed the same lines the editor shows who changed
the item, with **Compare**, **Keep mine** (saying how many of their lines it drops) and
**Use theirs**. Text not yet saved is kept in the browser and comes back when the item
is opened again.

**Insert reference…** (on an item, or on a document's bar) writes a reference, a list or a
table with `tyr ref`: pick items by key or give a query, whose items show while you type,
and the form shows the command it runs; in a document it also asks where a new list or
table goes (at the end, or at the end of a heading's section). In the text editor, `/` and
**List of items…** or **Table of items…** open the same form, whose **Insert** puts the list
or table where the caret is, also in text not saved yet: it shows the Markdown it inserts,
the editor shows the block saying that `tyr check --fix` fills it when you save, and saving
runs it on the file (no rows with `write_results: false`). In Document, **Remove** on a
table or a list a query fills removes it (after a second click, which names the written
references that go with it), and **Unlist** on an item a list names, or on a table's row a
reference names, takes it out alone (`tyr ref FILE --remove`). In the Document perspective, **Edit** in an item's
margin edits its text in place, as **Edit text** does in Browse (its fields and links in the
item pane beside it), and **Edit** on the text between items changes it in place (`tyr doc FILE --replace`), in the same
editor as an item's text (below), whose toolbar then offers headings of levels 1 to 4; while you edit, the document
waits with changes made meanwhile, and a save based on text an agent changed is refused and
offers **Keep mine** or **Use theirs**. Search's **Edit** in the margin of an item read
below the matches edits its text in place too, and its fields of several lines are edited
there as well.

The Document perspective shows each item as the terminal UI does, by its document's
[layout](#the-model-tyr-modelyaml): its heading at its level among the document's other
headings, the layout's values in the margin, at the right edge and on lines before and after
the text; the key's tooltip names the item's type. Its outline lists the document's headings
(underlined ones too); a click scrolls the document to the heading, just below the document
bar, whether or not an item is selected, and changes neither the selected item nor the
address. A link to a heading opened in a new tab or copied opens the document there. A
change read while you read (on disk, by an agent, in another window) leaves the view where
it is. While the selected item is out of view, the document bar shows its key and ↑ or ↓
at its right end; a click on it, or `L`, scrolls it back into view, a third down. Below
760 px the document bar stays at the top of the window.

Items are made of a document's text where they stand (see [Items of an existing
document](#items-of-an-existing-document)): in Document, the handle beside a block of the
text between items (a paragraph, a heading, a list), `V` or a text selection chooses it;
Shift+click, Shift+↑ ↓ or a longer selection chooses more. **Make items…** (or `c`) opens a
form right after the chosen text: one item, one per section or one per paragraph (each with
its count), the type, the key once (`REG-#` counts up), each required choice with nothing
chosen (**Make** waits until every one is), the required links with the nearest item's
target first, and a preview with a row per item, its title and the values it needs; **Make**
runs one `tyr create`, the command shown, and selects the first item made. **Turn back into
text** (on the bar after making, while the document still has the items, or in the item
pane) takes an item's tags off again with `tyr delete --keep-text`, the text left byte for
byte. Go to (`Ctrl+K`) also finds every other Markdown file of the project. In a document's
text, a relative link to another Markdown file of the project opens it in Document at the
heading its `#anchor` names (the browser's Back comes back); an image shows as a chip naming
it and is never loaded, and front matter shows as written.

The tree by files lists every document, also one without items. A document's id, layout
and fields show below its bar in the Document perspective; when the model declares fields
for documents, **Edit** there sets them (`tyr set FILE`). The item pane names the item's
document with the document's fields.

**Log** (`7`) reads the history a page at a time, as the terminal UI does: **Show older
history** under the list adds the next page, and the note beside it says how far back the
history was read, or that it reached the beginning.

**Model** (`8`) shows what `tyr-model.yaml` allows in two views, **Summary | Source** (`v`
switches them; the Source has an address of its own, `?view=source`). The **Summary** starts
with a row of contents and the **traceability**: which item types may link to which, the
most upstream first, each link marked `required` or `wanted` when a coverage rule asks for
it and `reviewed` when its links are reviewed, as a **Diagram** (boxes in layers with their
items, each leading to its type's card; a line lit under the pointer, a tap or with its box
focused, the rest fainter; at first in a window of 760 px or more) or a
**Matrix** (a table, the diagram's text alternative), the choice kept in the browser. Under **Coverage and review** each
coverage rule reads as a sentence, such as "Every sw_req and every sys_req needs a verifies
link from test", with how many items meet it ("none written yet" when there are none) and
**N not covered** opening Search with a query that lists them (it takes a link from an
obsolete item as given); then the reviewed link
types and the fields whose changes do not count. A card per item type follows: its items
(**N items** opens Search with them), where they are written, the key pattern, the links it
makes and receives, its template and wording rules, and its fields with their values and
marks as the terminal UI words them (`required`, `unique`, `shown`, `several`, `not in
review fingerprints`, `derived` with its template). Then the link types with their direction, coverage, review and number of links,
the external projects with their items and the links from here, the documents' fields,
autolinks and layouts. The **Source** is the file as written. **Edit** changes it as
text: **Check** validates it without writing, and **Save** writes only a valid model,
refused when the file changed since you opened it, with **Keep mine** and **Use theirs**
(`tyr model --replace`). An edit not saved stays while you look at the Summary (a dot on
**Source** says so). A model left broken on disk can be repaired
there; the Summary shows the error with a link to it.

**Edit text** opens the text as rich text or as Markdown (**Rich text** / **Markdown**; the
browser remembers your choice). As rich text, paragraphs, headings, lists and quotes are
edited as they look; type `# ` to `#### `, `- `, `1. ` or `> ` at the start of a line to make
that block, three backticks alone in a paragraph and then Enter or a space for a code block
(what you type after them is its language), `/` on an empty line for a block menu, and
Ctrl+K or `@` to insert a reference to an item (written with its text when you save; Ctrl+K
on selected text, such as a key, searches for it). Ctrl+B and Ctrl+I mark bold and italic.
The toolbar's **Code block** turns the paragraphs or headings at the caret, or the selected
ones, into one code block of their text as shown (a link or reference becomes its label); in
a list or quote it adds an empty code block after it. In a list, Tab nests an item and
Shift+Tab moves it out; Enter on an empty item or
Backspace at an item's start moves it out too, and at the top level ends the list with a
paragraph. What it cannot show as written (tables, code blocks, HTML, footnotes) stays
as it is, as a block whose Markdown you edit with **Edit source**, a block you leave
alone keeps its bytes, and a paragraph you edit keeps its line breaks. When an agent changed the item while you edited, **Compare** shows
word by word what it changed and what you changed from the text you both started from.

In the item pane a [derived field](#the-model-tyr-modelyaml) carries a Σ, its template as
the tooltip; it is not in the field form, and without a value it says which field it needs
(`— needs sequence`). A field of [several lines](#the-model-tyr-modelyaml) is shown below
its name, Markdown as the text is drawn, cut to 8 lines with **Show all**; the field form
gives it a box of several lines, and a Markdown field's **Edit** opens the editor above for
it (in place in Document, else in Browse), with the same drafts, **Compare**, **Keep
mine** and **Use theirs**, but no references. A change to the item that leaves the field
as it was asks nothing. Browse shows such fields below the item's text, and Document and
Search those the layout places before or after the text, each under its name.

An assistant can point you at what it did with `tyr_point` (or `tyr point` on the command
line): every open window shows a card with its message and the places, in order (an item,
a document, a link to review, an item's changes, the problems in a file). **Start** and
**Next** take you to each place in turn and tick it, in every window; **Later** keeps the
request behind the flag and count in the header, **Dismiss** drops it and **Done** closes
it. A place that changed since, or a link someone already reviewed, says so. Nothing moves
without your click, and the assistant does not wait for you: it can ask later what you
did. A terminal UI started with `tyr tui --mcp` gets the same requests beside the web UI,
and an answer in either counts in both.

**Ctrl+F** in Browse or Document finds text in what the view shows: the item's fields,
title and text, or the document's items and the text between them (not what **Items
only** hides). Every match is marked, **Enter** and **Shift+Enter** step through them, and
**Esc** closes the bar; Ctrl+F again in the bar is the browser's own find.

A click anywhere on a row or card of an item selects it: in the tree, the document, the
inspector's links, the check and the activity. Items are marked with an icon for an error,
a warning, or a change by an agent or on disk since you looked (the help lists them). The
item pane always shows the focused item: choosing a row in Review, Impact or Check focuses
its item, and Review and Impact open on the focused item's row, else on their first row;
after **Mark reviewed** Review goes on to the next link, as the TUI does. Every
view has its own address, so the browser's back and forward, bookmarks and shared links
work, and a link to an item shows where it goes. A link to an item of an external project
opens it in that project (served beside this one), from Browse and from the item pane; one
whose project is not available says so.

The tree starts folded: a group opens when you unfold it, when the focused item is in it
(by the tree, a link, a search or a document; it folds again when the focus moves on from
outside the tree, unless you unfolded it) or when the filter matches in it, and
switching between by trace and by files keeps the focused item in view. While obsolete
items are hidden, an item whose upstream items are all obsolete is a root, as in the TUI.
The buttons beside
**Show obsolete** unfold the whole tree, or fold it around the focused item: only the rows
leading to it stay, each group's others behind a row **N more** that shows them again; by
files the documents sit in their directories, as in the terminal UI, and every directory
and document stays listed, folded. **Problems** (⚠) and **Changed** at the right
end of the filter box filter the tree to the items with a problem or changed since you
looked, each with how many it keeps; the box shows the one chosen as a chip (× or **Esc**
removes it, typing replaces it).

**Current**, between your pinned items and the tree, is the trace of the focused item, as
`tyr trace` gives it: its upstream items with the roots at the top and each chain down to
the item, as the tree shows them, then the item, then what is below it, two levels
unfolded (deeper groups are read when you unfold them; a group of more than 20 shows its
first 20 and **N more**, upstream too, and a first level of more than 20 leaves the second
folded). An item with more than 20 items directly upstream shows those instead, nearest it,
each folded over its own upstream. Each row names the link to the row it hangs under, and its
tooltip says the link in words ("SW-1 refines SYS-1"); another project's item is
PROJECT:KEY, PROJECT the last part of the project's id as in the terminal UI, and opens in
that project. Current follows the focus wherever it moves, except
to a row chosen in Current itself: the rows stay where they are, so you can walk the trace,
and the crosshair in its header, `.` or **Trace from here** in the palette traces from the
item you are on. Its header folds it; unfolded it takes a share of the tree's height, set by
dragging its lower edge (as the pinned items'), so the tree below does not move as the
focus does.

Drag the edge of the tree, the item pane or the Document outline to resize it (or focus the edge and press ← →; a double-click resets it), and close or open it with its
button, `t`, `i` or `o`; a closed pane is a narrow rail that opens it again. The browser
keeps the widths and what you closed. Review, Search, Impact and Log start with the tree
closed, each keeping its own choice; Model starts with both the tree and the item pane
closed, keeping its own choice of each. A window too
narrow for the panes closes the item pane, then the tree, then the outline, on its own until it is wider
again; opened from its rail, such a pane slides over the view (**Esc** or a click outside
closes it). Below 760 pixels the panes are shown one above the other.
In the Log, Impact and Review, drag the border between the list and what is beside it
(or focus it and press ← →) to share the width between them; each keeps its own. The
list and the diff beside it scroll on their own; another row chosen shows its diff from
the top. Click in either (or Tab to it) and **Page Up**, **Page Down**, **Home** and
**End** scroll it. The switches above a diff stay in view as it scrolls.

**Review** (`5`) lists the links to review; beside the list, the chosen link's item and the
linked item that changed are shown one above the other, as in the terminal UI: the item as
Browse shows it, and the change since the link was reviewed, word by word, with **Mark
reviewed** (`R`). The list and each card scroll on their own; drag the border between the
cards (or focus it and press ↑ ↓) to give either more room. A linked item with no change
since the review is shown as it is now, saying so; with changes, as it is now under the
diff. When what changed cannot be shown (never reviewed, no version control, the version
reviewed not in the history), it is shown as it is now under the reason, as in the
terminal UI; a linked item of another project that is in no repository has no version
control (`history` false in `tyr review --list --format json`). Links another project
writes to items here are reviewed there: under the list's intro a line says "1 link from
PROJECT waits for review there." with **Review there →**, which opens that project's
Review on the link. In the item pane a link's `suspect` or `unreviewed` goes to its row in
Review, in the project it is written in. In Check, a `suspect-link` or `unreviewed-link`
warning has a **Review** button that opens Review at its item.

A diff's text (Log, Impact, Review) reads as **Rich text** at first, as the terminal UI's
rendered diff: each heading, paragraph, list item, table row and line of code compared as
it reads, the changed words marked inside it, a block added or removed shown whole, a
list's numbers no change. **Markdown** shows the text as written, line by line. The switch
sits above the diff, left of **Inline | Side by side**; `v` and `s` switch them, and each
choice is kept. A block whose Markdown alone changed (emphasis written otherwise, a
link's address) is marked `≈` (the terminal UI notes such a change only when nothing else
changed); when only the Markdown changed, not what it shows, the
diff says so and offers **Markdown**.

- The browser app is built into tyr. A tyr built from source without it serves a page
  saying how to build it: `cargo xtask web` (needs the `wasm32-unknown-unknown` target and
  `wasm-bindgen-cli` of the version in `crates/tyr-web/Cargo.lock`), then build tyr again.
- It listens on loopback only, unless `--host ADDR` and `--allowed-host HOST` say otherwise;
  pages of other sites cannot use it, and every write goes through tyr's operations, with
  the [write lock and hashes](#editing-behaviour) that keep writers from overwriting each
  other.
- `--port N`, or `webui.port` in [tyr-config.yml](#your-configuration-tyr-configyml), fixes
  the port; `webui.browser` names the browser.
- `--readonly` changes no file. The web UI changes whichever project you choose in the top
  bar, an external one (↗) included, through that project's model, as `tyr --project ID`
  does; such a write's notice names the project, and also this project's links it made
  suspect or left pointing to an obsolete or deleted item. An external this project's
  model marks `readonly: true` is read-only (" · read-only" in the selector). An item of
  another project shown here is edited in its project: "edit it there" goes to it.
  `--write-externals` (with `--mcp`) lets the agent change the external projects too.
  Where a project is read-only, the web UI says why in place of what would write
  (Read-only; on Review's card, for a marked external, the `tyr -C DIR review ITEM --to
  TARGET` command that marks the link in its own directory), and `e` and `R` say it too.
- The app ships its fonts, IBM Plex Sans and Mono and Source Serif 4 (SIL Open Font
  License), and Lucide's icons (ISC licence): their licences are in `crates/tyr-web/static/`.

## Your configuration: `tyr-config.yml`

Settings that belong to you rather than to a project live in `tyr-config.yml`: the editor
that `tyr edit`, `tyr create --edit` and `e` in the TUI open at the item's line, whether
the TUI starts with the mouse on, how often the web UI, `tyr mcp --port` and the TUI walk
the whole tree, and the web UI's port and browser:

```yaml
editor:
  command: code --wait --goto {file}:{line}:{column}   # or: nvim +{line} {file}
  windows_paths: auto      # WSL: Windows editors (.exe) get Windows paths; always | never
tui:
  mouse: true              # the TUI starts with the mouse on (M toggles it while it runs)
watch:
  walk_every: 15           # seconds between walks through the whole tree (1 to 86400)
webui:
  port: 7878               # the port tyr webui serves on; else a free one
  browser: firefox --new-tab   # the browser it opens; else $TYR_BROWSER, $BROWSER, the system's
```

The UIs that stay open look at the model, the directories and the files with tags every
2 s, so an edit, or a file added, removed or renamed, shows within 2 s. A file without tags
that gains its first one in place (appended to, or saved by an editor that writes in place)
is found by the walk every `walk_every` seconds; `r` in the TUI walks at once, and the web
UI's file watcher reports most such edits at once. A walk costs one look per file in the
tree: raise the period for a very large tree on a slow or network drive.

`{file}`, `{line}` and `{column}` are filled in; without `{file}` the file is appended
(with the line, for editors tyr knows). The command is split into words like a shell
would, or given as a list, and runs without a shell. Without the setting tyr uses
`$VISUAL`, then `$EDITOR`, then vi (notepad on Windows).

| System | Place (the first that applies) |
|---|---|
| any | `$TYR_CONFIG` |
| Linux, WSL | `$XDG_CONFIG_HOME/tyr/tyr-config.yml`, else `~/.config/tyr/tyr-config.yml` |
| macOS | `~/.config/tyr/tyr-config.yml` if it exists, else `~/Library/Application Support/tyr/tyr-config.yml` |
| Windows | `%APPDATA%\tyr\tyr-config.yml` |

`tyr config` shows the place, the editor in use, the mouse setting and the walk's period; `tyr config --init` writes a commented
file there.

## Tab completion

Completion is dynamic: item types, link types (only those FROM may use), field names and
enum values, and item keys and ids come from the project you are in. For a multiple field it
offers the values after each comma, after `+=` the values the item lacks and after `-=`
those it has.

| Shell | Add to | Line |
|---|---|---|
| bash | `~/.bashrc` | `source <(tyr completions bash)` |
| zsh | `~/.zshrc` | `source <(tyr completions zsh)` |
| fish | `~/.config/fish/config.fish` | `tyr completions fish \| source` |
| PowerShell | `$PROFILE` | `tyr completions powershell \| Out-String \| Invoke-Expression` |
| elvish | `~/.config/elvish/rc.elv` | `eval (tyr completions elvish \| slurp)` |

## Editing behaviour

`create`, `set`, `link`, `unlink`, `obsolete`, `delete`, `review`, `doc --replace|--add`,
`model --replace|--content` and `check --fix`, over MCP too, and the TUI's actions, which go
through the same operations, re-read the file they change, keep its line endings
(LF or CRLF), byte-order mark, indentation and comment style, change nothing else, check
that the result parses back to the intended change (the model: that it is a valid model),
and replace the file atomically. A link is written in
the style of the item it is added to: into the tag block of its closing tag, or as a plain
tag.

Several programs may write at once (an assistant over MCP, the TUI, the command line):
each write holds the project's write lock, in the user's runtime directory, never in the
project, so two writers never take the same key. Editors ignore that lock; for them,
`show --format json` (and `list --full`) gives each item's `hash`, and `set`, `link`,
`unlink`, `ref`, `obsolete`, `delete` and `move` take `--expected HASH` (MCP `expected`):
the write is refused with a conflict, and nothing written, when the item changed since it
was read. `model --raw` gives the model file's hash for `model --expected`, and `doc FILE
--format json` each prose part's for `doc FILE --replace … --expected`.

A write holds the lock only while it writes: standard input (`--text -`, `--from -`,
`NAME=@-`, `model --content -`) is read before the lock is taken, and `create --edit` releases it before your
editor opens. A writer that finds the lock held waits for its turn (in the order they came
within a program, in the system's queue across programs: never passed by one that came
later while it pauses), and after 1.5 s says whom it waits
for: `waiting for another tyr writing to this project (pid 4242: tyr check --fix)` (the
command line on standard error, the TUI in its status line, the web UI as a notice). It
gives up with an error of kind `busy` naming that pid after 60 s on the command line, 30 s
over MCP and in the web UI, and 3 s in the TUI, which waits on the thread that draws;
`TYR_LOCK_WAIT=SECONDS` sets the limit for all of them (the TUI's only to less). A stuck
holder can be ended by its pid; the lock is released when its process ends, however it
ends.

The lock and the registrations of running UIs live in the user's runtime directory
(`$XDG_RUNTIME_DIR/tyr` on Linux, `~/Library/Caches/tyr` on macOS, `%LOCALAPPDATA%\tyr`
on Windows, or `TYR_RUNTIME_DIR`). Every program writing to a project must use the same
one: a tyr started with another `TYR_RUNTIME_DIR` (or under another user) takes another
lock and does not wait for the others. Keep it on a local disk: on a network drive (NFS)
two writers might write at once ([ADR 0022](docs/adr/0022-concurrent-writes.md)).

Known issue: `tyr edit`, `tyr create --edit` and `e` in the TUI open the whole file in your
editor, and the editor's save replaces the file. A change written to that file meanwhile (by
an assistant over MCP, the command line or another window) is lost when you save, and tyr
does not say so; some editors warn that the file changed on disk. Don't let an assistant
write to a file you have open in your editor, or reload it there before saving. The web
UI's editor does not have this problem: it refuses a save over a change made meanwhile.

## Environment

| Variable | What it does |
|---|---|
| `TYR_CONFIG` | Your configuration file, instead of the usual place ([Your configuration](#your-configuration-tyr-configyml)). |
| `TYR_PROJECTS` | Where external projects are, for the session: `ID=PATH` entries ([Several projects](#several-projects)). |
| `TYR_RUNTIME_DIR` | The runtime directory: the write lock, the registrations of running UIs, MCP tokens ([Editing behaviour](#editing-behaviour)). |
| `TYR_STATE_DIR` | Your state directory, where your [pinned items](#pinned-items) are kept, instead of the platform's. |
| `TYR_LOCK_WAIT` | How long a writer waits for the write lock, in seconds, before it gives up as `busy`. |
| `TYR_LOCK_TRACE` | A file to which every tyr appends a line per write lock requested, acquired and released and per phase of a write (below). |
| `TYR_MCP_TOKEN` | The bearer token of MCP over HTTP when `--token` is not given. |
| `TYR_WATCH` | `poll` turns the server's file watcher off (`tyr webui`, `tyr mcp --port`, `tyr tui --mcp`): it then looks every 2 s and walks as configured. |
| `TYR_BROWSER`, `BROWSER` | The program that opens a web address (`tyr webui`, links in the TUI), unless `webui.browser` in your configuration names one. |
| `VISUAL`, `EDITOR` | Your editor (`tyr edit`, `create --edit`, `e` in the TUI). |
| `NO_COLOR` | No colours, as `--color never`. |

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

## Validating tyr

A team that relies on tyr's reports in a safety-related project validates the tool in its own
environment: [docs/validation.md](docs/validation.md) says which uses of tyr can be
classified (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports), what tyr
provides for each (the requirements marked with the use, the cases that verify them,
`tyr self-test`, `--stamp` and `tyr report`), how to run it and what is left to the team.
[docs/development-process.md](docs/development-process.md) describes how tyr is developed
and checked, and what that process lacks; [docs/known-issues.md](docs/known-issues.md) lists
the known malfunctions and limits per version, and [CHANGELOG.md](CHANGELOG.md) what changed
in each classified use, version by version.

## Development

The workspace has three crates: `crates/tyr-core`, the library with all of tyr's logic and
its API; `crates/tyr`, the `tyr` binary with the CLI, TUI and MCP frontends; and
`crates/tyr-server`, the web UI's server, also serving MCP over HTTP. The browser app
`crates/tyr-web` and the build tasks `xtask` are workspaces of their own. The binary's
default cargo features are `tui`, `mcp`, `mcp-http` (`tyr mcp --port`) and `webui`. See
[docs/architecture.md](docs/architecture.md) for the design, how to add an operation, a
frontend or a file format, and [docs/adr/](docs/adr/) for the decisions behind it.
Diagnostic codes are listed in [docs/diagnostics.md](docs/diagnostics.md).
Notes for coding agents are in [AGENTS.md](AGENTS.md), with skills in `.claude/skills/`;
`skills/tyr-requirements` is the skill shipped to users (also `tyr guide`), and
`docs/agent-trials/` measures how agents fare with it.

```sh
cargo xtask verify                          # fmt, clippy, test, check --strict, coverage
cargo xtask verify --web --full             # also the web UI (release wasm and its size
                                            # budget) and CI's feature matrix
cargo build -p tyr --no-default-features   # CLI only
```

`cargo xtask verify` runs clippy and the tests with and without default features in
parallel, the latter in `target/slim`, and prints one line per step; `--jobs N` (or
`TYR_VERIFY_JOBS`) caps its parallel build jobs, by default at 70 % of the cores, while
each lane's tests run on 8 threads, or its jobs if more (`TYR_TEST_THREADS` to change
it). `--web` adds the browser app's checks and quick build; `--full` adds CI's feature
matrix, tyr-core built for wasm32, its dependency rule, and clippy on CI's pinned Rust, also for Windows and
macOS when those targets are installed (with `--web`, the app's clippy on that Rust, its
release build on that Rust and its size budgets). CI runs clippy, the tests and the build without
frontends, with `--locked`, on Linux, macOS and Windows on Rust 1.93.1, and on Linux also
fmt, `tyr check --strict --unscanned` and `tyr coverage` on the repository, the tests without
frontends, the feature matrix, tyr-core for wasm32 and its dependency rule; a job checks
the web app's fmt and clippy, builds it with `wasm-opt` and checks its size budgets, and a
non-blocking job runs clippy and the tests on the latest stable Rust; `cargo deny`
checks the dependencies' licences, sources and advisories (`deny.toml`). A signed tag
`vX.Y.Z` makes a release (`.github/workflows/release.yml`; `cargo xtask release-check
vX.Y.Z` first, or `--dry-run` for the version not tagged yet). tyr's own
requirements are tyr items under `reqs/`, and every test is an item that verifies one:
`tyr check` and `tyr coverage` must stay at 100 % coverage. A change to a classified use goes
into the `[Unreleased]` section of [CHANGELOG.md](CHANGELOG.md) under "Classified uses",
naming every case whose `expected.json` it changes.
