# Requirements

```xml tyr
<tyr-item id="aaaaaaaa-0000-4000-8000-000000000001" type="req" key="R-1">
```

### Stop on low pressure

The pump shall stop below 2 bar.

```xml tyr
<tyr-lnik type="refines" target="aaaaaaaa-0000-4000-8000-000000000003"/>
<tyr-comment by="review">Is 2 bar gauge or absolute?</tyr-comment>
</tyr-item>
```

```xml tyr
<tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
```

### Restart

The pump shall restart above 3 bar.

```xml tyr
<tyr-field name="note">Hysteresis</tyr-feild>
</tyr-item>
```

```xml tyr
<tyr-item id="aaaaaaaa-0000-4000-8000-000000000003" type="req" key="R-3">
```

### Links are written as tags

A link is written `<tyr-link type="refines" target="…"/>`, not `<tyr-lnik …/>`, `<tyr-comment>`
or &lt;tyr-lnik>; questions go to <tyr-users@example.org>.

```xml
<tyr-lnik type="refines" target="R-1"/>
<tyr-comment>No tag of tyr's</tyr-comment>
```

```xml tyr
</tyr-item>
```
