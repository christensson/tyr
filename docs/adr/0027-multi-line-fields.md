# ADR 0027: Field values of several lines

Status: accepted (2026-12).

## Context

A field held one line. A rationale, a note on how an item is verified, or the assumptions
behind a number need several, often with a list or emphasis. Written into the item's text
they cannot be queried, laid out or left out of a table; written into a one-line field they
lose their form.

## Decision

- **Two kinds.** `type: text` holds plain text of several lines, `type: markdown` formatted
  text. Values are kept with their line breaks; leading and trailing blank lines, trailing
  spaces and the common indent are dropped and blank lines run together, as for any field
  body. `\r\n` reads as `\n`.
- **Where they may be.** Not `unique` (a key is one line), not `multiple`, not among the
  documents' fields (a document's fields sit in one tag), and not `left` or `right` in a
  layout, which have one line of room: `before` or `after`. These are model errors.
- **Markdown between tag blocks.** In a fenced Markdown file a `markdown` value is written
  after the item's text: the block holding the item's closing tag is split, and the value
  stands between `<tyr-field name="…">` and `</tyr-field>`, outside any fence, so that
  GitHub and GitLab render it with the document. The parser already reads a field's body
  across lines and cuts it from the item's text.
- **Text inside the tag.** A `text` value, and either kind in a source comment, is the
  body of a `<tyr-field>` node, line by line, each line with the comment's prefix.
- **Never a tag in a value.** A value holding `<tyr-` is refused: it would be read as a
  tag. A `<tyr-ref>` inside a field stays `misplaced-ref` for now. Fences are checked the
  same way: a Markdown value may hold code blocks, each closed, but no `xml tyr` block; a
  text value no line starting with ```` ``` ```` or `~~~`. These are refused with the
  other checks of `set` and `create`, before anything is written.
- **Headings warned about.** A heading inside a Markdown value would read as one of the
  document's headings, in the outline and in anchors. `check` warns `heading-in-field`.
- **Writing.** `set` and `create` take the value with its line breaks: in JSON and over MCP
  as `\n`, on the command line also as `NAME=@FILE` or `NAME=@-` (standard input, once per
  call); `@@` writes a value starting with `@`. Only long fields read files, so a value
  starting with `@` in another field is never taken for a path. Removing the field gives
  back the file as it was.
- **Reading.** `show` prints the value as a block under its name, and Document under the
  item's text when a layout places it there. A table cell holds the first 80 characters on
  one line, ending in `…`.

Rejected alternatives:

- Every value inside the tag block: simplest to write, but Markdown would show as code on
  every code host, which defeats `markdown`.
- A separate file per value: loses the item's place in its document and splits a review.
- An attribute with `&#10;` for line breaks: unreadable in the file.

## Consequences

- An item whose Markdown value sits between blocks spans more blocks; tools that look at
  an item's tag block (restyling, wrapped tags) treat the value as part of the item.
- The UIs give these fields room of their own: the web UI's item pane and its rich editor,
  the TUI's item pane shortened with the rest read on demand, and your editor for writing.
