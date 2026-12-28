# ADR 0026: Derived fields

Status: accepted (2026-12).

## Context

Some values are combinations of others. A key made of the document's domain and the item's
sequence number (`BRK-CHS-007`) and a budget that is the sum of two numbers are typical.
Written by hand, such values drift from what they are made of: a document's domain changes
and fifty keys stay as they were. Teams asked for values the model computes, which can
still be queried, listed and shown like any other field.

## Decision

- **Model only.** A field gets `derive:` in the model, on an item type's fields or the
  documents' fields, never in an item. A formula per item could not be reviewed in one
  place, would let one item contradict its type, and would cost a compilation per item.
- **A template with CEL holes.** The value is text with `{…}` holes, each an expression
  in CEL, the language queries already use: `COMB-{doc.domain}-{pad(sequence, 3)}`,
  `{weight * 2 + margin}`. `{{` and `}}` write braces. A template that is one hole keeps
  the hole's type, so arithmetic gives a number; any other template gives text. One
  language for queries and derived values, and no second template syntax beside the item
  templates' Jinja, which run once, at creation.
- **What a hole reads.** The owner's fields and its other derived fields by name, an
  item's `id`, `type`, `file`, `line` and `title`, and its document's fields and built-in
  values as `doc.NAME`. `pad(VALUE, WIDTH)` adds zeros on the left. Names are checked when
  the model is read: an unknown name, a cycle between derived fields, a hole that does not
  compile, and `required`, `show` or `multiple` on a derived field are model errors.
- **Numbers.** CEL refuses to add a whole number to a decimal. A hole that reads a `float`
  field, writes a decimal literal, or belongs to a field of `type: float` computes in
  decimals: tyr gives it whole numbers as decimals and writes its integer literals as
  decimals. Other holes keep whole numbers, and division truncates.
- **Computed once per scan, into `fields`.** After a scan, `derive::run` computes the
  documents' derived fields, then the items', in an order where each comes after what it
  reads. Values go into the items' and documents' `fields`, beside the written ones, so
  every reader (queries, `list`, `show`, layouts, tables, the key, `unique`) needs no
  change. `raw_fields`, and with them the item's hash, edits and `diff`, see only what is
  written. A value that a template reads but the item lacks leaves the derived field unset,
  as an unset written field is. An error such as a division by zero is reported by `check`
  as `derive-failed`.
- **Fast.** A hole that is a name, `doc.NAME` or `pad(…)` of one is read directly, without
  CEL, borrowing the value: as fast as a template engine of our own. Other holes are
  compiled once, when the model is read, and run with only the variables they read. A
  large project (2000 items or more) shares the items out over up to 8 cores. On 5000
  items over 50 documents, a pattern took 0.8 ms and an arithmetic hole 1.6 ms, against a
  scan of 12 to 18 ms. `tyr info` shows the time.
- **Read-only.** `set` and `create` refuse a derived field, naming the fields to set
  instead. A value written under its name is reported (`written-derived-field`) and
  removed by `check --fix`. `show` names the item type's derived fields under `derived`
  and marks them `name =` in its text, as both UIs do.
- **Not in review fingerprints.** The item's own inputs are counted already. Counting its
  document's would make every link to the document's items suspect when the document's
  `domain` changes, though no requirement changed.

Rejected alternatives:

- Jinja templates (`{{ doc.domain }}`), as item templates use: noisier for the common case,
  and a second expression language beside queries.
- Two keys, `pattern:` (names only) and `expr:` (arithmetic): more to learn, and no
  arithmetic inside a pattern.
- Computing on each read: a query, a list and a layout would each pay for it, and the web
  UI would compute in the browser what the server already knows.

## Consequences

- A derived key changes whenever what it is made of changes. Links and references hold
  ids, so they keep their targets, and `set` of an item's field writes the new key where
  they show it (ADR 0015). A key written in prose as plain text is not rewritten.
- `diff` and `log` show changes to written fields only: a derived value changes with its
  inputs, which they show. Where the input is a document's field, the document's row names
  the derived fields that read it and how many items have them; these are not listed.
