# Software requirements: architecture

`<tyr-item id="31769c08-a089-4af4-a364-45b8131b458c" type="sw-req" status="implemented">`

### Core library without frontend dependencies

The core library (`tyr-core`) shall not depend on command-line, terminal, MCP or async-runtime libraries, so that any frontend can link it.

`<tyr-field name="key">SW-ARCH-1</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`

`<tyr-item id="0649049f-6c02-47b5-addd-a54162fe25dc" type="sw-req" status="implemented">`

### Operations registry

The core library shall list every operation in one registry with its name, title, description, kind (read, write or destructive) and a function that runs it on JSON arguments; every operation shall be available as an MCP tool and as a CLI command.

`<tyr-field name="key">SW-ARCH-2</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`

`<tyr-item id="4e032bad-5c82-4203-a4cc-806ecb70e3fc" type="sw-req" status="implemented">`

### Typed errors

Operations shall fail with an error that carries a kind (not found, ambiguous, invalid input, not allowed, conflict, read-only, model, I/O or internal) and a message; the MCP server shall return the kind with tool errors.

`<tyr-field name="key">SW-ARCH-3</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`

`<tyr-item id="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5" type="sw-req" status="implemented">`

### Read-only access in the core

A workspace opened read-only shall refuse every operation that changes files, with a read-only error, whichever frontend calls it.

`<tyr-field name="key">SW-ARCH-4</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`

`<tyr-item id="89ca6405-c79f-4dd0-8696-cd188ba604cf" type="sw-req" status="implemented">`

### Operation schemas

The registry shall give a JSON Schema (draft 2020-12) of each operation's arguments and result, and `tyr schema [OPERATION]` shall print them with the API version.

`<tyr-field name="key">SW-ARCH-5</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`

`<tyr-item id="282b3a55-8604-4b5d-ac10-b637776107a7" type="sw-req" status="implemented">`

### Consistent JSON results

Every operation result shall be a JSON object, identical from the CLI's `--format json` and the MCP tools; `list` shall return `{items}` and, with `full`, each item's fields, text and outgoing links.

`<tyr-field name="key">SW-ARCH-6</tyr-field>`

`<tyr-link type="refines" target="395de277-7eab-4559-88c5-5ad8f7e91057"/>`

`</tyr-item>`
