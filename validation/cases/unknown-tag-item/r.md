# Requirements

A run says what it tested in its output, with <tyr-event-source type="ci" commit="1a2b3c4"/> and
an event for each test, <tyr-event target="R-1" status="passed"/>.

```xml tyr
<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="need" key="N-1">
```

The pump is not damaged.

```xml tyr
</tyr-item>
```

```xml tyr
<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-1">
```

The pump shall stop below 2 bar.

```xml tyr
<tyr-link type="refines" target="aaaaaaaa-0000-4000-8000-000000000001"/>
</tyr-item>
```

```xml tyr
<tyr-itme id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-2">
```

The pump shall restart above 3 bar.

```xml tyr
</tyr-itme>
```
