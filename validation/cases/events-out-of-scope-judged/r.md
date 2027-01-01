<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
In this release.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" later="true">
Of a later release, tested already.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3" later="true">
Of a later release, without a result.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
Verifies what is in and what comes later.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
Did not run.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>
