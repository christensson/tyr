<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test">
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001" reviewed="sha256:5250093fae27de05"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002" reviewed="sha256:f717f6704ddad313"/>
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003" reviewed="v2:sha256:dc02f6e79a88d929"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Reviewed in the older form and unchanged: still reviewed, and `tyr check --fix` writes the current form.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
Reviewed in the older form, then changed since: suspect, by the older calculation.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
The near miss: reviewed in the current form.
</tyr-item>
