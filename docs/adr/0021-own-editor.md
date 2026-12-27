# ADR 0021: Our own Markdown viewer and editor

Status: accepted (2026-12).

## Context

The web UI edits item text and document prose in every file type tyr reads: Markdown
documents, and items in source comments. People want to edit rendered Markdown
(WYSIWYG) and switch to the text as written. tyr's files are the database: an edit must
keep every byte it did not mean to change (ADR 0008, `edit.rs`), and text tyr owns
(references, lists, query rows, tables) must stay tyr's.

## Decision

- **Plain mode first.** Item text and prose are edited as written, in a text area over a
  highlighted copy that knows tyr's tags, and saved through the core (`set` with `text`,
  `edit_doc` by part). Every edit the web makes works in plain mode before rendered
  editing exists.
- **The rendered editor is our own**, not a JavaScript library: a model of blocks
  (paragraph, heading, list, quote and alert, code, table, rule, and tyr's lists, queries
  and tables as atoms) and inlines (text with marks, references as chips, breaks), with
  transactions and undo. Anything it does not understand is a raw block, kept and edited
  as source.
- **Source preservation:** each block keeps its original slice; an unchanged block is
  written back byte for byte, and an edited one follows the document's own conventions.
  A test checks that parsing and writing back every `.md` file of the repository gives
  the same bytes.
- **Prose between items** (amended 2026-12) is edited by the same editor (Rich text |
  Markdown) and saved with `edit_doc` replacing the part as read; `doc` gives prose
  without CR and `edit_doc` writes the file's line ends, so CRLF documents need no
  Markdown-only rule. Its toolbar offers headings of levels 1 to 4 where an item's offers
  one: a document's sections are its headings. A test checks every prose part of the
  repository and its examples the same way.
- **Lists and tables at the caret** (amended 2026-12): a list or table of items chosen in
  the editor (`/`) is inserted at the caret as its tags, written by tyr-core's
  `refs::new_block` as `ref` writes them, and filled after the save by `check --fix` on
  that file, as a reference is; `ref` keeps placing new blocks at the end of an item's
  text or by `before`/`after` in a document.
- **Undo** (amended 2026-12) is the editor's own: steps of its content and caret. The
  browser's undo knows only the browser's edits, and the editor makes blocks itself.
- **Paste**, and what is dropped from elsewhere (amended 2026-12), goes through Markdown: the editor shows the blocks that will
  be written, not the HTML it was given, so what Markdown cannot hold is gone when it is
  pasted, not when it is saved.
- **What the editor can't keep is edited as Markdown** (amended 2026-12), decided three
  times. Before it opens: each block is written with a word added and drawn between its
  neighbours; without the word this must be what the text drew. Once drawn: read back, it
  must be the same bytes. On each change: the words on the page must be those read and those
  written. A test asks the first of every Markdown file of the repository: none is refused.
- **An item in a source comment** is edited on its data view, without comment markers;
  `set` writes it back with the comment's prefix (ADR 0008).
- **Explicit save** (amended 2026-12): Ctrl+Enter or **Save** for text; the fields are one
  form with its own **Save**. A link is written when it is added or removed. (The
  decision was Ctrl+S, or Esc with a prompt, and fields saved at once.) A draft is kept in
  the browser's storage until saved, discarded or left for 30 days.
- **Keys work on Nordic layouts**: no binding needs AltGr, and a test checks the web and
  TUI bindings against the Swedish, Norwegian, Danish and Finnish layouts.

## Alternatives considered

- **ProseMirror, TipTap, Milkdown.** They own the document model and serialise it their
  way; keeping every untouched byte and tyr's own text would fight them, and they bring a
  JavaScript toolchain.
- **A Markdown text area only.** Rejected as the end state: reviewers read rendered text,
  and asked to edit it where they read it. It is the first step.

## Consequences

- More code of our own, tested natively (the model needs no browser).
- The risk of input-method and browser differences is met by shipping plain mode first,
  raw blocks, and a narrow scope of Markdown.
