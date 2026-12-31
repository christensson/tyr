# MCP server

tyr for AI assistants: the MCP server over stdio and HTTP, its tools, its file mode and
how to add it to Claude Code.

`tyr mcp` serves tyr's commands as MCP tools over stdio, for AI assistants. The read tools
are `tyr_model`, `tyr_check`, `tyr_info`, `tyr_coverage`, `tyr_events`, `tyr_projects`,
`tyr_list`, `tyr_show`, `tyr_doc`, `tyr_trace`, `tyr_impact`, `tyr_report`, `tyr_log`,
`tyr_diff`, `tyr_pins` and `tyr_guide`. The write tools are `tyr_init`, `tyr_edit_model`,
`tyr_create`, `tyr_set`, `tyr_edit_doc`, `tyr_link`, `tyr_unlink`, `tyr_ref`,
`tyr_obsolete`, `tyr_delete`, `tyr_move`, `tyr_review` and `tyr_assign_ids`, so an assistant
writes the model, the items and the prose around them without editing a file by hand. The
tools are generated from tyr's operations registry, with the schemas `tyr schema` prints.
Two are the server's own: `tyr_guide`, the guide for assistants (below), and, in a tyr built
with the web UI, `tyr_point`, which points the user at places in the open UIs, as
`tyr point` does. With `--readonly` only the tools that change no project file are offered
(the read tools, `tyr_guide` and `tyr_point`) and write calls fail; a call that only reads
(`tyr_review` with `list`, `tyr_edit_model` with `check`) still runs.
A call that only reads stops when the assistant cancels it; a write is always finished.

Started in a directory without a model, the server offers `tyr_init` and the model reference
(`tyr_model` with `schema`), and `tyr_guide`; the other tools answer that there is no
project yet. With `--readonly` the server does not start there.

Where a model is there but cannot be read (a typo, or a project it takes definitions from that
is not on this machine), the server starts too, and its instructions and its first line give
the reason: the assistant repairs the model with `tyr_edit_model`, or asks you where the
missing project is, and does not start a new one. `tyr_init` refuses to write over a model.

The server stays with the project it opened. When that folder goes (a delete, or a `git switch`
to a branch without it), each tool answers that it is gone, and none reads or writes a project
in a folder above; the tools answer again once it is back.

**Long answers.** An answer holds at most 40 kB, since a client cuts a longer one off.

- `tyr_doc {file}` gives a longer document in parts. Each ends with the lines it holds and the
  `from_line` of the next (`next_line` in the data); the first also lists the document's
  headings with their lines, at most 100, to go straight to a chapter. A part is of the file
  as it is when it is read: an edit meanwhile moves the lines.
- Of another tool that reads, the text comes alone when only the data is too long: its first
  line says so, and how to ask for less. The text has the verdict and the counts, and lacks
  what only the data has, such as fields, links and hashes; `tyr_list` with `full`, whose texts
  are in the data only, is refused instead.
- When the text is too long as well, the call is refused with the size and what narrows that
  very tool: `limit` for a list, `summary` for a check.
- A write always answers in full.

A mistaken argument is named with what it takes (`` `depth`: expected a number, got "x" ``),
and one that another tool has with that tool. Where a list of texts is expected, one text will
do. `tyr_set` with `check: true` shows what a new title or text would change, and what
`tyr_check` would then report, without writing it.

Hints in messages name tools
rather than commands (`tyr_assign_ids`, not `tyr check --fix`); one for another directory
names the tool on a server started there (`tyr_check` on `tyr -C sw/reqs mcp`).

The server's instructions tell an assistant the order of work and how to keep answers
small. The longer guide, on choosing item types and fields, phrasing requirements and
coverage queries, is a skill: copy `skills/tyr-requirements` into a project's
`.claude/skills/` for Claude Code. An assistant without the skill reads it with
`tyr_guide`: without arguments the introduction and a list of its sections, with `section`
one section by its title, or `all` for the whole. The server also offers it
to you as the prompt `tyr-guide`, and `tyr guide` prints the same text.

**Several projects, one server.** When the project has externals, every tool but `tyr_guide`
takes `project`, an external's id (or the id's last part), and runs in that project with its
own model ([ADR 0013](../adr/0013-one-server-for-several-projects.md)). An external is
read-only from here unless the server is started with `--write-externals`; then
`tyr_init {project}` starts a library where its location says, and the write tools change
it, but not an external the model marks `readonly: true`. No assistant starts a model or an index
over: `tyr init --force` is yours, on the command line. `tyr_list {project}` keeps its own
meaning: that project's items seen from here, so its queries see the links this project
writes into them.

**File mode.** For an assistant with its own file tools, `tyr mcp --files` recommends
editing the files instead ([ADR 0017](../adr/0017-mcp-file-mode.md)): its text answers give
each item of the project as `file:line-end`, the lines of its tags, relative to the project
root the instructions name, and they say so, with the `line` and `end_line` that say the same
in the data, and to edit those lines, then call `tyr_assign_ids`
(new ids, links and references written by key, the text tyr writes; it answers with what it
fixed and the check's counts) and `tyr_check`, which lists every finding. The
tools stay offered; `tyr_review` still confirms links, `tyr_edit_model` writes the model.
The guide's section "Editing files by hand" describes the format. Every item in JSON answers
carries `end_line`, in every mode.

`tyr_review` with `to` and `expected`, the `hash` `tyr_show` gave that item, confirms a link only
for the text the assistant read: changed since, nothing is marked
([Reviewing](review-and-history.md#reviewing)). With `group`, an ID from `list`, it confirms links with
the same small change together, only as they were listed
([Many links at once](review-and-history.md#many-links-at-once)). It marks only links that the call
names: the links of one item, those of several to one `to`, or a group. A path, `.`, a `query`, or
several items without `to` is refused, in an external project too, since it would confirm links
nobody read. You can still run `tyr review .` yourself.

Every call rescans the project; write tools refuse paths outside the project root. A failed
call is a tool error whose structured content is
`{"error": {"kind": "not-found", "message": "..."}}`.

For Claude Code:

```sh
claude mcp add tyr -- tyr -C /path/to/project mcp
claude mcp add tyr-ro -- tyr -C /path/to/project mcp --readonly
claude mcp add tyr -- tyr -C /path/to/product mcp --write-externals   # and its libraries
claude mcp add tyr -- tyr -C /path/to/project mcp --files             # edit files, tyr checks
```

**MCP over HTTP.** `tyr mcp --port N` serves the same tools over Streamable HTTP at
`http://127.0.0.1:N/mcp` (`--port 0` takes a free port), with every flag above, for an
assistant the client does not start itself. Clients send a bearer token: `--token`, else
`$TYR_MCP_TOKEN`, else one tyr keeps per project in your runtime directory, so a client's
setting survives restarts. It prints a ready line:

```sh
claude mcp add --transport http tyr http://127.0.0.1:7979/mcp --header "Authorization: Bearer …"
```

It listens on loopback only, unless `--host ADDR` and `--allowed-host HOST` name another
address and the name clients use; the line above then names that address (for `0.0.0.0`
loopback's, which works on the same computer). `tyr webui --mcp` serves the same endpoint beside the web
UI, so you watch and review what the agent writes as it writes it; `--mcp-readonly` keeps
the agent to reading while you edit, `--readonly` keeps both to reading, `--mcp-files` gives it file mode. `tyr tui --mcp` does
the same beside the terminal UI: what the agent writes shows at once, named as the agent's
in the activity (`A`), its requests to look at something wait under `!`, and `P` shows the
address and the token (use `--port N` to keep the address the same between runs).

Over HTTP the server keeps the project read: a tool that reads answers from what it holds,
after a look at the files known to hold tags and those the file watcher just reported (so an
edit made a moment before is seen; with `TYR_WATCH=poll`, a file's first tag only at the
next walk), instead of reading the whole project as `tyr mcp` on stdio does for every call,
and a write reads only what changed and shows in every open UI at once as the agent's.
