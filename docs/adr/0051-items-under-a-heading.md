# ADR 0051: Items under a heading

Status: accepted (2026-12). Extends ADR 0019 (moving items). Extended by ADR 0053
(chapters).

## Context

An item could be put next to another item or at the end of a file. A chapter without items
was out of reach: neither `create` nor `move` could name it. `ref`, `doc --add` and
`doc --move` take a heading as `before` or `after`, where `after` means after its whole
section, subsections included. That is right for a section, which lands beside it, and wrong
for an item: after "Limits" it would stand under Limits' last subsection.

## Decision

- **A new argument, `under`, for `create` and `move`**: last in the heading's own text, before
  the next heading of any level outside items and code, else at the end of the file. An
  item's own title ends no chapter. `before` and `after` keep taking items only, and name
  `under` when given a heading.
- **`first` with it**: right below the heading, above its text and items (a `<tyr-doc>` tag
  there stays above). Before the other items but after the introduction is `before` the
  first item.
- **A heading is named by its text or its whole line.** Two that read the same are never
  guessed: the error gives their lines, and `line` takes the first on or after it, as
  `create --prose --line` reads it.
- **A new title is one level below the heading**, and next to an item at that item's level:
  one item at the right level leads to more, and documents with `###` items under a `#` title
  go on as they are. A level the text gives is kept. `move` changes no text (ADR 0019), so no
  level either. Where a title is not at the level of the item beside it, the answer says so.
- **One wording for a place**, `edit/places.rs`: `under Limits, after SW-PED-1`. Beside
  `first under Limits`, a plain `under Limits` would not say "last", so the neighbour is
  named; equal headings are told apart by the heading around them. The same file lists a
  document's headings and places as data, for the terminal UI and the web UI to offer.
  `create` and `move` answer the place in words and as data. A source file has places of the
  same kind: after each item, above each test function without one (`above fn a`), at the end.
- **A new item in a source file starts above the next test function without an item**, in both
  UIs, and says which: next below the item it is made after, or below the last test of the
  same requirement, else the first in the file (`api::place::start`). It is a start, not a
  rule: every place is offered beside it, and `create` without a place still writes at the
  end. After an item that stands at no test it starts right after that one, since the file
  then has another order. What was shown is what is written: the form sends the line with
  the code seen there (`expected`), and a function that is gone or got an item is asked for
  again.
- **Equal lines are told apart by the lines around them.** `def test_open(self):` can stand in
  two classes, so its line alone would let the wrong one pass. The code as read is the line
  where no other reads so, else the lines it stands in above it, by indentation, and where
  these are equal too the hash of the file: then nothing can tell after a change which was
  meant, and the place is asked for again. A line given alone that is there twice is
  refused, also from the command line and over MCP. The position among the equal ones was
  used before; it is wrong as soon as two change places.
- **A move offers the item's own document**, in both UIs: its places in the order they have
  down the page, opened on the one the item has. Another file is a step of its own: whoever
  reads a document wants its places, and where the model does not limit files every source
  file is a target too. Items are not moved by a key, buttons or dragging: each slip would
  write a file, and there is no undo. Dragging would need another way beside it anyway
  (WCAG 2.2, 2.5.7).
- **The web UI reads a document's places with `ops/places`**, a read of the server's outside
  the registry, against ADR 0020's rule: its answer is the outline as data, which only a form
  needs. Assistants and the command line name a heading in words and are told where the item
  went; one more tool or argument would cost every MCP session its description.

## Alternatives considered

- **`--after HEADING` for items, as `ref` has it.** Rejected: it lands in the last
  subsection.
- **Another meaning of `after` for headings everywhere.** Rejected: it changes what `ref` and
  `doc` do today, documented and in use.
- **A path of headings** (`Chapter > Tests`) for equal ones. Rejected: a second way to name a
  heading, while `line` is there already.
- **An address by anchor.** Rejected: the anchor of the second of two equal headings
  depends on the renderer.
- **The nearest item's level for a new title under a heading.** Rejected: the level then
  depends on what happens to stand above; one below the heading is the same every time.

## Consequences

- With `line`, a change on disk just before the write can move another equal heading to
  it; the answer names the place.
- `first` puts the chapter's introduction below the item, where a plain Markdown viewer
  shows it as part of the item; the words `above its text` and the guide say so.
