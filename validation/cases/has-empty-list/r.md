<tyr-list>

<tyr-query q='has(fields.needs)'>

- [R-1: It needs rain.](r.md)
- [R-2: It needs nothing.](r.md)
- [R-3: Its list is written empty.](r.md)

</tyr-query>

</tyr-list>

<tyr-list>

<tyr-query q='"needs" in fields && size(needs) > 0'>

- [R-1: It needs rain.](r.md)

</tyr-query>

</tyr-list>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1" needs="rain">
It needs rain.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
It needs nothing.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3" needs=",">
Its list is written empty.
</tyr-item>
