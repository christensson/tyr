# Software requirements: finding and tracing

```xml tyr
<tyr-item id="514dd768-5f27-4bdb-8e32-e5203e941d03" type="sw-req" status="implemented">
```

### Filtered lists

`tyr list` shall list items, filtered by item type, field presence or value, and direct links to an item.

```xml tyr
<tyr-field name="key">SW-LIST-1</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5030f2fc-fe59-4d6b-941c-d3370283eb4d" type="sw-req" status="implemented">
```

### Query language

`tyr list` shall accept a CEL expression over each item's properties, fields and links, with functions for transitive and direct relations; a misspelt name or a query that cannot be evaluated shall be an error.

```xml tyr
<tyr-field name="key">SW-LIST-2</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1735adaf-4ec9-412d-ae62-b6be824ac8f3" type="sw-req" status="implemented">
```

### Show and trace

`tyr show` shall print an item with its fields, data and links in both directions, and `tyr trace` the tree of items upstream and downstream of it, following each link type's direction and marking cycles.

Both shall present links the same way, as the TUI does:
- grouped as Upstream and Downstream by each link type's direction, in the same order;
- an arrow saying which item the link is written in: → in this item, ← in the other;
- an empty side said as `(none)`, since nothing upstream or downstream is information;
- a broken link shown with its target and why it is not found, not left out.

Two differences are intended:
- `show` gives each linked item's location and lists linked obsolete items, marked, because it is the full record of one item;
- `trace` leaves both out (obsolete items unless `--obsolete`), because it is an overview many levels deep.

```xml tyr
<tyr-field name="key">SW-LIST-3</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5efaac47-d7c4-4e65-9468-01988658cfac" type="sw-req" status="implemented">
```

### Item references

Wherever an item is expected, tyr shall accept its full id, the value of a unique field, or a unique id prefix, and list the candidates when a reference is ambiguous.

```xml tyr
<tyr-field name="key">SW-REF-1</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

