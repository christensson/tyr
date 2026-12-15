# Architecture decisions

Each file here records one decision behind tyr's design: its context, the decision, the
alternatives considered and the consequences. The "Status" line at the top of each says
whether it holds and which later decision amends or replaces it.

<!-- The list is generated: `TYR_BLESS=1 cargo test -p tyr --test cli adr_index` -->

- [0001: Core library and frontend crate](0001-core-and-frontend-crates.md)
- [0002: Typed errors](0002-typed-errors.md)
- [0003: Operations registry](0003-operations-registry.md)
- [0004: Pluggable file formats](0004-pluggable-formats.md)
- [0005: Synchronous core with immutable snapshots](0005-sync-core-with-snapshots.md)
- [0006: Suspect links](0006-suspect-links.md)
- [0007: Optional version control behind one trait](0007-optional-vcs-layer.md)
- [0008: Markdown tags in `xml tyr` code fences](0008-fenced-markdown-tags.md)
- [0009: External projects](0009-external-projects.md)
- [0010: Item ids are random UUIDs (version 4)](0010-item-ids.md)
- [0011: Coverage rules that warn](0011-coverage-that-warns.md)
- [0012: Coverage by link name, with alternatives](0012-coverage-by-link-name.md)
- [0013: One server for a project and its externals](0013-one-server-for-several-projects.md)
- [0014: Multi-valued fields](0014-multi-valued-fields.md)
- [0015: References in text](0015-references-in-text.md)
- [0016: Link text, and links written by key](0016-link-text.md)
- [0017: File mode for the MCP server](0017-mcp-file-mode.md)
- [0018: Keys written as plain text](0018-plain-keys.md)
- [0019: Moving items and sections](0019-move.md)
- [0020: A web UI, and a server for it and for MCP over HTTP](0020-web-ui.md)
- [0021: Our own Markdown viewer and editor](0021-own-editor.md)
- [0022: Concurrent writes: a lock per operation, expected hashes, revisions](0022-concurrent-writes.md)
- [0023: Requests to point the user at places](0023-point-requests.md)
- [0024: Documents as items of a built-in type](0024-document-items.md)
- [0025: A Search perspective](0025-search-perspective.md)
- [0026: Derived fields](0026-derived-fields.md)
- [0027: Field values of several lines](0027-multi-line-fields.md)
- [0028: Search builder: groups, and/or, not, functions](0028-search-builder-groups.md)
- [0029: tyr-index.yaml opens a project in a sub-directory](0029-project-index.md)
- [0030: Watching: a quick look at known files, a walk for new ones](0030-watching-known-files.md)
- [0031: Autolinks](0031-autolinks.md)
- [0032: Pinned items, a personal list per user and project](0032-pinned-items.md)
- [0033: Layout for changes made by agents](0033-layout-for-agent-changes.md)
- [0034: Reference text is checked against its source](0034-reference-text-checked.md)
- [0035: Project files through one module](0035-project-files-through-one-module.md)
- [0036: Files the scan does not read](0036-files-the-scan-does-not-read.md)
- [0037: Names and values shown in plain words](0037-names-and-values-in-plain-words.md)
- [0038: What a check reads, and when it may pass](0038-what-a-check-reads.md)
- [0039: Items made from a document's text](0039-items-made-from-a-documents-text.md)
- [0040: A self-test in the binary](0040-a-self-test-in-the-binary.md)
- [0041: One report for a baseline and for a change](0041-one-report-for-a-baseline-and-a-change.md)
- [0042: Sorting list](0042-sorting-list.md)
- [0043: Releases with their validation](0043-releases-with-their-validation.md)
- [0044: Events: records of a run that annotate items](0044-events-records-of-a-run.md)

<!-- End of the generated list -->
