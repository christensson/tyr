<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1" owner="Body">
The wiper shall stop.
</tyr-item>

<tyr-table columns="key, owner">
<tyr-query project="lib" q='type == "need"'/>
</tyr-table>

<tyr-table columns="key, needs">
<tyr-query q='type == "req"'/>
</tyr-table>

<tyr-table columns="key, owner, needs">
<tyr-query project="lib" q='type == "need"'/>
<tyr-query q='type == "req"'/>

| Key             | Owner | Needs |
| --------------- | ----- | ----- |
| [N-1](lib/n.md) |       | rain  |
| [R-1](r.md)     | Body  |       |

</tyr-table>
