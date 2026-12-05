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

`tyr list` shall accept a CEL expression over each item's properties, fields and links, the item text as `text`, string tests including regular expressions (`matches`), and functions for transitive and direct relations; a misspelt name or a query that cannot be evaluated shall be an error that lists the variables and functions there are.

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

In JSON, `show` shall give each link once, in `links_out` or `links_in`, with its `direction` (`up` or `down`), so that the answer is not twice its size.

```xml tyr
<tyr-field name="key">SW-LIST-3</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a9f887f-320a-47e1-ab19-8af46625a5ef" type="sw-req" status="implemented">
```

### Document outline

The `doc` operation and `tyr doc FILE --outline` shall give a file as a document outline: its prose with the line each part starts on, and its items in file order by key (else short id), type and title, without their text, so that an assistant reads a document's structure and conventions without reading every item. With `item_text` (`tyr doc FILE --item-text`) each item shall come with its text, so that the document reads in one call as a reader sees it. Without a file the operation shall list the documents with items and their counts.

```xml tyr
<tyr-field name="key">SW-LIST-4</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3933be23-2291-4da6-a465-58662a06b0be" type="sw-req" status="implemented">
```

### Answers sized to the question

`list` shall answer with no more than was asked: `select` (`--select`) shall give only the named properties or fields of each item (among them its outgoing links as `type KEY`, and as `linked_from` its incoming ones, from other projects too), as column names once and one array of values per item; `count` (`--count`) only the number of matches; `group_by` (`--group-by`) the number of matches per combination of the named fields' values (or `type`), largest first; and `limit` (`--limit`) at most that many items, with the number that matched. A name that is neither a property nor a field of the model shall be refused, naming what is allowed.

```xml tyr
<tyr-field name="key">SW-LIST-5</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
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

