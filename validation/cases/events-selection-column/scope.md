<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping and washing, without a rain sensor and with a
heated nozzle.

<tyr-table columns="key, title, neds">
<tyr-query project="product" q='doc.key == "wipe.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>
<tyr-query project="product" q='doc.key == "wash.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>

| Key                      | Title                                                | Needs         |
| ------------------------ | ---------------------------------------------------- | ------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds.                   |               |
| [PRD-3](product/wash.md) | The washer shall spray for 1 s per press.            |               |
| [PRD-4](product/wash.md) | The washer shall stop after 5 s of continuous spray. |               |
| [PRD-6](product/wash.md) | The nozzle heater shall switch on below 3 °C.        | heated_nozzle |

</tyr-table>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000002" type="bench_scope" key="BENCH-1">
What the bench can run with a rain sensor.

<tyr-table columns="key, needs">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md" && "rain" in needs'/>

| Key                      | Needs |
| ------------------------ | ----- |
| [PRD-2](product/wipe.md) | rain  |

</tyr-table>
</tyr-item>
