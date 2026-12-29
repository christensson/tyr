<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping and washing, with a heated nozzle.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md"'/>
<tyr-query project="horn" q='type == "prd_req" && doc.key == "horn.md"'/>

| Key                      | Title                              |
| ------------------------ | ---------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds. |
| [PRD-7](horn/horn.md)    | The horn shall sound at 105 dB.    |

</tyr-table>
</tyr-item>
