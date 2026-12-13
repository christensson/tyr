# Software requirements: braking

```xml tyr
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req" asil="D" status="approved" latency_ms="10">
```

### Pedal to actuator latency

When the pedal sensor reports a press, the brake software shall command the actuator
within 10 ms[^budget].

```c
// The command path is: sensor ISR -> filter -> actuator queue.
```

| Step | Budget (ms) |
|:-----|------------:|
| sensor ISR | 1 |
| filter | 3 |
| actuator queue | 6 |

> [!WARNING]
> ASIL D: a change to this budget needs a safety review.

[^budget]: A small share of the 150 ms the customer allows (CUS-BRK-2), leaving the rest
  to the actuator and the brakes.

```xml tyr
<tyr-field name="key">SW-BRK-1</tyr-field>
<tyr-link type="refines" target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6" reviewed="v2:sha256:ddcaac33df16733a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="53f01fb8-6050-41b0-82f1-4868135b4f67" type="sw_req" asil="B" status="draft">
```

### Brake light output

While the actuator command is active, the brake software shall drive the brake light
output high, as <tyr-ref target="90d90628-8b5a-426d-8caf-9f707e50f4ff">[SYS-BRK-2](../system/brake.md#brake-light)</tyr-ref> requires.

```xml tyr
<tyr-field name="key">SW-BRK-2</tyr-field>
<tyr-link type="refines" target="90d90628-8b5a-426d-8caf-9f707e50f4ff" reviewed="v2:sha256:4f43cdaae277598c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="224333b9-bdf5-41b8-bbc1-6192cb586315" type="note">
```

### Sensor filtering

The pedal sensor is filtered with a 3-sample median before use.

```xml tyr
<tyr-link type="relates" target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8"/>
</tyr-item>
```
