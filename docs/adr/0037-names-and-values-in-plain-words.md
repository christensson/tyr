# ADR 0037: Names and values shown in plain words

Status: accepted (2026-12). Keeps ADR 0003 (one operation, every front end) and ADR 0015
(text tyr owns in files).

## Context

Field names are identifiers (`latency_ms`, `req_class`, `latencyMs`, `sw-ref`) and so are
many enum values (`in_review`, `not_applicable`). Views showed them as written, except
`<tyr-table>` headings, which already read `latency_ms` as "Latency ms". People asked to
read plain words; scripts, agents and queries need the names as written.

## Decision

- **Display only.** The conversion happens where a view shows a name or value to be read;
  files (except table headings, below), JSON, MCP results, `tyr schema`, queries, what
  `tyr set` takes, completion, CSS classes, sort and group keys and diagnostics keep them
  as written.
- **One function in tyr-core**, `display::styled`, and the model's `field_name`,
  `value_shown` and `column_name`, which every front end calls (the web through the
  same code compiled to wasm).
- **The model says how**: `display: {names, values, words}`, styles `sentence`, `title`,
  `lower`, `off`; a field type's `display:` and `labels:` for its values, a field's
  `label:` for its name. Defaults: names `sentence`, values `off`, so that values such as
  `eu` or `QM` read as before until a project asks.
- **Rendered views only.** The CLI's `--plain` (and piped output) and the TUI's `v` show
  names and values as written; the web, which has no plain mode, gives the written text
  as a tooltip where it differs.
- **Decoding rules.** Text that is already readable (a space or another character, one
  all-caps word, digits, `tyr-…`) stays; otherwise split at `_`, `-` and case changes,
  digits staying with their word; all capitals in several words read as lower case;
  all-caps words of two letters or more in mixed input, `words` entries and the built-in
  `ID` and `URL` keep their spelling; a single letter after the first word is upper case.
  Title case capitalises every word (no list of small words), for predictability.
- **Table headings follow names, cells do not.** With the default the heading of a
  `snake_case` or one-word name is what it was; a model change that alters a heading makes
  the table `stale-table` once, and `--fix` converges. Cells stay as written so that a
  search of the file finds the value.
- **Ties refused.** Two values of a type, or two fields of an item type, that would read
  the same are a model error naming the `label`/`labels` fix: a view could not tell them
  apart.
- **Item and link type names stay as written** for now: they appear in queries and narrow
  columns.

## Alternatives

- **Labels only, no decoding.** Rejected: verbose, and not what was asked.
- **Project-wide setting only.** Rejected: too coarse for "this enum yes, that one no".
- **Values converted by default.** Rejected: `eu` would read "Eu" in every project until
  `words` lists it.
- **Cells of written tables converted too.** Rejected: a search for `in_review` would no
  longer find the row.
- **The CLI's plain text converted too.** Rejected: scripts and agents read it back.
