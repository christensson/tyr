<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
### One link reviewed, one not

Two tests; the link of T-2 has no review recorded.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
### Reviewed

One test, its link reviewed.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
### Fails

Its test fails, over a link with no review recorded.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000004" type="req" key="R-4" obsolete="true">
### Obsolete

Its test passes, over a link with no review recorded.
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test" key="T-1">
### The first test of R-1

Opens it.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001" reviewed="v2:sha256:e3cfb3cf0ca03852"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test" key="T-2">
### The second test of R-1

Closes it.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000c" type="test" key="T-3">
### The test of R-2

Opens it.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002" reviewed="v2:sha256:5634eaf943ea4692"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000d" type="test" key="T-4">
### The test of R-3

Opens it.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000e" type="test" key="T-5">
### The test of R-4

Opens it.
<tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-00000000000f" type="test" key="T-6">
### Exercises R-2

Its link type is not reviewed.
<tyr-link type="exercises" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>
