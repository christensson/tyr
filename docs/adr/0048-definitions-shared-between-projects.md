# ADR 0048: Definitions shared between projects

Status: accepted (2026-12), amended for item types and link types (2026-12), by ADR 0055 (a
taken event source may have its own `expect_each`) by ADR 0058 (a source at the version
named) and by ADR 0059 (`--head`). Builds on ADR 0009 (external projects), 0044 (events) and
0047 (projects that use part of a product); departs from ADR 0009 for the externals a model
takes definitions from.

## Context

Projects of one product line check the same work products: a product's tests and its runs,
the fields of their requirements. Each model defined them again by hand, and the copies
drift: a project that cannot name a type of another declares a looser one (a vehicle's
`features` as a plain string where the platform has an enum), and nothing tells. ISO
26262-8 (clauses 7 and 8) and ASPICE (SUP.8, SUP.10) want each definition owned once and
its versions identified.

## Decision

- **Taken live from a project the model lists under `externals`.** `uses:` on the
  external names definitions taken as they are (`field_types`, `items`, `links`,
  `event_sources`, `events`);
  `from: PROJECT` on an entry takes one and adds to it. Every read of the model reads the
  source's model file; a change there applies at once, and `check` reports the items that
  no longer fit. There is no copy and no adoption step.
- **What may be added.** Field types and event sources are taken as they are. An event
  type taken with `from:` may add `out_of_scope` rules, put before the source's, so that
  where both hold the project's own reason is the one shown. Nothing taken is overridden,
  and nothing is narrowed.
- **Names.** A taken definition keeps its name; a name defined here and taken is refused.
  Field types a taken definition uses come with it. The item types and links a taken event
  type names and this model does not take are the defining project's (`test` reads
  `tyr/platform:test`), the opened project's own without a prefix; that project must be among the model's externals, as
  must the event sources a taken event type is made by (an error names what to add, rather
  than taking more than the model names).
- **Only the models along the way are read.** To take a definition tyr reads the source's
  model file, not its items or externals, and follows a definition the source takes in
  turn to the project that defines it. Projects may list each other as externals and take
  from each other; only a definition whose way leads back to itself is refused, naming each
  project on the way, and so is one project found at two directories.
- **A source must be found.** A project the model takes definitions from that cannot be
  found or read is an error, naming the project and where tyr looked, with `tyr projects
  add ID PATH`, which works in that state (it reads only the other project's model). This
  departs from ADR 0009, where a missing external is never a load error: without the
  definitions the model cannot be checked, and items checked against less than the model
  says would pass wrongly. An external the model takes nothing from keeps ADR 0009's rule.
  The error is of its own kind, `unavailable`, and does not call the model invalid: the
  missing project comes first, then the command, then why it is needed and where tyr looked.
  Faults of the model itself follow (the kind is then `model`); what only follows from the
  missing project is left out. `tyr projects` answers all the same: where projects are needs
  no definitions, no item is checked, and it is the command a newcomer needs then.
- **Old versions.** Where tyr reads the model of an old version (`diff`, `log`, `report
  --base`, `--head` of `report` and `events`: ADR 0059, amended 2026-12), it reads a source
  at the same commit when the source is in the same repository; otherwise as it is now, and
  the output says so. `diff` and `report --base` list the changes of the taken definitions
  also when the model file did not change, without the rules this model adds to them. `log`
  lists a commit that changed a taken definition too: the source's history is read for its
  items anyway, so its commits are compared when they touched its model file. In a shared
  repository both models are read at the commit; a commit of the source's own repository is
  compared by what the model takes now, since the two histories can't be matched. What the
  source changed and this model doesn't take stays in the source's log (amended 2026-12). A
  report's stamp already names each external's model and commit.
- **Item types** (amended 2026-12). An item type is taken with its fields, title, wording
  rules, `selection` and `test_function`. Where items are and what is written there (`files`, `paths`,
  `template`, and the `autolinks` its own model names) is each project's own and never
  taken; an entry with `from:` gives it, and may add fields with new names. The one thing of
  a taken type a project may give differently is the type of its key: a key's prefix says
  whose item it is.
- **Link types** (amended 2026-12) are taken with all their rules, by `uses:` only, since a
  rule's `from` names item types; a project adds rules by writing them under the same name.
- **Whose type a definition means.** In a taken rule or event type an item type the model takes too, by where it
  is defined and not by its name, is its own. Any other is the source's: as a target
  `PROJECT:TYPE`, and as the start of a rule left out, which `tyr model` shows; a link type
  none of whose rules starts here is refused. A link into the source's items is asked of
  this project's items (`require_outgoing`), which nobody else can check, and never of the
  source's (`require_incoming`), which is the source's duty. The latter is written as
  an exception of every item with `severity: off` (ADR 0049), so that `tyr events` does not
  report another project's part as `no link`. A rule into types of both projects becomes two.
  An event type whose target type is taken judges this project's items, through this
  project's links, which it must then take too; the other project's as long as it is not.
  A link type that meets a required link (`any_of`), or that an exception asks for, must be
  the source's too: one of this model's own of that name would meet or excuse the
  requirement without a word.
  A definition taken through a third project reads as that project has it: a type that
  project takes, and this one does not, is that project's.
- **What the source sees** (amended 2026-12). A link written in a project that uses the
  source counts for the source's `require_incoming` as one of its own when the source lists
  that project itself and it is loaded; link type and item type are the source's, by where
  they are defined (the same test as for a taken rule), with the fields the source adds to a
  type it takes itself; a rule of the source allows the link;
  and the item is not obsolete, has a valid id of its own and may have the link by its own
  model. Taking the types is the declaration: there is no key for it. Everything in doubt
  does not count, since a requirement wrongly shown as covered is the error nobody finds, and
  `check` says why a link does not, of the projects listed alone. `users.rs` decides it for
  every reader; coverage names the projects.
- **A using project that is not available** changes no verdict: an item without the link here
  is missing it, an error in a plain `check`, as before links from other projects counted.
  Nobody knows whether the link is there, and a check must not pass because a project is not
  cloned. The finding, coverage, reports and event runs name every listed project that is not
  available as where the link may be, also a library that only this project uses: tyr can't
  tell the two apart.
- **In `tyr events`** a run of the source judges its own targets. An item only a using
  project's test links to is `none` with that test named, not `no link`; no status gets
  better by such a link.
- **Not yet.** Taking every definition of a kind.

## Alternatives turned down

- A copy written into the project, adopted with a command and warned when stale: an extra
  file and step for every change in the source; the user chose a live reference, and a
  project holding only shared definitions as the fallback should that become a problem.
- `extends:` of a whole model: paths, templates and display are local, and a project wants
  part of a product's model.
- Another word than `from:` for item types: a second name for what field types and event
  types already say.
- A key pattern in the source wide enough for every project: automatic numbering needs a
  fixed prefix, and one project could write another's.
- Changing more of a taken item type (a stricter enum, `required` on its fields, other words):
  a project that needs less defines its own type; one that needs more asks the owner.
- `from: PROJECT` or `from: PROJECT:NAME` on a link rule: `from` names item types there, and
  `PROJECT:NAME` an item type of another project.
- Taking item types or link rules nobody named, because a taken rule names them: a model
  lists what it takes.
- Dropping `require_outgoing` with `require_incoming`: no project would then check that this
  one's items have their link.
- Judging both projects' tests with a taken event type whose target type is taken too: one
  run would need the results of both. `tyr events` runs in each project.
- Dropping an exception whose query names a type that is not taken: tyr would have to know
  what the query means, and a needed link could be excused, or asked for, without a word.
- Reading the source's whole project (its items, its externals): loading one project would
  load a product line, and mutual externals would load each other.

- A key on the external (`counts: true`) for the links to count: a second declaration beside
  the taken types, and a requirement would stay missing until somebody finds the key.
- Counting a link by its name: any project's `satisfies` would cover a requirement.
- Leaving the items open (`not checked`, a warning) while a using project is not available, as
  for a link into such a project: a plain `check` passed with a requirement nobody satisfies.
  Whoever has only the source checked out gets an error for each requirement instead, which
  names the projects to get.
- Reading all of a using project's findings before its links count: checking one project
  would check the product line. Its own `check` does that.

## Consequences

- A project's CI must have the source too, or every tyr command fails there; each
  project's CI should check against the source's main branch.
- `tyr model`, its JSON and the Model perspective of both UIs say what each external gives.
- New validation cases `shared-field-type`, `events-shared`, `shared-unavailable` and
  `shared-circle` (U2, U7), `shared-item-type` and `shared-item-type-missing` (U2), and
  `shared-link-type` and `shared-link-type-split` (U3), and `events-shared-own` (U7).
- The source's `check` depends on the projects it lists: a change in one can open a gap in
  the source, and the source's CI needs them all: without one, what only it satisfies fails.
- New validation cases `coverage-from-users` and `coverage-from-users-unavailable`
  (U3), and `events-from-users` (U7).
- An item type the source renames stops every project that takes it until the old name is
  back or their models follow: the source adds the new name, the projects move their items,
  the source removes the old one.
- `examples/wiper-vehicle` takes the platform's `verdict`, `rig-run` and `testrun`; its
  `features` is now the platform's enum.
