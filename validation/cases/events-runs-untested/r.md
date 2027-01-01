<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Of both orders, tested in one.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" only_in="b">
Of order b alone.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Of both orders, tested in each.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1" only_in="b">
Written for order b.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2" only_in="b">
Written for order b, as what it verifies.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3" only_in="b">
Written for order b, beside another test.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000014" type="test" key="T-4">
Of both orders.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>
