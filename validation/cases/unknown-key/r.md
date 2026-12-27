<tyr-list>

<tyr-query q='key in ["R-1", "R-8"]'>

- [R-1: Found.](r.md)

</tyr-query>

</tyr-list>

<tyr-list>

<tyr-query q='type == "req" && (key == "R-7" || "R-9" == key)'/>

</tyr-list>

Near misses: a retired item's key, a key left out, a prefix, another field, and a
project that is not there.

<tyr-list>

<tyr-query q='key == "R-2"'/>
<tyr-query q='key != "R-8" && !(key in ["R-7", "R-9"])'>

- [R-1: Found.](r.md)

</tyr-query>
<tyr-query q='key.startsWith("R-7")'/>
<tyr-query q='key.matches("R-[89]")'/>
<tyr-query q='has(fields.note) && (note == "R-8" || key == note)'/>
<tyr-query project="up" q='key == "U-1"'/>

</tyr-list>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Found.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" obsolete="true">
Retired.
</tyr-item>
