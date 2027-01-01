# ADR 0046: Out of scope of a run

Status: accepted (2026-12). Extends ADR 0044 (events); keeps its conservative outcomes.
Extended by ADR 0049 (exceptions), ADR 0050 (looking at part of a run) and ADR 0055 (runs a
result is expected in).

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
- **Where runs are expected** (ADR 0055, 2026-12), a rule excuses an item run by run, by the
  same test as below, also in a run that no file came from; an item is out of scope when it is
  in every one of them.
- **A result of what is out of scope is a warning** (`event-out-of-scope`, amended 2026-12):
  a passed or failed event of a target that a rule naming `sources` excuses for the event's
  own source, or whose every item is excused, one of them by such a rule. It counts, but the
  source's fields or the rule is wrong, and nothing said so. One warning for each source and
  rule; `--strict` fails on it. A target that also links to something in scope belongs in the
  run. A rule without `sources` holds for the whole project (a product's requirements that a
  project does not select) and says nothing of a run: no warning, so that a project can judge
  the whole results of the product it uses. Where both kinds match, the one with `sources`
  holds for this run and warns.
- **Shown, never hidden**: each rule with its reason, the sources it held for and the
  items it put out of scope, in `events`, `report --events` and `tyr model`.
- **Applicability and verification environment are the same mechanism**: `items` may
  match a requirement (a variant it does not apply to) or a test (an environment it does
  not run in).

- **A misspelled name never excuses.** A misspelled field, enum value or item type in
  `items` would excuse nothing, or with `!` everything, without a word: the model
  refuses it. Where the rule judges another project's items, whose fields the model does
  not know, `check` and `events` report it once that project is loaded, and the rule
  counts nothing; while one of the projects is not available it is a warning, and the
  rule counts nothing either. A query that fails over a project counts nothing there,
  and is not reported. An item without a value for a field that decides the query stays
  in scope, also for a field of several values, which `tyr list --query` reads as an
  empty list: `!("windows" in runs_on)` says nothing of a test without `runs_on`. (The
  checks are those of ADR 0049; values compared through an expression other than lists
  added up are not checked.) A `sources` that fails for a source holds
  for none and is not reported: source types differ in their fields, so a rule for one
  often has nothing to read in another.
- **Nor does one that can never mean what it says** (amended 2026-12): `rig != "hill"`,
  `type != "runn"` and `!linked_from("verifes")` always held, and excused a test that nobody
  ran. A link type that no project here has, a value of a kind the field never holds, and in
  `sources` a value or source type that cannot be, are errors of `check` and `events`, and the
  rule excuses nothing. They are not refused when the model is read: it would not open at all,
  and an old version with the slip could be neither judged (`--head`) nor compared. A key that
  no item has is a warning: `key != "R-5"` excuses R-5 once it has another key.
- **A function that answers yes or no, used as a list or a number**
  (`linked_from("x").size() > 0`), is such a mistake (amended 2027-01): lists refuse it, a rule
  with it excuses nothing, and the model still opens.
- **`has(fields.X)` asks everywhere whether a value is given** (amended 2027-01), in a rule as in
  a list. In lists it was true of a field of several values that is not set, since such a field
  reads as an empty list there; it still does, where its value is read.

What to look at is another question: `tyr events --query` changes no judgement (ADR 0050).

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
- An item that a rule matches and that has a result says both: `pass`, and by which rule no result was
  expected (2027-01).
- Where runs are expected, the items that pass though every test of them is excused in one of
  the runs are named with that run (2027-01). They stay `pass`: a test that needs a rig and a
  test meant for one variant look the same in the model, and for the first the pass is right.
  Said once below the counts and not at each item, since with rigs it holds for many. Rejected:
  no pass under `--strict`, which would turn gates red over rules that are right.
- A rule too broad (`items: 'true'`, no `sources`) makes every missing result out of
  scope: it is a claim the team reviews, as a coverage rule is; every result shows it
  with its item count, a failure still fails, and `--strict` still needs targets.
- U7 gains cases for the rules (`events-out-of-scope*`).
- tyr gates its own results per system as well as over all of them (ADR 0045).
