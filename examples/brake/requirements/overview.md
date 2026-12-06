# Brake controller: overview

This document holds no requirement of its own. It refers to the requirements with
`<tyr-ref>` tags, whose text `tyr check --fix` writes and keeps up to date.

The controller brakes when the driver presses the pedal, as <tyr-ref target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6">[SYS-BRK-1](system/brake.md#brake-on-pedal-press)</tyr-ref>
requires, and lights the brake light, as <tyr-ref target="90d90628-8b5a-426d-8caf-9f707e50f4ff" show="key-title">[SYS-BRK-2: Brake light](system/brake.md#brake-light)</tyr-ref>
requires. Both serve the customer's <tyr-ref target="b87445d4-eba1-4e39-88c0-7eb57441c04c" project="tyr/brake-customer-reqs" show="key-title">[CUS-BRK-1: Braking on demand](../../brake-customer-reqs/requirements/customer.md#braking-on-demand)</tyr-ref>.
The latency is measured by the test <tyr-ref target="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da">[1cb97a70](../tests/test_latency.cpp#L4)</tyr-ref>.

## Software requirements

<tyr-list>

- <tyr-ref target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" show="key-title">[SW-BRK-1: Pedal to actuator latency](software/brake-sw.md#pedal-to-actuator-latency)</tyr-ref>
- <tyr-ref target="53f01fb8-6050-41b0-82f1-4868135b4f67" show="key-title">[SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)</tyr-ref>

</tyr-list>

## Not yet approved

The requirements whose status is not yet `approved`, found by a `<tyr-query>`: tyr writes
the items it finds and keeps them up to date.

<tyr-list>

<tyr-query q='has(fields.status) && status != "approved"' sort="key">

- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)
- [SYS-BRK-2: Brake light](system/brake.md#brake-light)

</tyr-query>

</tyr-list>

## Safety levels

The system requirements and their ASIL, in a `<tyr-table>`: tyr writes a row per item
its query finds, with the columns it names.

<tyr-table columns="key, title, asil">
<tyr-query q='type == "sys_req"' sort="key"/>

| Key                                               | Title                | Asil |
| ------------------------------------------------- | -------------------- | ---- |
| [SYS-BRK-1](system/brake.md#brake-on-pedal-press) | Brake on pedal press | D    |
| [SYS-BRK-2](system/brake.md#brake-light)          | Brake light          | B    |

</tyr-table>
