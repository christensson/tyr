# System requirements: braking

```xml tyr
<tyr-doc owner="Brake team" status="approved"/>
```

This document holds the system requirements of the brake controller. Items are written
as `<tyr-item>` nodes; see the repository README.

```xml tyr
<tyr-item id="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6" type="sys_req" asil="D" status="approved">
```

### Brake on pedal press

The brake controller shall apply the brakes when the driver presses the brake pedal.

> [!note]
> Rationale: drivers expect the car to slow down as soon as the pedal moves.

```xml tyr
<tyr-field name="key">SYS-BRK-1</tyr-field>
<tyr-field name="standard">ISO 26262 functional safety <https://en.wikipedia.org/wiki/ISO_26262></tyr-field>
<tyr-link type="satisfies" target="b87445d4-eba1-4e39-88c0-7eb57441c04c" project="tyr/brake-customer-reqs" reviewed="v2:sha256:de6683deaa3ec335"/>
<tyr-link type="satisfies" target="e2e3234d-4cbb-4936-83b5-cc2eb1bcea83" project="tyr/brake-customer-reqs" reviewed="v2:sha256:32a23fb8ddf780a0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="90d90628-8b5a-426d-8caf-9f707e50f4ff" type="sys_req" asil="B" status="review">
```

### Brake light

The brake controller **shall** switch on the brake light while the brakes are applied:

- while the pedal is pressed;
- when the controller brakes on its own, such as in an emergency stop.

```xml tyr
<tyr-field name="key">SYS-BRK-2</tyr-field>
<tyr-link type="satisfies" target="bb96ba9b-8eb4-426b-8120-42d1808688eb" project="tyr/brake-customer-reqs" reviewed="v2:sha256:76e41f6779a8d365"/>
</tyr-item>
```
