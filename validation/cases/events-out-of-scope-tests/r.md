<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
A requirement whose one test runs only on Linux.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
A requirement whose one test runs on every system.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
A requirement for Linux only, verified by a test that runs on every system.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4">
A requirement for every system, verified by the same test.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000005" type="req" key="R-5">
A requirement whose test passed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1" runs_on="linux">
The first test, on Linux only.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
The second test, on every system.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3">
The third test, on every system.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000e" type="test" key="T-5">
The fifth test, on every system.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000005"/>
</tyr-item>
