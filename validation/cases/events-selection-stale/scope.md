<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping and washing, without a rain sensor and with a
heated nozzle.

<tyr-table columns="key, title">
<tyr-query project="product" q='doc.key == "wipe.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>
<tyr-query project="product" q='doc.key == "wash.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>

| Key                      | Title                                                |
| ------------------------ | ---------------------------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds.                   |
| [PRD-3](product/wash.md) | The washer shall spray for 1 s per press.            |
| [PRD-4](product/wash.md) | The washer shall stop after 5 s of continuous spray. |
| [PRD-6](product/wash.md) | The nozzle heater shall switch on below 3 °C.        |

</tyr-table>
</tyr-item>
