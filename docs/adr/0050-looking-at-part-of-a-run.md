# ADR 0050: Looking at part of a run

Status: accepted (2026-12). Extends ADR 0044 (events) and 0046 (out of scope of a run).
Extended by ADR 0066 (a diff narrowed by a query).

## Context

`tyr events` gives the status of every item a run judges. People ask about part of them:
the requirements of one safety level, one component, one document. Until now they joined
`tyr list` and the JSON of `tyr events` by hand, repeating the project and its scope in the
query. ADR 0046 decided that only rules in the model say what a run is *not meant to judge*,
so that each has a reason and is reviewed; what someone wants to *look at* is another
question, and it changes with the reader.

## Decision

- **A query narrows what is shown, never what is judged.** `tyr events --query` filters the
  finished result. No status, count or verdict is computed after it, so none can depend on
  it; a requirement's row still lists every test that links to it.
- **The query runs over the items judged**, in whichever loaded project they are, so it names
  no project. It lists the items it matches, and the targets it matches or that link to an
  item it matches: a requirement comes with its evidence. Not the other way round: a test
  with a safety level does not bring in a requirement that has another. An event type
  without an `outcome` follows no links, so there a target is listed only when it matches.
- **A query that fails over one project says so.** Two projects may give a field of the same
  name another shape; the items it failed on are named as such beside the result, not
  silently taken for items that do not match.
- **A filtered output says so**, in its first line, its last line and the JSON (`query`), and
  counts what it does not show per outcome and status, failures included. `counts` in JSON
  stay the whole run's: a script that ignores `query` reads whole numbers, never those of a
  part as if they were whole.
- **The exit status is the run's**, with `--strict` too. The last line says when only
  something that does not match keeps the run from passing.
- **Items out of scope are counted, not listed**: the run says nothing of them.
- **A query that can never match is refused**, as `tyr list` refuses it. An empty answer to a
  mistyped level would read as "nothing fails".
- **A report is never filtered.** It is archived, and holds the whole result.
- **`--group-by` answers the same question for every level at once**, and hides nothing: a
  table of the statuses per value of a field, those without a value in a row of their own.
  An item with several values counts in each of their rows; tyr does not pick the highest,
  which is the project's decision. The table says so and counts each item once in its last
  row. `tyr report --events` takes it too, beside the whole lists: this is the form to cite.

## Alternatives turned down

- **A gate over what the query matches** (`--strict` judging the part): an unreviewed query
  could turn a gate green. A gate for one level is a rule in the model, for the runs meant
  for it (`out_of_scope` with `sources`), with its reason.
- **The status in `tyr list`** (`tyr list --events FILE`): it would need the event type, the
  links and the scope rules, and has no place for the problems in the event files.
- **A narrower selection item** per level: it changes the project's scope in every run.
- **Named views in the model**: possible later, when a team wants to share them.

## Consequences

- The output of `tyr events --query` is a working view: it finds what to fix. It is not
  evidence by itself, since nobody has reviewed its query and it may be too narrow without
  anyone seeing it, as for a requirement with no level set. The full report, with a table
  per level, is what to cite.
- `left_out` in JSON counts every row not listed, by `--summary`, `--group-by` or the query.
- U7 gains cases (`events-query*`, `events-group-by*`).
