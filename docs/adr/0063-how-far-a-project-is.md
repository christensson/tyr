# ADR 0063: How far a project is

Status: accepted (2026-12). Amends ADR 0060: a run's counts may stand in a second place.
Amended 2027-01: what is decided is decided for a text.

## Context

tyr had every number that says how far a project is, each in a place of its own: the check, the
coverage, the review and a run's events. None said how many requirements are decided, because the
model does not say which value of a field means that. A project without errors, whose requirements
are all drafts, looked finished.

## Decision

- **The model says which values mean done**, with `done:` on the enum type. tyr never guesses it
  from a field called `status` or a value called `approved`. It stands beside the values, so it is
  written once, holds for every item type with such a field, and travels with the type to the
  projects that take it, which can't set it differently (ADR 0048).
- **Four parts, never one share**: decided, linked, to review and to repair, and with a run named,
  tested. An item without a value, or with one the type doesn't have, is counted apart, never as
  done. Obsolete items and those of other projects are not counted.
- **Each number comes from the function of the command that owns it**: `tyr check`, `coverage`,
  `review` and `events`. The validation cases hold them equal.
- **Data in the result, words in one core function** (`api/how_far.rs`), with the place where a UI
  opens what a number counts. Every front end draws the same lines. A number of a run names the
  rows of Results it counts, and only while as many stand there (`how_far/counted.rs`).
- **Nothing is green.** What is wrong is marked; a full count is plain text. "Linked", never
  "covered": a link says that somebody pointed at the requirement, not that it is tested.
- **What a run says stands there only for files somebody named** (ADR 0044), from the judgement of
  `tyr events`, with the run's commit. In a UI the line also says when the run was judged, that it may
  be out of date, and that the view is not the evidence. ADR 0060 allowed a run's numbers in Check
  alone; that there is no mark on an item and no count in the header stays.
- **What is decided is decided for a text** (2027-01): a write that changes the text, a merge that
  joins the two (ADR 0068) and a change report say so, by one rule (`decided.rs`). tyr sets no status
  back and warns of nothing: in a trial most such changes were corrections, and a yes undone over a
  typo is worse than a line too many. Lists say nothing, since only the history knows the text.

## Alternatives turned down

- **Guessing from the field's name:** wrong in some project, and nobody would see it.
- **One percentage for the project:** it hides which part is missing.
- **One `progress: {field, done}` for the model:** every item type would need the same field name, and
  it can't be shared with the type.
- **`done` on each item type:** the same list again for every type.
- **An own `done` on a taken type:** two projects would call different things approved by one word.
- **The run's date:** tyr knows none; a source has only the fields its model gives it.

## Consequences

- A product that counts more values as done raises the numbers of every project that takes the type,
  though nobody approved anything there. `tyr diff`, `tyr log` and the weakened rules of `tyr report`
  name it in those projects when the product is in the same repository or its `version` is named
  (ADR 0058), and else the report says that what changed there is not known; `tyr info` itself doesn't.
- A tyr that doesn't know `done` refuses the model, also of a project that takes definitions from
  it: such projects update tyr first.
- Two item types that share a type share its `done`; where it differs, each has a type of its own.
