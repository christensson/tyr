# ADR 0049: Exceptions to a required link

Status: accepted (2026-12). Extends ADR 0011 and 0012 (required links) and 0046 (out of
scope of a run). Extended by ADR 0065 (known gaps).

## Context

A link rule asks for the link from every item of a type: every software requirement needs a
test. Projects decide per requirement how it is verified, usually in a field: by a test, an
analysis, a review, or not at all. A requirement verified by a review never gets a link from
a test, so `check`, `coverage` and `tyr events` list it as a gap for good, among the
requirements whose test is really missing. An event type's `out_of_scope` rule can excuse it
in a run, but it says something else (this run was not meant to judge it) and `check` and
`coverage` do not read it.

## Decision

- **`except` on the requirement.** `require_incoming` and `require_outgoing` as an object
  take a list of exceptions, each a query over the items (`items`) with a `reason`, the
  shape of an `out_of_scope` rule:

  ```yaml
  require_incoming:
    severity: warn
    except:
      - items: 'verified_by == "review"'
        reason: Verified by a review, not by a test.
  ```

- **What is not named still needs the link.** A query that is false, fails or reads a field
  the item has no value for excepts nothing. A field of several values that is not set has
  no value here, where `tyr list --query` reads an empty list: `!("test" in kinds)` must not
  excuse a requirement nobody decided on.
- **Mistakes are told when the model is read**: a field no type of the rule has, a value its
  enum does not have, an item type the model does not have. Where the items are another project's, `check` tells them.
  A link type that no project here has and a value of a kind the field never holds `check` tells
  too (amended 2026-12; ADR 0046 says why the model still opens), and an exception with a mistake
  excepts nothing. A key that no item has is a warning.
- **An exception removes a need, never a result.** In `tyr events` it changes `no link`
  only, to a status of its own, `no link needed`, which `--strict` accepts. A test linked to
  an excepted item is judged as always.
- **One place decides** (`exceptions.rs`) for `check`, `coverage`, `info`, `report`, both
  UIs and `events`, so that they agree. `events` reads the rules of the project the link is
  of, also for an event type taken from it (ADR 0048). With several rules that ask for the
  same link, all of them must except the item.
- **Always counted.** The excepted items are left out of a rule's total and shown beside it
  with their number and reasons. 100 % is of the items that need the link. A rule that
  excepts every item is not met, and `--strict` fails.
- **`severity: off` with `except`**: no link is required and nothing is measured; only `tyr
  events` reads the exceptions. A project whose tests are not linked yet starts there and
  changes to `warn` later. Without `except` it is refused: `false` says the same.
- **An excepted item that has the link** is counted and named by `coverage`, with no
  diagnostic: a test beside a review is no fault.

## Alternatives turned down

- **`when:`**, the items that do need the link: shorter, but an item without a value, or
  with one added to the enum later, drops out of the gaps without a word.
- **A map of fields and values** instead of a query: a second language for conditions, which
  cannot ask for a rationale.
- **A condition on the whole link rule**: it would also decide whether the link is allowed,
  so a test linked to a reviewed requirement would be an error.
- **On the item type**: turned down in ADR 0012, a second place for coverage.
- **`out of scope` as the status**: it would mix "needs no test" with "not in this run".
- **A warning for an excepted item with the link**: it would fail `check --strict` for extra
  tests.
- **`selected("TYPE")` in an exception**: what part of a product a project uses is a matter
  of its runs (ADR 0047); an exception holds wherever the item is used.

## Consequences

- A review and "not applicable" are different claims: the first needs evidence, which a rule
  of its own can ask for (a review record for the requirements verified by review), the
  second a rationale, which the exception's query can ask for (`verified_by == "none" &&
  size(rationale) > 0`). The guide shows both; tyr does not build the difference in.
- An exception that is too broad is a claim the team reviews, as an `out_of_scope` rule is;
  `report --base` lists a new one as a weakened rule, and the items it excepts; of a changed
  one, how many more and fewer items it excepts.
- A query in an exception and in `tyr list` differ for an unset field of several values.
- JSON consumers of `events` meet a new status in models that use `except`.
- Models without `except` give the same reports as before.
- New validation cases `coverage-except*`, `invalid-exception*` and `events-except*` (U3,
  U7).
