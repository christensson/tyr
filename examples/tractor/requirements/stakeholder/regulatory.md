# Stakeholder requirements: authorities

The obligations from law and from standards that the company takes on for the tractor in the
EU, its first market. Each requirement is our commitment, in one sentence, to a group of
obligations; the obligations themselves are items of the regulations library (project
`tyr/tractor-regulations`, sibling directory `../tractor-regulations`), to which each
requirement is linked with `complies_with`. The detail, the clause and the limit values are
there, not here.

Three kinds of commitment, one section each: what EU type-approval of the vehicle demands;
other EU law that applies beside it; and standards that no authority imposes but that we
commit to because the state of the art or the market demands them.

**Status of this document: draft.** The obligations in the library were written from memory
and none has yet been checked against its source (`source_check: unverified` there). The
applicability of the machinery and cybersecurity law to the tractor is not settled; see
STK-AUT-12 and STK-AUT-15. Requirements for the United Kingdom and North America (STK-BUS-3)
are not yet written.

Related documents: [customers](customer.md), [our company](company.md).

## EU type-approval of the vehicle

```xml tyr
<tyr-item id="d407f15e-fdab-4c2b-9cad-2088c68bb6e0" type="stk_req"
  priority="must"
  source="Regulation (EU) No 167/2013"
  stakeholder="authority"
  status="draft">
```

### EU whole-vehicle type-approval

The tractor shall hold EU whole-vehicle type-approval as a wheeled tractor of category T1 for every variant offered in the EU before that variant is offered for sale, and each tractor shall be delivered with its certificate of conformity and statutory plate.

Acceptance: type-approval certificates covering every catalogued EU variant; inspection of delivered tractors for certificate and plate.

```xml tyr
<tyr-field name="key">STK-AUT-2</tyr-field>
<tyr-field name="rationale">Without EU type-approval no tractor can be sold or registered in the first target market; the certificate of conformity is what lets the dealer register it (see STK-DLR-3).</tyr-field>
<tyr-link type="complies_with" target="ab3b3135-dedc-4a9c-a79d-196687a22151" project="tyr/tractor-regulations" reviewed="v2:sha256:653ce1409c6d39f6"/>
<tyr-link type="complies_with" target="af94e446-e727-4ef1-9d98-a0a1711b59a3" project="tyr/tractor-regulations" reviewed="v2:sha256:47b51f56cb174faa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="72c6baf7-1010-4fa4-a8c3-9b8aaccb7d0e" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) 2015/68"
  stakeholder="authority"
  status="draft">
```

### EU type-approval: braking

The tractor shall meet the braking requirements for EU type-approval of its vehicle category, alone and with every kind of trailer it is approved to tow.

Acceptance: approval test reports for every variant of brakes, axles, tyres and trailer brake connection offered.

```xml tyr
<tyr-field name="key">STK-AUT-1</tyr-field>
<tyr-field name="rationale">A condition of type-approval. Braking is also what the operator asks for first (STK-OPR-1); the legal performance is the floor under that need, not its measure.</tyr-field>
<tyr-link type="complies_with" target="7499f52c-ec3c-46d3-b1a4-e563e10736ed" project="tyr/tractor-regulations" reviewed="v2:sha256:d3538ee26f5d8a94"/>
<tyr-link type="complies_with" target="394aa836-5d2b-4fdc-848f-c7c62dc570b4" project="tyr/tractor-regulations" reviewed="v2:sha256:4bb5ef936d686036"/>
<tyr-link type="complies_with" target="aa1b2203-1831-4d50-b6d3-284b1ade4dac" project="tyr/tractor-regulations" reviewed="v2:sha256:2d7677569d42241e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b3c8492-a721-40ae-a6b5-760553a8ea8e" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) No 1322/2014"
  stakeholder="authority"
  status="draft">
```

### Protection of the operator in a roll-over

The tractor shall meet the EU type-approval requirements for the protection of the operator when the tractor overturns and, where it is offered for work with a risk of falling objects, against those objects: protective structure, seat-belt anchorages and seat belt.

Acceptance: approval test reports for every cab and protective structure variant offered.

```xml tyr
<tyr-field name="key">STK-AUT-3</tyr-field>
<tyr-field name="rationale">Overturning is the most frequent cause of death on tractors; a protective structure and a worn seat belt together make it survivable. A condition of type-approval.</tyr-field>
<tyr-link type="complies_with" target="d893afe6-fa26-455e-a06b-7ab3819facc3" project="tyr/tractor-regulations" reviewed="v2:sha256:18b6d2b71294a121"/>
<tyr-link type="complies_with" target="7b899bfe-65bd-463d-91ba-3575808b4691" project="tyr/tractor-regulations" reviewed="v2:sha256:b97c29e88d5e0b73"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a85a80a5-2c9e-4abf-b435-b7a2b00d9cb2" type="stk_req"
  priority="must"
  source="Delegated Regulations (EU) No 1322/2014 and (EU) 2018/985"
  stakeholder="authority"
  status="draft">
```

### Legal noise limits

The tractor shall stay within the EU type-approval limits for noise, both at the operator's ear and emitted to its surroundings.

Acceptance: approval test reports for every variant of cab, engine and exhaust system offered.

```xml tyr
<tyr-field name="key">STK-AUT-4</tyr-field>
<tyr-field name="rationale">Conditions of type-approval. The limit at the operator's ear is a legal floor only; what operators expect is far lower and is stated in STK-OPR-2.</tyr-field>
<tyr-link type="complies_with" target="9338d87d-1922-4b1f-89a7-5a101359f78c" project="tyr/tractor-regulations" reviewed="v2:sha256:3b2812ac81e5e7d8"/>
<tyr-link type="complies_with" target="b7e56a56-b252-42ad-90f9-4dda6938b560" project="tyr/tractor-regulations" reviewed="v2:sha256:daac1fd319600607"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c56a8f7d-8d6d-4c2d-b90d-aa74d4ffd25b" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) No 1322/2014"
  stakeholder="authority"
  status="draft">
```

### Guarding of the power take-off

Every power take-off of the tractor shall be guarded as EU type-approval requires.

Acceptance: approval test report and inspection for every power take-off variant offered, front and rear.

```xml tyr
<tyr-field name="key">STK-AUT-5</tyr-field>
<tyr-field name="rationale">Entanglement in a turning power take-off shaft kills and maims; the guard on the tractor is the fixed half of the protection, the guard on the implement's shaft the other. A condition of type-approval.</tyr-field>
<tyr-link type="complies_with" target="1724586d-5e9d-48c4-8b17-46e18f7311ab" project="tyr/tractor-regulations" reviewed="v2:sha256:3b8bea70b41637cd"/>
</tyr-item>
```

```xml tyr
<tyr-item id="446b15e4-b0b7-44e1-baa3-3dbf6e2573b6" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) No 1322/2014"
  stakeholder="authority"
  status="draft">
```

### Operator's manual with the prescribed content

Each tractor shall be delivered with an operator's manual that has the content EU type-approval prescribes, in the official language or languages of the member state in which it is sold.

Acceptance: review of the manual against the prescribed content list, in each language version, before start of sales in that member state.

```xml tyr
<tyr-field name="key">STK-AUT-6</tyr-field>
<tyr-field name="rationale">The manual is part of the approved vehicle: residual risks that the tractor itself does not remove are handled by informing the operator. It is also the first thing a court reads after an accident.</tyr-field>
<tyr-link type="complies_with" target="f7526979-1066-4ef9-b0e5-ce43444e938a" project="tyr/tractor-regulations" reviewed="v2:sha256:930c326e27c8be66"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe243cea-1c95-46c2-bdc4-d3bf5947323f" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) 2015/208"
  stakeholder="authority"
  status="draft">
```

### Fit for the public road: lighting, dimensions and masses

The tractor shall meet the EU type-approval requirements for use on public roads as to its lighting and light-signalling and as to its dimensions and masses, in every configuration of tyres, ballast and couplings offered in the EU.

Acceptance: approval test reports and the declared masses and dimensions for every catalogued configuration.

```xml tyr
<tyr-field name="key">STK-AUT-7</tyr-field>
<tyr-field name="rationale">A tractor spends a large share of its hours on public roads among faster traffic, often with wide or long loads. Conditions of type-approval; the declared masses also decide what the customer may carry and tow.</tyr-field>
<tyr-link type="complies_with" target="4b3e0f51-0321-4357-a258-13e7a3342281" project="tyr/tractor-regulations" reviewed="v2:sha256:77bcdb0046b2abcd"/>
<tyr-link type="complies_with" target="e2439c70-9cf7-4d84-b1be-5dbd8bfc9d51" project="tyr/tractor-regulations" reviewed="v2:sha256:78a110635904625a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="44b22b57-81e0-42c9-9d18-f77a014e4733" type="stk_req"
  priority="must"
  source="Delegated Regulation (EU) 2015/208"
  stakeholder="authority"
  status="draft">
```

### Electromagnetic compatibility

The tractor shall meet the EU type-approval requirements for electromagnetic emissions and immunity, with every electrical and electronic option offered.

Acceptance: approval test reports for the vehicle in its worst-case electrical configuration and for each separately approved electronic sub-assembly.

```xml tyr
<tyr-field name="key">STK-AUT-8</tyr-field>
<tyr-field name="rationale">A condition of type-approval. Electronics now control steering, brakes and transmission, and the tractor works beside radio transmitters, power lines and its own implements' electronics.</tyr-field>
<tyr-link type="complies_with" target="78f34256-cb2c-4beb-9986-47b90879db39" project="tyr/tractor-regulations" reviewed="v2:sha256:549012462ae001b2"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6b72381a-e626-42b4-8902-750ad1bf2d13" type="stk_req"
  priority="must"
  source="Regulation (EU) 2016/1628 and Delegated Regulation (EU) 2018/985"
  stakeholder="authority"
  status="draft">
```

### Exhaust emissions

The tractor shall meet the EU exhaust emission requirements in force at its start of sales, for every engine offered: an engine approved to the current emission stage, installed within the conditions of that approval, with the prescribed warnings to the operator and reactions when the emission control cannot work.

Acceptance: engine type-approval certificates, the engine manufacturer's written acceptance of the installation, and approval test reports for the warning and reaction functions.

```xml tyr
<tyr-field name="key">STK-AUT-9</tyr-field>
<tyr-field name="rationale">A tractor whose engine is not approved to the emission stage in force cannot be type-approved. The power band of the range (STK-BUS-4) decides which limits apply, and the way the engine is installed decides whether its approval stays valid.</tyr-field>
<tyr-link type="complies_with" target="6c9ee197-3b8a-4340-8812-b09a57f2a143" project="tyr/tractor-regulations" reviewed="v2:sha256:5d3a6cbcf3cf9054"/>
<tyr-link type="complies_with" target="45f7caa7-0933-43d5-85c4-bcfd79491882" project="tyr/tractor-regulations" reviewed="v2:sha256:af2ab6b06233a11f"/>
<tyr-link type="complies_with" target="63223492-8ecf-4dc0-b637-92846869be8b" project="tyr/tractor-regulations" reviewed="v2:sha256:a72a015ba7895cf6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="808c4834-fdba-4328-ae10-c904b1188236" type="stk_req"
  priority="must"
  source="Regulation (EU) No 167/2013"
  stakeholder="authority"
  status="draft">
```

### Every tractor built conforms to the approved type

The company shall be able to show the approval authority, for every tractor built, that it conforms to the approved type in all characteristics that the type-approval covers.

Acceptance: conformity-of-production arrangements accepted by the approval authority before start of production; no open finding from its audits.

```xml tyr
<tyr-field name="key">STK-AUT-10</tyr-field>
<tyr-field name="rationale">The approval covers a type, not each tractor. The authority grants it only when it trusts the production to repeat the type, and can withdraw it when production drifts; this binds production as much as development (see STK-PRD-3).</tyr-field>
<tyr-link type="complies_with" target="91fa41bf-b87f-4fa2-b672-ba27e68e7a6f" project="tyr/tractor-regulations" reviewed="v2:sha256:19b157581a518901"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3af59d5-e33d-4e2e-8e7a-efcc4f457c00" type="stk_req"
  priority="must"
  source="Regulation (EU) No 167/2013"
  stakeholder="authority"
  status="draft">
```

### Repair and maintenance information for independent repairers

The company shall make the tractor's repair and maintenance information, including its diagnostic information and equipment, available to independent repairers on the terms EU type-approval prescribes, from the start of sales.

Acceptance: at start of sales an independent repairer obtains through the public access point the same information for a given tractor as an authorised dealer.

```xml tyr
<tyr-field name="key">STK-AUT-11</tyr-field>
<tyr-field name="rationale">The law protects the owner's free choice of repairer. It decides what our service information and diagnostic equipment must be able to give to people outside our dealer network (see STK-SVC-4).</tyr-field>
<tyr-link type="complies_with" target="ee4af054-69bd-4b3d-a2cd-81252aa767ac" project="tyr/tractor-regulations" reviewed="v2:sha256:cff69a89fedd861b"/>
</tyr-item>
```

## Other EU law

```xml tyr
<tyr-item id="9dd3a888-5a81-4b5c-bd85-37fcb2d63b56" type="stk_req"
  priority="must"
  source="Regulation (EU) 2023/1230; until it applies, Directive 2006/42/EC"
  stakeholder="authority"
  status="draft">
```

### Safety of what type-approval does not cover

The tractor, and every machine the company mounts on it, shall meet the EU machinery safety requirements for each risk that the type-approval of the tractor does not cover.

Acceptance: a list, agreed with the homologation function, of the risks and mounted machines outside type-approval; for each, the risk assessment and the declaration of conformity.

```xml tyr
<tyr-field name="key">STK-AUT-12</tyr-field>
<tyr-field name="rationale">Type-approval does not cover every risk of a tractor, and not the machinery we mount on it. For what is left the machinery law applies, with its own risk assessment and file. Which risks those are is not yet settled (see REG-EU20231230) and has to be settled early, because it decides who signs what.</tyr-field>
<tyr-link type="complies_with" target="811aea49-569c-4c68-8743-1813d666029b" project="tyr/tractor-regulations" reviewed="v2:sha256:e9a1d7b13be1669a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d4990b8-11c7-42cb-9f8a-e02da580a263" type="stk_req"
  priority="must"
  source="Regulation (EU) 2024/2847 (Cyber Resilience Act); applicability to be confirmed by legal counsel"
  stakeholder="authority"
  status="draft">
```

### Cybersecurity at sale and over the support period

The tractor, with its connected services and service equipment, shall meet the EU cybersecurity requirements for products with digital elements when it is sold, and the company shall handle and report its vulnerabilities as those requirements prescribe for the whole declared support period.

Acceptance: conformity assessment under the act completed before start of sales; a vulnerability handling process in operation, shown by an exercise from report of a vulnerability to delivered update and notification.

```xml tyr
<tyr-field name="key">STK-AUT-15</tyr-field>
<tyr-field name="rationale">A connected tractor can be reached from outside, and its data and its functions are worth attacking. The act applies in full before the planned start of sales (STK-BUS-2); its duties last for years after each sale and need an organisation as well as a product.</tyr-field>
<tyr-link type="complies_with" target="fd36a58c-5116-4ec6-8eee-f21bb0df754f" project="tyr/tractor-regulations" reviewed="v2:sha256:a25f82d48fe4e1b6"/>
<tyr-link type="complies_with" target="9f4cd109-971c-4942-a27d-3e07d2a57c2c" project="tyr/tractor-regulations" reviewed="v2:sha256:b3dba6edb4c5d2fc"/>
<tyr-link type="complies_with" target="65a88247-07fa-405c-afbb-9628bb64fac9" project="tyr/tractor-regulations" reviewed="v2:sha256:2c9df9dc00cf502a"/>
</tyr-item>
```

## Standards we commit to

```xml tyr
<tyr-item id="6ab564bb-c8ce-4cc7-9061-9a27b4f8c523" type="stk_req"
  priority="must"
  source="ISO 25119; company commitment to the state of the art, to be confirmed by the product safety officer"
  stakeholder="authority"
  status="draft">
```

### Functional safety of control systems

Every function of the tractor in which the failure of an electrical, electronic or software-based control can cause harm shall be identified, graded and developed as ISO 25119 requires.

Acceptance: a hazard analysis and risk assessment covering all functions of the tractor; for each function with a performance level above QM, a safety case assessed by a person independent of its development.

```xml tyr
<tyr-field name="key">STK-AUT-13</tyr-field>
<tyr-field name="rationale">Electronics and software stand between the operator and the brakes, steering, transmission, hitch and power take-off. ISO 25119 is the accepted state of the art for them in agriculture: it is the measure applied after an accident, and where the type-approval rules refer to it, the proof they ask for.</tyr-field>
<tyr-link type="complies_with" target="2af332e4-5e18-493a-8de6-52a1c0f2da80" project="tyr/tractor-regulations" reviewed="v2:sha256:1ce4c2741ba56131"/>
<tyr-link type="complies_with" target="30541eb6-51b7-4f7b-8161-b37f483f3d26" project="tyr/tractor-regulations" reviewed="v2:sha256:aff4e96d0ce0b3a2"/>
</tyr-item>
```

```xml tyr
<tyr-item id="00e637a2-6f3b-49a0-9e16-d0fdb8340705" type="stk_req"
  priority="must"
  source="ISO 11783; company commitment, to be confirmed by product management (which tractor ECU class and which further functions to declare)"
  stakeholder="authority"
  status="draft">
```

### Conformance to the implement communication standard

The tractor shall conform to ISO 11783 in the functions it declares, and the conformance shall be confirmed by the independent conformance test that the market recognises.

Acceptance: conformance test certificate (AEF) for each declared function, on record before start of sales.

```xml tyr
<tyr-field name="key">STK-AUT-14</tyr-field>
<tyr-field name="rationale">No authority demands ISOBUS; farmers and implement makers do. It is the agreed way in which a tractor works with electronically controlled implements of other makes (see STK-FRM-3), and buyers look for the independent certificate.</tyr-field>
<tyr-link type="complies_with" target="6eacdc54-6d19-4ed5-911d-32b0a6ae9422" project="tyr/tractor-regulations" reviewed="v2:sha256:4d513be3a2f80d62"/>
<tyr-link type="complies_with" target="81890dc6-c2a5-4f10-b6fb-9a44248b0397" project="tyr/tractor-regulations" reviewed="v2:sha256:f92593fbb11caeeb"/>
</tyr-item>
```
