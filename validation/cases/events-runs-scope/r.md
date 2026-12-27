<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Of every edition.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" edition="pro">
Of the pro edition only.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Of every edition, tested with the pro edition only.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
Passed in each run but one that does not exist.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
Verifies what the pro edition has.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3">
Verifies something of the pro edition and something of every edition.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>
