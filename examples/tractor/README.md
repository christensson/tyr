# Example: tractor requirements

The top of a requirements set for a product with several engineering disciplines: 47
stakeholder requirements from customers, from the company itself and from authorities. The
model also defines the levels below (system, subsystem, and one type each for mechanics,
electrics, software and industrial design), which are empty. Regulations and standards are a
second project, [`../tractor-regulations`](../tractor-regulations), listed under `externals`.

An AI assistant wrote the model and the items with `tyr mcp`, as a trial of tyr for agents.
The content is illustrative: no stakeholder was asked and no regulation text was consulted.

```sh
tyr check --strict
tyr projects                                   # both projects
tyr list -q 'stakeholder == "dealer"'
tyr list -q 'type == "stk_req" && !linked_from("satisfies")'   # not yet covered below
tyr trace STK-AUT-1                            # up into the regulations library
```

The rest of this file is the project's own README, as the assistant wrote it.

## Tractor: requirements

Requirements of the mid-size agricultural tractor, EU market first. Managed with tyr; the model
is in `tyr-model.yaml`, the obligations of regulations and standards are in the sibling project
`../tractor-regulations`.

### State (2026-12)

Only the top level is written: the stakeholder requirements, 47 items, all `draft`.

| Document | Stakeholders | Items |
|---|---|---|
| [requirements/stakeholder/customer.md](requirements/stakeholder/customer.md) | farmers (6), operators (7), dealers (3), service technicians (4) | 20 |
| [requirements/stakeholder/company.md](requirements/stakeholder/company.md) | production (3), business (4), aftersales (3), brand (2) | 12 |
| [requirements/stakeholder/regulatory.md](requirements/stakeholder/regulatory.md) | authorities; each item linked with `complies_with` to obligations in `../tractor-regulations` | 15 |

System, subsystem and discipline requirements are not written. Their item types are defined in
the model and are empty. The model's rule that every stakeholder requirement is satisfied by a
system requirement is switched off until that work starts; the reason and the way back are in
the comment at the `satisfies` link in `tyr-model.yaml`.

### Before any of this is approved

- No customer and no company function has confirmed a requirement. The `source` of each item
  names who has to. `tyr list --query 'source.contains("Assumption")'` lists them.
- Values marked "to be confirmed" or "open" in the text are proposals or missing decisions.
- No obligation in `../tractor-regulations` has been checked against its source text.

### Known gaps in the stakeholder level

Considered and left out of this first set; to be decided when the set is reviewed with the
stakeholders:

- Operators: protection against dust, spray and vapours in the cab (the type-approval side,
  cab categories, is also not yet in the regulations library); ride and handling on the road.
- Farmers: purchase price and financing are covered only through the company's side
  (STK-BUS-1).
- Authorities: steering, field of vision, mirrors, glazing, tyres, couplings and the other
  type-approval subjects not yet recorded in the library; the Data Act (behind STK-FRM-6) and
  the Radio Equipment Directive; everything for the United Kingdom and North America
  (STK-BUS-3).
- Company: capacity and volume, supplier and purchasing needs, end-of-life and environmental
  commitments of the company.
