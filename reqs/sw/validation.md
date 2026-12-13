# Software requirements: validation of tyr

What a team that qualifies tyr for a safety-related project needs from it: the requirements of the uses it classifies, cases to run, a report, the known issues and the changes per use (STK-47).

```xml tyr
<tyr-item id="3aaae988-b5a0-43bb-b779-30f5769cf289" type="sw-req" status="implemented">
```

### Requirements of the classified uses

Each software requirement that a team's classified use relies on shall name the use in its field `uses`: U2 structure and fields (`check`), U3 coverage (`coverage` and the missing-link diagnostics), U4 suspect links (`check` and `review --list`), U5 reports (the JSON and text of `check`, `coverage`, `info` and `review --list`); the model shall show the values in those words. Writing items (U1) and reading them in the terminal UI, the web UI and over MCP (U6) shall not be marked. Each such requirement shall be verified by at least one case of `validation/cases`, each case an item of type `case` in `validation/cases.md` that names its fault, its near miss, its expected report and the malfunction it reveals, one item for each case directory; `validation/index.json` shall list each use with its requirements and their cases, as the items say.

```xml tyr
<tyr-field name="key">SW-VAL-1</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```
