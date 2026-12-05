# Stakeholder requirements: our company

What our own company needs from the tractor in order to build it, earn money with it, support
it in the field and keep its name: production, business, aftersales and brand.

Each requirement states one need of a company function, followed by an acceptance criterion.
Requirements do not say how the tractor is to meet them.

**Status of this document: draft, not yet confirmed by any function.** The requirements are
assumptions of requirements engineering. The `source` field of each names who has to confirm
it. Several values (target cost, launch date, budgets) are decisions of the product board that
have not been taken; they are marked open and must be filled in before the requirement can be
approved.

Related documents: [customers](customer.md), [authorities](regulatory.md).

## Production

```xml tyr
<tyr-item id="6e15b7a7-0632-4cde-8c4b-fb445cfad418" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by the head of manufacturing and the plant's capacity plan"
  stakeholder="production"
  status="draft">
```

### Built in the existing assembly plant

Production needs to build the tractor in the company's existing assembly plant, on its existing main line and at that line's planned cycle time.

Acceptance: manufacturing feasibility review at each design milestone, showing no new building, no new main line and an investment in tools and equipment within the project budget (value to be set by the product board).

```xml tyr
<tyr-field name="key">STK-PRD-1</tyr-field>
<tyr-field name="rationale">A new plant or a new main line would cost more than the product can earn back at mid-size tractor volumes, and would move the start of sales by years.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="101961c5-3e0d-44ab-a1f8-c90aad7a17d0" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by the head of manufacturing"
  stakeholder="production"
  status="draft">
```

### Every variant on one line in any order

Production needs to build all model, option and market variants of the tractor on one line in any order of sequence, and to finish each tractor on the line.

Acceptance: manufacturing feasibility review showing that every catalogued variant passes the same stations within the cycle time, with no variant-specific work after the end of the line.

```xml tyr
<tyr-field name="key">STK-PRD-2</tyr-field>
<tyr-field name="rationale">Tractors are built to order in many configurations and in small numbers of each. Batches, or variants finished off the line, tie up stock and floor space and lengthen delivery times; later markets will add variants.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="31ed35d3-f564-4e20-9992-98c4d160e9cd" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by the heads of manufacturing and quality, with first-pass figures of our current range"
  stakeholder="production"
  status="draft">
```

### Proven complete and working before it leaves the line

Production needs to confirm, for every tractor and within the cycle of the line, that it is complete and that all its functions work, and needs nearly all tractors to pass this at the first attempt.

Acceptance: the end-of-line check covers every function in the tractor's build specification; six months after start of production at least 95 % of tractors pass it without rework (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-PRD-3</tyr-field>
<tyr-field name="rationale">A fault found at the dealer or on the farm costs many times what it costs on the line. A tractor that cannot be checked completely before it leaves is repaired in the yard, or by the customer's dealer.</tyr-field>
</tyr-item>
```

## Business

```xml tyr
<tyr-item id="ce3d2abc-146d-4e34-9292-73beae4a29d9" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; target price, margin and target cost to be set by the product board in the business plan"
  stakeholder="business"
  status="draft">
```

### Planned margin at a market price

The business needs the tractor to earn the margin of the business plan when sold at the market price of its power class.

Acceptance: the manufacturing cost of the reference configuration of each model, calculated at each design milestone and measured at start of production, is not above the target cost set by the product board (value open).

```xml tyr
<tyr-field name="key">STK-BUS-1</tyr-field>
<tyr-field name="rationale">The tractor is sold at the price level the market sets for its power class. The margin is therefore decided by its cost, and most of the cost is fixed by decisions made in the first phase of development.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="75acee82-c9cb-4405-8ca7-716ade66ae37" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; date to be set by the product board"
  stakeholder="business"
  status="draft">
```

### Start of sales in the EU on the planned date

The business needs the tractor to be on sale in the EU, type-approved and deliverable, on the date of the business plan.

Acceptance: first customer deliveries in the EU on the planned date. Working assumption until the product board decides: public launch in November 2029, deliveries from the first quarter of 2030.

```xml tyr
<tyr-field name="key">STK-BUS-2</tyr-field>
<tyr-field name="rationale">Tractors are ordered in autumn and winter for the coming season, and the trade expects new models at the main European show. A launch that misses the ordering season loses a year of sales, and the dates of new legal requirements (see STK-AUT-12, STK-AUT-15) depend on it.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="cfbd10d6-da38-4d1a-ae95-955dc40e4f7c" type="stk_req"
  priority="must"
  source="Company strategy: EU market first, other markets later (project brief, 2026-12); markets and the share of market-specific parts to be confirmed by the product board"
  stakeholder="business"
  status="draft">
```

### Later markets without changing the common tractor

The business needs to offer the tractor in the United Kingdom and in North America after the EU launch without changing the parts that are common to all markets.

Acceptance: an analysis of the UK and North American requirements at each design milestone shows that every difference from the EU tractor is confined to parts listed as market-specific, and that these are no more than 10 % of the tractor's part numbers (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-BUS-3</tyr-field>
<tyr-field name="rationale">The EU volume alone does not carry the investment. If a later market forces changes to the parts all tractors share, the cost and delay of that market are those of a new product.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="d625c1bc-ed25-4b53-9eae-8f775da44d8a" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; power range and number of models to be confirmed by product management from the market analysis"
  stakeholder="business"
  status="draft">
```

### A range that covers the mid-size segment

The business needs the tractor to be offered as a range of models that covers the rated engine powers of the mid-size segment, so that a dealer has a model against each main competitor.

Acceptance: at least three models with rated engine powers spread between about 75 kW and 130 kW (range and number to be confirmed); for each, product management names the competitor models it is sold against.

```xml tyr
<tyr-field name="key">STK-BUS-4</tyr-field>
<tyr-field name="rationale">Buyers choose a tractor by rated power first and compare models of the same power across makes. A range with gaps sends the customer, and the dealer, to a competitor for the missing size.</tyr-field>
</tyr-item>
```

## Aftersales

```xml tyr
<tyr-item id="a9fdb800-06a6-4b11-aac3-38efe8e3232c" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; budget to be set in the business plan, target to be confirmed with warranty data of our current range"
  stakeholder="aftersales"
  status="draft">
```

### Warranty cost within the plan

Aftersales needs the warranty cost of the tractor to stay within the budget of the business plan.

Acceptance: from the second year of production, no more than 0.5 warranty repairs per tractor in its first 12 months of use, and a warranty cost per tractor not above the budgeted share of its net price (target value to be confirmed, budget open).

```xml tyr
<tyr-field name="key">STK-AFT-1</tyr-field>
<tyr-field name="rationale">Warranty cost comes straight out of the margin, and each warranty repair is a tractor standing still on a customer's farm (see STK-FRM-2).</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="a5897415-fa9e-48b2-bbae-c21721ca1718" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed with the company's parts supply policy"
  stakeholder="aftersales"
  status="draft">
```

### Service parts for the whole working life

Aftersales needs to supply every part that wears or can fail in use, as a service part, from the first delivery of the tractor until at least 15 years after the end of its production (period to be confirmed).

Acceptance: at start of sales every such part is orderable under a part number; a supply plan covers each of them for the stated period, including electronic parts and their software.

```xml tyr
<tyr-field name="key">STK-AFT-2</tyr-field>
<tyr-field name="rationale">Tractors work for 15 years and longer (see STK-FRM-5) and are worth nothing without parts. Parts supply is a main reason to buy a make again, and parts are a large share of the company's profit.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="efe0a813-4089-42d5-aafa-c8b9ebcf5821" type="stk_req"
  priority="should"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by aftersales management and the dealer council"
  stakeholder="aftersales"
  status="draft">
```

### Knowing the fault before driving to the farm

Aftersales needs a fault of a tractor in the field to be known to the dealer, with the information needed to diagnose it, before anyone visits the tractor, when its owner has consented (see STK-FRM-6).

Acceptance: for the faults on the list of STK-SVC-2, the information that the technician would read at the tractor is available at the dealer within 15 minutes of the fault occurring, for a tractor within mobile network coverage whose owner has consented (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-AFT-3</tyr-field>
<tyr-field name="rationale">Dealers cover large areas. A first visit only to find out what is wrong, and a second with the right part, doubles the cost of the repair and the time the tractor stands (see STK-FRM-2).</tyr-field>
</tyr-item>
```

## Brand

```xml tyr
<tyr-item id="2c36b0ec-c943-4169-aa5b-e2fa28b6f41a" type="stk_req"
  priority="should"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by brand management"
  stakeholder="brand"
  status="draft">
```

### Recognised as ours at a distance

The brand needs the tractor to be recognised as a product of our make from a distance, without its name or badge being read.

Acceptance: in a customer clinic, at least 80 % of respondents from the target group name the make from pictures of the tractor with names and badges removed (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-BRD-1</tyr-field>
<tyr-field name="rationale">A tractor is seen from far off, in the field and on the road, and every one of them advertises the make. Farmers are loyal to a make, and a tractor that is not recognised does not use that loyalty.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="ea42c259-0e4b-457a-bc1f-7ffede976ada" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by brand management; reference: the company control scheme and interface guideline"
  stakeholder="brand"
  status="draft">
```

### Operated like the rest of our range

The brand needs an operator who knows our other current machines to find the main functions of the tractor identified and operated in the same way.

Acceptance: review of the operator's controls and displays against the company control scheme and interface guideline, with no deviation that brand management has not accepted.

```xml tyr
<tyr-field name="key">STK-BRD-2</tyr-field>
<tyr-field name="rationale">Farms and contractors run several of our machines and move operators between them. The same way of operating across the range is a reason to stay with the make, and it lowers the risk of operating errors (see STK-OPR-5).</tyr-field>
</tyr-item>
```
