<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1" owner="Body" grade="gloss">
The wiper shall stop.
</tyr-item>

<tyr-table columns="key, grade">
<tyr-query project="lib" q='type == "need"'/>

| Key             | Paint grade  |
| --------------- | ------------ |
| [N-1](lib/n.md) | B            |

</tyr-table>

<tyr-table columns="key, grade">
<tyr-query project="lib" q='type == "need"'/>

| Key             | Safety grade |
| --------------- | ------------ |
| [N-1](lib/n.md) | B            |

</tyr-table>

<tyr-table columns="key, grade">
<tyr-query project="lib" q='type == "need"'/>
<tyr-query q='type == "req"'/>

| Key             | Safety grade / Paint grade |
| --------------- | -------------------------- |
| [N-1](lib/n.md) | B                          |
| [R-1](r.md)     | gloss                      |

</tyr-table>
