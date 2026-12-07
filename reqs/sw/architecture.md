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

The core library shall list every operation in one registry with its name, title, description, kind (read, write or destructive) and a function that runs it on JSON arguments, in the opened project or, for the operations that need none (init, the model reference), in a directory; every operation shall be available as an MCP tool and as a CLI command, whose flags and positionals carry the operation's argument names (snake_case as kebab-case, a repeatable flag in the singular, a batch as `--from`), apart from listed exceptions with their reason.

```xml tyr
<tyr-field name="key">SW-ARCH-2</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4e032bad-5c82-4203-a4cc-806ecb70e3fc" type="sw-req" status="implemented">
```

### Typed errors

Operations shall fail with an error that carries a kind (not found, ambiguous, invalid input, not allowed, conflict, read-only, model, I/O or internal) and a message; the MCP server shall return the kind with tool errors.

```xml tyr
<tyr-field name="key">SW-ARCH-3</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5" type="sw-req" status="implemented">
```

### Read-only access in the core

A workspace opened read-only shall refuse every operation that changes files, with a read-only error, whichever frontend calls it. A call that only reads, such as `review` with `list`, shall run there, and without the write lock; a read-only MCP server still offers only the tools that never write.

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
<tyr-item id="282b3a55-8604-4b5d-ac10-b637776107a7" type="sw-req" status="implemented">
```

### Consistent JSON results

Every operation result shall be a JSON object, identical from the CLI's `--format json` and the MCP tools; `list` shall return `{items}` and, with `full`, each item's fields, text and outgoing links, without what repeats (the short id beside the id, the key among the fields), and each link's target with its key.

```xml tyr
<tyr-field name="key">SW-ARCH-6</tyr-field>
<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c1643eb7-8b15-46b6-ae18-ed1b2d884960" type="sw-req" status="implemented">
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
