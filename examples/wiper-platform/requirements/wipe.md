# Wiping

The wiper arm and its motor: every configuration has them.

```xml tyr
<tyr-item id="4be1dd16-c6a4-496c-92cc-dacf8d50afd9" type="prd_req">
```

### Two speeds

The wiper shall run at two speeds, slow and fast, as the driver selects.

```xml tyr
<tyr-field name="key">PRD-WIPE-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="48fdb75d-39cd-4bf1-ad71-f4eebeedb12c" type="prd_req">
```

### Park position

The wiper shall return to its park position within 2 s when switched off.

```xml tyr
<tyr-field name="key">PRD-WIPE-2</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="9e1dcd43-f39a-4ef0-a594-31908b9cf0e2" type="prd_req" needs="rain">
```

### Start in rain

The wiper shall start when the rain sensor reports rain and the switch is set to automatic.

```xml tyr
<tyr-field name="key">PRD-WIPE-3</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="b215c572-842c-4133-b888-6ca2b1846531" type="prd_req">
```

### Interval

The intermittent interval shall be adjustable from 2 s to 20 s.

```xml tyr
<tyr-field name="key">PRD-WIPE-4</tyr-field>
</tyr-item>
```
