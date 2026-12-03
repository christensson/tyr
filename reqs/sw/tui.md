# Software requirements: terminal UI

`<tyr-item id="9d6c778d-ad2c-447c-84e1-6ee65f1aa507" type="sw-req" status="implemented">`

### Browse traces

`tyr tui` shall show the focused item between its upstream and downstream items, as given by each link type's direction, and let the user walk to them with the arrow keys and back.

`<tyr-field name="key">SW-TUI-1</tyr-field>`

`<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>`

`</tyr-item>`

`<tyr-item id="d36be524-9bd4-49d4-9c3e-49ffad76c1a6" type="sw-req" status="implemented">`

### Layout and search

The TUI shall show the item's data in a pane that can be split horizontally or vertically, and find items by fuzzy search over keys, titles and data.

`<tyr-field name="key">SW-TUI-2</tyr-field>`

`<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>`

`</tyr-item>`

`<tyr-item id="fd63be0d-3a64-4d5c-a51d-06bae7abbf89" type="sw-req" status="implemented">`

### Create and link

The TUI shall add links from the focused item and create child and sibling items from templates, asking for the values the model requires.

`<tyr-field name="key">SW-TUI-3</tyr-field>`

`<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>`

`</tyr-item>`

`<tyr-item id="d72195a8-d16e-4ef7-bab2-9fb273c2708c" type="sw-req" status="implemented">`

### Tree pane

`tyr tui` shall show a tree pane of all items, by trace (items without upstream links at the top, their downstream items below) or by files (directories, files, items in file order), switched with `m`. Rows shall fold and unfold, the rest of the screen shall follow the tree's selection, an item focused elsewhere shall be revealed in the tree, and `t` shall show and hide the pane; `Tab` moves between the tree and the lists.

`<tyr-field name="key">SW-TUI-4</tyr-field>`

`<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>`

`</tyr-item>`

`<tyr-item id="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8" type="sw-req" status="implemented">`

### Text visualizations

The text pane of `tyr tui` shall show an item's text either as plain text, exactly as read, or rendered by the first visualization that applies to the item, toggled with `v` and named in the pane title. Visualizations shall be pluggable (one interface, one list); the first one shall render Markdown (headings, emphasis, code, links, lists, quotes, tables, rules) as styled text wrapped to the pane's width.

`<tyr-field name="key">SW-TUI-5</tyr-field>`

`<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>`

`</tyr-item>`
