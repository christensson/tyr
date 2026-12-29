<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-1">
The vehicle has no rain sensor and uses the product for nothing else.

<tyr-table columns="key, title">
<tyr-query project="product" q='type == "prd_req" && doc.key == "wipe.md" && "rain" in needs'/>
<tyr-query project="product" q='type == "prd_req" && doc.key == "wash.md" && "rain" in needs'/>

| Key | Title |
| --- | ----- |

</tyr-table>
</tyr-item>
