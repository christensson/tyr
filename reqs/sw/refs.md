# Software requirements: references

```xml tyr
<tyr-item id="859d7fd0-797e-46b2-ba96-ea0868558036" type="sw-req" status="implemented">
```

### Reference syntax

tyr shall read a `<tyr-ref target="…">` node, with optional `project` and `show` (`key` or `key-title`) attributes and optional text, as a reference to an item, both in an item's text and in a document's text outside items, and a `<tyr-list>` node as a list of the references it holds. It shall report a reference without a target or with another `show` as malformed, and a reference or list in an `xml tyr` block, or a reference written over several lines, as misplaced.

```xml tyr
<tyr-field name="key">SW-TREF-1</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="95aeaba3-f424-4501-b362-0b58be4696c7" type="sw-req" status="implemented">
```

### Reference text

tyr shall write as a reference's text the target's key, else its short id, followed by a colon and its title for `show="key-title"`. In a Markdown file the text shall be a link to the target's file, relative to the referring file, with the anchor of the target's first heading (named as the file type's `anchors` setting says: `github`, the default, or `gitlab`) or, for an item in a source file, the line of its opening tag (`#L12`). An item of an external project shall be linked only when the model gives that project's `path`.

```xml tyr
<tyr-field name="key">SW-TREF-2</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cea337a6-7328-431c-bf64-ebdfcdf5669f" type="sw-req" status="implemented">
```

### Reference checks

tyr check shall report a reference to an item that does not exist as an error (`dangling-ref`), one naming a project not listed under externals as `unknown-project`, and as warnings a reference whose text is empty or differs from what tyr writes, or that names its target by key or short id (`stale-ref`), and a reference to an obsolete item from outside an obsolete item (`ref-to-obsolete`). References into an external project that is not available shall be counted in its `external-unavailable` warning.

```xml tyr
<tyr-field name="key">SW-TREF-3</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c9f7594-a78b-4e85-af06-cc3730eae25b" type="sw-req" status="implemented">
```

### Fixing references

tyr check --fix shall rewrite the text of every stale reference, give a self-closing reference a closing tag, and write the id of a target named by key or short id, keeping every other byte of the file, and shall report how many references it rewrote in each file.

```xml tyr
<tyr-field name="key">SW-TREF-4</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="28f2a3ec-ce79-43b6-b5aa-28db3fde576d" type="sw-req" status="implemented">
```

### References leave items unchanged

A reference's text shall not count in the review fingerprint of the item it is written in, so that a change in its target's title or place does not make links to that item suspect, and reference and list tags shall not appear in an item's title.

```xml tyr
<tyr-field name="key">SW-TREF-5</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eb32e96a-37e6-4455-a9b3-92ab943aaaa5" type="sw-req" status="implemented">
```

### Documents with references

tyr shall track a file that holds references, lists or a `<tyr-doc>` tag as a document even when it holds no item: tyr doc lists it with its count of items, references and lists, and tyr check checks its references.

```xml tyr
<tyr-field name="key">SW-TREF-6</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="39a8c2bb-1d07-4a92-be38-e1cbf2174244" type="sw-req" status="implemented">
```

### Reference counts

tyr stats shall count, when a project has references or lists, the references (in items and outside items), how many are stale and how many dangling as tyr check reports them, the items they refer to, the lists, and the documents with references or lists but no item, within the paths given; with no reference and no list it shall show no such counts.

```xml tyr
<tyr-field name="key">SW-TREF-7</tyr-field>
<tyr-link type="refines" target="35e9bdb3-0b99-494d-ae67-cf081e10d5d4"/>
</tyr-item>
```
