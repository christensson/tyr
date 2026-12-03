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

