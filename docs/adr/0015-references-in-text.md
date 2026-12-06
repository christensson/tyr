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
- A file with references, lists or a `<tyr-doc>` tag is a document even without items:
  `tyr doc` lists it and `tyr check` checks it.

Rejected alternatives:

- Markdown links alone (`[SW-12](sw.md#…)`): tyr cannot tell them from other links, and
  nothing names the target by id.
- `show="item"` on the reference for a block: a tag that is inline or a block by an
  attribute, with different rules for each.
- Copying the target's text into the referring file: two copies of a requirement.

## Consequences

- Renaming a target or editing above it in a source file makes references stale until
  `tyr check --fix` runs; `--strict` CI then fails on the warning.
- Content written by hand inside a reference is replaced; wording of one's own goes
  outside the tag.
