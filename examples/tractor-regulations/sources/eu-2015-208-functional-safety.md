```xml tyr
<tyr-item id="906a5ae6-b36d-4d8d-b254-3e3f5452a1b4" type="regulation" edition="2015, as amended (among others by Delegated Regulations (EU) 2016/1788 and 2018/829); amendment list to be verified" kind="regulation" market="eu" status="draft">
```

### Delegated Regulation (EU) 2015/208 - vehicle functional safety requirements (RVFSR)

Supplements Regulation (EU) No 167/2013 with the requirements for safe use of the vehicle on the road: structural integrity, maximum speed and speed governor, steering, field of vision, glazing, mirrors, lighting and light-signalling, electromagnetic compatibility, dimensions and masses, tyres, and mechanical couplings.

"Functional safety" here is the regulation's own term for road safety of the vehicle; it is not the functional safety of control systems, for which see REG-ISO25119. Applies to the tractor as a condition of EU type-approval (REG-EU167). Written from memory: annex numbers and limit values in the obligations below must be checked against the consolidated text before any item is approved.

```xml tyr
<tyr-field name="key">REG-EU2015208</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="4b3e0f51-0321-4357-a258-13e7a3342281" type="reg_req" clause="Annex XII (to be verified)" source_check="unverified" status="draft">
```

### Lighting and light-signalling installation

The vehicle shall carry the mandatory lighting and light-signalling devices (among them dipped-beam headlamps, direction indicators, hazard warning, stop lamps, position lamps, rear registration plate lamp and retro-reflectors), each of an approved type and installed within the prescribed positions, visibility angles and colours.

To verify: the annex number, the list of mandatory and optional devices, and the provisions for lamps hidden by mounted implements. The annex is aligned with UN Regulation No 86.

```xml tyr
<tyr-field name="key">REG-EU2015208-1</tyr-field>
<tyr-link type="part_of" target="906a5ae6-b36d-4d8d-b254-3e3f5452a1b4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="78f34256-cb2c-4beb-9986-47b90879db39" type="reg_req" clause="Annex XV (to be verified)" source_check="unverified" status="draft">
```

### Electromagnetic compatibility

The vehicle and its electrical and electronic sub-assemblies shall not emit radiated electromagnetic disturbance above the prescribed broadband and narrowband limits, and the functions that affect the driver's direct control of the vehicle shall remain unaffected when the vehicle is exposed to the prescribed field strength.

To verify: the annex number, the limits and the immunity field strength. The annex is aligned with UN Regulation No 10.

```xml tyr
<tyr-field name="key">REG-EU2015208-2</tyr-field>
<tyr-link type="part_of" target="906a5ae6-b36d-4d8d-b254-3e3f5452a1b4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e2439c70-9cf7-4d84-b1be-5dbd8bfc9d51" type="reg_req" clause="Annex XXI (to be verified)" source_check="unverified" status="draft">
```

### Dimensions and masses

The vehicle shall not exceed the maximum dimensions for use on the road, and its technically permissible maximum laden mass, axle masses and towable masses shall be declared by the manufacturer and shall stay within the limits for its category.

To verify: the annex number and the limits. From memory: width 2.55 m, height 4 m, length 12 m; a mass limit of 18 t for a two-axle tractor. Wider tyre equipment and national exemptions for road use are a matter of member-state traffic law, not of this annex.

```xml tyr
<tyr-field name="key">REG-EU2015208-3</tyr-field>
<tyr-link type="part_of" target="906a5ae6-b36d-4d8d-b254-3e3f5452a1b4"/>
</tyr-item>
```
