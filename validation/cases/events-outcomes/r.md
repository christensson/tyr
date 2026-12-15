<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Verified by a test that failed once.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
Verified by a test that passed after a skip.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Verified by a test only skipped.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4">
Verified by a passing test and one without events.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000005" type="req" key="R-5">
Verified by a test without events.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000006" type="req" key="R-6">
Verified by no test.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1">
Fails once among passes.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
Skipped, then passed.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3">
Only skipped.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000d" type="test" key="T-4">
Never run.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000005"/>
</tyr-item>
