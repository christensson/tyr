<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping, and what is approved of its washing.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md" && status != "rejected"'/>
<tyr-query project="product" q='type == "prd_req" && doc.key == "wash.md" && status == "approved"'/>

| Key                      | Title                                     |
| ------------------------ | ----------------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds.        |
| [PRD-4](product/wash.md) | The washer shall spray for 1 s per press. |

</tyr-table>
</tyr-item>
