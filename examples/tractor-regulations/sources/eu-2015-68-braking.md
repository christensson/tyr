```xml tyr
<tyr-item id="a96a0df1-6740-4db2-b6b2-e7c858951de8" type="regulation" edition="2015, as amended (among others by Delegated Regulations (EU) 2016/1788 and 2018/828); amendment list to be verified" kind="regulation" market="eu" status="draft">
```

### Delegated Regulation (EU) 2015/68 - vehicle braking requirements (RVBR)

Supplements Regulation (EU) No 167/2013 with the braking requirements for the approval of agricultural and forestry vehicles: service, secondary and parking braking of the tractor and the control and supply of trailer brakes.

Applies to the tractor as a condition of EU type-approval (REG-EU167). Written from memory: annex numbers and limit values in the obligations below must be checked against the consolidated text before any item is approved.

```xml tyr
<tyr-field name="key">REG-EU201568</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="7499f52c-ec3c-46d3-b1a4-e563e10736ed" type="reg_req" clause="Annex II (to be verified)" source_check="unverified" status="draft">
```

### Service brake performance

The vehicle shall meet the service braking performance prescribed for its category and maximum design speed, laden and unladen, in the Type-0 test with the engine disconnected, and shall keep the prescribed residual performance after the heating (fade) test.

To verify: the limit values. From memory, for a maximum design speed above 30 km/h the stopping distance is at most 0.15 v + v^2/130 m (v in km/h), that is a mean fully developed deceleration of at least 5.0 m/s2; up to 30 km/h the terms are v^2/92 and 3.55 m/s2. Also to verify: control force limits and the fade test procedure.

```xml tyr
<tyr-field name="key">REG-EU201568-1</tyr-field>
<tyr-link type="part_of" target="a96a0df1-6740-4db2-b6b2-e7c858951de8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="394aa836-5d2b-4fdc-848f-c7c62dc570b4" type="reg_req" clause="Annex II (to be verified)" source_check="unverified" status="draft">
```

### Parking brake performance

The parking braking system shall hold the laden vehicle stationary on the prescribed up and down gradient by purely mechanical means, with the operator absent, and shall hold the prescribed gradient for the combination of the tractor with an unbraked trailer.

To verify: the gradients. From memory 18 % for the tractor alone and 12 % for the combination.

```xml tyr
<tyr-field name="key">REG-EU201568-2</tyr-field>
<tyr-link type="part_of" target="a96a0df1-6740-4db2-b6b2-e7c858951de8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aa1b2203-1831-4d50-b6d3-284b1ade4dac" type="reg_req" clause="Annex I, with Annex XIII for hydraulic connections (to be verified)" source_check="unverified" status="draft">
```

### Control and supply of trailer brakes

A tractor approved to tow a braked trailer shall provide a trailer brake connection of the dual-line type (one control line and one supply line, pneumatic or hydraulic), shall apply the trailer brakes in the prescribed relation to its own service braking (compatibility band), and shall cause the trailer to brake automatically if the connection fails or the trailer breaks away.

To verify: the annex numbers, the compatibility bands, and the date from which a single-line hydraulic connection alone is no longer accepted for new vehicles.

```xml tyr
<tyr-field name="key">REG-EU201568-3</tyr-field>
<tyr-link type="part_of" target="a96a0df1-6740-4db2-b6b2-e7c858951de8"/>
</tyr-item>
```
