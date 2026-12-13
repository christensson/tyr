# Software requirements: reports

The evidence of a baseline and of a change in one report, `tyr report` (STK-48).

```xml tyr
<tyr-item id="14f064d0-edc7-499f-8e5d-2731fce958be" type="sw-req" status="implemented" uses="U5">
```

### Baseline report

`tyr report` shall give the manifest (the stamp of `--stamp`), a verdict per gate (the check, as `check` or with `--strict` as `check --strict` judges it; the coverage rules met and the items missing a required link; with a reviewed link type, the suspect and unreviewed links), every item in its paths with its id, key, type, title, `status` or the fields `--field` names, obsolete flag, file, line and hash (what `impact` and `expected` compare), and every open check finding and suspect or unreviewed link with its reason, saying `none open` when there is none. It shall exit 0 whatever it reports.

```xml tyr
<tyr-field name="key">SW-REP-1</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c45c2b5b-ca82-4af9-b793-141727e33326" type="sw-req" status="implemented" uses="U5">
```

### Trace matrices

For each coverage rule, in the model's order, the report shall give the items the rule applies to with the items whose links cover them, and the items at the other end with the items they cover, both sorted by name, and list the rule's uncovered items and those whose link goes into a project that is not available before them.

```xml tyr
<tyr-field name="key">SW-REP-2</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="81da46cc-e983-49fd-8f26-e4d2d36b19f1" type="sw-req" status="implemented" uses="U5">
```

### Changes since a baseline

With `--since REV`, the report shall list the items added, changed (with the parts that changed), retired and removed since that version, the items affected downstream as `impact` finds them, and the model's changes with the rules made weaker; without `vcs: git` it shall fail as `impact` does.

```xml tyr
<tyr-field name="key">SW-REP-3</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cdc32f90-0cbd-441f-b1aa-9d216a04b619" type="sw-req" status="implemented" uses="U5">
```

### Report output

The report shall be Markdown made to be posted, its first line `<!-- tyr-report -->` and each section folded (`<details>`) with its counts in its summary, or JSON with the same content; the same files and versions shall give the same bytes (no date, no timing, sorted lists). `--summary` shall keep the manifest, the verdict and the counts, `--limit N` at most N rows per list with how many more there are, `--section` only the sections named; tyr shall call no host and read no token for it. The command and the MCP tool `tyr_report` shall take the same arguments.

```xml tyr
<tyr-field name="key">SW-REP-7</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```
