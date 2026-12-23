<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1" verified_by="test">
Verified by a test, with one.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3" verified_by="review">
Verified by a review: needs no test.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4" verified_by="review">
Verified by a review, with a test that failed: a failure stands.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000005" type="req" key="R-5" verified_by="review">
Verified by a review, with a test that has no event.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000006" type="req" key="R-6">
How it is verified was never said: a gap.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1">
A test that passed.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
A test that failed.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3">
A test without an event.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000005"/>
</tyr-item>
