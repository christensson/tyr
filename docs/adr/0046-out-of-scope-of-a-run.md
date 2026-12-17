# ADR 0046: Out of scope of a run

Status: accepted (2026-12). Extends ADR 0044 (events); keeps its conservative outcomes.

## Context

A run often covers part of a project by design: one system, one variant, one rig. Judged
alone, such a run shows every requirement whose tests run elsewhere as `partly` or
`none`: tyr's own Windows tests leave 138 of 347 software requirements so, although
every one of them passes over all systems. ISO 26262-8 clause 9 and ASPICE SWE.4–6 ask
a verification report to state its scope, its environment and the reason for what was
not verified, not to leave it out.

## Decision

- **The scope is project content.** An event type lists `out_of_scope` rules in the
  model: `items` (a query, run over the items of every loaded project the event type
  judges), `sources` (an expression over a source's fields) and a `reason`. No
  command-line filter: the scope is reviewed and versioned with the project, and every
  front end and report shows the same.
- **A rule removes an expectation, never a result.** An item is out of scope only when
  every source read excuses it; a target with an event is judged as always; an item's
  status becomes `out of scope` only where it would have been partly, none or no link.
  A failure always stands.
- **Shown, never hidden**: each rule with its reason, the sources it held for and the
  items it put out of scope, in `events`, `report --events` and `tyr model`.
- **Applicability and verification environment are the same mechanism**: `items` may
  match a requirement (a variant it does not apply to) or a test (an environment it does
  not run in).

## Alternatives turned down

- **`--exclude QUERY` on the command line**: an unreviewed scope with no reason, and a
  second argument on `report`.
- **One expression over item and source**: a new CEL environment; one rule per system
  does the same with the query engine as it is.
- **Variants in the model**: coverage, check and the UIs per variant; not needed yet.

## Consequences

- A new status, `out of scope`, accepted by `--strict`; JSON consumers see it.
- A rule whose query matches tests also excuses the requirements only those tests
  verify; a rule meant for requirements names their type (`type == "sw_req" && …`).
  `tyr model` and the guide say so beside the rules.
- A rule too broad (`items: 'true'`, no `sources`) makes every missing result out of
  scope: it is a claim the team reviews, as a coverage rule is; every result shows it
  with its item count, a failure still fails, and `--strict` still needs targets.
- U7 gains cases for the rules (`events-out-of-scope*`).
- tyr gates its own results per system as well as over all of them (ADR 0045).
