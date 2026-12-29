# ADR 0025: A Search perspective

Status: accepted (2026-12). Amended by ADR 0028 (the builder's groups).

## Context

Both UIs could filter the tree with a CEL query, but had no place to find items, choose
several and read them side by side: every unverified requirement of an area, say, to read
them together and then open one in Document or Impact. A query had to be written by hand,
and words from a title could only find one item at a time (`/`).

## Decision

- **A perspective of its own, third.** Search sits after Browse and Document (key 3); the
  later perspectives move up one (Check 4, Review 5, Impact 6, Log 7, the web UI's Model
  8). Muscle memory for the old numbers was judged worth less than keeping the reading
  perspectives together. The tree is hidden in Search (its state comes back on leaving),
  since the matches are the list to move through.
- **Words or a query, told apart by the core.** `tyr_core::query::classify` reads the box:
  CEL when it holds an operator, a quote, a call or `!name`, else words. Words must each
  occur in the title or key, case-insensitive (`query::words_match`, also `list --search`;
  since then also in the text, ranked after, and in the text fields, ranked last and
  naming the fields: `query::words_rank`). Fields are searched by `list --search` and the
  Search perspectives only: Go to and the item pickers look for an item by what names it.
  Enum values are not: the word `must` would list half a project. Words never decide what a
  document, a rule or `set --query` takes; those read CEL alone;
  a query is CEL as `tyr list` takes it. A chip shows which, and switches it for text the
  rule reads wrongly.
- **Live where it stays fast, submitted where it would not.** Words are matched as typed:
  in the web UI against the index the app already holds (2–4 ms for 5000 items in wasm),
  in the TUI by `list` in-process. A query runs on Enter: the server needs about 170 ms
  for one over 5000 items, and a half-typed query is mostly an error; it is checked as
  typed (`Query::compile`, which builds to wasm) and the error is shown.
- **Pages, not streaming.** The core evaluates a query in one synchronous pass, so
  streaming would not bring the first row sooner and would need a new event protocol.
  `list` takes `offset`; the web UI reads 200 rows at a time as the list nears its end and
  only the columns of the rows in view. The TUI reads all matches at once, in-process.
- **One builder, in the core.** `tyr_core::query_builder` lists the fields and the
  comparisons each offers (from the model), writes CEL from conditions and reads back only
  what it wrote (an exact round trip); hand-written text is not guessed at. (ADR 0028 widened
  this to any query of the builder's conditions, `&&`, `||`, `!( )` and parentheses, and
  added groups, not and counts.) The web UI
  shows it as a panel, the TUI as a popup; the help on searching comes from it too.
- **The chosen items are an intersection.** A new search keeps chosen the items it still
  finds and no others, so that narrowing a search keeps what was picked. Words typed into
  a query on their way to being CEL would otherwise drop everything: pruning waits until
  the search is run or the box left (TUI) or typing rests (web UI, 700 ms). What a
  narrower search let go is remembered with that search and chosen again when the box
  returns to it, the same text or words that are each part of its words
  (`query::returns_to`), so that typing a word and deleting it again loses nothing.
  Choosing a single row, Clear selection (Esc in the grid) or another project forgets
  them.
- **The items are read as Document draws them.** Each chosen item is laid out by its own
  document's layout (`list --select laid` for the web UI, `lay_item` in the TUI) with the
  same drawing as Document (`views::laid_body`, `document::lay_one`), so an item looks the
  same wherever it is read.

## Consequences

- Key numbers changed for Check, Review, Impact, Log and Model; the help, README, the
  requirements and the tests changed with them. A point request can name `search`.
- `list` gained `offset`, `search` and the selectable `laid`, useful outside the UIs
  (paging an agent's reads, words instead of a query).
- `/` (the TUI's fuzzy jump, the web palette) stays: it goes to one item; Search reads
  several.
