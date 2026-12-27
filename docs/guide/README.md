# User guide

The manual of tyr. Start with the [Quick start](../../README.md#quick-start) in README,
which also says what tyr is and how to install it; the chapters follow the order of a
working day, from writing items to reviewing and sharing them.

## Everyday tasks

| To… | Command | Read |
|---|---|---|
| start a project whose check passes | `tyr init`, `tyr create` | [Quick start](../../README.md#quick-start) |
| say which items, fields and links there may be | `tyr model` | [The model](model.md) |
| add a requirement | `tyr create` | [Where a new item goes](items.md#where-a-new-item-goes) |
| link a test to a requirement | `tyr create test FILE -l REQ`, `tyr link TEST REQ` | [Linking a test](items.md#linking-a-test-to-a-requirement) |
| make items of a document that exists | `tyr create --prose` | [Items of an existing document](items.md#items-of-an-existing-document) |
| find items | `tyr list` | [Queries](commands.md#queries) |
| change an item's key | `tyr set ITEM key=NEW` | [Changing a key](items.md#changing-a-key) |
| rename an item type, a field or a value | `tyr model --from` | [Renaming](model.md#renaming-a-type-a-field-or-a-value) |
| review a link whose target changed | `tyr review` | [Reviewed links](review-and-history.md#reviewed-links) |
| see what a planned change would reach | `tyr trace ITEM --down` | [Commands](commands.md#commands) |
| see what a change already made reaches | `tyr impact` | [Version control](review-and-history.md#version-control) |
| see test results per requirement | `tyr events` | [Events](events.md) |
| stop a merge that breaks the rules | `tyr check --strict` | [CI checks](../ci-check-setup.md) |
| use another project's requirements | `tyr projects` | [Several projects](several-projects.md) |
| let an assistant work with tyr | `tyr mcp` | [MCP server](mcp-server.md) |

## Chapters

1. [Items](items.md): requirements and tests as items in Markdown and source comments, an
   existing document turned into items, references, lists, queries and tables.
2. [The model: `tyr-model.yaml`](model.md): item types, fields, links, coverage rules,
   file types, layouts, documents, autolinks and templates.
3. [Commands](commands.md): every command and flag, paths, global options, JSON and the
   query language.
4. [Review and history](review-and-history.md): reviewed and suspect links, impact, log
   and diff with git, evidence reports.
5. [Events](events.md): what a run says of the items, such as test results: the tags a
   run writes, each requirement's status, events in a baseline report.
6. [Several projects](several-projects.md): linking into other tyr projects, in the same
   repository or another, with worktrees and several agents; definitions taken from them.
7. [Product lines](product-lines.md): one configurable product, several projects, each
   stating its part of it and judged on the product's results for that part.
8. [Terminal UI](terminal-ui.md): `tyr tui`, its perspectives and keys.
9. [Web UI](web-ui.md): `tyr webui`, its perspectives, editing, reviewing and keys.
10. [MCP server](mcp-server.md): tyr for AI assistants, over stdio or HTTP.
11. [Your configuration, pins and environment](configuration.md): your editor and
    settings, pinned items, how tyr writes beside other writers, environment variables.

Reference elsewhere: the [diagnostic codes](../diagnostics.md) `tyr check` reports, the
[known issues](../known-issues.md), `tyr --help` and `tyr COMMAND --help`, `tyr schema`
(the JSON of every operation), `tyr model --schema` (the model file) and `tyr guide` (the
[guide for AI assistants](../../skills/tyr-requirements/SKILL.md)).
