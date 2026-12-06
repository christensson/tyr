# ADR 0017: File mode for the MCP server

Status: accepted (2026-12).

## Context

The MCP server's instructions say to write everything through its tools, never by hand.
An assistant that has its own file tools (Claude Code's Read and Edit) pays for that: every
change is a tool call whose arguments carry the text, and a change that a file edit makes
in one step (moving a paragraph, rewording three items in one section) takes several
calls. In the December 2026 trials the session that edited files and used the command line
(E) needed fewer turns than the one that used the MCP (D) for the same brief.

What made hand edits risky is mostly gone: `tyr check --fix` (the MCP's `tyr_assign_ids`)
gives new items their ids, turns links and references written by key into ids (ADR 0016),
and rewrites what tyr writes (reference text, lists, tables, wrapping, paired tags in
documentation comments). Only a fingerprint (ADR 0006) must come from a tool, because it
says that someone read both items.

## Decision

- **A server flag, `tyr mcp --files`.** The server's instructions then replace the "never
  by hand" sentence with the file workflow: read with the tools, edit the item's lines with
  your own file tools, then `tyr_assign_ids` and `tyr_check`; the tools remain for what
  needs tyr (`tyr_review`, `tyr_edit_model`, `tyr_create` for the next free key). Every
  tool stays offered: the flag changes what the server recommends, not what it allows.
  It conflicts with `--readonly`, which offers no `tyr_assign_ids`.
- **Ranges in answers.** Every item summary (and `create`'s result) carries `end_line` in
  JSON, in every mode. In file mode the MCP's text answers write the place of an item of
  the project as `file:line-end`, the lines of the item's tags, so an assistant reads
  exactly those lines; the instructions name the project root the paths are relative to.
  An item of another project keeps `file:line`: its files are not this project's. The
  command line's text is unchanged.
- **The guide describes the format completely** (section "Editing files by hand"), since
  in file mode it is the reference for what to write.

## Alternatives considered

- **A per-call argument** (`files: true` on every read tool). Rejected: the choice belongs
  to the client's setup, not to each call, and the instructions, which set the order of
  work, cannot vary per call. The flag pattern exists (`--readonly`, `--write-externals`).
- **Removing the write tools in file mode.** Rejected: `tyr_create` with `key: PREFIX-#`,
  `tyr_link` with review state and `tyr_set` on a field are still the shortest way for some
  changes; the assistant chooses.
- **Ranges in the command line's text too.** Rejected for now: people read `file:line` as
  a jump target in their editors and terminals; a range breaks that.

## Consequences

- An assistant with file tools can work on tyr files as a person does, with tyr as the
  checker and fixer; trial F measures it against D and E.
- `end_line` is new in every JSON item summary; consumers that compare whole objects see
  one more key.
