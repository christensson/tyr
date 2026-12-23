<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="req" key="R-1">
A requirement with its link and its test.
<tyr-link type="satisfies" project="product" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000002" type="req" key="R-2">
A requirement without a test.
<tyr-link type="satisfies" project="product" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000003" type="req" key="R-3">
A requirement that satisfies nothing.
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000004" type="test" key="T-1">
A test of two requirements.
<tyr-link type="verifies" target="bbbbbbbb-0000-4000-8000-000000000001"/>
<tyr-link type="verifies" target="bbbbbbbb-0000-4000-8000-000000000003"/>
</tyr-item>
