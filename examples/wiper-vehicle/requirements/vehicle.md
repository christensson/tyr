# Vehicle requirements: wiping and washing

The van's own requirements, each allocated to the platform requirements that meet it.

```xml tyr
<tyr-item id="be71f62d-2525-456c-a038-ed9aa730be1c" type="veh_req">
```

### Clear view

The van shall keep the driver's view through the windscreen clear while driving in rain.

```xml tyr
<tyr-field name="key">VEH-1</tyr-field>
<tyr-link type="allocates" target="4be1dd16-c6a4-496c-92cc-dacf8d50afd9" project="tyr/wiper-platform"/>
<tyr-link type="allocates" target="48fdb75d-39cd-4bf1-ad71-f4eebeedb12c" project="tyr/wiper-platform"/>
<tyr-link type="allocates" target="b215c572-842c-4133-b888-6ca2b1846531" project="tyr/wiper-platform"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe955dd8-7c24-4e25-b44b-9ab03c73a453" type="veh_req">
```

### Washing

The van shall clean the windscreen on the driver's request.

```xml tyr
<tyr-field name="key">VEH-2</tyr-field>
<tyr-link type="allocates" target="44e2d44a-d3f7-45b6-880c-d331cbc65695" project="tyr/wiper-platform"/>
<tyr-link type="allocates" target="ef2402d7-a403-47a6-ab6f-73dc1d18e81e" project="tyr/wiper-platform"/>
<tyr-link type="allocates" target="34c3874c-6f88-475a-b804-450cf36440c1" project="tyr/wiper-platform"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f885836d-ea1f-4e9f-a520-d93642420c57" type="veh_req">
```

### Washing in frost

The van shall clean the windscreen at outside temperatures down to −20 °C.

```xml tyr
<tyr-field name="key">VEH-3</tyr-field>
<tyr-link type="allocates" target="8324b3b7-2fa9-46e3-9996-3285ea085f49" project="tyr/wiper-platform"/>
</tyr-item>
```
