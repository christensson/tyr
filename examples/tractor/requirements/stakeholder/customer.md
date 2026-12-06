# Stakeholder requirements: customers

What the people who buy, drive, sell and repair the tractor need from it. The tractor is a
mid-size agricultural tractor with a cab (working assumption: rated engine power between about
75 kW and 130 kW, see STK-BUS-4), sold in the EU first.

Each requirement states one need in the stakeholder's own terms, followed by an acceptance
criterion that says how we would know the need is met. Requirements do not say how the tractor
is to meet them.

**Status of this document: draft, not yet confirmed by any customer.** Every requirement here
is an assumption of requirements engineering, written from general knowledge of the market. The
`source` field of each says so and names who has to confirm it. Figures marked "to be
confirmed" are proposals to start that discussion, not agreed targets.

Related documents: [our company](company.md), [authorities](regulatory.md).

## Farmers

The farmer owns the tractor, pays for it and for its running, and decides on the next one.

```xml tyr
<tyr-item id="5073687d-142b-40f6-9cf1-5386b13f244b" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews and by the published test results of the reference competitors"
  stakeholder="farmer"
  status="draft">
```

### Fuel cost per unit of work

The farmer needs the tractor to use no more diesel and exhaust fluid per unit of work done than the tractors it competes with.

Acceptance: in an independent standard test of field and transport work (for example the DLG PowerMix), the cost of diesel and exhaust fluid per kWh of work is not higher than that of the best of three reference competitors, which product management names at project start.

```xml tyr
<tyr-field name="key">STK-FRM-1</tyr-field>
<tyr-field name="rationale">Fuel is the largest running cost of a tractor over its life, and buyers compare published consumption figures before they compare anything else.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="35ee7197-9979-411a-bca8-257b3c181fa0" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews and by warranty data of our current range"
  stakeholder="farmer"
  status="draft">
```

### Ready for work when the season demands it

The farmer needs the tractor to be ready for work on the days on which the season allows the work to be done.

Acceptance: over the first five years or 5 000 operating hours, a tractor that is maintained as prescribed is out of work because of a failure on no more than 2 of every 100 planned working days, as a fleet average (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-FRM-2</tyr-field>
<tyr-field name="rationale">Field work has to be done in the few days that weather and crop allow. A day lost at sowing or harvest costs the farmer more than the repair, and is what owners remember when they buy the next tractor.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="4f2a631f-d7a7-42f1-8540-7a7d13b896ef" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews and a survey of the implements on customer farms"
  stakeholder="farmer"
  status="draft">
```

### Works with the implements the farm already owns

The farmer needs the tractor to work with the mounted, semi-mounted, trailed, power-take-off-driven, hydraulically driven and electronically controlled implements of other makes that are usual for its power class, without modification of the implement or of the tractor.

Acceptance: every implement on a reference list agreed with product management (at least 20 implements of at least 8 makes, front and rear, with and without electronic control) is attached and operated through all of its functions.

```xml tyr
<tyr-field name="key">STK-FRM-3</tyr-field>
<tyr-field name="rationale">A farm owns implements of many makes and ages, worth more than the tractor, and replaces the tractor more often than the implements. A tractor that cannot work with them is not bought.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="50a63ab9-d3b9-471d-afda-fea3c6986db8" type="stk_req"
  priority="should"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews and by agronomy advice on soil compaction"
  stakeholder="farmer"
  status="draft">
```

### Field work without harmful soil compaction

The farmer wants to do field work without compacting the soil below the tilled depth.

Acceptance: in its working trim for drilling and for heavy draught work, the tractor works in the field at a tyre inflation pressure of no more than 1.0 bar while carrying the loads of that work (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-FRM-4</tyr-field>
<tyr-field name="rationale">Compaction below the tilled depth lowers yield for years and cannot be undone by normal cultivation. Farmers on heavy or wet soils choose tractor and tyres by it.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="b2f43860-14e4-44bd-a6b0-332d7940d75b" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews and by used-tractor market data"
  stakeholder="farmer"
  status="draft">
```

### Long working life

The farmer needs the tractor to stay in productive work for at least 12 000 operating hours or 15 years, whichever comes first, without replacement or overhaul of its engine, transmission, axles or frame, when maintained as prescribed (target values to be confirmed).

Acceptance: durability evidence for the named assemblies to the stated life under a load profile agreed with product management.

```xml tyr
<tyr-field name="key">STK-FRM-5</tyr-field>
<tyr-field name="rationale">A mid-size tractor is financed over many years and is often the farm's main tractor for a decade and a second tractor after that. Expected life sets the resale value, and with it the real price the farmer pays.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="bf1d4475-addf-497a-932a-743fa40246ee" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by farmer interviews. Legal side: Regulation (EU) 2023/2854 (Data Act), not yet recorded in the regulations library"
  stakeholder="farmer"
  status="draft">
```

### The farm controls its own data

The farmer needs the data which the tractor records about the farm's fields, work and machine use to be available to the farm in a documented format that farm software of other suppliers can read, and to reach no other party without the farmer's consent.

Acceptance: a complete season's recorded data is exported and read into two farm management programs of other suppliers; an audit of all data flows from the tractor finds none to a third party that the owner has not consented to.

```xml tyr
<tyr-field name="key">STK-FRM-6</tyr-field>
<tyr-field name="rationale">Records of fields, work done and yields are business information of the farm. Farmers will not accept that they are locked into one supplier's software or that their data reach others unasked.</tyr-field>
</tyr-item>
```

## Operators

The operator drives the tractor: the farmer, a family member, an employee or a seasonal driver.

```xml tyr
<tyr-item id="760b5e73-f813-4121-974d-150748b1fd88" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews and by accident statistics of the agricultural insurers"
  stakeholder="operator"
  status="draft">
```

### Confident stopping with a loaded trailer

The operator needs to stop the tractor and a fully loaded trailer safely and predictably, on the road and on slopes.

Acceptance: in a driving test with the heaviest trailer the tractor is approved to tow, fully laden, on dry and on wet road and on a downhill gradient of 15 %, the combination stops from its maximum speed within its lane with tractor and trailer in line, and the test operators rate the braking as predictable (gradient and rating method to be confirmed).

```xml tyr
<tyr-field name="key">STK-OPR-1</tyr-field>
<tyr-field name="rationale">Road transport with trailers is a large share of tractor use; stopping is the operator's first safety concern.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="a48d8e2f-2e01-4be6-a6cb-4f7718a71e4b" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews and by published cab noise figures of the reference competitors"
  stakeholder="operator"
  status="draft">
```

### A quiet workplace

The operator needs to work a full day in the cab without hearing protection and without tiring from noise.

Acceptance: the noise level at the operator's ear, cab closed, at rated engine speed under load, is not above 72 dB(A) (target value to be confirmed against the reference competitors).

```xml tyr
<tyr-field name="key">STK-OPR-2</tyr-field>
<tyr-field name="rationale">Operators spend ten hours and more a day in the cab in season. Noise tires, and a quiet cab is among the first things an operator notices on a demonstration drive. The legal limit (REG-EU13222014-3) is far above what the market accepts.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="51fcce82-22e0-4cbb-bee0-763d513b922b" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews. Reference value from Directive 2002/44/EC (vibration at work), which binds the employer, not the manufacturer"
  stakeholder="operator"
  status="draft">
```

### A full day's driving without harmful vibration

The operator needs to drive a full working day in the field, on farm tracks and on the road without harmful vibration of the body.

Acceptance: the daily whole-body vibration exposure A(8) at the seat stays below 0.5 m/s2 over an eight-hour reference day of field work and transport, which is to be defined with product management.

```xml tyr
<tyr-field name="key">STK-OPR-3</tyr-field>
<tyr-field name="rationale">Back trouble from whole-body vibration is the typical occupational illness of tractor drivers. A farm that employs drivers has to keep their exposure below the legal action value and needs a tractor that lets it do so in a normal working day.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="12b2a0ea-312a-4b4b-b932-90f49eb971bf" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews and observation of work on customer farms"
  stakeholder="operator"
  status="draft">
```

### Seeing the work and the surroundings from the seat

The operator needs to see from the normal seated position, by day and in darkness: the rear coupling points while hitching, a front-mounted implement or loader tool through its whole lifting range, the outer edges of the front and rear tyres, and crossing traffic when entering a road.

Acceptance: demonstration with operators from small (5th percentile female) to tall (95th percentile male) stature, by day and at night, each of whom confirms sight of every named item without leaving the seat.

```xml tyr
<tyr-field name="key">STK-OPR-4</tyr-field>
<tyr-field name="rationale">The operator works by watching the implement and the ground and often works near people, animals and buildings. What cannot be seen from the seat is damaged or run over, and leaning to see is tiring over a day.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="23c70a94-6f8f-4ed8-ae6c-614bb1b8d617" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews and dealer feedback on handover problems"
  stakeholder="operator"
  status="draft">
```

### Everyday tasks learnt in a short handover

An operator who has driven tractors, but never this one, needs to carry out the everyday tasks correctly after a short handover.

Acceptance: in a usability test with at least 12 such operators, after 30 minutes of instruction at least 90 % start the tractor, drive it on the road, attach a mounted implement, engage the power take-off, operate a hydraulic service and set a working depth, without help and without an error that affects safety.

```xml tyr
<tyr-field name="key">STK-OPR-5</tyr-field>
<tyr-field name="rationale">Farms and contractors put seasonal and occasional drivers on the tractor with little instruction. Functions that are not understood are not used, or are used wrongly, and mistakes with hitch, power take-off or hydraulics hurt people.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="945c7765-a675-4cd6-9dd6-c69865e09b78" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews and by accident statistics of the agricultural insurers"
  stakeholder="operator"
  status="draft">
```

### Hitching alone and out of the danger zone

The operator needs to attach and detach implements and trailers alone, with nobody standing between tractor and implement while either of them moves.

Acceptance: demonstration with each kind of implement and trailer coupling offered for the tractor, by one operator, who is at no time between tractor and implement while the tractor or its linkage moves.

```xml tyr
<tyr-field name="key">STK-OPR-6</tyr-field>
<tyr-field name="rationale">Most operators work alone and change implements several times a day. Being crushed between tractor and implement while hitching is one of the common serious tractor accidents.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="9cefe58e-f769-4408-8c6e-8182b9005390" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by operator interviews; temperature range to be confirmed for the EU and later markets by product management"
  stakeholder="operator"
  status="draft">
```

### Comfortable temperature in the cab

The operator needs a comfortable temperature in the cab in all weather of the tractor's markets.

Acceptance: at outside temperatures from -20 °C to +40 °C, with full sun load at the upper end, the cab air temperature at head height reaches 18 °C to 24 °C within 15 minutes of starting and stays there (values to be confirmed).

```xml tyr
<tyr-field name="key">STK-OPR-7</tyr-field>
<tyr-field name="rationale">The cab is a glass-walled workplace in summer sun and winter frost. An operator who is too hot or too cold works worse and less safely, and opens doors and windows, which lets in the noise and dust the cab is there to keep out.</tyr-field>
</tyr-item>
```

## Dealers

The dealer sells the tractor, prepares and registers it, and stands for it towards the customer.

```xml tyr
<tyr-item id="b334b558-0b58-4f46-a4a4-68d3377753c7" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed with the dealer council and with sales data of the segment"
  stakeholder="dealer"
  status="draft">
```

### A fitting tractor for each farm from the price list

The dealer needs to configure, from the options in the price list, a tractor that fits each customer's farm.

Acceptance: at least 90 % of the configurations on a reference list of tractors sold in the segment, drawn up with the dealer council, are built from catalogued options without a special order (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-DLR-1</tyr-field>
<tyr-field name="rationale">Farms differ in crops, soils, implements and roads, and the dealer sells by fitting the tractor to the farm. What the price list does not offer, the dealer loses to a competitor or has to improvise at the dealership's own risk.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="46cc2306-6b3e-4bb3-bdc4-1c9f18eff40a" type="stk_req"
  priority="should"
  source="Assumption of requirements engineering, 2026-12; to be confirmed with the dealer council and with pre-delivery times of our current range"
  stakeholder="dealer"
  status="draft">
```

### Short preparation before delivery

The dealer needs to prepare a tractor that arrives from the factory for handover to the customer in a short time and with ordinary workshop equipment.

Acceptance: one technician completes the pre-delivery inspection and the fitting of all dealer-fitted options of the order in no more than 4 working hours (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-DLR-2</tyr-field>
<tyr-field name="rationale">Preparation before delivery is paid by the dealer's margin and falls in the weeks before the season, when the workshop is busiest.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="c5e67fa7-fed6-42fe-a2ee-a06b1013af0d" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed with the dealer council and with the homologation function"
  stakeholder="dealer"
  status="draft">
```

### Registration for the road without extra approval

The dealer needs to register each tractor for road use in any EU member state with the documents delivered with it, in every configuration the price list offers there, without an individual inspection or a national approval.

Acceptance: analysis by the homologation function that every catalogued configuration is covered by the type-approval and by the national road-use rules of each member state in which it is offered.

```xml tyr
<tyr-field name="key">STK-DLR-3</tyr-field>
<tyr-field name="rationale">Customers drive the tractor on public roads from the first day. A dealer who has to obtain an individual approval, or to explain that a tyre or hitch option is not road-legal in the customer's country, loses time and sales.</tyr-field>
</tyr-item>
```

## Service technicians

The service technician of the dealer maintains and repairs the tractor, mostly on the farm.

```xml tyr
<tyr-item id="633a5458-0335-49d7-a9df-28842e5e44e7" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by interviews with dealer technicians and by service times of our current range"
  stakeholder="service_technician"
  status="draft">
```

### Regular service by one technician on the farm

The service technician needs to carry out each regular service alone, on the farm, with the tools carried in a service van.

Acceptance: a trained technician completes the largest of the regular services (expected at 500 operating hours) in no more than 2.0 working hours, without lifting equipment (target value to be confirmed).

```xml tyr
<tyr-field name="key">STK-SVC-1</tyr-field>
<tyr-field name="rationale">Regular services are done on the farm, between jobs, by one technician with a service van. Service time is a cost the farmer sees on every invoice and compares between makes.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="46c2bfb6-1756-4ed3-b521-f6f87248db1e" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by interviews with dealer technicians and by repeat-repair data of our current range"
  stakeholder="service_technician"
  status="draft">
```

### Finding the failed part without trial and error

The service technician needs to identify the failed replaceable part without replacing parts on trial.

Acceptance: for at least 90 % of the faults on a list agreed with aftersales, a trained technician with the standard diagnostic equipment names the failed part within 30 minutes (target values to be confirmed).

```xml tyr
<tyr-field name="key">STK-SVC-2</tyr-field>
<tyr-field name="rationale">On a tractor with many electronic functions, finding the fault takes longer than repairing it. Replacing parts on suspicion costs warranty money and the customer's trust.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="ec9b7df8-691c-4a8c-a4d1-00299664b532" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by interviews with dealer technicians and by workshop accident reports"
  stakeholder="service_technician"
  status="draft">
```

### Service and repair without exposure to stored energy

The service technician needs to do every service and repair task without working under a raised part that is not mechanically secured and without exposure to pressure, electrical energy, heat or spring force that cannot first be released or isolated.

Acceptance: review of every task in the workshop manual against these two conditions, and demonstration of a sample of tasks chosen by aftersales.

```xml tyr
<tyr-field name="key">STK-SVC-3</tyr-field>
<tyr-field name="rationale">Technicians are hurt by raised parts that come down, by hydraulic oil under pressure and by hot or electrically live parts. Much of the work is done alone and outdoors, where improvised supports are the rule.</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="2c4b9e88-dba4-44cf-a74f-d5b307b4c1c9" type="stk_req"
  priority="must"
  source="Assumption of requirements engineering, 2026-12; to be confirmed by interviews with dealer technicians"
  stakeholder="service_technician"
  status="draft">
```

### Service information for the individual tractor

The service technician needs the repair instructions, diagrams and parts lists that are valid for the individual tractor, as built and as later modified, at the place of repair, also where there is no network connection.

Acceptance: for a sample of tractors of different configurations and build dates, the information retrieved by vehicle identification number matches the tractor, and is retrieved with the network switched off.

```xml tyr
<tyr-field name="key">STK-SVC-4</tyr-field>
<tyr-field name="rationale">Tractors differ by options and by changes during production, and they are repaired in yards and fields without network coverage. Instructions for the wrong variant lead to wrong parts and wrong repairs.</tyr-field>
</tyr-item>
```
