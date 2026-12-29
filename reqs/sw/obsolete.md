# Software requirements: obsolete items

```xml tyr
<tyr-item id="d13da0f9-f315-45e6-a2a5-2762294f361f" type="sw-req" status="implemented" uses="U2">
```

### Obsolete flag

tyr shall read `obsolete="true"` on an item's open tag as retiring it, shall report any other value than true or false, shall reserve the name for fields, shall offer it as the CEL variable `obsolete` and in JSON results, and `tyr obsolete ITEM [--undo]` shall add or remove the attribute, keeping every other attribute and link as written, and list the active items that still link to it.

```xml tyr
<tyr-field name="key">SW-OBS-1</tyr-field>
<tyr-link type="refines" target="71c12c16-0c9c-4ca2-a4a9-cf2666f8a773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2e31cd7e-ae7d-4611-a839-17b1d2e86df4" type="sw-req" status="implemented">
```

### Obsolete items hidden by default

`list`, `trace`, `info` and `coverage` counts, the TUI tree, link lists and pickers, and shell completion shall leave obsolete items out by default; `--obsolete`, a query using `obsolete`, or `z o` in the TUI shall include them, marked as obsolete. `show` shall still show an obsolete item.

```xml tyr
<tyr-field name="key">SW-OBS-2</tyr-field>
<tyr-link type="refines" target="71c12c16-0c9c-4ca2-a4a9-cf2666f8a773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de0600a2-4ff6-4b3f-927d-0d7d8b1db422" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### Obsolete items still checked

`tyr check` shall apply every rule to obsolete items, including unique values, so retired keys are not reused, except these: obsolete items shall neither need links nor count as links for other items; their links shall be neither suspect nor unreviewed (SW-CHECK-9), nor reported as leading to an obsolete item or outside a selection (SW-CHECK-27), and a reference in their text not as naming an obsolete item; and they shall not be reported for a placeholder (SW-CHECK-14), a key written as plain text (SW-TREF-22) or a missing test function (SW-CHECK-38). A link from an active item to an obsolete one shall be a `link-to-obsolete` warning.

```xml tyr
<tyr-field name="key">SW-OBS-3</tyr-field>
<tyr-link type="refines" target="71c12c16-0c9c-4ca2-a4a9-cf2666f8a773"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```
