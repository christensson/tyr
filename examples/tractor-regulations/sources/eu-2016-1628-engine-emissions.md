```xml tyr
<tyr-item id="184bd629-e97c-4ad8-ab12-14b9ab298693" type="regulation" edition="2016, as amended; Stage V; with Delegated Regulations (EU) 2017/654 and 2017/655 and Implementing Regulation (EU) 2017/656" kind="regulation" market="eu" status="draft">
```

### Regulation (EU) 2016/1628 - emission limits and type-approval of engines for non-road mobile machinery (Stage V)

Sets the gaseous and particulate emission limits (Stage V) and the type-approval procedure for internal combustion engines of non-road mobile machinery. It binds the engine manufacturer first; it reaches the tractor through REG-EU2018985, which requires tractor engines to be approved to it, and through the duties it places on the manufacturer who installs the engine.

Written from memory: engine category names, power bands, limit values and article numbers in the obligations below must be checked against the consolidated text before any item is approved.

```xml tyr
<tyr-field name="key">REG-EU20161628</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="45f7caa7-0933-43d5-85c4-bcfd79491882" type="reg_req" clause="Art. 18 and Annex II (to be verified)" source_check="unverified" status="draft">
```

### Stage V exhaust emission limits

The engine shall not exceed the Stage V limits for carbon monoxide, hydrocarbons, nitrogen oxides, particulate mass and particle number of its category and power band, over the prescribed steady-state and transient test cycles and for the prescribed emission durability period.

To verify: the limit values. From memory, for category NRE engines of 56 kW up to but not including 130 kW: CO 5.0, HC 0.19, NOx 0.4, PM 0.015 g/kWh and particle number 1 x 10^12 per kWh; for 130 kW to 560 kW the same except CO 3.5 g/kWh. The power band of the tractor's engines decides which row applies.

```xml tyr
<tyr-field name="key">REG-EU20161628-1</tyr-field>
<tyr-link type="part_of" target="184bd629-e97c-4ad8-ab12-14b9ab298693"/>
</tyr-item>
```

```xml tyr
<tyr-item id="63223492-8ecf-4dc0-b637-92846869be8b" type="reg_req" clause="Art. 15; Delegated Regulation (EU) 2017/654 Annex IV (to be verified)" source_check="unverified" status="draft">
```

### Engine installation and emission control in use

The manufacturer who installs the engine shall follow the engine manufacturer's installation instructions so that the engine stays within its approval, and the machine shall warn the operator and then limit its performance (operator inducement) when the emission control cannot work correctly, for example when the reagent is missing or of wrong quality or when the system has been tampered with. The operator shall be given the information needed to keep the emission control working.

To verify: the article and annex numbers and the warning and inducement thresholds.

```xml tyr
<tyr-field name="key">REG-EU20161628-2</tyr-field>
<tyr-link type="part_of" target="184bd629-e97c-4ad8-ab12-14b9ab298693"/>
</tyr-item>
```
