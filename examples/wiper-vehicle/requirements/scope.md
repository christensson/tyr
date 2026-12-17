# The vehicle's part of the wiper platform

The Vela 3 van has a heated washer nozzle and no rain sensor. Its part of the platform is
written below: one query per platform document, with the van's options. `tyr check`
reports the table as out of date when the platform changes, and `tyr check --fix`
writes it again.

```xml tyr
<tyr-item id="3c8e5a1f-7b24-4d96-a0e3-9f1b6c2d8e47" type="platform_scope">
```

### Wiping and washing, with a heated nozzle

The van uses the platform's wiping and washing, without the rain sensor and with the
nozzle heater (item definition, section 2).

<tyr-table columns="key, title">
<tyr-query project="tyr/wiper-platform" q='doc.key == "requirements/wipe.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>
<tyr-query project="tyr/wiper-platform" q='doc.key == "requirements/wash.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>

| Key                                                                        | Title              |
| -------------------------------------------------------------------------- | ------------------ |
| [PRD-WIPE-1](../../wiper-platform/requirements/wipe.md#two-speeds)         | Two speeds         |
| [PRD-WIPE-2](../../wiper-platform/requirements/wipe.md#park-position)      | Park position      |
| [PRD-WIPE-4](../../wiper-platform/requirements/wipe.md#interval)           | Interval           |
| [PRD-WASH-1](../../wiper-platform/requirements/wash.md#spray-per-press)    | Spray per press    |
| [PRD-WASH-2](../../wiper-platform/requirements/wash.md#spray-limit)        | Spray limit        |
| [PRD-WASH-3](../../wiper-platform/requirements/wash.md#wipe-after-washing) | Wipe after washing |
| [PRD-WASH-4](../../wiper-platform/requirements/wash.md#nozzle-heater)      | Nozzle heater      |

</tyr-table>

```xml tyr
<tyr-field name="key">SCOPE-1</tyr-field>
</tyr-item>
```
