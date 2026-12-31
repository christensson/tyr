# ADR 0071: A table's columns are those of the projects it asks

Status: accepted (2026-12). Amends ADR 0015 and ADR 0037, completes ADR 0070.

## Context

A `<tyr-table>` lists items of other projects, and its columns were read by the model of the
project its document is in. A field that only the other project has was refused; one that only
this project has was accepted and stayed empty over every row; one that both have stood under
this project's name, above values that mean something else there.

## Decision

- A table **asks** the project of each query and reference in it, its own where one names none,
  and its own when it holds none.
- A column is right when it is a built-in one (`key`, `title`, …), or when a project the table
  asks has a field of that name, in any item type. Any other is an error (`malformed-tag`) that
  names the projects asked, the nearest name and a linked project that has the field. Linked
  projects that the table does not ask make no column right, nor does the opened one.
- Where no project at hand has the column and one asked is not available, nobody can judge it:
  `external-unavailable` counts it beside the links, references and queries, so
  `--require-externals` fails. Beside a query, reference or tag that does not tell which project
  it asks, which is an error of its own, the column waits for that. The text stays as it is written in each of these cases.
- A heading is the name that the asked projects which have the column give it. Where they give
  different ones all stand there, in the order asked: `Paint grade / Safety grade`. Cells keep
  their values as written.
- `check` judges columns, over all projects, and not the scan of a file, whose result is kept
  while another project's model changes. `refs/columns.rs` is the one place that knows a table's
  columns; `doc` gives the headings in JSON, so that no front end works them out.
- In a selection item a wrong column leaves the selection not known (ADR 0047): its rows wait,
  so nobody would see it change. It hides no item, so it is no place that could not be read.

## Alternatives

- Any linked project makes a column right. A misspelt name would pass when some unrelated
  project happens to have it.
- Every project asked must have the column. A table of own and product items could not show a
  field of one of them.
- Judge by the rows found. A right column would become wrong when the query finds nothing.
- A warning in place of the error. One that can't be cleared is soon not read.
- One neutral heading where the names differ. It would hide that they differ, or drop a unit.

## Consequences

- What `check` says of a table can change when a linked project's model does, and its rows are out
  of date when a label there changes.
- An item whose project lacks the field has an empty cell, as one whose type lacks it has.
- Tables that stood under this project's name for another's field are out of date once;
  `tyr check --fix` writes them.
- A label with a `|` is escaped above another project's items in a Markdown table. Above a
  project's own items it stays as it was written before, where it breaks the table.
- Rows written as records are read back by where their values start, not by the headings, which
  another project may have renamed since.
