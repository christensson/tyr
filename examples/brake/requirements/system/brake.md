# System requirements: braking

This document holds the system requirements of the brake controller. Items are written
as `<tyr-item>` nodes; see the repository README.

```xml tyr
<tyr-item id="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6" type="sys_req" asil="D" status="approved">
```

### Brake on pedal press

The brake controller shall apply the brakes when the driver presses the brake pedal.

```xml tyr
<tyr-field name="key">SYS-BRK-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="90d90628-8b5a-426d-8caf-9f707e50f4ff" type="sys_req" asil="B" status="review">
```

### Brake light

The brake controller shall switch on the brake light while the brakes are applied.

```xml tyr
<tyr-field name="key">SYS-BRK-2</tyr-field>
</tyr-item>
```
