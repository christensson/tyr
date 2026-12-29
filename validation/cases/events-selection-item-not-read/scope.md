<tyr-itme id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping and washing, with a heated nozzle.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md"'/>
<tyr-query project="product" q='type == "prd_req" && doc.key == "wash.md" && needs.all(f, f in ["heated_nozzle"])'/>

| Key                      | Title                                         |
| ------------------------ | --------------------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds.            |
| [PRD-2](product/wash.md) | The nozzle heater shall switch on below 3 °C. |

</tyr-table>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000002" type="platform_scope" key="SCOPE-2">
The workshop's test rig uses the product's wiping.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md"'/>

| Key                      | Title                              |
| ------------------------ | ---------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds. |

</tyr-table>
</tyr-item>
