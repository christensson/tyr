# Software requirements: command line

`<tyr-item id="63192457-75ca-4ffd-9ff7-91138bca2a03" type="sw-req" status="implemented">`

### JSON output

Every read command shall print JSON with `--format json`.

`<tyr-field name="key">SW-CLI-1</tyr-field>`

`<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>`

`</tyr-item>`

`<tyr-item id="9eb86eac-40df-4597-9106-bfd00a214602" type="sw-req" status="implemented">`

### Tab completion

`tyr completions SHELL` shall enable completion for bash, zsh, fish, PowerShell and elvish, with item types, link types allowed from the given item, field names and values, and item keys and ids taken from the current project.

`<tyr-field name="key">SW-CLI-2</tyr-field>`

`<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>`

`</tyr-item>`

`<tyr-item id="ee4189ca-9c06-4259-a743-3780a580ef75" type="sw-req" status="implemented">`

### Paths and query on the command line

`tyr list`, `tyr stats`, `tyr check` and `tyr tui` shall take PATH arguments relative to the current directory, so that `tyr list .` lists the items below it; without PATH they shall cover the whole project. `tyr list` and `tyr tui` shall take the CEL query with `-q`/`--query`, never as a positional argument. A positional argument that does not exist but looks like a query shall fail with a message that shows the same query with `-q`. With a scope, text output shall say what it covers (`Scope …`, `ok: … in reqs/sw/`, `No items in …`).

`<tyr-field name="key">SW-CLI-3</tyr-field>`

`<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>`

`<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>`

`</tyr-item>`

