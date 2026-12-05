# Software requirements: MCP server

```xml tyr
<tyr-item id="b871e9fa-e97a-44a2-b1d2-be741cda3ec3" type="sw-req" status="implemented">
```

### Tools mirror the commands

`tyr mcp` shall serve MCP over stdio with a tool for every operation of the registry, returning the same data as the command line's JSON output, and report failures as tool errors.

```xml tyr
<tyr-field name="key">SW-MCP-1</tyr-field>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3b349e56-e393-4539-a85f-d0f388fd3743" type="sw-req" status="implemented">
```

### Read-only mode

With `--readonly`, `tyr mcp` shall offer only the tools that do not change files.

```xml tyr
<tyr-field name="key">SW-MCP-2</tyr-field>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7ce328a-539f-4072-b913-98b6b0976f98" type="sw-req" status="implemented">
```

### Start a project over MCP

A read-write `tyr mcp` shall start where there is no `tyr-model.yaml`, say in its instructions that there is none and how to start one, and offer the `init` operation as `tyr_init`, which writes the starter model in the directory the server was started for. The other tools shall then fail with a message that names `init`. Operations that need no project (`init`, and `model` with `schema`) shall run without one. A read-only server shall still refuse to start without a project, since it could not create one.

```xml tyr
<tyr-field name="key">SW-MCP-3</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a344d500-84f2-4726-95b0-42d107391ea1" type="sw-req" status="implemented">
```

### Results kept to a readable size

The MCP server shall not return a read tool's result larger than 40 kB: it shall answer instead with a tool error giving the size and how to narrow the question (a query, a type, paths, or `list` with `select`, `count`, `group_by` or `limit`), since a client cuts off or fills its context with a larger one. Write tools shall be exempt, so that a change made is always reported.

```xml tyr
<tyr-field name="key">SW-MCP-4</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2c49e243-6cda-4ded-9dcb-d8c052611aff" type="sw-req" status="implemented">
```

### Messages an assistant can act on

Over MCP, a hint that names a command (`tyr check --fix`, `tyr review X --to Y`) shall name the tool and its arguments instead; every diagnostic of `check` shall name the item it is in by key or short id; `create` shall refuse an item without a place rather than only render it, and shall report what `check --strict` finds in each new item.

```xml tyr
<tyr-field name="key">SW-MCP-5</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b839dd54-f52a-41d1-a0a1-ba54bc4a6cf2" type="sw-req" status="implemented">
```

### Guidance for an assistant

The MCP server's instructions shall state, in under 300 words, the order of work, how to refer to items, how to create several items and change wording, how to keep answers small, the suspect-link cycle and what crosses projects. A longer guide for assistants (choosing types and fields, splitting out a library, phrasing and sourcing requirements, coverage queries, documents) shall ship as a skill in the repository and be printed by `tyr guide`.

```xml tyr
<tyr-field name="key">SW-MCP-6</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```
