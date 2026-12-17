# Washing

The washer pump and its nozzles.

```xml tyr
<tyr-item id="44e2d44a-d3f7-45b6-880c-d331cbc65695" type="prd_req">
```

### Spray per press

The washer shall spray for 1 s per press of the switch.

```xml tyr
<tyr-field name="key">PRD-WASH-1</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="ef2402d7-a403-47a6-ab6f-73dc1d18e81e" type="prd_req">
```

### Spray limit

The washer shall stop after 5 s of continuous spray.

```xml tyr
<tyr-field name="key">PRD-WASH-2</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="34c3874c-6f88-475a-b804-450cf36440c1" type="prd_req">
```

### Wipe after washing

The wiper shall make three strokes after each spray.

```xml tyr
<tyr-field name="key">PRD-WASH-3</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="8324b3b7-2fa9-46e3-9996-3285ea085f49" type="prd_req" needs="heated_nozzle">
```

### Nozzle heater

The nozzle heater shall switch on below 3 °C outside temperature.

```xml tyr
<tyr-field name="key">PRD-WASH-4</tyr-field>
</tyr-item>
```
