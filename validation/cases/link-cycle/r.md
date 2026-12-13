<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000002"/>
<tyr-link type="relates" target="aaaaaaaa-0000-4000-8000-000000000003"/>
Refines R-2.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
Refines R-1: a cycle.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="relates" target="aaaaaaaa-0000-4000-8000-000000000001"/>
Refines R-1, no cycle; relates both ways is no cycle either.
</tyr-item>
