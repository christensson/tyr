<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="need" key="N-1">
A need.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="rule" key="L-1">
A rule.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-1" origin="need">
Satisfies the need.
<tyr-link type="satisfies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-2">
Complies with the rule.
<tyr-link type="complies_with" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000005" type="req" key="R-3" origin="internal">
Internal: needs neither link.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000006" type="req" key="R-4" origin="need">
From a need, without a link: a gap.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000007" type="req" key="R-5">
Its origin was never said: a gap.
</tyr-item>
