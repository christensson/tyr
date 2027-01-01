<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Allocated by an order that was withdrawn since.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
Allocated by an order in force.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Allocated by no order, with a test that passes.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
The test of R-1.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
The test of R-2.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3">
The test of R-3.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000021" type="order" key="ORD-1" obsolete="true">
An order that is withdrawn.
<tyr-link type="allocates" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000022" type="order" key="ORD-2">
An order in force.
<tyr-link type="allocates" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>
