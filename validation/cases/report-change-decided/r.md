# Requirements

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1" status="agreed">
The valve closes.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2" status="agreed">
The pump stops within 4 s.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3" status="agreed">
The lamp lights.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4" status="agreed" obsolete="true">
The horn sounds.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000005" type="req" key="R-5" status="agreed" owner="Bo" limit="10.0">
The fan
turns.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000009"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000006" type="req" key="R-6" status="in_review">
The tank holds 6 l.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000008" type="req" key="R-8" status="agreed">
The belt moves.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000009" type="req" key="R-9" status="agreed" limit="6">
The brake holds.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000010" type="req" key="R-10" status="draft">
The light blinks twice.
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>
