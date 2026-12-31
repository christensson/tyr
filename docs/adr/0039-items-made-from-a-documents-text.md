# ADR 0039: Items made from a document's text

Status: accepted (2026-12). Amends ADR 0024 (which files front ends open as documents).

## Context

A requirements engineer bringing an existing specification into tyr (a customer's document
converted to Markdown, a design document) had to retype it: `create` renders the type's
template, writes `TODO: title` without a title, and puts the item at the end of a file or
next to another item, never around text that stands there. Nothing turned an item back
into text either.

Measured on 40 prose-heavy files (README, architecture, 37 ADRs, a legacy specification):
691 top-level blocks, 32 % headings, 47 % paragraphs, 17 % lists, 3 % tables; 0.4 % of
block texts stand twice in their file. Compound requirements (two `shall`s) are common
(23–46 % of the items of the examples and of tyr's own), but only part of them in separate
sentences. A prototype that wrapped tags around each section of a regulation whose tags
had been removed gave back the original items exactly, and a diff of only added lines.

## Decision

- **`create` with `prose`.** One operation makes items (ADR 0003): `prose` is text of the
  Markdown document `file` that becomes the new item's text where it stands. It is found
  as `edit_doc`'s `replace` is: standing once outside every item, or the first on or after
  `line`, and with `expected` (the part's hash from `doc`) unchanged since it was read.
- **Whole blocks.** The text starts at a top-level block's first line and ends at one's
  last (`markdown::blocks`: paragraphs, headings, lists, tables, code, quotes, HTML,
  rules, front matter, the one rule both UIs choose by), or an entry's of a list that is
  not nested in another (amended 2026-12-26). A text starting or ending inside
  a block is refused otherwise; splitting a paragraph is done by hand first, or later (below).
- **Verbatim.** The item's text is the text byte for byte, line ends the file's; the type's
  template is not used. A heading it starts with is the title, else its first line (as for
  any item without a heading). `title` writes a heading one level below the nearest
  heading of the document's text above (`###` without one, at most `######`): the only
  text tyr adds. A heading after the first line is refused: headings above the deepest
  level stay the document's structure, and a section becomes an item with its heading
  first. A heading alone is refused too: an item needs text under its title. Tags other
  than `<tyr-ref>` are refused.
- **One write.** Fields, next free keys, required fields and links are checked as for any
  new item before anything is written. With `items`, every text of one file is found in
  the file as read, refused if two overlap, the keys counted down the document whatever
  the order given, and all are written in one write, all or nothing (`item N of M` names a
  refusal). Fields of several lines follow, the file put back if one fails.
- **The inverse: `delete` with `keep_text`.** The item's tags, fields and links go, its
  text stays in its place byte for byte; refused as `delete` is. An item made without
  `title` and turned back gives the file as it was; a title's heading stays, and the
  result names it.
- **Proposals in the core.** For chosen blocks and a type, `create::proposals` gives the
  items to make: one item, one per section of the deepest heading level, one per
  paragraph, or one per list entry (a converted specification often lists its
  requirements), a block without the type's `required_words` joining the item before it as
  its note. A proposal holding a required word more than once is marked, never split.
  Both UIs show the same proposals with the same words.
- **Nothing is left out in silence.** What was chosen and becomes no item, or joins
  another, has a row with its reason: requirements of an old document had ended up in no
  item because they said "can". The core makes one plan (`create::prose::Look`), both UIs
  draw its rows and write the items and keys they drew. A block that starts with a number
  of the key's form is an item whatever its words: the author numbered it. One way more,
  "Every paragraph", makes each block an item. A switch per row was turned down: a choice of
  fewer blocks does the same. `create` can't see what was meant: with `items` it names what
  lies between them and is in none, and counts what is above and below.
- **The numbers of the text as keys**, offered first when every item starts with one, all
  differ and none is taken in the project. A number is taken only as it is written, at the
  start of the block and where it numbers what follows ("R-5 applies here" is a sentence);
  nothing is normalised: a key that isn't in the document would be found by nobody. The
  number stays in the text, whose wording doesn't change.
- **A look before the write.** `create` with `prose` takes `check`, for scripts and
  assistants, which see no preview. For other items it is refused: `create` without a file
  prints them.
- **Files without items.** A converted specification has no tags. `doc` with `all` lists
  every other Markdown file the walk finds, each with the item types that may be in it
  (none for a README outside every type's paths); both UIs' Go to list the same. `doc FILE` and `--tui` open any
  Markdown file of the project, the command that makes an item of its text named only
  where a type may be; a file whose path leaves the project stays refused. Reads by name
  resolve links: a file whose real path leaves the project is refused too, in every
  front end (the web API and MCP over HTTP read by name for another machine). ADR 0024's
  "a document is a file with items, references, lists or a `<tyr-doc>`" stays for what
  documents count.
- **Made from the text, in diffs.** An item added to a Markdown file whose text stood
  among the file's prose blocks in the version compared with, and no longer does, is
  marked `prose` in `diff`, `log`, `impact` and `report`, its text diffed against that
  prose: a reviewer sees which words changed, if any, not the whole text as new. Blocks
  are compared without whitespace differences; a near match keeps two thirds of the
  words of both; a heading the item added (`title`) is named, not counted; several items
  made from one block (split by hand first) count together. The reverse marks an item
  turned back into text. Only within one path: a text moved to another file is not
  this. Above 200 candidate blocks in one file only exact matches count, and items made
  together are looked for up to 50 candidate blocks and 20 items left unmatched: the
  search stays fast when a file is rewritten while items are added. A run of blocks has
  no item between them; a file whose lines outside items lost no words the items hold is
  not read as Markdown at all. The words
  ("made from the text, wording unchanged", "turned back into text") come from the core
  (`Prose::describe`), for every front end. Each changed file's two versions are kept
  for it (`history::Versions`), and the matching is done once per file.

## Not done

- A sentence split (a text starting or ending at a sentence inside a paragraph): a later
  change with its own rules. (For an item's own text built since: ADR 0064.)
- Table rows as items with columns as fields: an import, which moves wording into fields.
- An undo stack: everything is checked before the one write, the UIs preview from the
  proposals, `check` looks, and `keep_text` undoes.
- A rule in `check` for compound requirements: it would fire on a quarter or more of the
  items of existing projects.

## Consequences

- `create`'s `line` has a second meaning with `prose` (where the text stands), as
  `edit_doc`'s has; both say where in the file.
- A table whose query finds the new items goes stale, reported in the findings
  (`tyr check --fix`).
- A file without items is not among the known files a long-running front end looks at
  (ADR 0030) until its first item: a change to it shows after the next walk, except in
  the TUI while it shows it (its look stats the open document).
- A paragraph deleted and an item with nearly its words added in the same change
  elsewhere in the file reads as made from it: the diff against the prose shows the
  difference either way.
