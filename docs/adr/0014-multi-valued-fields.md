# ADR 0014: Multi-valued fields

Status: accepted (2026-12), built.

## Context

A field holds one value. In the tractor trials (`docs/agent-trials`) session A asked twice,
in two rounds, for a requirement that applies to "EU and UK" in its `market` field, and
worked around it with a combined enum value (`eu_uk`) that queries and counts could not
take apart. The same need shows for variants, stakeholder groups and referenced standards.

## Decision

1. **`multiple: true` on a field** makes it hold several values of its type:
   `{name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}`. It is a
   property of the field, not a kind, so a shared `field_types` entry can be single in one
   item type and multiple in another.
2. **Only `enum`, `pattern` and `string` fields may be multiple.** A bool has no list
   meaning, a list of numbers is almost always a table that belongs in the text, and a
   url's title may hold a comma. `multiple` together with `unique` is refused: a key is
   one value.
3. **Written as one value, the values separated by commas**, as an attribute or a
   `<tyr-field>` node like any field: `market="eu, uk"`. tyr writes `, ` and reads any
   spacing. A value of a multiple field never holds a comma: the model refuses such enum
   values and check refuses such elements. Repeated `<tyr-field>` nodes were rejected:
   a duplicate field is an error today, an attribute cannot repeat, and one line is easier
   to review in a diff.
4. **The typed value is always a list** (`["eu", "uk"]`, also for one value), in a fixed
   order (the model's for an enum, otherwise sorted) without duplicates. The
   fingerprint of reviewed links (ADR 0006) uses that list, so reordering values by hand
   never makes a link suspect. Turning `multiple` on keeps every existing value valid;
   turning it off makes a value with several entries a check error.
5. **`set` and `create` change them through `fields`**: `market=eu,uk` (or an array in
   the object form) replaces the list, `market+=uk` adds and `market-=eu` removes. Adding a
   value that is there, or removing one that is not, changes nothing, so a call can be
   repeated. Separate `add`/`remove` arguments were rejected: a second shape for fields,
   and one more flag per command.
6. **Queries see a list**: `"uk" in market`, `size(market) > 1`, `market.exists(m, …)`.
   An unset multiple field is an empty list. A comparison of a multiple field with a
   string (`market == "uk"`), which CEL answers with a silent `false`, is refused before
   the query runs, naming the `in` form. The field filter `-f market=uk` matches lists
   that contain `uk`, and `group_by` counts an item once per value.

## Consequences

- A model can say what a combined enum value only pretended to say, and every front end
  (CLI, MCP, TUI) changes one value without sending the others.
- JSON consumers see an array for a multiple field (in an item's fields, in `select` rows,
  `[]` when unset, and in queries); a single field is unchanged. Results that describe a
  change (`set`, `diff`) keep the old and new value as written and add `added` and
  `removed` lists.
- `group_by` counts can add up to more than the items; the result says so.
