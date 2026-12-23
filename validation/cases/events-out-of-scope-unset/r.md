<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
A requirement whose one test runs only on Linux.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
A requirement whose one test does not say where it runs.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
A requirement whose one test names no system in its list.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4">
A requirement whose one test runs on both systems.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1" runs_on="linux">
The first test, on Linux only.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
The second test, which does not say where it runs.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3" runs_on=",">
The third test, with a list that names no system.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000d" type="test" key="T-4" runs_on="linux, windows">
The fourth test, on both systems.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>
