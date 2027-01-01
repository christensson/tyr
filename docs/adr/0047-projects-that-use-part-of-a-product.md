# ADR 0047: Projects that use part of a product

Status: accepted (2026-12). Builds on ADR 0009 (external projects), 0015 (references),
0044 (events) and 0046 (out of scope of a run).

## Context

A configurable product is specified once, with every option (a "150 %" model); each
project that uses it takes part of it, by component and by option. Tests verify the
product. A project's verification report must judge the product's results against the
project's part only, and say why the rest is left out (ISO 26262-8 clause 9, -6 Annex C;
ASPICE SYS.5, SWE.6). A link from the project to each product requirement is the work
product lines exist to avoid.

## Decision

- **Applicability is data of the product.** A multiple enum field of features on items
  and documents (`needs`), read by queries; tyr has no variability concept of its own.
- **A project's part is a requirement of the project.** Item types marked `selection:
  true` select the items their lists and tables name: a query per product document with
  the project's features, and references for single items. The rows are written into
  the file, so a change of scope is a diff, and a product change that alters a selection
  is reported until the project writes it again (`stale-table` in `check`,
  `stale-selection` in `events` for a selection its rules read). The judgement uses the
  selection as its queries find it now: a new product requirement is expected at once.
- **`selected("TYPE")`** makes each kind of selection usable by every query: lists,
  tables and the `out_of_scope` rules of ADR 0046, which remain the only way to leave an
  item out of a judgement, with their reason. The type is always named: a project may
  hold several kinds of scope, and a name that is no selection type is refused, in a
  query before any item is read and in a rule when the model is read, so a typo can
  never put every item out of scope. Only the opened project's selection items count,
  whichever project a query runs over, and a query in a selection item may not call
  `selected` (a selection never depends on another).
- **A query reads the links of the opened project and of those its model lists** (amended
  2026-12), whichever project it runs over. A product may list all its customers, and each of them
  then loads the others: another customer's link put a requirement into or out of scope here, and
  whether that project was cloned decided a gate. A key names an item of a listed project before
  one that a listed project only links into, such as a supplier's; no other project is looked in.
- **A link outside every selection is a warning** (`link-outside-selection`): a
  project that allocates a need to a part of the product it does not select has a gap in
  its item definition or its selection; `check` says so for links into a project that
  the selections look in, and nothing changes for other externals.
  A link can leave the selection on purpose (amended 2027-01): an order `replaces` a requirement
  it does not take. The model says so at the link rule (`outside_selection: true`), by name, `from`
  and `to`, never for a whole project or a single link, so that no other link passes with it. The
  question is then turned round: a target that is still selected is the mistake, since both
  requirements would apply (`link-inside-selection`).
- **Events on an external's items** follow that project's links (`through:
  [PROJECT:LINK]`, the items none reaches found by its link rules) and compare a run's
  commit with that project's.

## Not known, gone, empty (amended 2026-12)

A query that finds nothing and one that can't be answered are not the same, though both give no
rows. Taken for the same, an option renamed in the product emptied a selection, and the rules
excused what it had ordered.

- **A query that cannot be answered makes the selection *not known*** for the project it asks,
  or for every project where that can't be told (its `project` is not listed or left out, its
  attributes are malformed). So does a tag of the item that is not read at all: not closed,
  misspelt, with a broken quote. And so does an item that is not read itself, since its own tag
  has such a mistake, its type is misspelt or its file can't be read or holds a merge conflict:
  it is in no list, which looks like no selection at all. The type written there is asked first,
  so that a mistake in a test says nothing of the selection. `selected` is refused there, a rule that reads it excuses
  nothing, `events` fails with the reason at the query, and no text is rewritten from it (ADR
  0015).
- A project that is listed but not there makes nothing unknown: none of its items is judged,
  and a second product that is missing must not turn the judgement of the first red.
- **A query that names a document or key that is not there is answered**, with a warning in
  `check` and in `events` (`unknown-key`); a reference to an item that is not there is an error
  in both. The rules judge by what is found, and the rows of the selection wait until the query
  names what is there: they are what was reviewed, and the only trace of what was lost.
- **A selection that finds nothing is an answer.** A project may use nothing of a product, so it
  is a note in `check` and `events` and fails no gate. An empty query among several is not told:
  one query per product document is the pattern of the guide.
- **An item in force must say so.** A rule that reads a selection type of which no item is in force
  (`no-selection`: there is none, or the only one was made obsolete) is a warning in both, since
  such a rule leaves everything out. An obsolete selection still selects nothing.
- **A link from an obsolete item doesn't count for `linked_from`** (2027-01), as it doesn't for
  coverage: an order that is withdrawn selects nothing and allocates nothing. A selection that
  leaned on one is stale until it is reviewed. With `!` this puts more out of scope. That is meant:
  the allocation is withdrawn, and coverage says so too. `links_to`, `reaches`, `reached_by` and
  `related` follow every link that is written, since they also serve to find what still hangs on
  an obsolete item.
- **A link is measured by what the selections are about**, not by what they find now: the types
  they select, those their queries ask for, and those a rule names beside `selected`. Else the last
  requirement to leave a selection took the warning about links to requirements with it. Every
  type would be too many: a link to a hazard or a test is no part of the project's scope.

- **What changed is told in words, once written and once more when it is.** `stale-table`,
  `stale-query` and `stale-selection` name the items that came and went, and `check --fix` names
  those it wrote: it is the last time that anybody sees what left. Ten names at most, some of what
  left among them.
- **The rows of a selection item are always written**, whatever `write_results` says. They are
  what was reviewed; a setting for quiet files would switch off the only guard. While anything
  the item selects is not known, all its rows wait, so that one review sees the whole change.

- **An item left out for want of a value is noted.** `status != "rejected"` fails on an item
  without a status, which then is not selected; that is how every query reads a missing value, and
  another meaning in selections alone would be worse. Only the author knows what was meant, so
  `check` gives a note with the condition that takes them in. It counts exactly: the query is asked
  again of the items on which it failed for a missing value, with `null` there, which differs from
  every value and equals none.

Turned down: a warning per empty query (noise in every project without an option); the rows last
written as the selection while it is not known (a judgement by text that may be old, without
anybody's decision); a count in the item that it has to meet (one more number to keep).

## Alternatives turned down

- Links to product documents with a feature field (documents are not linkable, ADR 0024;
  tyr would have to know what a feature means).
- Variant names on product requirements (the product would list every project).
- A scope in the project's model (not a reviewed requirement of the project).
- A selection type every unselected item falls out of without a rule (a hidden rule
  without a reason).
- Accepting only runs of the project's configuration (left to the project's files and
  reuse argument for now; every source's fields are in every result).

## Consequences

- References and queries in a selection item mean something; elsewhere they still do
  not (ADR 0015).
- New warning codes `stale-selection` (events) and `link-outside-selection` (check); U7
  gains cases for external targets and selections, U2 one for the link.
- A rule that names no item type also excuses the requirements only its tests verify
  (ADR 0046): the guide writes selection rules as `type == "prd_req" && …`.
- `examples/wiper-platform` and `examples/wiper-vehicle` show it end to end.
