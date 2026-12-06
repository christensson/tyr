# Software requirements: the web UI

The browser front end (`tyr webui`, `crates/tyr-web`, ADR 0020).

```xml tyr
<tyr-item id="5ded177a-0d27-44d4-8ba6-7502ce45ff48" type="sw-req" status="implemented">
```

### Start the web UI

`tyr webui [ITEM]` shall serve the project and its externals on loopback (`--port`, else `webui.port` in tyr-config.yml, else a free port), print a one-time login address and open it in the browser (`webui.browser`, else `TYR_BROWSER`, `BROWSER`, the system's) unless `--no-open`, on the item when one is given; `--readonly` and `--write-externals` as elsewhere. It shall write a discovery file readable by the user only, so that a second `tyr webui` for the same project opens the running server with a new login address instead of starting another. A build without the browser app shall serve a page that says how to build it.

```xml tyr
<tyr-field name="key">SW-WEB-1</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="794bcaef-dc60-4495-aa11-1a26044c7173" type="sw-req" status="implemented">
```

### Read the project in the browser

The web UI shall show the served project as the TUI does, from the same operations: a navigator with the tree by trace or by files, a filter that takes text or a query as in `tyr list`, and the marks ✗ (an error) and ! (a warning); an inspector with what `tyr show` gives (fields, ← Upstream and Downstream → with (suspect) and (unreviewed), references); and the perspectives Browse, Document, Check (with Coverage), Review, Impact and Log, the last three with the word diff of the change, Review only with a `review: true` link type and Impact and Log only with `vcs:`, saying why when absent. Every view shall have its own address, so that the browser's back and forward and bookmarks work; Ctrl+K or / shall search all items and commands, and 1–6, ↑ ↓, y, Y, f, a, r and ? work as in the TUI.

```xml tyr
<tyr-field name="key">SW-WEB-2</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3133a565-3715-4c43-a89f-cb0713e577e3" type="sw-req" status="implemented">
```

### Follow changes live

The web UI shall follow the project over the server's event stream: a change by an agent (MCP), on disk or in another window shall update every view without reloading the page, show a notice saying who changed which items, and mark the changed items ● until the user looks at them; an activity list (a) shall keep the changes with their source and time. A dropped connection shall be shown as Offline and, once back, the project read again.

```xml tyr
<tyr-field name="key">SW-WEB-3</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31a3708f-56db-43ba-a54a-816b9f210fea" type="sw-req" status="implemented">
```

### Render Markdown safely

The web UI shall render items and documents from Markdown (headings, paragraphs, lists, quotes and alerts, code, tables, footnotes) with tyr's own renderer, escaping all text taken from files so that no markup or script in a file reaches the page; a `<tyr-ref>` or a link whose text starts with a key shall become a link to the item, and `<tyr-list>`, `<tyr-query>` and `<tyr-table>` shall be drawn as framed blocks naming their query.

```xml tyr
<tyr-field name="key">SW-WEB-4</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```
