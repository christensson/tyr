# ADR 0015: References in text

Status: accepted (2026-12).

## Context

Requirements mention other items: "as SW-12 requires", a section that lists the
requirements of a feature. Written as plain text, such a mention is not checked, goes stale
when the item's key or title changes, and is no link on the code host. Trace links
(`<tyr-link>`) are the wrong tool: they say how items relate for coverage, and they are
written apart from the text.

## Decision

- A `<tyr-ref target="…"/>` names an item in text: an item's text, or a document's text
  outside items. Optional attributes: `project` (an item of an external project, as on
  `<tyr-link>`) and `show`, `key` (the default) or `key-title`.
- The content between the tags is tyr's. It is the target's key (else its short id), with
  `key-title` also its title. In a Markdown file it is a link to where the target is
  written, relative to the referring file: with the anchor of the target's first heading,
  or `#L<line>` (its opening tag) for an item in a source file. Code hosts (GitHub, GitLab)
  drop the unknown tag and keep its content, and CommonMark parses Markdown between
  inline tags, so the link works there. A reference stays on one line inside a paragraph:
  a tag alone on its line starts an HTML block, where Markdown is not read. In source
  comments the content is plain text.
- Anchors are named as the file type's `anchors` setting says: `github` (the default) or
  `gitlab` (runs of `-` made one); repeated headings are numbered as renderers do.
- An item of an external project is linked only when the model gives the project's `path`:
  elsewhere its place differs between checkouts.
- `tyr check` reports `dangling-ref` (error), and warns `stale-ref` (empty or out-of-date
  content, or a target named by key or short id), `ref-to-obsolete` and `misplaced-ref` (in
  an `xml tyr` block, or written over several lines). `tyr check --fix` writes the content,
  and the id of a target named by key or short id. The line of a source-file target is
  part of the link, so editing above it makes references stale; fixing them is one command.
- References are never fenced (this amends ADR 0008): in a tag block their link would show
  as code.
- A reference's content is left out of the item's review fingerprint (ADR 0006), so a
  change to its target's title or place does not make links to the item suspect. Its tags
  are left out of the item's title. A reference is not a link and counts for no coverage
  rule. A tag in a code span or a code block is an example, not a reference: it stays in
  the fingerprint as written (links to an item whose text shows such an example became
  suspect once when this was settled).
- A `<tyr-list>` holds references; the document view shows their items as blocks, by a
  layout (`layout="…"`, else the document's). Between the references stands Markdown that
  code hosts render (a bulleted list). Showing items as blocks is the list's job, not a
  `show` value of the reference: one tag keeps one grammar (inline), and a later
  `<tyr-table>` and `<tyr-query>` (items by a query) fit beside it.
- A `<tyr-query q="CEL"/>` in a list adds the items a query finds (as `tyr list -q`),
  among the list's references in file order; `sort` (`file`, the default, or `key`, with
  numbers compared as numbers), `limit`, `project` and `show` (`key-title` by default)
  shape them. Its content is tyr's like a reference's: `tyr check --fix` writes the items,
  one `- ` line each (blank lines around them in Markdown, so that a tag alone on its line
  does not swallow them in an HTML block; the comment's prefix in a source comment), so
  that the code host shows the list and a change in it shows in the diff. `tyr check`
  warns `stale-query` when the content is not what the query finds and reports
  `invalid-query` for a query that fails. The model can keep the content out of files
  (`write_results: false`, default `true`): then the content is to be empty and only
  tyr's views show the items. The content is left out of the fingerprint; the query's
  attributes stay in it. A query runs once per snapshot (cached in the project's graph).
- **Text waits for an answer** (amended 2026-12). While a query can't be answered (its project
  is not listed or not there, it is malformed, fails or asks for what cannot be there), no
  command rewrites its text or the rows of its table: finding nothing then says nothing of what
  was asked for, and the rows taken out would be a loss that reads as a decision. The fault is
  reported, not the text as stale. A query that is answered and finds nothing empties its text.
- A `<tyr-table columns="…">` holds references and queries like a list and shows one row
  per item, with the columns it names (`tyr list --select` names and fields). Its
  children hold no text; tyr writes the rows after them: a pipe table in Markdown (the key
  a link), and in a source comment, where only ASCII fits, a grid of columns two spaces
  apart, or, when the grid is wider than the file type's `line_width` (100 without one),
  one record per row (`Heading: value`, aligned, wrapped, `---` between records), as a
  terminal shows a table too wide for it. Where a table is read, a line above it says what its
  queries ask and find (`refs::Caption`), "not known" where one has no answer: rows alone don't
  tell which project they come from, nor that some are missing. It is never written. In a documentation comment (`///`, `//!`,
  `/**`, `/*!`) the rows go in a ```` ```text ```` fence between blank comment lines:
  rustdoc and Doxygen render the comment as Markdown, which runs a grid's rows together
  and takes its dashes, or a record's `---`, for a heading underline. The comment style
  decides, with no setting. A model-wide `line_width` is the default for
  every file type, and a file type's `write_results` overrides the model's. `stale-table`
  warns about rows not as tyr writes them; they are left out of the fingerprint.
- `tyr ref` writes them all: a reference in place of a mention, items into the last list
  or table (or a new one), and a query (`--query`) into a list or table, then their text
  as `check --fix` writes it, so that what one call writes is current at once.
  Elsewhere in a text, a list or table is written as its tags with `set` or `edit_doc`,
  and `tyr check --fix` writes its content (the web editor does so at the caret; amended
  2026-12).
- **`set` writes a new key where the old one shows** (amended 2026-12; it left this to
  `tyr check --fix` before, and the web UI ran both). The references, lists, tables and link
  texts (ADR 0016) that the new key puts out of date are written in the same write, by the
  core, for every front end: exactly what `tyr check --fix` would write because of the key.
  Worked out by doing it, in memory: what is out of date after the key's change and was not
  before.
  - Text out of date before for another reason stays, is named in the answer and is still
    reported. So is what the rest of the same `set` puts out of date, such as a new title.
  - A link or reference that names the item by the old key gets its id: it would lead nowhere.
    A link the model does not allow is left and named, as `tyr check --fix` leaves it.
  - The old key in plain words, in a query's own text and in the model may mean something
    else: listed, never written. So are the other projects, whatever their `readonly` says:
    only their own `tyr check --fix` writes in them. A query whose list loses the item by it is
    named apart from those that only hold the word.
  - All files or none. A file with an unresolved merge conflict that shows the key refuses
    the change, with `--check` too: tyr writes in such a file only to remove the markers, and
    a key changed in some places only is what this ends. A file that cannot be written puts
    the others back. A reference in a blockquote is written, as `tyr check --fix` does.
  - A target by key that found nothing and that the new key makes valid was broken before:
    it is left, reported, for `tyr check --fix`.
  - A key derived of a field (ADR 0026) counts when `set` changes that field of the item; not
    when it is made of the title or of a document's field, whose references wait for
    `tyr check --fix`.
- A query that needs a key no item has is a warning (`unknown-key`, amended 2026-12): its list
  silently lacks an item whose key changed. Only `==` and `in` that have to hold count; a key
  left out (`!=`), a prefix or a pattern asks for no certain item. A file that no item is in
  (`doc.key ==`, `file ==`) is told by the same rules. `tyr list -q` says nothing:
  whether a key exists is a fair question.
- A file with references, lists or a `<tyr-doc>` tag is a document even without items:
  `tyr doc` lists it and `tyr check` checks it.

Rejected alternatives:

- Markdown links alone (`[SW-12](sw.md#…)`): tyr cannot tell them from other links, and
  nothing names the target by id.
- `show="item"` on the reference for a block: a tag that is inline or a block by an
  attribute, with different rules for each.
- Copying the target's text into the referring file: two copies of a requirement.

## Consequences

- Changing a target's title, its key by hand in an editor, or lines above it in a source
  file makes references stale until `tyr check --fix` runs; `--strict` CI then fails on the
  warning. A key changed with `set` does not (amended 2026-12).
- Content written by hand inside a reference is replaced; wording of one's own goes
  outside the tag.
- With stored query results, a change to any item can make a query in another file stale:
  creating a draft makes the "not yet approved" list stale until `tyr check --fix` runs.
  That is the price of a list the code host shows and a diff that tells; projects that
  prefer quiet files set `write_results: false`. The rows of a selection item are written all
  the same (amended 2026-12): they are what was reviewed (ADR 0047).
