# Software requirements: terminal UI

```xml tyr
<tyr-item id="9d6c778d-ad2c-447c-84e1-6ee65f1aa507" type="sw-req" status="implemented">
```

### Browse traces

`tyr tui` shall show the focused item between its upstream and downstream items, as given by each link type's direction, and let the user walk to them with the arrow keys and back.

```xml tyr
<tyr-field name="key">SW-TUI-1</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d36be524-9bd4-49d4-9c3e-49ffad76c1a6" type="sw-req" status="implemented">
```

### Layout and search

The TUI shall show the item's data in a pane that can be split horizontally or vertically, and find items by fuzzy search over keys, titles and data.

```xml tyr
<tyr-field name="key">SW-TUI-2</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fd63be0d-3a64-4d5c-a51d-06bae7abbf89" type="sw-req" status="implemented">
```

### Create and link

The TUI shall add links from the focused item and create child and sibling items from templates, asking for the values the model requires.

```xml tyr
<tyr-field name="key">SW-TUI-3</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d72195a8-d16e-4ef7-bab2-9fb273c2708c" type="sw-req" status="implemented">
```

### Tree pane

`tyr tui` shall show a tree pane of all items, by trace (items without upstream links at the top, their downstream items below) or by files (directories, files, items in file order), switched with `m`. Rows shall fold and unfold, the rest of the screen shall follow the tree's selection, an item focused elsewhere shall be revealed in the tree, and `t` shall show and hide the pane; `Tab` moves between the tree and the lists.

```xml tyr
<tyr-field name="key">SW-TUI-4</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8" type="sw-req" status="implemented">
```

### Text visualizations

The text pane of `tyr tui` shall show an item's text either as plain text, exactly as read, or rendered by the first visualization that applies to the item, toggled with `v` and named in the pane title. Visualizations shall be pluggable (one interface, one list); the first one shall render Markdown (headings, emphasis, code, links, lists, quotes, tables, rules) as styled text wrapped to the pane's width.

```xml tyr
<tyr-field name="key">SW-TUI-5</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="46d39a04-0afa-4b29-892f-1c798b9dee6c" type="sw-req" status="implemented">
```

### Filter the tree with a query

The TUI shall filter the tree pane by a CEL query, the query language of `tyr list`, entered in a prompt (`f`) that offers the queries used earlier in the session. The tree shall then show the matching items, in trace mode together with the items upstream of them as dimmed context and unfolded down to the matches, in file mode in their files; its title shall show the query and the number of matches. A query that does not compile or evaluate shall keep the prompt open with the error. An empty query or `F` shall remove the filter, and a rescan shall run the filter again.

```xml tyr
<tyr-field name="key">SW-TUI-6</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e0b748a7-d4e0-430e-982a-3eda14725ac9" type="sw-req" status="implemented">
```

### Tree limited to paths

`tyr tui PATH…` shall limit the tree to the items in those paths, and `tyr tui -q QUERY` shall start with that filter; scope and filter combine, the tree shall show the scope above its rows, and removing the filter shall keep the scope.

```xml tyr
<tyr-field name="key">SW-TUI-7</tyr-field>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="62617420-e9b0-4808-8770-831024989675" type="sw-req" status="implemented">
```

### Items of external projects in the TUI

The TUI shall list linked items of external projects in the upstream and downstream panes marked with their project id, shall walk to them, find them in the search and offer them as link targets where the rules allow, shall show such an item's text with a note that it is read-only here, and shall refuse to link from it or create items after it. A key shall show the external projects and whether they are available.

```xml tyr
<tyr-field name="key">SW-TUI-8</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0edd2537-b09a-4ef1-a304-ecf0f67f3f43" type="sw-req" status="implemented">
```

### History in the TUI

When the model names a version control system, a key in the TUI shall open a log view of the focused item: the commits that changed it, newest first, with a first row for changes not committed yet, and the selected commit's id, author, date and summary beside the list. A key in the view shall switch between the focused item and all items within the tree's scope; for all items, each commit shall list the items it added, modified or removed, and the user shall be able to go to one of them. The view shall read a limited number of commits and read older ones when the user moves past the last, and shall say that it is reading before it does. Without version control, or for an item of an external project, the key shall say why there is no history instead of opening the view.

```xml tyr
<tyr-field name="key">SW-TUI-9</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47ef61f4-655a-4953-9a68-5259639568ca" type="sw-req" status="implemented">
```

### Key help in the TUI

A key in the TUI shall show the keys of every view. The help shall scroll when it does not fit the terminal, and closing it shall return to the view it was opened from.

```xml tyr
<tyr-field name="key">SW-TUI-10</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```
