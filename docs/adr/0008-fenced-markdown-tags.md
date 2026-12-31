# ADR 0008: Markdown tags in `xml tyr` code fences

Status: accepted (2026-12). Amended by ADR 0015: references are never fenced.

## Context

Renderers such as GitLab and GitHub drop unknown HTML, so plain `<tyr-…>` tags vanish from
rendered Markdown. tyr used to write each tag as a code span alone on its line. Those spans
need a blank line between them to render on separate lines, so every field, link and the
closing tag became a paragraph of its own, scattered through the item. Readers want an
item's tags shown together, apart from its text.

## Decision

- In Markdown files, a fenced code block whose info string has `xml` as its first word and
  `tyr` among the others (case-insensitive) is a **tag block**. Its content is scanned for
  tags. Its fence lines are blanked in both views, so they are never item text. Any other
  fence, and every fence in a source comment, stays an example.
- `xml` comes first so that renderers highlight the tags. `tyr` marks the block as tyr's
  own, so plain `xml` examples in documentation are not read as items.
- **An opening tag alone in another fence is told** (`item-not-read`). An example shows an
  item whole; an item in a wrong fence never is, since its text stands outside. A warning, not
  an error: a document may show half an item. So it turns `tyr check --strict` red, and not
  `coverage --strict` or `events --strict`, whose counts lack nothing for an example. An item
  whole in one wrong fence stays unsaid: that is how an example looks.
- The model's `tags` setting on the markdown file type has two values: `fenced` (the
  default) and `hidden` (plain tags). `visible`, the earlier name, is read as `fenced`.
- tyr writes one block with the opening tag above the item's text, and one with the fields,
  links and closing tag below it. A new link goes into the block that holds the closing
  tag. A block left empty by a removed link is removed with its fences.
- Code-span tags are still read. `tyr check` reports them, and items mixing styles, as
  `tag-style`, and `tyr check --fix` rewrites each run of adjacent tags as one block. Every
  attribute is kept byte for byte (ADR 0006).
- **Of a tag and a code span, what starts first wins**, as in CommonMark. Backticks in a value
  are part of it; a tag inside a code span is an example. Code used to be blanked before tags
  were read, which left values with spaces where the code stood: a key that was none, a query
  that asked for something else. Where a tag parses only with its code blanked (a `"` between
  the backticks), it is told as `malformed-tag`, not read: a selection with such a query is
  then not known, instead of empty.
- Text inside a tag block that is not a tag still counts as item text, but `check` warns
  (`text-in-tag-block`), since renderers show it as code.

Rejected alternatives:

- Code spans joined by hard line breaks (`` `…`\ ``): tedious to write and easy to break.
- Indented code blocks: they clash with lists and other indented content.
- `<details>` or `<pre>`: renderers strip unknown tags inside them, too.
- HTML comments: they hide the tags, which `tags: hidden` already offers.

## Consequences

- Rendered files show each item as its text between two small highlighted blocks.
- Existing projects convert with `tyr check --fix`; ids, fields, links and text are
  unchanged, which `tyr list --format json` before and after confirms.
- An unclosed tag block runs to the end of the file, as in CommonMark. The item inside it
  then reports `unterminated-item` as usual.

## Addendum: references

`<tyr-ref>` and `<tyr-list>` (ADR 0015) are never fenced: their content is a link that
must render. `check` reports one in a tag block as `misplaced-ref`, and `tag-style` does not
count them.

## Addendum: long opening tags

An item with several attribute fields gives an opening tag well past 100 characters.

- `line_width` on a file type (off by default) sets the longest line for an opening tag.
  tyr writes a longer one with id and type on the first line and each other attribute on
  a line of its own, indented two spaces. A change to one field then touches one line of
  a diff.
- The continuation prefix follows the comment style, not the text before the tag: a line
  comment repeats its marker (never code before it), a starred block its ` * `, other
  blocks only indentation, and a Markdown list item its content indentation. One helper
  serves new items and rewraps, so both agree in every built-in and declared format.
- `check` warns `long-tag` and `check --fix` wraps, copying attributes as written. Every
  rewrite is read back and refused if any item changes.
- Items in Markdown blockquotes are not restyled or wrapped into blocks: tyr reads no
  fences inside blockquotes.

