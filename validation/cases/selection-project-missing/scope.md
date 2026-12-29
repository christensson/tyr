<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle uses the product's wiping.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md"'/>
<tyr-ref project="product" target="aaaaaaaa-0000-4000-8000-000000000003"/>

| Key                      | Title                                     |
| ------------------------ | ----------------------------------------- |
| [PRD-1](product/wipe.md) | The wiper shall run at two speeds.        |
| [PRD-3](product/wash.md) | The washer shall spray for 1 s per press. |

</tyr-table>
</tyr-item>

<tyr-list>

<tyr-query q='type == "platform_scope"'/>

</tyr-list>
