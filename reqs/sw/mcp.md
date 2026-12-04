# Software requirements: MCP server

```xml tyr
<tyr-item id="b871e9fa-e97a-44a2-b1d2-be741cda3ec3" type="sw-req" status="implemented">
```

### Tools mirror the commands

`tyr mcp` shall serve MCP over stdio with tools for the model, check, stats, list, show, trace, create, link, unlink and id assignment, returning the same data as the command line's JSON output, and report failures as tool errors.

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

