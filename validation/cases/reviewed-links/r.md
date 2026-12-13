<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test">
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001" reviewed="sha256:0000000000000000"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002" reviewed="v2:sha256:f59d37a332e3ab20"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004" reviewed="not-a-fingerprint"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Changed since it was reviewed: suspect.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" status="draft">
Reviewed and unchanged: current.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Never reviewed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4">
A malformed fingerprint.
</tyr-item>
