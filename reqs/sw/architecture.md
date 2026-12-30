# Software requirements: architecture

```xml tyr
<tyr-item id="31769c08-a089-4af4-a364-45b8131b458c" type="sw-req" status="implemented">
```

### Core library without frontend dependencies

The core library (`tyr-core`) shall not depend on command-line, terminal, MCP or async-runtime libraries, so that any frontend can link it.

```xml tyr
<tyr-field name="key">SW-ARCH-1</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0649049f-6c02-47b5-addd-a54162fe25dc" type="sw-req" status="implemented">
```

### Operations registry

The core library shall list every operation in one registry with its name, title, description, kind (read, write or destructive) and a function that runs it on JSON arguments, in the opened project or, for the operations that need none (init, the model reference), in a directory; every operation shall be available as a CLI command, and as an MCP tool but for those that change only the user's own state (`pin`, `unpin`: SW-MCP-11) or are a person's decision (`known_gaps`, SW-CLI-30); the command's flags and positionals carry the operation's argument names (snake_case as kebab-case, a repeatable flag in the singular, a batch as `--from`), apart from listed exceptions with their reason. The writes that only the user interfaces offer (splitting an item with its links and taking that back: SW-CREATE-19, SW-CREATE-21) shall be in no registry. A software requirement shall name every operation by its command. Commands that ask no project anything but are about tyr itself or the user's settings (`guide`, `completions`, `config`, `self-test`) shall be commands, not operations.

```xml tyr
<tyr-field name="key">SW-ARCH-2</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4e032bad-5c82-4203-a4cc-806ecb70e3fc" type="sw-req" status="implemented">
```

### Typed errors

Operations shall fail with an error that carries a kind (not found, ambiguous, invalid input, not allowed, conflict, read-only, busy, model, unavailable for a project the model needs, I/O or internal) and a message; the MCP server shall return the kind with tool errors.

```xml tyr
<tyr-field name="key">SW-ARCH-3</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5" type="sw-req" status="implemented">
```

### Read-only access in the core

A workspace opened read-only shall refuse every operation that changes files, with a read-only error, whichever frontend calls it. A call that only reads, such as `review` with `list` or `edit_model` with `check`, shall run there, and without the write lock; a read-only MCP server still offers only the tools that never write. Every front end shall decide whether a call writes by the registry's rule.

```xml tyr
<tyr-field name="key">SW-ARCH-4</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="89ca6405-c79f-4dd0-8696-cd188ba604cf" type="sw-req" status="implemented">
```

### Operation schemas

The registry shall give a JSON Schema (draft 2020-12) of each operation's arguments and result, and `tyr schema [OPERATION]` shall print them with the API version.

```xml tyr
<tyr-field name="key">SW-ARCH-5</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="282b3a55-8604-4b5d-ac10-b637776107a7" type="sw-req" status="implemented" uses="U5">
```

### Consistent JSON results

Every operation result shall be a JSON object, identical from the CLI's `--format json` and the MCP tools; `list` shall return `{items}` and, with `full`, each item's fields, text and outgoing links, without what repeats (the short id beside the id, the key among the fields), and each link's target with its key.

```xml tyr
<tyr-field name="key">SW-ARCH-6</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c1643eb7-8b15-46b6-ae18-ed1b2d884960" type="sw-req" status="implemented" uses="U3">
```

### Operations limited to paths

The `list`, `info`, `coverage` and `check` operations shall accept `paths`: files, directories (everything below them, matched by whole path components) or globs (`*` within a directory, `**` across), relative to the workspace's directory (the user's current directory for the CLI, the project root for MCP) or absolute. They shall then report only items, counts, coverage subjects and diagnostics in those files, while reading the whole project so that links across the boundary resolve and count; `check` with `fix` shall change only files in scope. A path outside the project shall fail with `invalid-input`, a missing one with `not-found`; results shall name the scope.

```xml tyr
<tyr-field name="key">SW-ARCH-7</tyr-field>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b4120430-c8e9-4653-b507-1af81f6a7b01" type="sw-req" status="implemented">
```

### Version control behind one interface

The core shall reach version control only through one trait in its `vcs` module, so that another system is one more implementation, and the git backend shall run the `git` program with project-relative paths so it works on Linux, macOS, Windows and WSL.

```xml tyr
<tyr-field name="key">SW-ARCH-8</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
<tyr-link type="refines" target="2e60b1cf-22cd-424a-bd6c-6b04215401d7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fb4b210e-2db5-4611-82eb-26cd6873abc1" type="sw-req" status="implemented">
```

### What changed between two snapshots

The core library shall compare two snapshots of a project by item id and hash and give the items added, changed (also moved to another file) and removed, and the files they are in, and also the file of a document added, removed or changed in its title, id, layout or fields (documents are no items), so that a long-running front end can say what changed whoever changed it.

```xml tyr
<tyr-field name="key">SW-ARCH-9</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dd32091d-e870-4753-9c53-bc6d466b5eaa" type="sw-req" status="implemented">
```

### Pinned items kept per user and project

The core shall keep each user's pinned items and documents of a project, in the user's order, in one JSON file per project root (named by the root's key, as the write lock is) in the user's state directory: `$TYR_STATE_DIR`, else `$XDG_STATE_HOME/tyr` or `~/.local/state/tyr` on Linux (a relative value ignored), `~/Library/Application Support/tyr` on macOS and `%LOCALAPPDATA%\tyr-state` on Windows, apart from the runtime directory; never in the project and never under its write lock. A pin shall keep the item's id (and its project's id, or a document's path) and the key and title last seen, so that a pin no longer in the project is shown and unpinned by them; of items of several projects with one id, all pinned, the bare id shall unpin this project's, and `PROJECT:ID` another's. A write shall read, change and write the file under a lock file of its own (at most 2 s, then `busy`) and atomically, so that writers at once lose nothing; reading a missing file, or without a state directory, shall give no pins and never fail, and a write that cannot create or write the directory shall be an I/O error saying to set `TYR_STATE_DIR`. The file shall carry a version: one of a newer version shall be shown and never written, and one that cannot be read shall be reported and kept as `.bad` when the next write replaces it. A long-running front end shall tell a change of the file by its time and length, and by its contents while its time is recent. A workspace opened as an external project of another (`--project`, MCP's `project`, a UI's other project) shall keep its pins in that project's list, each pin naming its project, and name them relative to itself; a project opened on its own shall keep its own list. An item of a project the opened one does not use shall be refused with the command that pins it there. The file shall be written as version 2 only while it holds a document of an external project.

```xml tyr
<tyr-field name="key">SW-ARCH-10</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="15eeb3d8-6a62-4958-9e24-f6264a1ca612" type="sw-req" status="implemented">
```

### Who asks, in every request

The server shall know the principal of every request, publish its changes under the principal's name, and ask its authenticator for the principal's access to the project before a write through the web API (MCP's one principal, the agent, keeps the endpoint's own access), so that a service with several users can be added without changing the operations or the HTTP API.

```xml tyr
<tyr-field name="key">SW-ARCH-11</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8677eac1-4314-4316-895c-c8c420021862" type="sw-req" status="implemented">
```

### Project files through one module

The core library shall read, write, create, look at and walk the project's files and directories (items, documents, the model, the index, templates, the projects file) only through its store module, and record every write of a project file for the read after it (except `init`'s, after which the project is read whole), so that another storage can later be added in one place; only the write lock, the note of a write under way (SW-PLAT-10) and the user's pins, none of them a project file, use the file system directly.

```xml tyr
<tyr-field name="key">SW-ARCH-12</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1fb785b8-9e27-42c8-aca3-983846d411ef" type="sw-req" status="implemented">
```

### A running front end stays with the project it opened

The web server, the terminal UI and the MCP server, over stdio as over HTTP, shall stay with the project they opened: each refresh, read and write shall find it in its own folder, never in a folder above it, below it or named by a changed `tyr-index.yaml`, and an external project shall be opened and written only where it lies. A command shall go on finding its project upwards from where it runs.

- When the folder or its model file is gone, for more than the moment in which version control replaces a file, every write shall be refused, and the error shall say which of the two is gone, where, that nothing is written, and when tyr goes on; it shall not advise `init`. The web UI and the terminal UI shall go on showing the project as it was last read, and what is typed shall stay; an assistant's reads shall get the error.
- A folder that holds another project (another id, and none of the items read before; with no items read before, another id and items) shall be told and refused likewise, but not a project whose id was changed.
- When the project is back, as it was or changed, they shall go on by themselves.

```xml tyr
<tyr-field name="key">SW-ARCH-13</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```
