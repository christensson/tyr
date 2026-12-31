# ADR 0070: An item is read by its own project's model

Status: accepted (2026-12). Extends ADR 0009 and ADR 0037.

## Context

A project shows items of the projects it links to: in its documents' lists, in traces, in the
results of a test run. Each project has its own model, and both may define a type, a field or a
link type of the same name with another meaning. A document that listed another project's
requirement read it by its own model: under the value of a field that is unique only here, or,
without such a type, under the short id.

## Decision

- What an item **is** is read from the model of the project it belongs to: its key, its fields,
  their kinds, names and values, where its values stand when no layout says so, and what of it
  can be reviewed.
- What a project **asks of** an item is read from the model of the project that asks: link rules,
  coverage, results, `readonly`, and which layout a page uses. A document's layout for a type name
  goes for another project's type of that name too: the page decides what it places. A link is
  judged by the model of the project it is written in.
- In code a type name never travels without its project. The core takes an item as `World` and
  `ItemRef`, which lead to its model, beside the page (`api::document::Page`); no caller hands in
  a model for the item. The browser app names a type with its project (`state::TypeOf`), and reads
  the model of another project when the first item of it is shown.
- A model that can't be read is no reason to use another: the item is shown as written.

## Alternatives

- The core sends the label and the shown value with each field. Every result would grow, for
  agents too, and each new view could forget it again.
- Each view checks whether the item is another project's. It repairs the places known today and
  nothing holds the next one.
- Another project's fields are always shown as written. Its requirements would read worse in the
  project that uses them than in their own.

## Consequences

- The same item reads the same in its own project and in a list elsewhere, unless the page's
  layout places other fields.
- Tests list items of two projects whose models contradict each other
  (`crates/tyr-core/tests/common/contradicting.rs`).
- The columns and headings of a `<tyr-table>` follow the projects it asks (ADR 0071).
- A window of the web UI reads one more model per other project it shows an item of, and keeps it
  no longer than the project is served from the same folder with the same model.
