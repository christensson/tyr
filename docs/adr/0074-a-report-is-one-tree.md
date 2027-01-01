# ADR 0074: A report is one tree, and a writer makes its text

Status: accepted (2027-01). Adds to ADR 0041 (the report), 0033 (the layout) and 0001 (the crates).

## Context

`tyr report` was made as strings of Markdown in the program's crate. Somebody who reads evidence
without tyr and without a code host needs a page, and the web UI is to hand out the same report. A
second way to make it would say every sentence twice, and one of them would soon leave something out.
Names were also escaped where somebody had thought of it: a revision, a run or a group of open rows
went into the Markdown as they were.

## Decision

- **A report is built once, as a tree of blocks** (`ReportResult::tree`, types in
  `written/tree.rs`): headings, sections, facts, tables, lists, paragraphs, notes and compared
  texts. Its parts say what they are: an item's name, a title, the word of a status of one
  item, target or event with what it means, code. Nothing in it is Markdown or HTML.
- **A writer turns it into text and escapes in one place** (`written/markdown.rs`). A writer
  matches every kind of block and inline without a `_`: a new one doesn't compile until each
  writer has it. No writer reads Markdown to find out what something is. The one that writes
  Markdown looks over its own text once, for a tag of tyr's that the scan would take for a real one
  (`written/no_tags.rs`).
- **The text of an item stays as its author wrote it**, mark-up included, in lines of pieces that
  are in both versions or in one. So a changed sign of mark-up is seen as a change too.
  A field that is no Markdown has the signs that would format it as characters of their own.
- **tyr's sentences that hold code between backticks are split when the tree is built.**
- **The Markdown is byte for byte what it was**; eight reports are kept as files of a test.
- **The page** (`written/html.rs`, `tyr report --out FILE.html`) is one file for a reader without tyr: no
  script, font, picture or address outside, a style sheet of at most 3,000 bytes in the colours of the
  web UI, and a Content-Security-Policy that lets nothing load or run. It says the words of the Markdown in
  the same order (a test compares both for every validation case) with every section open, since what
  is folded is neither printed nor always found.
- **A name is a link by its place in the tree, not by its text.** A builder says which place tells of an
  item (`At::Home`, `At::Trace`). The anchor is the name, so `report.html#SW-1` can be written in a
  mail; a name that two items have, in either version, is no link (`ReportResult::shared_names`): none is
  better than a wrong one.
- **Paper can't scroll**: a cell with a word of more than 30 characters may break it anywhere in print.
- **Every report names its project** (`name:`, else `id:` of the model): a file sent by mail says whose it is.
- **The self-test's report is such a tree too** (`crates/tyr/src/selftest/report.rs`), with the same
  writers; its Markdown has no marker and folds nothing. Its page has the one link that leaves a
  page, to tyr's known issues: an inline of its own (`Inline::KnownIssues`) whose address is a constant.
- **It lives in `tyr-core`.** `tyr-server` depends on no other crate of tyr's and must be able to
  hand a report out. A document that is handed on is no user interface: what a UI shows stays in
  the UIs (ADR 0001).
- **A file's text is made in one place** (`written/file.rs`, `ReportResult::file`): the writer's text without
  escape sequences and with its seal (ADR 0041). `--out` only says where it may go. So two front ends
  can't hand out files that differ by a byte. The module is not built for the browser, which gets the
  text from the server.

## Alternatives

- **The Markdown turned into HTML.** The renderer is the web app's, and it can't know that `SW-1` in
  a cell is an item or that a word is a status: links and marks would be guessed from text.
- **A second renderer from the result.** Every sentence written twice; refused.
- **A crate of its own for the writers.** ADR 0033 turned one down for what the UIs share and ADR 0020
  one for the types, for the same reason: another crate to keep in step, for nothing that the
  linker doesn't do. The browser app never calls the writers, so they are left out of it.
- **The release notes of `tyr diff --markdown` in the tree too.** They are a draft to be edited
  (ADR 0066) and are written only as Markdown. They keep their strings and take the escaping and the
  compared texts from the writer.

- **Item texts rendered in the page.** A change of mark-up would not be seen, and a text could become
  markup. They stand as written, with the changed words marked.
- **Folded sections, a script to sort, pictures inside, `--html`.** What is folded isn't printed; sorting is
  what tyr is for; a picture is many times the report, and a diff can't show its change; the ending of
  `--out` says the format.

## Consequences

- A new section or sentence of the report is written in the tree, once.
- All text is escaped, so a `<` or `&` in a name starts no HTML and a `|` ends no cell.
- In Markdown a `*` or `_` of a name gets a backslash only where it would format
  (`src/\_\_init\_\_.py`, but `snake_case`), and a backslash one only where it would be left out.
  What formats depends on the names beside it and on tyr's own `**`, so it is decided on the written
  line (`written/markdown/names.rs`) and not in the tree. Backticks and links in a name still
  format, a backslash before a backtick is not seen, and a web address stays as it stands:
  code hosts make it a link with every character.
- The tree is made for a writer, not for a program: what reads a report by machine takes the JSON.
- The page is of no classified use, as the Markdown is of none: U5 is the JSON.
