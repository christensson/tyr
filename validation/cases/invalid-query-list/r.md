<tyr-list>

<tyr-query q='type == "req" && linked_from("reviews").size() > 0'/>

</tyr-list>

<tyr-list>

<tyr-query q='type == "req" && linked_from("reviews") == true'>

- [R-1: Reviewed, and without a test.](r.md)
- [R-2: Reviewed, which is all it needs.](r.md)

</tyr-query>

</tyr-list>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
Reviewed, and without a test.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
Reviewed, which is all it needs.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
Verified by a test.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="review" key="V-1">
The review of both.
<tyr-link type="reviews" target="aaaaaaaa-0000-4000-8000-000000000001"/>
<tyr-link type="reviews" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000021" type="test" key="T-3">
The test of R-3.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>
