<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" owner="" level="1">
An empty required string: no value, so missing.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" owner=" " level="2">
Only a space: no value either.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" owner="ana" level="">
An empty required int: missing, not an invalid number.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" owner="ana" level="3" size="">
Both given; an empty int that is not required is no value, and no error.
</tyr-item>
