---
name: tyr-requirements
description: Write and maintain requirements with tyr (the tyr MCP tools or the tyr command): set up a project and its model, choose item types and fields, write stakeholder and lower-level requirements, link and trace them, split out a library such as regulations, and answer coverage questions cheaply. Use when a task creates, changes, reviews or reports on tyr items.
---

# Working with requirements in tyr

tyr keeps requirements as `<tyr-item>` nodes in Markdown (and source comments), checked
against `tyr-model.yaml`. Items and documents go through the tools, never hand edits. The
model is the exception: no tool writes `tyr-model.yaml`, you edit it as a file and check
it with `tyr_model`. An MCP server serves one project; for a second one (a library beside
it) use its own server or the command line (`tyr -C ../regs init`, `tyr -C ../regs create
…`). `tyr guide` prints this text.

## Order of work

1. `tyr_model`: learn the item types, fields, link types and coverage rules. Without a
   project: `tyr_init`, then edit `tyr-model.yaml` with `tyr_model {schema: true}` as the
   reference, and `tyr_model` again until it loads.
2. Look before writing: `tyr_list` with `count`, `group_by` or `select` (see below);
   `tyr_doc {file}` for a document's outline with its prose.
3. Write: `tyr_create` (several at once with `items`), `tyr_set`, `tyr_link`,
   `tyr_edit_doc` for headings and prose between items.
4. `tyr_check` (with `strict` for wording rules), and fix what it reports.

## The model

- **One type per level and discipline, a field for the rest.** A type when the items need
  other fields, other links or another place in the trace (`stk_req`, `sys_req`, `mech_req`,
  `sw_req`, `test`). A field when only a property differs (`stakeholder: customer|company`,
  `priority`, `market`). Many types that share every field are a field in disguise.
- **Keys**: a unique `pattern` field such as `STK-\d+` or `SW-[A-Z]+-\d+`. Write
  `key=SW-BRK-#` and tyr takes the next free number after that prefix; a key with a fixed
  prefix (`STK-\d+`) may be left out altogether.
- **Rationale and source** as fields, not prose, when you will want to list them.
- **Rules of one name**: several link rules may share a name (`refines` from each level
  to the one above). What may be linked is their union, but `require_outgoing` and
  `require_incoming` count only links that match their own rule. So give one rule per
  source type listing every allowed target in `to`, and put a coverage requirement on the
  rule whose `from` and `to` it is about.
- **Regulations: a type, a field or a link?** Put the regulations and their clauses in a
  library project (`regulation` and `reg_req` types). Your own requirement that answers a
  clause links to it (`complies_with`), and its `source` field names the stakeholder.
  A `regulatory: true` field instead loses the trace to the clause.
- **Coverage**: `require_incoming` on a link rule says every target needs such a link.
  While a level is still unwritten use `warn`, not `false`: `tyr_stats` keeps counting it
  and `check` passes. Switch to `true` when the level is done.
- **A separate project** for what has its own owner and life: regulations, standards, a
  customer's specification, a platform shared by products. Give it an `id`, list it under
  `externals` with a `path`, and link to it as `<id>:<type>` in a rule's `to`. Its items
  are read-only from here; `tyr_list {project}` reads them.

## Writing a requirement

- One need per item, stated as a testable "shall" sentence, with an acceptance criterion
  (a number and how it is measured) and a rationale.
- Name the source: a stakeholder, a clause, an interview. Mark what you could not confirm
  ("clause number to verify"), never invent precision.
- Title: a few words naming the need, not the solution.
- Change text with `tyr_set {item, replace, with}` (a word or a sentence), or
  `{title}`. Retire released items with `tyr_obsolete`; `tyr_delete` is for drafts nothing
  links to.

## Cheap answers

A full listing costs about 1 kB per item. Ask for the shape of the answer instead:

| Question | Call |
|---|---|
| How many musts per stakeholder? | `tyr_list {query: 'type == "stk_req"', group_by: ["stakeholder", "priority"]}` |
| Which requirements have no test? | `tyr_list {query: 'type == "sw_req" && !linked_from("verifies")', select: ["key", "title"]}` |
| Which regulation clauses does nothing take on? | `tyr_list {project: "acme/regs", query: '!linked_from("complies_with")', select: ["key"]}` |
| Is anything left? | `tyr_list {query: …, count: true}` |
| One item in full, with its links | `tyr_show {item}` |
| Coverage per rule | `tyr_stats` |

Create related items in one `tyr_create {type, file, items: [...]}` call: later items may
link to earlier ones by key, and keys count up in order.

## Changes and review

Link types with `review: true` record their target's fingerprint. When the target's text
or fields change, `tyr_check` reports the link as suspect. Read both items, adjust the
source if needed, then confirm with `tyr_review {items: [source], to: target}`.
`tyr_impact` shows what a change reaches. A library cannot see who uses it: run check in
the project that links to it.

## Documents

A document is a Markdown file: a `#` title, an introduction, `##` sections, the items
under them. `tyr_create {file, …}` appends, `{after|before: KEY}` places next to an item.
`tyr_edit_doc {file, add, after|before}` writes headings and prose between items,
`{replace, with}` changes prose outside items.
