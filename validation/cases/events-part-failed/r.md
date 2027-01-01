<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Tested, and a test of a part of it failed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
Tested, and a test of a part of it passed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
Verifies the whole of both.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
Verifies a part, and fails.
<tyr-link type="verifies_part" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3">
Verifies a part, and passes.
<tyr-link type="verifies_part" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000014" type="test" key="T-4">
Verifies a part, and has no result.
<tyr-link type="verifies_part" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>
