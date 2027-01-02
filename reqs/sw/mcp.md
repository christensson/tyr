# Software requirements: MCP server

```xml tyr
<tyr-item id="b871e9fa-e97a-44a2-b1d2-be741cda3ec3" type="sw-req" status="implemented">
```

### Tools mirror the commands

`tyr mcp` shall serve MCP over stdio with a tool for every operation of the registry but the changes of the user's pins (SW-MCP-11) and `known_gaps`, which is for people (SW-CLI-30), returning the same data as the command line's JSON output, and report failures as tool errors. When its input closes it shall end with status 0, also right after a call.

```xml tyr
<tyr-field name="key">SW-MCP-1</tyr-field>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3b349e56-e393-4539-a85f-d0f388fd3743" type="sw-req" status="implemented">
```

### Read-only mode

With `--readonly`, `tyr mcp` shall offer only the tools that do not change files. The MCP endpoint beside a UI shall do so with `--mcp-readonly`, and with `--readonly` of the UI (SW-CLI-33).

```xml tyr
<tyr-field name="key">SW-MCP-2</tyr-field>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7ce328a-539f-4072-b913-98b6b0976f98" type="sw-req" status="implemented">
```

### Start a project over MCP

A read-write `tyr mcp` shall start where there is no `tyr-model.yaml`, say in its instructions that there is none and how to start one, and offer the `init` operation as `tyr_init`, which writes the starter model in the directory the server was started for. The other tools shall then fail with a message that names `init`. Where a model (or a `tyr-index.yaml`) is there and cannot be read, it shall start too and say neither there nor on standard error that there is none: it shall give the reason, how to repair the file with `tyr_edit_model`, or for a project the model needs that is not found to ask the user where that is, and not to start a new one. `init` over a model or an index that is there shall refuse, saying that nothing was written and how to change the file; only the command line shall add that `--force` starts over. Starting over is a person's decision: `init` with `force` shall be refused over MCP, on stdio and HTTP and with `--files`, and by the web UI's API, writing nothing and naming the operation that changes the model, and no tool shall list `force`. What needs no project (`init`, `model` with `schema`, and `tyr_guide`, SW-MCP-12) shall run without one. A read-only server shall still refuse to start without a project, since it could not create one.

```xml tyr
<tyr-field name="key">SW-MCP-3</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a344d500-84f2-4726-95b0-42d107391ea1" type="sw-req" status="implemented">
```

### Results kept to a readable size

The MCP server shall not return a read tool's result larger than 40 kB: a document it shall give in parts (SW-LIST-18); where only the structured data is larger and the text fits, it shall answer with the text alone, whose first line says that the data was left out, its size and how to ask for less, and give no structured result, unless what was asked for is in the data only (`list` with `full`); otherwise it shall answer with a tool error giving the size and what narrows the question, since a client cuts off or fills its context with a larger one. What narrows it shall be named in the arguments of the tool called; for one item too long, what is long in it and the call that reads its text in parts or lists its links in pieces, or its place in the file. Write tools shall be exempt, so that a change made is always reported; `assign_ids` shall answer with what it fixed and the check's counts per code, not every finding, which `check` gives (`tyr check --fix` lists them). Results shall leave out what goes without saying, in both front ends: the model shall leave out keys at their default (`required: false`, `review: false`, empty `paths`) and name built-in file types that no item type uses in `other_files` only.

```xml tyr
<tyr-field name="key">SW-MCP-4</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2c49e243-6cda-4ded-9dcb-d8c052611aff" type="sw-req" status="implemented">
```

### Messages an assistant can act on

Over MCP, a hint that names a command (`tyr check --fix`, `tyr review X --to Y`) shall name the tool and its arguments instead, a flag an error names (`--line`) its argument (`line`), as in an error about an entry of a `--from` list, and a command run in another directory (`tyr -C DIR check`) the tool on a server started there (`tyr_check` on `tyr -C DIR mcp`), in tyr's own messages only: the project's text (item text, fields, titles, document prose, the model as written) shall be given as written; every diagnostic of `check` shall name the item it is in by key or short id; `create` shall refuse an item without a place rather than only render it, and shall report what `check --strict` finds in each new item. An argument that a tool, or an object among its arguments, does not take shall be refused before anything is written, named with the one likely meant or those it does take and its schema lists, and one that `edit_doc` or `edit_model` takes, given to `doc` or `model`, with that tool; one of another type by its name, what is expected and what was given. A file that is not found shall be said to be in an external project only where that project has it. One text shall do for a list of texts. The same in the lists `--from` reads and in the web UI's requests. A tool's description and its arguments' shall name other tools by the names they are called by (`tyr_obsolete`).

```xml tyr
<tyr-field name="key">SW-MCP-5</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b839dd54-f52a-41d1-a0a1-ba54bc4a6cf2" type="sw-req" status="implemented">
```

### Guidance for an assistant

The MCP server's instructions shall state, in under 300 words (what a read-only server, one with `--files`, external projects, and a model that is missing or broken add comes on top, together in under 500 words but for that model's error), the order of work, how to refer to items, how to create several items and change wording, how to keep answers small, the suspect-link cycle and what crosses projects. A longer guide for assistants (choosing types and fields, splitting out a library, phrasing and sourcing requirements, coverage queries, documents) shall ship as a skill in the repository, be printed by `tyr guide`, and be offered by the MCP server as the prompt `tyr-guide` and by section as the tool `tyr_guide` (SW-MCP-12). Tool descriptions shall be short (what the tool does, what it returns where the answer does not show it, and its one trap, in one to three sentences) and each argument's description one line; the `project` that the server adds to its tools (SW-MCP-7) is the one argument without a description, since the instructions say what it is, once for all tools; the guide shall hold the rest (query variables, `select` properties, field forms, references, history paging). `tools/list` shall leave out what a client need not be told (the schema dialect, defaults of false or empty, an integer's format, `null` in an optional type, the argument types' own descriptions, hints at MCP's defaults), write an argument's type where it is used (no `$defs`, no `oneOf`), and stay under 36 kB for the example project with 1 kB of that in reserve, each tool within a budget that grows with its number of arguments.

```xml tyr
<tyr-field name="key">SW-MCP-6</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d34143d7-0713-4626-996b-6d01e4ad46f2" type="sw-req" status="implemented">
```

### One server for a project and its externals

When the opened project has externals, or there is no model yet, every MCP tool but `tyr_guide` shall take `project` (the server shall tell the client when that changes, and its instructions shall say whether it writes to externals), an external's id or the id's last part, and run the operation in that project with its own model, as if the server had been started there; `tyr --project ID COMMAND` shall do the same on the command line. An external shall be read-only from here unless the server is started with `--write-externals`, and a refused write shall name that flag; one the opened project's model marks `readonly: true` stays read-only with it (SW-PROJ-8). The web UI's own writes are not limited by `--write-externals` (SW-WEB-40). `init` with `project` shall write the starter model with the external's id in the directory its location names. `list` shall keep its own `project`, listing that project's items as seen from here (ADR 0013). Every server's instructions shall say what `project` is, a read-only server's and one without a project too. A `project` that is wrong, that fits several projects or that is no text shall be refused with what to give instead.

```xml tyr
<tyr-field name="key">SW-MCP-7</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4936565d-16c7-4fe8-87a7-608f961f8deb" type="sw-req" status="implemented">
```

### File mode

With `--files`, `tyr mcp` shall tell the assistant in its instructions to edit the items' files with its own tools and then call `tyr_assign_ids` and `tyr_check`, keeping the tools for what needs tyr (fingerprints, the model, the next free key), naming the project root the files' paths are relative to and the place of an item both as the text gives it and as the data does (`line`, `end_line`), and shall write the place of each item of the project in its text results as `file:line-end`, the lines of its tags, wherever the result gives the item's `end_line`; an item of another project keeps `file:line`. Every item summary and the result of `create` shall give the item's `end_line` in JSON, with and without `--files`, as the files hold it after the write. `--files` shall be refused with `--readonly`.

```xml tyr
<tyr-field name="key">SW-MCP-8</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6081e63c-c3ef-40d4-a435-26414bd6395e" type="sw-req" status="implemented">
```

### MCP over HTTP

`tyr mcp --port N` shall serve the same tools over MCP Streamable HTTP at `/mcp`, with every flag of the stdio server, behind a bearer token from `--token`, `TYR_MCP_TOKEN` or one kept per project in the user's runtime directory, with the server's security, and print the address and a ready `claude mcp add` line; `tyr webui --mcp` shall mount the same endpoint with access of its own (`--mcp-readonly`, `--mcp-files`), read-only where the UI is (`--readonly`), and its writes shall reach the web UI as the agent's. A server serving MCP over HTTP (`tyr mcp --port`, `tyr webui --mcp`, `tyr tui --mcp`) shall run the tools in the projects it serves, off its async workers: a read on the snapshot it keeps, after a look at the model, the directories, the files known to hold tags and those the watcher named since its last rescan, so that it sees a file changed a moment before (a file without tags rewritten in place where no watcher reports it only at the next walk), refused with the error, as on stdio, while the project's model can't be read, except for the model itself; a write as a write of the web UI is run (SW-PLAT-5), published once as one change from MCP by "the agent (MCP)" without a rescan after it, whatever its duration; a call with `project` in the external it serves under that id; and a call it cannot run so (a project it does not serve or could not load, a write in an external the model marks `readonly: true`, which is refused with that reason) on its own, as on stdio.

```xml tyr
<tyr-field name="key">SW-MCP-9</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6b4ed0c4-364e-4ac7-a293-8dd583a733a4" type="sw-req" status="implemented">
```

### MCP server above the project

An MCP server started where tyr opens a project through a `tyr-index.yaml` (or with `-C` a directory inside a project) shall serve that project, its tools taking and giving paths relative to the project root; in file mode its instructions shall name that root, not the server's directory. Where there is no project, its instructions shall offer `tyr_init` with `index` for a project in a directory below.

```xml tyr
<tyr-field name="key">SW-MCP-10</tyr-field>
<tyr-link type="refines" target="bc10976c-f952-454c-8207-4740ee699972"/>
</tyr-item>
```

```xml tyr
<tyr-item id="99838051-83b5-4151-9499-b80be64c111c" type="sw-req" status="implemented">
```

### Pinned items read, never written, over MCP

The MCP server shall offer `tyr_pins`, the items and documents the user pinned in the project and its external projects, one list whichever `project` is named, as `tyr pins` gives them, and neither `pin` nor `unpin`: a call naming them shall be refused as not allowed, with a hint to point the user at the items with `tyr_point`. Its description and the guide (`tyr guide`) shall say that the list is the user's and that an assistant suggests items for it by pointing at them.

```xml tyr
<tyr-field name="key">SW-MCP-11</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="19692e7c-7e74-4bb3-925d-ca9c531d7ff0" type="sw-req" status="implemented">
```

### The guide as a tool

The MCP server shall offer the guide of `tyr guide` as the read-only tool `tyr_guide`, an assistant being seldom able to open the prompt: without `section`, or with an empty one, its introduction and its sections, each with its title, a line on what it holds and its size; with `section` that section's text (its title in any letter case), or with `all` the whole guide, as written. An unknown section shall be refused as not found, naming those there are. It shall answer without a project and on a read-only server, over stdio and HTTP alike, and take no `project`, being the same in every project. The server's instructions shall point to it.

```xml tyr
<tyr-field name="key">SW-MCP-12</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ecd4e88d-d75b-4c9f-9c8d-1d9113e653cc" type="sw-req" status="implemented">
```

### Reviews only the links it names

The MCP server shall not mark links reviewed that a call does not name, so that an assistant cannot confirm the links of a project unread: a `tyr_review` that would mark links for a path (`.`, a directory, a file, a glob), for what a `query` finds, or for several items without `to` shall be refused as not allowed and write nothing, whatever else it gives, also in an external project and over HTTP. The refusal shall name the calls that work (the list, one item with `to`, a `group`) and say that the user can confirm a whole path in a terminal. The links of one item, those of several items to one `to`, and a `group` shall be marked, and a list shall take every form. The server's instructions, the hint of `edit_model` and the guide (`tyr guide`) shall not tell an assistant to review a path; what they say of `tyr review .` shall stay the user's command, not be written as a tool. On the command line `tyr review` shall take paths as before (SW-CLI-14).

```xml tyr
<tyr-field name="key">SW-MCP-13</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```
