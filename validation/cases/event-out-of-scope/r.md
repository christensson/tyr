<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Every edition.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" edition="pro">
Pro only.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3" edition="pro">
Pro only, too.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4" edition="later">
No edition yet.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1">
Verifies one in scope of a basic run and one out.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
Verifies only what is out of scope of a basic run.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3">
Verifies only what is out of scope of a basic run, and was skipped there.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000d" type="test" key="T-4" rig="true">
Needs the rig.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000e" type="test" key="T-5" rig="true">
Needs the rig, and verifies what is out of scope of a basic run and of every run.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000f" type="test" key="T-6">
Verifies only what is out of scope of every run.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>
