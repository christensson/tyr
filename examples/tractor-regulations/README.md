# Example: regulations library

Regulations and standards for an agricultural tractor and the obligations in them, as a tyr
project of its own. The tractor project in [`../tractor`](../tractor) lists it under
`externals` and links its authority requirements to the obligations here with
`complies_with`, a reviewed link: when an obligation changes, the links to it are flagged.

An AI assistant wrote it with `tyr mcp`, from memory. It is an illustration of structure,
not a source of regulatory facts.

```sh
tyr check --strict
tyr list -q 'source_check == "unverified"'
cd ../tractor && tyr list --project tractor-regulations
```

The rest of this file is the library's own README, as the assistant wrote it.

## Regulations and standards library

Regulations and standards, and the obligations in them, that products link into. Managed with
tyr; the model is in `tyr-model.yaml`. One file per document in `sources/`: the `regulation`
item at its head describes the document and says how it applies; the `reg_req` items below it
are its obligations.

**Everything here was written from memory in 2026-12 and nothing has been checked against the
source texts.** Every obligation carries `source_check: unverified` and names in its text what
has to be verified (clause numbers, limit values, dates). Set `source_check` to `verified`
only after comparing the item with the consolidated text of the edition named in the document
item; `status` is our own review of the item and is a separate matter.

    tyr list --query 'source_check == "unverified"'

### Documents

| Key | Document | Kind | Obligations |
|---|---|---|---|
| REG-EU167 | Regulation (EU) No 167/2013, type-approval framework | regulation, EU | 4 |
| REG-EU201568 | Delegated Regulation (EU) 2015/68, braking | regulation, EU | 3 |
| REG-EU13222014 | Delegated Regulation (EU) No 1322/2014, construction: operator protection | regulation, EU | 5 |
| REG-EU2015208 | Delegated Regulation (EU) 2015/208, vehicle functional safety: road equipment | regulation, EU | 3 |
| REG-EU2018985 | Delegated Regulation (EU) 2018/985, environmental performance | regulation, EU | 2 |
| REG-EU20161628 | Regulation (EU) 2016/1628, engine emissions Stage V | regulation, EU | 2 |
| REG-EU20231230 | Regulation (EU) 2023/1230, machinery | regulation, EU | 1 |
| REG-EU20242847 | Regulation (EU) 2024/2847, Cyber Resilience Act | regulation, EU | 3 |
| REG-ISO25119 | ISO 25119, safety-related parts of control systems | standard, global | 2 |
| REG-ISO11783 | ISO 11783, ISOBUS | standard, global | 2 |

Keys: `REG-` and a short name of the document; obligations add `-` and a running number.

### Not yet recorded

Only the main obligations of each document are recorded. Known to matter for a tractor and
still missing:

- further type-approval subjects: steering, field of vision and wipers, mirrors, glazing,
  tyres, mechanical couplings, speed governor, operating space and access, seats, controls,
  falling-object and penetrating-object protection in detail, protection against hazardous
  substances (cab categories), anti-lock braking above 60 km/h;
- Regulation (EU) 2023/2854 (Data Act), Directive 2014/53/EU (radio equipment), the batteries
  regulation, chemicals law;
- standards: ISO 26322 (tractor safety), ISO 4254-1, ISO 500 (power take-off), ISO 730
  (three-point linkage), ISO 24882 (cybersecurity of agricultural machinery, in preparation),
  OECD tractor codes;
- every other market: the enum `market` already has `uk` and `na`.
