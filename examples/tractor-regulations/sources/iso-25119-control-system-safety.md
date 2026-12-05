```xml tyr
<tyr-item id="9be1b8d8-4f0e-4281-ba68-838351d88a22" type="regulation" edition="ISO 25119-1 to -4:2018, with the 2020 amendments (to be verified)" kind="standard" market="global" status="draft">
```

### ISO 25119 - tractors and machinery for agriculture and forestry: safety-related parts of control systems

Functional safety standard of the agricultural sector, in four parts: general principles (1), concept phase (2), series development of hardware and software (3), and production, operation, modification and supporting processes (4). It grades safety functions by agricultural performance level (AgPL a to e), which the tractor project records in the `agpl` field of its requirements.

A standard, not law: it becomes binding where a regulation refers to it and as the accepted state of the art for product liability. Whether and where the delegated acts of Regulation (EU) No 167/2013 cite it (for electronic control of steering and braking) must be verified. Written from memory.

```xml tyr
<tyr-field name="key">REG-ISO25119</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="2af332e4-5e18-493a-8de6-52a1c0f2da80" type="reg_req" clause="Part 2, hazard analysis and risk assessment (clause number to be verified)" source_check="unverified" status="draft">
```

### Hazard analysis and required performance level

For each function of an electrical, electronic or programmable control system whose failure can cause harm, a hazard analysis and risk assessment shall be carried out, and the required agricultural performance level (AgPL a to e, or QM where no safety requirement results) shall be determined from the severity of harm, the exposure and the possibility of avoiding the harm.

To verify: the clause number and the risk graph.

```xml tyr
<tyr-field name="key">REG-ISO25119-1</tyr-field>
<tyr-link type="part_of" target="9be1b8d8-4f0e-4281-ba68-838351d88a22"/>
</tyr-item>
```

```xml tyr
<tyr-item id="30541eb6-51b7-4f7b-8161-b37f483f3d26" type="reg_req" clause="Parts 2 to 4 (clause numbers to be verified)" source_check="unverified" status="draft">
```

### Development and validation to the required performance level

Each safety-related part of a control system shall be specified, designed, implemented and verified to the hardware category, diagnostic coverage, mean time to dangerous failure and software requirement level that its required AgPL demands, and the achieved safety shall be validated at vehicle level and kept through production, service and later modification, with the evidence documented.

To verify: the clause numbers and the tables that relate AgPL to category, diagnostic coverage and software requirement level.

```xml tyr
<tyr-field name="key">REG-ISO25119-2</tyr-field>
<tyr-link type="part_of" target="9be1b8d8-4f0e-4281-ba68-838351d88a22"/>
</tyr-item>
```
