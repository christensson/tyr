# ADR 0012: Coverage by link name, with alternatives

Status: accepted (2026-12). Extended by ADR 0049 (exceptions) and ADR 0065 (known gaps).

## Context

`require_incoming` and `require_outgoing` belong to one link rule, and until now only links
that matched that rule's own `from` and `to` counted. Two findings from the tractor trials
(`docs/agent-trials`) show that this is not how people model:

- **One link name, several rules.** A model often splits one relation over several rules,
  such as `satisfies` from system to stakeholder requirements and from notes to stakeholder
  requirements, and sets `require_incoming` on one of them. A stakeholder requirement that a
  note satisfies was still reported as uncovered. Session A rewrote its model because of
  this, and could not tell from `tyr stats` (now `tyr coverage`) why its numbers were wrong.
- **Either of two relations.** A system requirement must trace to a need, either a
  stakeholder requirement it `satisfies` or a regulation it `complies_with`. No rule could
  say so: requiring both is wrong, and requiring neither leaves the gap unmeasured.

## Decision

- **Every rule of the name counts.** A rule's requirement is met by a link of the rule's
  name from (or to) any item type that some rule of that name allows. The rule still decides
  which items need the link (its `to` for `require_incoming`, its `from` for
  `require_outgoing`).
- **Alternatives.** `require_incoming` and `require_outgoing` take an object as well as
  `true`, `false` or `warn`:

  ```yaml
  - {name: satisfies, from: sys, to: stk}
  - name: complies_with
    from: sys
    to: 'regs:obligation'
    require_outgoing: {any_of: [satisfies, complies_with], severity: warn}
  ```

  `any_of` names the links that meet the requirement; the rule's own name always counts,
  whether listed or not. Each name must be the name of a link rule. `severity` is `error`
  (the default, as `true`) or `warn`.
- The model, as `tyr model` prints it, keeps the written form: a requirement with
  alternatives reads back as the object.
- Diagnostics and `tyr coverage` name every counted link: "no outgoing satisfies or
  complies_with link".

## Alternatives considered

- **A requirement on the item type** (`items: - name: sys, require_outgoing: [...]`). It
  reads well, but it is a second place for coverage, and the severity, the coverage rows and
  the external-project rules of ADR 0009 and 0011 would all need to be built twice.
- **Keeping coverage per rule** and documenting it. The trials show that assistants and
  people both expect the name to count, and the rule-only behaviour cannot express "either".

## Consequences

- A project whose model splits a name over several rules may see fewer uncovered items
  than before; none can appear that were not reported before.
- `tyr coverage` rows show the alternatives with the link name, so a reader sees what counts.
