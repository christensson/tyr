# Software requirements: references

```xml tyr
<tyr-item id="859d7fd0-797e-46b2-ba96-ea0868558036" type="sw-req" status="implemented">
```

### Reference syntax

tyr shall read a `<tyr-ref target="…">` node, with optional `project` and `show` (`key` or `key-title`) attributes and optional text, as a reference to an item, both in an item's text and in a document's text outside items, and a `<tyr-list>` node as a list of the references it holds. It shall report a reference without a target or with another `show` as malformed, and a reference or list in an `xml tyr` block, or a reference written over several lines, as misplaced.

```xml tyr
<tyr-field name="key">SW-TREF-1</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="95aeaba3-f424-4501-b362-0b58be4696c7" type="sw-req" status="implemented">
```

### Reference text

tyr shall write as a reference's text the target's key, else its short id, followed by a colon and its title for `show="key-title"`. In a Markdown file the text shall be a link to the target's file, relative to the referring file, with the anchor of the target's first heading (named as the file type's `anchors` setting says: `github`, the default, or `gitlab`) or, for an item in a source file, the line of its opening tag (`#L12`). A title written into Markdown (a reference, the rows of a list or a table, a report) shall read there as itself: outside code spans, brackets, backslashes and the `*` and `_` that would be emphasis get a backslash, and one between two letters or digits only where it would be lost otherwise. An anchor made by an earlier version of tyr, which left out some `_` and `-` that code hosts keep, shall still lead to its heading. An item of an external project shall be linked only when the model gives that project's `path`.

```xml tyr
<tyr-field name="key">SW-TREF-2</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cea337a6-7328-431c-bf64-ebdfcdf5669f" type="sw-req" status="implemented" uses="U2">
```

### Reference checks

tyr check shall report a reference to an item that does not exist as an error (`dangling-ref`; when a loaded project listed under externals has the item, it shall name that project and the attribute to add; for a target written as `PROJECT:ITEM` with a project the model knows, which a command takes and a tag does not, it shall give the `target` and the `project` attribute to write, the target by its id where the item is found, and so shall `dangling-link`), one naming a project not listed under externals as `unknown-project`, and as warnings a reference whose text is empty or differs from what tyr writes, or that names its target by key or short id (`stale-ref`), and a reference to an obsolete item from outside an obsolete item (`ref-to-obsolete`). A reference, list, table or query in an `xml tyr` block shall be reported by its own tag's name (`misplaced-ref`). References into an external project that is not available shall be counted in its `external-unavailable` warning.

```xml tyr
<tyr-field name="key">SW-TREF-3</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c9f7594-a78b-4e85-af06-cc3730eae25b" type="sw-req" status="implemented">
```

### Fixing references

tyr check --fix shall rewrite the text of every stale reference, give a self-closing reference a closing tag, and write the id of a target named by key or short id, but for a target whose id does not stand for it (SW-CHECK-55), keeping every other byte of the file, and shall report how many references it rewrote in each file. Given paths (`tyr check --fix PATHS`, `paths` of `tyr_assign_ids` over MCP and of the web UI's write after an edit), it shall fix only what is written in the files there; only the review fingerprints of links elsewhere that a fix would make suspect are written again, as without paths.

```xml tyr
<tyr-field name="key">SW-TREF-4</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="28f2a3ec-ce79-43b6-b5aa-28db3fde576d" type="sw-req" status="implemented">
```

### References leave items unchanged

A reference's text shall not count in the review fingerprint of the item it is written in, so that a change in its target's title or place does not make links to that item suspect, and reference and list tags shall not appear in an item's title.

```xml tyr
<tyr-field name="key">SW-TREF-5</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1f35b15d-bd9a-4a18-8c93-f93e7fd69096" type="sw-req" status="implemented">
```

### Keys written as plain text

With `plain_keys: warn` or `fix` in the model, `tyr check` shall warn (`plain-key`) about each key of an item of this project that is not obsolete, written as plain text, as a word of its own, in the text of an item that is neither obsolete nor in a quote, or in a document's prose between items, where `tyr ref` could write a reference and nothing else reads the word: not in tags, references, addresses, paths, front matter, formulas, nor in what Markdown reads as code, a link (shortcut links and their definitions too), HTML (comments too) or a heading, over several lines, in a list or quote and after a byte order mark too, the indentation in a source comment counted from its marker, and not an item's own key in its text. The warning shall name the `tyr ref` command, or, for a key that stands several times in the same text, `tyr ref FROM --all` (how to write one by hand, when a listed project has the key too, which `--all` leaves); with `fix`, `tyr check --fix`. A key two items share, that of an item whose id another item has or is no UUID, and keys of other projects, shall not be looked for. With `fix`, `tyr check --fix` shall write each such key as a reference (then completed as any reference by key), and shall record again, and report, the fingerprint of each reviewed link of this project to an item whose text it changed that was current before, in whichever file the link is. Without the setting, keys in text shall not be looked for; any other value shall be a model error. `tyr model` shall show the setting (ADR 0018).

```xml tyr
<tyr-field name="key">SW-TREF-22</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eb32e96a-37e6-4455-a9b3-92ab943aaaa5" type="sw-req" status="implemented">
```

### Documents with references

tyr shall track a file that holds references, lists or a `<tyr-doc>` tag as a document even when it holds no item: tyr doc lists it with its count of items, references and lists, and tyr check checks its references.

```xml tyr
<tyr-field name="key">SW-TREF-6</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="39a8c2bb-1d07-4a92-be38-e1cbf2174244" type="sw-req" status="implemented">
```

### Reference counts

`tyr info` shall count, when a project has references or lists, the references (in items and outside items), how many are stale and how many dangling as tyr check reports them, the items they refer to, the lists, and the documents with references or lists but no item, within the paths given; with no reference and no list it shall show no such counts.

```xml tyr
<tyr-field name="key">SW-TREF-7</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ccd33080-cd78-41b6-add1-bfd99f347f73" type="sw-req" status="implemented">
```

### References shown

tyr show shall list an item's references (`ref →`, the item each names) and the references that name it (`ref ←`, with the item or the place they are written in), marking stale and dangling ones, and shall render each reference as a link labelled with its target as it is now. tyr doc FILE and tyr show --use-layout shall show the items a `<tyr-list>` names where the list stands, with a dashed bar and the place each is held, by the list's layout or else its document's; tyr doc --containing shall also list the documents that only refer to the items.

```xml tyr
<tyr-field name="key">SW-TREF-8</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="48ab8b2b-e670-4125-9514-16649e8186d6" type="sw-req" status="implemented">
```

### References in the terminal UI

The terminal UI shall show a document with references but no items in the Document perspective's outline, with its count of references, and open it on the first item it lists. The Document view shall show the items a list names as cards with a dashed bar and the place each is held, also in the outline, as stops for the arrow keys, and shall render references in text as links. The Item pane shall show the focused item's references both ways; following one (a click, or u, which also opens web links, with a choice when there are several) focuses the item named, or opens the document a reference outside items is written in, keeping the item in focus where that document lists it. In the Document perspective u shall also offer, for a listed item, the document that holds it, opened on the item. The footer shall name what u does for the focused item: open a link, go to a reference, or both.

```xml tyr
<tyr-field name="key">SW-TREF-9</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="15bd7c8b-0138-4327-8548-5009a7a6e88f" type="sw-req" status="implemented">
```

### Writing references

The `ref` operation (`tyr ref FROM TO…`, MCP `tyr_ref`) shall write a reference to TO into the text of FROM, an item or a Markdown document's file (its text outside items), with the reference's text as tyr check --fix writes it and every other byte kept: by default in place of TO's key (or a given mention) where it stands once in the text, outside tags and code, as a word of its own; with `list`, into the last list in FROM or a new one at the end of its text (its lines starting as the text's first line does, never inside a footnote or a list item the text ends with), leaving out items it lists already. It shall refuse a mention that is missing or ambiguous with a hint naming `--mention` and `--list`, and say what it wrote and where. Several keys at once: SW-TREF-29.

```xml tyr
<tyr-field name="key">SW-TREF-10</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c225937b-987d-46ea-8328-9ccef0362f76" type="sw-req" status="implemented">
```

### Writing references in the terminal UI

The terminal UI's actions menu shall offer, for an item of this project, to refer to an item its text mentions by key (picking among those mentioned; refused when it mentions none) and to list an item in its text, both through the `ref` operation, saying in the status line what was written and where.

```xml tyr
<tyr-field name="key">SW-TREF-11</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a" type="sw-req" status="implemented" uses="U2">
```

### Queries in lists

A `<tyr-query q="CEL"/>` inside a `<tyr-list>` shall add to the list the items its query finds, as `tyr list -q` finds them (obsolete ones only when the query uses `obsolete`), after and among the list's references in file order; `project="ID"` shall query an external project, `sort="key"` order the items by key with numbers compared as numbers (else file order), `limit="N"` cut them, and `show` say how they read (`key-title` by default). A query outside a list, or with a missing `q` or an unknown attribute or value, shall be reported with what it takes. A query shall run once per scan. `tyr check` shall warn (`unknown-key`) of a query that needs an item to have a key (`key ==`, `key in`, joined by `&&` and `||`) that no item of the queried project has, and by the same rules of one that needs an item to be in a file (`doc.key ==`, `file ==`, also with `in`) that no item is in, naming the keys or paths, an obsolete item's counting as there, and what to do: resolve an open merge conflict of that project first; give the query the project that has the keys; for another project see whether its copy is up to date; else write the present key or path, or take it out. It shall not warn of a key the query only leaves out (`!=`, `!( )`), of a prefix or pattern, of a comparison with anything but text, or of a project that is not available. `tyr list` shall not warn: whether a key exists is a fair question.

```xml tyr
<tyr-field name="key">SW-TREF-12</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6ac45fa9-55eb-469c-aa85-c1b31141df1e" type="sw-req" status="implemented">
```

### Query text

The text between a query's tags shall be tyr's: `tyr check --fix` shall write the items it finds one per line, `- ` and the item as a reference in that file reads it (a Markdown link in a Markdown file, with blank lines around them so that they render as a list; in a source comment each line with the comment's prefix), and the rest of the file shall keep every byte. `tyr check` shall warn when the text is not what the query finds (`stale-query`), naming the first line of its text that differs, counted in that text (what it reads and what the query gives, a line missing or a line left over) and how many more lines differ, and report a query that fails, or that can never match (SW-LIST-16), as an error (`invalid-query`). While a query cannot be answered (it is malformed, fails or can never match, or its project is not listed or not available), its text shall be left as written by every command and shall not be called stale; what stands in the way is reported instead. A query that is answered and finds nothing shall empty its text, but not over a copy that is another version than the model names. With `write_results: false` in the model, or on the file type (which wins), the text shall stay empty, but in a selection item (SW-TREF-18). A query in a table shall hold no text: the table shows its items. The text shall not count in an item's review fingerprint, but the query shall. `tyr info` shall count queries and the stale and invalid ones.

```xml tyr
<tyr-field name="key">SW-TREF-13</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="72bd15ff-9d80-4b71-ac77-3e9688d99285" type="sw-req" status="implemented">
```

### Queries shown

`tyr show`, `tyr doc FILE` and the terminal UI's Document view shall show the items a document's query finds where the query stands, as they show a listed item, and a query that lists nothing shall say why (no item matches, or the query fails). Rendered item text shall show a query as the items it finds now, each a link. `tyr show` shall list the queries that find an item (`listed_by`), and in the terminal UI `u` shall go from an item to the lists whose query finds it.

```xml tyr
<tyr-field name="key">SW-TREF-14</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae6c8a00-bc5a-4c45-b5a0-180950d9008e" type="sw-req" status="implemented">
```

### Tables

A `<tyr-table columns="key, title, status">` in a Markdown file or a source comment shall hold `<tyr-ref>` and `<tyr-query>` children, mixed, and show one row per item they name or find, in file order. Its columns shall take fields, as SW-TREF-28 says whose, and the names `tyr list --select` takes but `end_line`, `hash`, `link_ids`, `laid` and `tyr-found-in`; `key` shall be the key, else the short id. A table without columns, with an unknown column, or holding a list or a table, shall be reported with what it takes. A reference in a table shall hold no text: the table shows its item. Prose added with `edit_doc` and text set with `set` may hold tables and queries.

```xml tyr
<tyr-field name="key">SW-TREF-15</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1a733861-d0f6-4399-8c09-bbd3fdc0cf65" type="sw-req" status="implemented">
```

### Table text

The text after a table's last child shall be tyr's: `tyr check --fix` shall write its rows, and the rest of the file shall keep every byte. In a Markdown file the rows shall be a pipe table between blank lines, the `key` column a link to each item. In a source comment they shall be ASCII only: a heading row, a row of dashes and a row per item, columns two spaces apart, when that fits the file type's `line_width` (100 when it has none); else one record per item, `Heading: value` lines with the values aligned after the longest heading and wrapped there, `---` between records; a tag in a value shall be written as text (`&lt;tyr-`). `tyr check --fix` shall replace all text after the last child, and a table in an `xml tyr` block shall not be written. `tyr check` shall warn when the text is not the rows (`stale-table`). While one of its queries cannot be answered (SW-TREF-13), or a tag in it is not read (not closed, misspelt, a broken quote), or one of its references has no target or is into a project not listed or not available, the whole text shall be left as written and not be called stale; so shall the text of a table, or of a query in a list, of a selection item (SW-LIST-15) while a query of it names a key or file that is not there (SW-TREF-12) or a reference in the table an item that is not there, as this is reported, and every text of a selection item while it is not known what the item selects (SW-LIST-19); and so shall every text in an item that may be a selection and is not read as one (SW-LIST-19), or below its tag; with `write_results` false for the file it shall stay empty, but in a selection item (SW-TREF-18). The text shall not count in an item's review fingerprint, but the columns and children shall. `tyr info` shall count tables and the stale ones.

```xml tyr
<tyr-field name="key">SW-TREF-16</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a9821e23-943c-4fd0-ab15-6e4960161bff" type="sw-req" status="implemented">
```

### Tables shown

`tyr doc FILE` shall give a document's table with its columns and rows (each with its item and cells), and the terminal UI's Document view shall draw it as a table whose rows can be selected like items, cutting rows too wide with `…`. Rendered item text (`tyr show`, the terminal UI) shall show a table as a pipe table of its rows as they are now, the `key` column a link. In both, a query of the table that fails shall show why, below the rows the table's other children give or in their place.

```xml tyr
<tyr-field name="key">SW-TREF-17</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="319f5f52-c081-494c-9458-8eb74bd3c9f2" type="sw-req" status="implemented">
```

### Results written per file type

A file type's `write_results` shall override the model's for its files, and `tyr model` shall show it. The rows of a selection item (SW-LIST-15) shall be written and compared whatever either says: they are what was reviewed, and without them a change of the selection would pass unseen.

```xml tyr
<tyr-field name="key">SW-TREF-18</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f13a314b-93b1-4286-b32b-731d138e0626" type="sw-req" status="implemented">
```

### Writing queries and tables

The `ref` operation shall take `query` (with `sort` and `limit`): a `<tyr-query>` added after the items, to the last list in FROM or a new one (it implies `list`), with its items written as `check` with `fix` writes them; and `table` (implied by `columns`): the items and the query added to the last `<tyr-table>` in FROM, or with `columns` to a new table with those columns (`key, title` by default), with its rows written. Named items and a query shall mix. A query that fails, a column that is wrong for the projects of the items and the query (SW-TREF-28), or `sort` and `limit` without a query shall be refused before anything is written. In Markdown a blank line shall stand before a query and before an item after one, so that the list renders.

```xml tyr
<tyr-field name="key">SW-TREF-19</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8253e961-a1c9-41a1-b6ce-8d28bc137833" type="sw-req" status="implemented">
```

### Writing queries and tables in the terminal UI

The terminal UI's actions menu shall offer to list the items a query finds (asking whose items where the model lists other projects, then the query, with an example naming the first item type of the project asked) and to add a table of them (asking whose items, then for the columns, `key, title` filled in, with some fields of the project asked named, then the query), then in both for the order, in file order or by key, and a limit, saying how many items the query finds; this project is offered first, unless every query of the item asks one other project already, and the project chosen shall stand in the question for the query; a column that the project asked has not (SW-TREF-28), a project that is not available, a query that fails and a limit that is no number shall be refused at their own question, with what was typed kept; through the `ref` operation, saying in the status line what was written, how many items the query finds and where.

```xml tyr
<tyr-field name="key">SW-TREF-20</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="27c84702-11f0-4064-bc5c-9b90967a6a21" type="sw-req" status="implemented">
```

### Tables in documentation comments

In a documentation comment (`///`, `//!`, `/**`, `/*!`) a table's rows shall be written in a text fence: a blank comment line, ```` ```text ````, the grid or the records, ```` ``` ```` and a blank comment line, so that rustdoc and Doxygen show them as written. The comment style shall decide, with no setting; other comments shall keep the rows without a fence. `tyr check` shall warn about a table in a documentation comment written without the fence (`stale-table`), and `tyr check --fix` shall add it.

```xml tyr
<tyr-field name="key">SW-TREF-21</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e427d6c5-85fc-4684-9705-9caccbfe95c7" type="sw-req" status="implemented">
```

### Placing and removing references

The `ref` operation shall place a new list or table in a document (FROM a file) `before` or `after` an item of it or a heading (after a heading: at the end of its section), with a blank line around it; in an item's text, or for a mention, it shall refuse `before` and `after`. With `remove` and TO it shall take out FROM's references to TO (also a TO no item has, as a reference in FROM names it): a mention becomes the text it reads as, an entry of a list or table goes with its line, and a list or table left with no entry and no query goes whole; with `remove`, TO and `line`, only those in the list or table on that line; with `remove` and `line` alone, the list or table on that line goes whole, its queries and the rows tyr wrote with it. In a document, `expected` with `line` shall be the `list_hash` that `doc` gives for each table and each row of a list, of the whole as it is written: the one that reads so on that line shall be meant, or the only one that reads so elsewhere in the file as it is now; else, changed or with several that read so, nothing shall be written and the answer shall say which. With `line`, the answer shall name the list or table there (its tag, line and query). A removed line after a blank line shall take it along when a blank line, the host's end or the item's tags follow (a blank line before the next entry stays), every other byte shall be kept (CRLF included), and a table that lost a row shall have its rows written again. `edit_doc`'s `add` shall take a heading as `before` or `after` too. In both, `line` shall take the first of several headings that read the same on or after that line. `ref` shall answer with `findings`: what the write changed in the check about FROM. In the TUI's Document, the actions menu shall offer, on an item the open document shows without holding it, to take it out of the list or table that names it (only there: TO with `line`), or, after asking, to remove the list or table whose query finds it, whole, through the same operation, the question naming how many written references go with it. `doc` shall mark a table's row `named` when a reference of the table names it, and give as the table's `written` how many references are written in it.

```xml tyr
<tyr-field name="key">SW-TREF-23</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="55c91e06-1ba3-4448-bc84-bb2bbc67cba0" type="sw-req" status="implemented">
```

### Autolinks in text as readers see it

Text as a reader sees it (an item's text, its `markdown` fields and a document's prose) shall show each match of an autolink rule that applies as a Markdown link to the rule's url, its groups percent-encoded (every byte but letters, digits and `-._~`) and its text the rule's `text`, else the match. A match shall be left as written when it lies in code (fenced, indented or a code span), math, a link or its address, a bare address, a link reference definition, a footnote, an HTML comment or tag, or a reference, query, list or table tag; when it starts or ends inside a word, a hyphen between letters or digits joining one (so `12-BUG-3` and `BUG-3-V2` hold no `BUG-3`); when it holds a line break or `|`; and when it names an item of the project that holds the text or of one its model lists, or lies inside such a name (an id-like run of letters, digits, `-` and `_` around it): a key or another unique field's value, an id, or a short id of 8 hex digits or more that only one id starts with (so `REF-24` in the key `SW-REF-24` stays as written, while a match such as `42-AB-12` that only holds a key `AB-12` as a part is a link). Of overlapping matches the leftmost shall win, at the same place the rule listed first. The rules of the project that holds the text shall apply, also to an external project's items shown in this one. Files, `--plain` text, JSON, MCP results, diffs, fingerprints and `check` shall see the text as written. The browser shall find the same matches as the program, with the same groups, for every rule a model may have.

```xml tyr
<tyr-field name="key">SW-TREF-24</tyr-field>
<tyr-link type="refines" target="55d703e7-576b-433a-b522-3a2cb8230092"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0ed77831-e271-41c6-8494-ac56f34c3bd1" type="sw-req" status="implemented">
```

### Table headings in plain words

A `<tyr-table>`'s headings, written into files and shown in every view, shall be its columns' names as `display.names` gives them in the model of each project it asks (SW-TREF-28), or a field's `label`; its cells shall keep values as written. A model that sets neither `display.names` nor `display.words` shall keep the headings written before (first letter capital, `_` a space; a `label` still applies), as shall a name the style leaves as written; a table whose headings a model change alters shall be `stale-table` until `tyr check --fix` writes them.

```xml tyr
<tyr-field name="key">SW-TREF-25</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3712e218-401c-4529-ab1a-1a09c6b71712" type="sw-req" status="implemented">
```

### Queries over an external project, written

`tyr ref --query QUERY --query-project ID` and `query_project` of `tyr_ref` shall write the query with `project` set to the whole id of the external project ID names (its id, or the id's last part), refuse an ID that is no external of the opened project, naming its externals, and refuse `query_project` without a query.

```xml tyr
<tyr-field name="key">SW-TREF-26</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4a51276f-6e2a-405c-a5e0-409b21322b83" type="sw-req" status="implemented">
```

### What a table asks and finds

Above a table with queries, `tyr doc FILE`, rendered item text (`tyr show`, the terminal UI) and the documents and item texts of both UIs shall show one line in the same words: how many items its queries find together, each counted once; which project the first query asks, its limit and its condition; how many more queries there are, naming each other project they ask; and how many rows come by reference. JSON of `doc` gives its parts as the table's `caption`.

Where a query has no answer (SW-LIST-19) or a tag in the table is not read, the line shall say "not known", or that the rest is not known, never that nothing is found; it shall show that query, and the reason where nothing below the table gives it. A long condition shall be cut at the end of a word outside quotes, shown by `…`; project, limit and count never are. The web UI gives the whole line in a tooltip.

The web UI shows an item's table as its rows are written: where those are not the rows of now, not written yet, or kept out of the file (`write_results: false`), its line shall say so. The terminal UI's line shall be followed by how many of the rows it hides as obsolete.

```xml tyr
<tyr-field name="key">SW-TREF-27</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1c7e82d7-4a42-4809-814b-7b64fa40c887" type="sw-req" status="implemented" uses="U2">
```

### Columns of another project's items

A table asks the projects of its references and queries: its own where a child names none, or where it has no child. A column shall be accepted when it is one of the built-in names or a field of a project the table asks, in any item type. Any other shall be an error at the table that names the projects asked, the nearest name, and a linked project that has the field; the text of the table shall stay as it is written. Where no project asked that is there has the column, and one is not available, the column shall not be judged: the warning about that project shall count it. Nor shall it be judged beside a query, reference or tag of the table that does not tell which project it asks (one the model does not list, not well formed, not read), which is an error of its own. A heading shall be the name that the projects asked which have the column give it, each different name once, in the order they are asked (`Paint grade / Safety grade`); names that differ only in case, blanks, `_` or `-` shall count as one. An item whose project has no such field shall have an empty cell. A wrong column shall not count as a place where items may be missing; in an item of a selection type it shall leave the selection not known. A table that asks its own project alone shall keep the headings it had. Every front end shall show the headings that the core gives.

```xml tyr
<tyr-field name="key">SW-TREF-28</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef" type="sw-req" status="implemented">
```

### Every plain key at once

`ref` with `all` (`tyr ref FROM --all`) shall write every key of an item of this project that stands as plain text in the text of FROM, an item, or a file and then the texts of its items too, as a reference with the text tyr writes, all of them or none, also without `plain_keys` in the model and in a Markdown file without items. What is a plain key shall be what the check warns about with `plain_keys` (not code, headings, links, an item's own key, obsolete items or a longer word), and every other byte shall stay, references that were out of date included. It shall leave, and name with the reason, a key that an item of a listed project has too, one that two items have and one of an item without an id, and name the items in a file whose text it leaves since they have no id or are in a quote. A reviewed link of this project to an item it changed shall stay reviewed when it was current before, and no other: a suspect or unreviewed link shall keep what it records; where a mark cannot be written again, nothing shall be written. With `check` it shall write nothing and answer what it would do. It shall refuse, with `check` too, TO, a file that tyr does not read, an item that is obsolete or in a quote, and every argument that shapes another reference, list or table, and `check` shall be refused without `all`. The answer shall say how many keys became references, in how many items and whether in the file's text, which, and how many links stayed reviewed.

```xml tyr
<tyr-field name="key">SW-TREF-29</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```
