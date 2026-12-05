```xml tyr
<tyr-item id="3bccc198-14dd-41bf-9d4a-e68c9ce887ca" type="regulation" edition="2024; reporting duties apply from 11 September 2026, the remainder from 11 December 2027 (dates to be verified)" kind="regulation" market="eu" status="draft">
```

### Regulation (EU) 2024/2847 - Cyber Resilience Act

Horizontal cybersecurity requirements for products with digital elements placed on the EU market: security properties of the product, handling of vulnerabilities over a support period, and reporting to the authorities.

Applicability to the tractor must be confirmed by legal counsel: the act excludes motor vehicles approved under Regulation (EU) 2019/2144, and, as far as remembered, does not exclude agricultural vehicles approved under Regulation (EU) No 167/2013, which has no cybersecurity requirements of its own. Until that is confirmed the library treats the act as applying to the tractor, its telematics unit and its service tools. A sector standard for cybersecurity engineering of agricultural machinery (ISO 24882) was in preparation when this was written and is not yet recorded here. Written from memory.

```xml tyr
<tyr-field name="key">REG-EU20242847</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="fd36a58c-5116-4ec6-8eee-f21bb0df754f" type="reg_req" clause="Art. 13 and Annex I Part I (to be verified)" source_check="unverified" status="draft">
```

### Essential cybersecurity requirements of the product

A product with digital elements shall be designed, developed and produced, on the basis of a documented cybersecurity risk assessment, so that it is placed on the market without known exploitable vulnerabilities and with a secure default configuration, protects against unauthorised access, protects the confidentiality and integrity of the data and commands it stores, processes and transmits, limits its attack surface, and can receive security updates.

To verify: the article number, the full list of Annex I Part I, and the conformity assessment route (self-assessment or third party) for the tractor's product class.

```xml tyr
<tyr-field name="key">REG-EU20242847-1</tyr-field>
<tyr-link type="part_of" target="3bccc198-14dd-41bf-9d4a-e68c9ce887ca"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9f4cd109-971c-4942-a27d-3e07d2a57c2c" type="reg_req" clause="Art. 13 and Annex I Part II (to be verified)" source_check="unverified" status="draft">
```

### Vulnerability handling over the support period

The manufacturer shall, for a declared support period, identify and document the components of the product (software bill of materials), remedy vulnerabilities without delay by security updates provided free of charge, test the product's security regularly, and operate a coordinated vulnerability disclosure policy with a public contact point.

To verify: the article number and the minimum support period. From memory at least five years, or the expected time of use if that is shorter; a tractor's time of use is far longer, so the period to declare needs a decision.

```xml tyr
<tyr-field name="key">REG-EU20242847-2</tyr-field>
<tyr-link type="part_of" target="3bccc198-14dd-41bf-9d4a-e68c9ce887ca"/>
</tyr-item>
```

```xml tyr
<tyr-item id="65a88247-07fa-405c-afbb-9628bb64fac9" type="reg_req" clause="Art. 14 (to be verified)" source_check="unverified" status="draft">
```

### Reporting of exploited vulnerabilities and severe incidents

The manufacturer shall notify every actively exploited vulnerability in the product, and every severe incident affecting its security, to the designated national incident response team and to ENISA, by an early warning, a fuller notification and a final report within the prescribed delays, and shall inform the affected users.

To verify: the article number and the delays. From memory: early warning within 24 hours, notification within 72 hours, final report within 14 days of a fix being available (one month for incidents).

```xml tyr
<tyr-field name="key">REG-EU20242847-3</tyr-field>
<tyr-link type="part_of" target="3bccc198-14dd-41bf-9d4a-e68c9ce887ca"/>
</tyr-item>
```
