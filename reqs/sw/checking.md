# Software requirements: checking

```xml tyr
<tyr-item id="4501c9cd-14c4-4059-952f-e9c84516d537" type="sw-req" status="implemented">
```

### Validation

`tyr check` shall validate ids, item types, placement, fields and links against the model, report each problem as `file:line:col: severity[code]: message` and exit with status 1 when there are errors.

```xml tyr
<tyr-field name="key">SW-CHECK-1</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe" type="sw-req" status="implemented">
```

### Assign missing ids

`tyr check --fix` shall give every item without an id a new UUIDv4 before checking.

```xml tyr
<tyr-field name="key">SW-CHECK-2</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="164b5713-a9c1-40d3-a3e1-5405c81ffa03" type="sw-req" status="implemented">
```

### Coverage statistics

`tyr stats` shall report item and link counts per type and, for every required-link rule, the share of items that satisfy it and the items that do not.

```xml tyr
<tyr-field name="key">SW-CHECK-3</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eaecbcee-e22d-431b-8830-4f63abd2814f" type="sw-req" status="implemented">
```

### Tag style check and rewrite

`tyr check` shall warn about Markdown items whose tags are not in the style the model asks for, including items written as code spans or in a mix of styles, and `tyr check --fix` shall rewrite them in that style without changing any item's id, fields, links or text.

```xml tyr
<tyr-field name="key">SW-CHECK-4</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5fdfffaf-15fb-4009-a19d-654e1d2aed0f" type="sw-req" status="implemented">
```

### Documented diagnostic codes

Every diagnostic shall carry a stable code (such as `dangling-link`) that scripts may match on, and `docs/diagnostics.md` shall list every code with a one-sentence explanation.

```xml tyr
<tyr-field name="key">SW-CHECK-5</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6585ef0e-aa78-43b8-b446-bbe3e3dd481a" type="sw-req" status="implemented">
```

### Load time in statistics

`tyr stats` shall report how long loading the project took, in total and per phase (finding and validating the model, scanning files and parsing items, building the link graph), with the number of files and bytes scanned, as text and as `timing` in JSON.

```xml tyr
<tyr-field name="key">SW-CHECK-6</tyr-field>
<tyr-link type="refines" target="acc761f7-21e4-4b98-8df6-4fffcbc03e47"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ef293417-dbed-49b5-9b27-48318f77792a" type="sw-req" status="implemented">
```

### Strict wording check

`tyr check --strict` (and the `check` operation with `strict`) shall also report, as errors, every item without a title (`missing-title`) and every item whose type lists `required_words` in the model but whose text contains none of them as a whole word, ignoring case (`missing-required-word`, naming the words). Words inside an alert (a quote starting with `[!NOTE]` or another alert type) shall not count, since the obligation belongs in the requirement's own text, and the message shall say so when a required word occurs only there. Without `--strict` these rules shall not run. The model shall refuse an empty `required_words` list and entries that are not single words.

```xml tyr
<tyr-field name="key">SW-CHECK-7</tyr-field>
<tyr-link type="refines" target="c3e1e257-7392-40df-9d7b-b79eeb3b70c8"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="88b5b780-e7e1-4b82-87aa-5d69ef1bee14" type="sw-req" status="implemented">
```

### Long opening tags

`tyr check` shall warn (`long-tag`) about an opening tag with a line longer than its file type's `line_width`, and `tyr check --fix` shall wrap it in the layout of new items, copying every attribute as written and changing no item's id, fields, links or text.

```xml tyr
<tyr-field name="key">SW-CHECK-8</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e" type="sw-req" status="implemented">
```

### Suspect and unreviewed links

`tyr check` shall report a link of a reviewed type whose fingerprint no longer matches its target as `suspect-link`, and one without a fingerprint as `unreviewed-link`, both warnings naming the `tyr review` command that confirms the link, and a `reviewed` value that is not a fingerprint as a malformed tag. It shall report nothing for links of other types, links from obsolete items, or dangling links. `tyr check --fix` shall never write a fingerprint.

```xml tyr
<tyr-field name="key">SW-CHECK-9</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce20e746-d2fa-4c42-b096-04a33011d54e" type="sw-req" status="implemented">
```

### Check and coverage in brief

`check` with `summary` (`tyr check --summary`) shall give the diagnostics as counts per code, severity and, for a missing link, the link rule it reports, errors first and then by count, each with its first three diagnostics and the keys of all its items, in place of the full list, which is then left out, with the same totals and exit status. `stats` with `uncovered: false` (`tyr stats --no-uncovered`) shall give each rule's coverage as numbers without listing the uncovered items.

```xml tyr
<tyr-field name="key">SW-CHECK-10</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="63055caa-f339-48c7-9f5a-6b7646c7cf0b" type="sw-req" status="implemented">
```

### Check multi-valued fields

`tyr check` shall check each value of a multiple field against the field's type, report a value given twice as a `repeated-value` warning, and report a required multiple field without a value as missing. A field that holds one value but is given several valid values separated by commas shall be reported with the hint to make it `multiple: true` in the model.

```xml tyr
<tyr-field name="key">SW-CHECK-11</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="574e53ed-e40e-4856-9f02-9eca58442892" type="sw-req" status="implemented">
```

### Tags in documentation comments

In a documentation comment (`///`, `//!`, `/**`, `/*!`) the tags tyr writes without content (links, fields, references, queries, lists, tables) shall be written paired (`<tyr-link …></tyr-link>`), since rustdoc warns about a self-closing tag it does not know (`invalid_html_tags`); only the tags in the part an edit changes shall be paired, so tags the user wrote keep their bytes. `tyr check` shall warn about a self-closing tag in a documentation comment (`self-closing-tag`), and `tyr check --fix` shall write it paired, changing no item's id, fields, links or text. Other comments and Markdown shall keep self-closing tags. Doxygen shows tyr's tags as text; that is accepted.

```xml tyr
<tyr-field name="key">SW-CHECK-12</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```
