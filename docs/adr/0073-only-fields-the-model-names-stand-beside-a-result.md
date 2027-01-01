# ADR 0073: Only fields the model names stand beside a result

Status: accepted (2027-01). Adds to ADR 0044 (events).

## Context

Every field of an event stood in the row of its result, and every field of its source in the list
of sources: in `tyr events`, in the report and in both UIs. Runs were called by whatever field told
them apart. Where two runs of a day differed in who tested, they were called by two people's names,
and an archived report held who failed what. Who tested belongs in the file of a bench test; beside
each verdict it reads as a mark for the person.

tyr can't know that a field holds a name: fields are the model's, and so are their names.

## Decision

- **A field stands beside a result only where the model says so**: `with_results: true` at a field of
  an event source or event type. Without it nothing of the field stands there, measured values
  included. tyr neither guesses which field says who tested nor warns of the key there: what a
  project's reports show, the project decides in its model.
- **A list of sources shows these fields, those that tell the runs apart (`expect_each`) and the
  commit, and how many others the file has**: `3 more fields in the file`. So nobody takes them for
  lost, and a reader knows where to look.
- **A run is named by fields that can't be a name by accident**: those with the key or in
  `expect_each`, and integers and booleans where these are not enough. An enum needs the key, since it can list people. Where
  these don't tell two runs apart, the result file does, then the line.
- **JSON keeps every field**, the data of an MCP answer too. It is what the file holds, for a program
  that asked for it; a filter there would break those that read a field the model doesn't name. The
  text of an MCP answer follows the rule.

## Alternatives turned down

- **The key `show`.** At an item's field it means that `tyr create` writes a visible tag.
- **A key that hides a field** (`person: true`). Forgotten, it shows the name, and nobody
  notices. Forgetting `with_results` leaves out a value, and the number of the others says so.
- **Guessing by the field's name** (`tester`, `by`). It misses other words and languages, and hides a
  field that means something else.
- **Leaving the sources' lists as they were.** The name is then one line above the result.

## Consequences

- With a model that names no field, texts lose what they showed until now, such as a measured
  value, and rows are shorter. The examples and the guide name theirs.
- Runs may be called by their file (`run.log, line 1`), which says less than a value does.
- A project can still show who tested: by the key at that field, or by a name written into another
  one.
