# Customer requirements: braking

What the vehicle manufacturer requires of the brake system.

```xml tyr
<tyr-item id="b87445d4-eba1-4e39-88c0-7eb57441c04c" type="customer_req" priority="must">
```

### Braking on demand

The vehicle shall brake when the driver presses the brake pedal.

```xml tyr
<tyr-field name="key">CUS-BRK-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="e2e3234d-4cbb-4936-83b5-cc2eb1bcea83" type="customer_req" priority="must">
```

### Short reaction time

The brakes shall start to act no later than 150 ms after the driver presses the brake pedal.

```xml tyr
<tyr-field name="key">CUS-BRK-2</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="bb96ba9b-8eb4-426b-8120-42d1808688eb" type="customer_req" priority="should">
```

### Visible braking

Following traffic shall be able to see that the vehicle is braking.

```xml tyr
<tyr-field name="key">CUS-BRK-3</tyr-field>
</tyr-item>
```
