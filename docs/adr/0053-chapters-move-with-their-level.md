# ADR 0053: Chapters move with their level

Status: accepted (2026-12). Extends ADR 0019 (moving items and sections) and ADR 0051 (items
under a heading). Extended by ADR 0067 (broken links).

## Context

`tyr doc --move` moved a chapter's bytes. Next to a heading of another level it landed as it
was: `### Tests` after `## Doors` became a subchapter of Doors, though "after Doors" says it
stands beside it, and items could end up under another heading without a word. A chapter that
became a file of its own had no title, and a hint said how to add one. No front end but the
command line could offer the places at all.

## Decision

- **A chapter takes the level of its place**: beside a heading its level, `under` a heading
  one level below, in a new or empty document level 1. Its subheadings change by as much. The
  words of the place are then true: after Doors means beside Doors.
- **No item changes.** An item's title is part of its text, which reviews and fingerprints
  cover. So a place where an item would stand under another heading than before is refused,
  and left out where places are offered, with the reason. In most documents the items' titles
  stand one level below their chapter, and the places of the chapter's own level all work.
- **`under` for `edit_doc`**, as ADR 0051 has it for items: a chapter becomes the last
  subchapter, added text goes last in the heading's own text. It is the only way into a
  heading that has no subchapter yet.
- **Beside an item the level stays**, and the answer names the items that then stand under
  the chapter. The user named that neighbour, so it is a way to put a heading above
  items that are there already.
- **`HEADING:LINE`** names one of several equal headings (`Tests:38`), where a separate `line`
  could tell only one of the two in question apart. The line must be that heading's, so a
  document changed meanwhile is refused, not misread.
- **The document's title is not offered for a move**: moving it is moving the document.
- **Links to a heading are named, not rewritten**: an ordinary link is the author's text, and
  tyr's own references follow by `check --fix`. The answer to the write names each link that
  leads nowhere, or to another heading, from then on.
- **A look before the move, for the UIs**: `api::chapter::look` takes `edit_doc`'s arguments
  and says what the write would do. As `ops/places` it is a read of the server's outside the
  registry (`ops/chapter`): on the command line and over MCP the answer to the write says it
  all, and names the way back. Its hash given as `expected` refuses the write of a chapter that
  changed meanwhile.
- **The places come from the outline** (ADR 0051) and are computed without another read, in the
  browser too; the command line refuses by the same rule.

## Alternatives considered

- **Keep the levels, and say so.** Rejected: the chapter then stands where nobody put it.
- **Shift the items' titles along.** Rejected: it changes the text of approved requirements,
  and marks their links suspect.
- **An option to keep or to shift.** Rejected: a question at every move, for an answer that the
  place already gives.
- **A sibling heading as the way into an empty chapter.** Rejected: it needs a chapter there
  first.

## Consequences

- A document whose items' titles stand at the level of their chapter offers few places for
  some chapters; the reason names the item in the way.
- Moved there and back a chapter is as before, but for what the move sets right: a blank line
  around it and a line break at the end of the file stay, and an underlined heading that was
  deeper than level 2 in between stays written with `#`s.
- A chapter put between an item and a subchapter takes that subchapter along when it moves
  again. The answer to the first move names it.
