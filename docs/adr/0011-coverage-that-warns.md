# ADR 0011: Coverage rules that warn

Status: accepted (2026-12). Extended by ADR 0049 (exceptions) and ADR 0065 (known gaps).

## Context

A project is written top down: stakeholder requirements first, system requirements later.
A rule such as "every stakeholder requirement is satisfied by a system requirement"
(`require_incoming: true`) is right for the finished set, but while the lower level is not
written every item breaks it. `tyr check` then fails on the expected gap and can no longer
show a real defect. In the tractor trial (`examples/tractor`) the assistant switched the
rule off, after which `tyr stats` (now `tyr coverage`) stopped measuring the coverage at all: there was nothing
between "an error for every item" and "not measured".

## Decision

- `require_incoming` and `require_outgoing` take `true`, `false` or `warn`. `warn` reports
  each missing link as a warning (`missing-incoming-link` / `missing-outgoing-link`, the same
  codes), so `tyr check` passes and `--strict` still fails on it; `tyr coverage` counts the
  rule as before and marks it `(warn)`. `error` is accepted as a synonym of `true`.
- Warning rather than a separate "not started" switch per item type: one key the user
  already knows, no new concept, and the gap stays listed where coverage is read.
- The model, as `tyr model` prints it, keeps the written form (`true`, `false`, `"warn"`),
  so it reads back as it is written.

## Consequences

- A project switches a level from `warn` to `true` when the level is complete; until then
  `tyr check --strict` in CI can show whether it is.
- A rule on an external item type (`project:type`) may warn too: a library of regulations
  can be linked into gradually, with its uncovered obligations listed by `tyr coverage`.
