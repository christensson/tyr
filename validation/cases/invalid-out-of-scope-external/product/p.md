<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="PRD-1">
Its one test runs on Windows too, and has no event.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="PRD-2" sold_in="us">
Only for the US market, which this rig is not for.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="PRD-3">
Its one test passed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1" runs_on="linux, windows">
The first test, on both systems.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2" runs_on="linux, windows">
The second test, on both systems.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3" runs_on="linux, windows">
The third test, on both systems.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>
