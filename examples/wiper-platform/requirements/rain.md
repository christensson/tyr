# Rain sensor

```xml tyr
<tyr-doc needs="rain"/>
```

The automatic wiping of the configurations with a rain sensor: every requirement of this
document needs the option.

```xml tyr
<tyr-item id="19e91d66-a0dd-4cfe-939a-32c244a4de06" type="prd_req">
```

### Sensor reading

The rain sensor shall be read every 100 ms.

```xml tyr
<tyr-field name="key">PRD-RAIN-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="4051eed4-ebe6-4e36-ae16-8861e912b490" type="prd_req">
```

### Sensor fault

The wiper shall fall back to the slow speed when the rain sensor reports a fault.

```xml tyr
<tyr-field name="key">PRD-RAIN-2</tyr-field>
</tyr-item>
```
