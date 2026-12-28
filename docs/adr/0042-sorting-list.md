# ADR 0042: Sorting list

Status: accepted (2026-12). Keeps ADR 0003 (one operation, every front end) and ADR 0015
(`<tyr-query sort>`).

## Context

The web UI's Search reads a query's matches 200 at a time (`offset`, `limit`) and words
through the index, then the server. People asked to order the matches by a column, such as
the highest ASIL first. Sorting the rows a front end holds orders only the page read: the
next page breaks the order, and reading every match first would undo "Search reads only
what it shows". `list` had no order but the project's, and `<tyr-query sort>` only `file`
or `key`.

## Decision

- **`list` sorts**, before `offset` and `limit` page the matches, so that page 2 goes on
  where page 1 ended: `sort` (`--sort [-]NAME,…`), names of properties (`key`, `id`,
  `short_id`, `type`, `title`, `file`, `line`, `obsolete`) or fields (derived ones too),
  in order of precedence, `-NAME` descending (one token per name, a comma list as
  `--select`; `--sort=-x` for the shell). Every front end gets it: the CLI, MCP, the TUI's
  Search (`z S`) and the web's headings.
- **One comparator per kind** (`api/list/sort.rs`, public and wasm-clean): numbers by
  value; `false` before `true`; an enum's values in the model's order for the item's own
  type (a value not in the list after the listed ones, by text); other text case aside
  with its digits read as numbers, then as written (`SW-2` before `SW-10`, `a` beside
  `A`); a url by its title; a multiple field by its values put in the field's order,
  compared as a list; `file` by path, then line. Values of different kinds under one name
  order numbers, booleans, enum values, text, lists, so that the order is total.
- **Missing values last**, ascending and descending: a reader looks for the values, in a
  table and a listing alike. An empty multiple field is missing. An item without a key
  has no `key` to sort by.
- **Ties keep the list's order**: project order, and with `search` the title and key
  matches first, those in fields only last. Not "ties by key": project order is tyr's default everywhere, and a
  second name (`--sort status,key`) asks for more.
- **Refused**: `text`, `hash`, `links`, `link_ids`, `linked_from`, `laid`, `end_line`,
  unknown names, and `sort` with `count` or `group_by`, naming what sorts. Documents
  (`type: ["tyr-doc"]`) sort by the names `select` takes for them.
- **Cheap enough to do each time.** One key vector per match, built once; with `limit`
  only the first `offset + limit` are sorted whole (a partial selection, then a sort of
  that prefix), the match's position the last tie-break so that the unstable sort equals
  a stable one. On 50,000 items a sort costs some 20–40 ms per request, a full sort of
  titles 140 ms: nothing is cached.

## Consequences

- Every front end sorts the same way; the web app pre-sorts the words it matched in its
  index with the same comparator, and the server's answer agrees.
- A sort spanning item types whose same-named enum fields list different values ranks
  each item by its own type's list, so the ranks mix; rare, and still a total order.
- `<tyr-query sort>` stays `file|key`: a written order is a file format decision. It may
  later take fields through this comparator.
- `tools/list` grows by one argument; other descriptions were trimmed to stay under its
  cap.
