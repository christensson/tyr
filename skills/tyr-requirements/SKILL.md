---
name: tyr-requirements
description: Write and maintain requirements with tyr (the tyr MCP tools or the tyr command): set up a project and its model, choose item types and fields, write stakeholder and lower-level requirements, link and trace them, split out a library such as regulations, and answer coverage questions cheaply. Use when a task creates, changes, reviews or reports on tyr items.
---

# Working with requirements in tyr

tyr keeps requirements as `<tyr-item>` nodes in Markdown (and source comments), checked
against `tyr-model.yaml`. Write through the tools where you have them (an edit is checked,
re-read and placed for you); people, and assistants without the tools, edit the files as
described in "Editing files by hand" below. The model too goes through the tools: `tyr_model {raw: true}` shows the file as written, `tyr_edit_model {replace, with}`
(or `{edits: [{replace, with}, …]}` for several) changes it and writes it only when it is valid (every problem is reported at once).
One MCP server serves a project and the projects it links into: tools take `project`
(see "A separate project" in the section "The model"). `tyr guide` prints this text, and
`tyr_guide {section}` gives one section of it (`all`: the whole).

## Order of work

1. `tyr_model`: learn the item types, fields, link types and coverage rules. Without a
   project: `tyr_init`, then change the starter with `tyr_edit_model`, with
   `tyr_model {schema: true}` as the reference. `tyr_edit_model {check: true}` validates a change without
   writing it. For requirements in a sub-directory of a repository, `tyr_init {index: "reqs"}`
   at the top writes a `tyr-index.yaml` that opens the project in `reqs/` from there (and a
   starter model in it when it has none); paths are then relative to `reqs/`, the project
   root. Where there is no model, the error names projects found below.
2. Look before writing: `tyr_list` with `count`, `group_by` or `select` (see "Cheap answers"
   and "The tools in detail"); `tyr_doc {file}` for a document's outline with its prose (any Markdown file of the
   project reads so, a README too; `all` lists them).
3. Write: `tyr_create` (several at once with `items`), `tyr_set`, `tyr_link`,
   `tyr_ref` for references in text, `tyr_edit_doc` for headings and prose between items.
   Every write answers with `findings`: what it changed in the check (a missing required
   link, a placeholder, links that turned suspect, a reference to an obsolete item, text
   out of date). Fix them as you go. `tyr_delete` refuses an item that a reference, list
   or table names; remove those with `tyr_ref {remove}` first (`force` deletes anyway and
   leaves them dangling).
4. `tyr_check` (with `strict` for wording rules; it then fails on warnings too) at the end,
   and fix what it reports: also the links that new items still need from others, which no
   write reports. A project with no item yet gets a `no-items` warning (so
   `strict` fails); `unreadable` and `unclosed-code` errors name files whose items were
   not read. For CI, on the command line, `tyr coverage --strict` and
   `tyr review --list --strict` are gates too: they exit 1 unless every rule is met in
   full and no link waits for review (the tools give the same numbers, not an exit status;
   in a model that reviews no link type, nothing waits and `tyr_review {list: true}` says
   so in `note`).

## The model

- **One type per level and discipline, a field for the rest.** A type when the items need
  other fields, other links or another place in the trace (`stk_req`, `sys_req`, `mech_req`,
  `sw_req`, `test`). A field when only a property differs (`stakeholder: customer|company`,
  `priority`, `market`). Many types that share every field are a field in disguise.
- **Several values**: `multiple: true` on an enum, pattern or string field when an item can
  have more than one (`market: eu, uk`); not a combined value such as `eu_uk`. Change it with
  `tyr_set {fields: ["market+=us"]}` or `["market-=eu"]`, without sending the others. In
  queries it is a list: `"uk" in market`, never `market == "uk"`. A query naming a field,
  enum value, item type or link type the project lacks is refused, and so is a value of
  another kind (`slot == "2"` of an int): use the value, not its label.
- **Keys**: a unique `pattern` field named `key`, such as `STK-\d+` or `SW-[A-Z]+-\d+`.
  Write `key=SW-BRK-#` and tyr takes the next free number; a required
  key with a fixed prefix (`STK-\d+`) may be left out. The name `key` makes it the item's
  name everywhere (references, tables, `select: ["key"]`); an item without one goes by its
  short id. Give the field `required: true` unless items may go without; where they may,
  `tyr_create` writes a key only when you give one, and `no_key` in its answer says how to
  add it (`tyr_set {item, fields: {key: "SW-BRK-#"}}`).
- **Rationale and source** as fields, not prose, when you will want to list them. A
  rationale of several lines, with a list or emphasis, is a `type: markdown` field (`text`
  for plain lines): give it with line breaks (`\n`) in `tyr_set {fields: […]}`, and no
  heading inside it.
- **Derived fields** are computed, never written: `derive: 'BRK-{doc.domain}-{pad(sequence, 3)}'`
  or `derive: '{weight * 2 + margin}'` in the model. Set the fields they read (here
  `sequence`, or the document's `domain`), never the derived one; queries, `select` and
  layouts read it like any field. Use one for a key made of other values instead of
  writing that key by hand.
- **Mentions of other tools' items** (a bug `BUG-42`, a wiki page) stay plain text in the
  item; the model's `autolinks:` (a regex and an `https://…/$1` url) shows them as links
  where tyr renders text. Give a rule a specific prefix, never a generic `[A-Z]+-\d+`, and
  write keys of this project's items as references, not as autolinks.
- **Names people read**: name fields and enum values as identifiers (`latency_ms`,
  `in_review`); tyr's views show them as words ("Latency ms"; values too with the model's
  `display: {values: sentence}`), with `label:` or `labels:` for exact text. Tools, queries
  and `tyr_set` always take the names as written, never the words shown.
- **Rules of one name**: several link rules may share a name (`refines` from each level
  to the one above). What may be linked is their union, and a coverage requirement counts
  a link of its name under any of them. Put the requirement on the rule whose items need
  the link (its `to` for `require_incoming`, its `from` for `require_outgoing`). Rules of
  one name must agree on `review` (a link's fingerprint goes by its name); tyr refuses the
  model otherwise.
- **Regulations: a type, a field or a link?** Put the regulations and their clauses in a
  library project (`regulation` and `reg_req` types). Your own requirement that answers a
  clause links to it (`complies_with`), and its `source` field names the stakeholder.
  A `regulatory: true` field instead loses the trace to the clause.
- **Coverage**: `require_incoming` on a link rule says every target needs such a link.
  While a level is still unwritten use `warn`, not `false`: `tyr_coverage` keeps counting it
  and `check` passes. Switch to `true` when the level is done. When either of two links
  will do, list them: `require_outgoing: {any_of: [satisfies, complies_with], severity:
  warn}`. On a library's type (`to: 'regs:obligation'`, `require_incoming: warn`), an
  obligation added to the library and taken on by nothing is reported by `check`.
  Items that need no such link, such as requirements verified by a review, are named with a
  reason: `require_incoming: {severity: warn, except: [{items: 'verified_by == "review"',
  reason: Verified by a review.}]}`. Name the values that need none (`==`, not `!=`), so
  that a missing or new value stays a gap. `coverage` counts them apart (`not_needed`).
  `severity: off` with `except` requires nothing and only `tyr_events` reads it. Ask the
  user before excepting anything: it is their claim.
- **A known gap is a person's decision** (a link or required field that old items still lack
  when a rule is new, in `tyr-known-gaps.yaml`): propose it with its reason and the command,
  `tyr known-gaps --add --rule LINKTYPE --reason TEXT`; don't write the file yourself. Never
  tell the user that a known gap is covered or closed.
  In a project whose types others take, links written in those it lists under `externals`
  count too (`covered_from`); one not available is named (`may_be_in`) where items here lack a link.
- **A separate project** for what has its own owner and life: regulations, standards, a
  customer's specification, a platform shared by products. Give it an `id`, list it under
  `externals` with a `path`, and link to it as `<id>:<type>` in a rule's `to`.
  `tyr_list {project}` reads its items as seen from here. Every other tool but
  `tyr_guide` takes `project` too and runs in that project with its own model: `tyr_init {project}` starts it (never over a model that is there: only a person does that),
  `tyr_create {project, ...}` writes into it, when the server was started with
  `--write-externals` (on the command line: `tyr --project ID ...`). An entry with
  `readonly: true` is maintained elsewhere: nothing writes it from here.
  To check items and runs the same way as that project, take its field types, item types,
  link types, event sources and event types instead of copying them: `uses: {items: [test],
  links: [verifies]}` on the external, or `from: ID` on an event type (which may add `out_of_scope` rules) or an item
  type (which gives its own `files`, `paths` and `template`, may add fields, and may give
  the key's type, for a prefix of its own). In a taken link rule an item type taken too is
  this project's own, another one the other project's; more rules are written here under the
  same name, never with `from: ID`. A taken event type judges this project's tests when
  their type is taken too, else the other project's. They are read from its model each time; it must
  then be found (`tyr projects add --local ID PATH`).
- **Results of a run** (test results, review decisions, analysis findings) are events,
  not items: `event_sources:` types the run (commit with `role: commit`, environment),
  `events:` the results (`targets` the item types, `fields`, and an `outcome` with the
  field, the values that `pass` and `fail`, and the links it goes `through`, such as
  `verifies`). Only fields with `with_results: true` stand beside a result (the day, the
  measured value; not who tested). The run writes `<tyr-event target="FULL ID" status="passed"/>` into its own
  logs or XML; never add result items or fields such as `test_passed` to the project.
  One pass is enough unless the source type names what makes runs different
  (`expect_each: [machine]`, enum or bool fields): a result is then needed from each.
  A run that covers part of the project by design (one system, variant or rig) gets
  `out_of_scope` rules on the event type (`items` a query, `sources` over the run's
  fields, a `reason`), never a filter: a rule on tests also excuses the requirements only
  they verify; a rule for requirements names their type. An item without a value for a
  field the query needs stays in scope (`!has(fields.NAME)` asks for those).
- **A configurable product and the projects that use it** (product lines): in the
  product, a multiple enum field of features (`needs`) on items and documents says where
  a requirement applies (unset: everywhere). Each project lists the product under
  `externals` and states its part in an item of a type marked `selection: true`: a
  `<tyr-table>` with one `<tyr-query project="…">` per product document and the
  project's features (`(needs + doc.needs).all(f, f in ["heated_nozzle"])`), never a
  link per product requirement. Its event type targets the product's tests, `through:
  [PRODUCT:verifies]`, with the rule `items: 'type == "prd_req" &&
  !selected("platform_scope")'` and its reason. `stale-selection` and
  `link-outside-selection` say when the product or the project's links moved away from
  the selection; `invalid-query` and `unknown-key` that a query of it can't be read or names
  what is gone: mend the query, never the rows; `no-selection` that none is in force.
  A link that leaves the selection on purpose (an order that `replaces` a product requirement)
  has `outside_selection: true` at its rule in the model: the user's decision, not yours.

## Writing a requirement

- One need per item, stated as a testable "shall" sentence, with an acceptance criterion
  (a number and how it is measured) and a rationale. Both go in the item's text, as
  their own sentences or paragraphs, unless the model has a field for them.
- The model can hold these rules per item type, checked by `tyr_check {strict: true}`:
  `required_words: [shall]`, `forbidden_words: [easily, quickly, as appropriate]`,
  `required_paragraphs: ["Acceptance:"]` (a paragraph or list item starting so) and
  `one_requirement: true` (one sentence with a required word; the required paragraphs,
  and a list right after one ending in `:`, left out). `tyr_model` shows them per type;
  without any, `tyr_check {strict: true}` checks only titles and its `notes` say so.
- `line_width` (model-wide, or per file type) wraps the opening tags' attributes and
  fits tables in source comments; tyr never rewraps your prose.
- Name the source: a stakeholder, a clause, an interview. Mark what you could not confirm
  ("clause number to verify"), never invent precision.
- Title: a few words naming the need, not the solution.
- Change text with `tyr_set {item, replace, with}` (a word or a sentence), or
  `{title}`; with `check: true` it only says what would change and what `tyr_check` would then
  report. The same fields for many items: `tyr_set {items: [...]}` or `{query}` with
  `fields`, all or nothing; call it with `check: true` first, tell the user what would
  change and how many links would turn suspect, then without. `tyr_link` likewise takes several
  `from` (or a `query`) and `to`; several links wait for a review: read both items of each, then
  confirm it. To give links another target, such as the tests of a
  requirement that was replaced, use `tyr_link {from, to, instead_of: OLD}`, never `tyr_unlink`
  and `tyr_link`: that would record the new target as reviewed, unread. Then read both items of
  each and review it. Retire released items with `tyr_obsolete`; `tyr_delete {items: [...]}` is for drafts
  nothing else links to, several in one call. It refuses an item that a tag holds: retire it, and
  use `force` only when the user asked for this item to be deleted. A test goes with its function: when you delete the
  function, delete its item too (only its comment goes, never code), and look at `links_gone` for a
  requirement with `left: 0`. Two items with one id (`duplicate-id`): delete
  one by its place, `FILE:LINE`, after asking which when the two differ and carrying over, in the
  file, what the message says only the other has; then check again, as that moves lines. After a git merge, look at `tyr_diff {base: "HEAD"}` and
  `{base: "MERGE_HEAD"}` before it is committed: values, links or items may be gone though the
  check passes, and an item may be agreed or reviewed with a text that only the other branch had; the
  `note` of `tyr_check` names them.
- Reorganize with `tyr_move {items, before|after|under|line|to}` (`line` alone: above the
  function there, in a source file; items keep ids, links and review
  fingerprints) and `tyr_edit_doc {file, move: HEADING, before|after|under, to}` for a whole
  chapter, whose headings take the level of the place while its items stay unchanged;
  never by deleting and creating again, which gives new ids and breaks links.

## Cheap answers

A full listing costs about 1 kB per item. Ask for the shape of the answer instead:

| Question | Call |
|---|---|
| How many musts per stakeholder? | `tyr_list {query: 'type == "stk_req"', group_by: ["stakeholder", "priority"]}` |
| Which requirements have no test? | `tyr_list {query: 'type == "sw_req" && !linked_from("verifies")', select: ["key", "title"]}` |
| Which regulation clauses does nothing take on? | `tyr_list {project: "acme/regs", query: '!linked_from("complies_with")', select: ["key"]}` |
| What takes on this clause, and what links to these items? | `tyr_list {query: 'related("REG-EU-4")', select: ["key"]}`; `select: ["key", "linked_from"]` |
| Is anything left? | `tyr_list {query: …, count: true}` |
| How many requirements per market? (`market` multiple) | `tyr_list {group_by: ["market"]}`: an item counts once per value (`groups_overlap`) |
| Which items have these words in the title, key, text or a text field? | `tyr_list {search: "brake pedal", select: ["key", "title"]}` |
| The next page of a long answer | `tyr_list {query: …, select: […], offset: 200, limit: 200}` |
| The largest values first | `tyr_list {sort: ["-priority", "key"], select: ["key", "priority"], limit: 20}`: `-NAME` descending, an enum in the model's order, items without the value last |
| Which items mention trailers? | `tyr_list {query: 'text.matches("(?i)trailer")', select: ["key", "title"]}` |
| One item in full, with its links | `tyr_show {item}` |
| What would a change of this item reach? | `tyr_trace {item, down: true}`; then search the texts for the number or word that changes. `tyr_impact` follows changes already made |
| Coverage per rule | `tyr_coverage {summary: true}` (numbers only); `rules`, `types` narrow it |
| Which items lack a link? | `tyr_coverage {rules: ["verifies"]}` |
| How far are we? | `tyr_info`: how many items are decided (`progress`: by the values the model calls `done`), linked (`coverage`), to review and to repair; with `events: ["build/*.log"]` also what that run says. No errors is not finished |
| What does the project hold? | `tyr_info`: documents, items, links, references, externals in numbers |
| What does check report, in short? | `tyr_check {summary: true}` (counts per code and link rule, three examples and up to 20 keys) |

`matches` takes a regex over the text, so one call finds several words:
`text.matches("(?i)brake|trailer")`.

Create related items in one `tyr_create {type, file, items: [...]}` call: later items may
link to earlier ones by key, and keys count up in order. A requirement beside one with the same
parent and values: `tyr_create {like: "SW-1", title, text}`. Read what its answer says was taken
and what not; its links need a review, and it has no test until you link one. A requirement that
says two things: the same with `prose`, the piece to take out of SW-1 as it is written there.
Then read each test that links to SW-1: it stays, moves
(`tyr_link {from: ["T-1"], to: "SW-9", instead_of: "SW-1"}`) or links to both; never move them
all unread. SW-1's own links lose their review: remove one that only SW-9 needs now. Read a whole document, prose and
item text in order (and each item's id and layout values, `placed`), with `tyr_doc {file, item_text: true}`.
A long one comes in parts: go on with the same call and `from_line`, which each part names
(`next_line`); the first lists the headings with their lines. When an answer says that it is
the text alone, its data was too long and left out: ask for less where you need hashes,
fields or links.

## The tools in detail

The tool descriptions are short; what they leave out is here.

- **Queries** (`tyr_list {query}`, `<tyr-query>`): CEL over each item's `id`, `type`, `key`
  (else the short id), `title`, `text` (as read; `data`: as written, with tags), `file`, `line`, `obsolete`, `fields` (a map),
  `links` (`{type, target}`), `doc` (its document: `key`, `name`, `dir`, `title`, its
  fields as `doc.owner`) and each field by name. A multiple field is a list (`"uk" in
  market`, `size(market) > 1`; unset: `[]`, and `has(fields.market)` is false); the links of a type are counted by
  `size(links.filter(l, l.type == "verifies"))`. Functions: `reaches(item[, link])`,
  `reached_by(item[, link])`, `related(item)` (a direct link either way), `links_to(link)`,
  `linked_from(link)` (from an item not obsolete), `selected("TYPE")` (in the selection of an
  item of a type marked `selection: true` in this project's model: the items its lists and
  tables name).
  Obsolete items are left out unless the query uses `obsolete`. `type: ["tyr-doc"]`
  lists the documents, by `key` (the path), `name`, `dir`, `title` and their fields.
- **`select`** takes `key`, `id`, `short_id`, `type`, `title`, `file`, `line`, `end_line`,
  `text`, `obsolete`, `hash` (what writes take as `expected`), `links` (`type KEY`),
  `link_ids` (`type ID`, `PROJECT:ID` in another project), `linked_from` (`KEY type`),
  `laid` (the values the document's layout places), `tyr-found-in` (with `search`: the
  fields that alone hold a word) and field names.
- **Fields** in `tyr_create` and `tyr_set`: an object or `name=value` strings; a multiple
  field takes a list or `name=a,b`, and in `set` `name+=c` / `name-=a`. A value ending in
  `#` (`key: SW-BRK-#`) takes the next free number; a required key with a fixed prefix
  may be left out. An empty value removes a field (not a required one). `id`, `type` and `obsolete` are not
  fields. `tyr_set {item: PATH, fields}` sets a document's own fields (`documents:` in the
  model). Values are checked before anything is written. A new key is written in every
  `<tyr-ref>`, list and table that shows the old one; `names` in the answer lists what is
  left to you (plain words, queries, the model, other projects).
- **Text**: `tyr_set {replace, with}` needs a piece that occurs once in the item; in a
  source comment a line break needs no comment marker. `text` replaces the whole text, a
  Markdown heading kept unless the new text starts with one.
- **New documents**: `tyr_create {file, doc_title, intro, heading, items}` writes a whole
  document in one call; `tyr_edit_doc {add}` adds prose to it later.
- **References** (`tyr_ref`): without `list` or `table`, the target's key (or `mention`),
  standing once in the text as a word of its own, becomes the reference; `all` without `to`
  does it for every key typed in an item, or in a file and its items, and reviewed links stay
  reviewed (`check`: only look). A new list or
  table in a document goes at its end, or `before`/`after` an item or heading.
  `remove` with `to` takes those references out (a mention keeps its text, a list entry
  goes, an emptied list goes whole; a `to` no item has, by the id the reference writes,
  for a `dangling-ref`); with `line` (each list's line in `tyr_doc {file}`)
  only in that list, or alone the whole list or table.
- **`expected`**: every write takes the item's `hash` as last read and is refused with a
  conflict if the item changed since; give it when someone else may write meanwhile.
  `tyr_create` with a code `line` takes that line as you read it.
- **History**: `tyr_log` reads `depth` commits (default 1000, `"all"`) and lists `limit`
  (default 20); `next` in the answer continues it. `tyr_impact` leaves out changes only to
  fields marked `suspect: false`, and lists an item whose links were only reviewed as
  `reviewed`; an affected item has `review: suspect` while its link waits for a review and
  `reviewed: true` once it had one, and `also_changed` counts those that changed themselves. `refers` names the items and
  document lines whose text refers to a modified item: read them too, no link makes them suspect. `tyr_review {list: true}` gives a suspect link's
  `reviewed_version`: `tyr_diff {item: target, base: that commit}` shows what changed;
  `history: false` means the target's project has no version control to compare in.
- **`tyr_report`**: a baseline's evidence (verdicts, items with hashes, trace matrices,
  what is open), or with `base` a change's (word diffs, findings and gaps introduced and
  closed, links made suspect, reviews done): call it with `summary` first, then
  `sections` and `limit`.
- **`tyr_events {paths}`** reads a run's files (never scanned) and gives, per event type,
  each target's outcome and each item's status through the outcome's links: `pass` only
  when every target linking to it passed; `partly`, `none`, `not_concluded`, `fail` and
  `no_link` otherwise, `no_link_needed` where the link's rules except the item, or `out_of_scope` where a model rule excuses a missing result
  (each rule shown with its reason). A requirement whose test has no event is not passed, and
  `missing_in` names the expected runs (`runs`) without a result;
  `summary` lists only what does not pass. `query` lists only the items it matches (one
  safety level) and their targets, in any project judged: `ok` and `counts` stay the whole
  run's, so tell the user what is not shown. `group_by: ["safety"]` counts the statuses per
  value instead (an item with two values in both rows), also in `tyr_report {events}`,
  which adds the events to a baseline.
- **`tyr_move`** keeps ids and fingerprints; into or out of a source file the item is
  written again in its comment style. It is refused where the model does not allow the
  type, when the item shares a line with other text, code or another's tags, and when it
  would not read the same where it lands. Code is never taken along: a refusal names the
  line, so edit the comment there first.
- **`no-test-function`** (for item types marked `test_function: true`): an item in source
  code stands at no test any more. Look for the test first: moved, give the item its place
  with `tyr_move {items, line}`; deleted, `tyr_delete` its item too, and look at what
  `tyr_check` then says of the requirement. Never point the item at another test to end the warning.
  A test below `#if 0` counts as gone. A requirement whose only test is gone fails `tyr coverage --strict`
  and stays a known gap. tyr writes no code: write the test function first, then its item.
- **`broken-link`** (with `broken_links: warn` in the model): an ordinary link in a document with
  items names a file or heading that is not there. The message has the call that changes it; look
  which heading was meant (`tyr_doc {file}` shows them) before you take the one it guesses.
  Markdown files without items are not looked at.
- **`tyr_assign_ids`** also writes links' target keys as their text (`link_text: true`),
  keys typed as plain text as references (`plain_keys: fix`), self-closing tags in
  documentation comments paired, and a reviewed link's fingerprint of an older form
  (`old-fingerprint`) that still matches in the current form. It answers with what it fixed
  and the check's counts per code; `tyr_check` lists the findings.

## Changes and review

Link types with `review: true` record their target's fingerprint. When the target's text
or fields change, `tyr_check` reports the link as suspect. Read both items, adjust the
source if needed, then confirm with `tyr_review {items: [source], to: target}`. Only links you name are confirmed: a path, `.`,
a `query`, or several items without `to` is refused. Give
`expected` too, the target's `hash` from `tyr_show`, so that a text changed since you read it
is not confirmed. `tyr_review {items, to, undo: true}` takes back a review made too soon: the link
waits again, with the mark it had before. The list puts links with only the same small change (a renamed value, a key,
line breaks) in `groups`; confirm one with `tyr_review {group: ID}` only when the user agrees
that the change means nothing new. Asked when a link was reviewed, use `tyr_review {list: true, all: true}`,
narrowed by `items` or `to`: `reviewed_in` names the commit that recorded each review, not who judged, and in `changed_since`
what of the link's own item changed after it: the review stands, but say so to the user. Never remove a link only to end a finding: its target may be missing because
an item was lost, a merge is not finished or another project's copy is old (`tyr_projects`), so
ask the user when a target is missing. A link
another project writes to an item here is reviewed in that project: `tyr_review {list:
true}` counts them in `elsewhere`, by project (`project`), with the command that lists them there
(`command`). Turning
`review: true` on for a link type that has links makes each of them `unreviewed`
(`tyr_edit_model`'s hint says how many): tell the user, who may confirm them all unread, once, by
running `tyr review .` in a terminal; you can't. Taking it away settles no review: the hint says how
many links were waiting; never do it to end findings. When
importing from another tool, create a link it marks as needing a review with
`tyr_link {from, to, unreviewed: true}`: it then waits for a review as unreviewed.
An answer with `still` says that an item is decided as before with another text: tell the user, who
decides whether the yes holds, and set no status back unasked. What was agreed at a version and
changed since: `tyr_report {base: "m2", sections: ["verdict", "changed"]}`.
`tyr_impact` also says which files with items or events changed outside of items (`outside`): read
those too. `model_changed` says that the model did: a rule may judge every item otherwise now. It doesn't mention changes in files without any, such as code: `git status` and `git diff` show them. It shows what a change reaches, also in the projects that use this one, when this
model lists them under `externals` (`reaches` counts their items by project); a library that
does not list its users cannot see them: run impact and check in the project that links to
it. Impact there counts the library's changes too (for a `base` or `head`, only when both
share a repository; `project` compares it in its own).
A write into the library from that project (`project`) names that project's links it made suspect,
or left pointing to an obsolete or deleted item, in its `findings`.
`tyr_log` lists the commits that changed items, looking back `depth` commits of the history
(default 1000). In a long history it may stop early with `next`: to read on, call it again
with the same arguments and that `next`; `{depth: "all"}` reads to the beginning at once.

When the user follows your work in the web UI (`tyr webui`) or the terminal UI
(`tyr tui --mcp`; every one open gets the request), point them once, at the end of a
piece of work, at what needs their eyes: `tyr_point {message, targets}`. The message (Markdown) says what you did and why to look;
`targets` lists the places in the order to visit them, each with a `note`:
`{kind: "item", item}`, `{kind: "document", file, line}`, `{kind: "link", item, link_type,
target}` (a suspect link to review; `link_type` only where several join the two), `{kind: "change", item}` (its diff),
`{kind: "problems", file}` or `{kind: "perspective", perspective}`. One place alone:
`{item, message}`. The user decides whether and when to look; do not wait for it, poll or
point again. When you come back to the work, `tyr_point {status: id}` says what they did;
`{withdraw: id}` takes back a request that no longer holds. Do not start those UIs
yourself: the user opens them, and the terminal UI refuses to start without a terminal.

The user's pinned items (`tyr_pins`) are the items and documents they keep at hand, in
their order: a hint of what they work on. One list holds the opened project's and its
external projects' pins, the same whichever `project` you name. The list is theirs, not
the project's; no tool changes it. To suggest items for it, point at them; the user pins what they keep.

## Documents

A document is a Markdown file: a `#` title, an introduction, `##` sections, the items
under them. Write a new one in one call:
`tyr_create {type, file, doc_title, intro, items: [{title, heading: "Comfort", …}, {title, …}]}`
writes the title, the introduction, each `heading` before its item, and the items in order.
An item's `text` may start with its title as a heading one level below its section's
(`heading: "### Brakes"`, `text: "#### Hold\n\nThe tractor shall …"`); the level is kept.
`{after|before: KEY}` places next to an item, its title at that item's level; in a source
file both write into KEY's comment, about KEY's code. `{file, under: HEADING}` (also of
`tyr_move`) places last in the text of a heading that is there, before its first
subheading, the title one level below it; `first: true` right below the heading, above its
introduction (which a plain Markdown viewer then shows as part of the item); `line` picks
one of several equal headings. `place` in the answer says where the item went, with a
`note` when its title's level is not that of the item beside it. For a new test, write the function first, then
`tyr_create {type, file, line}` with the line of its `fn` or `def`: the item goes above
it (and above its `#[test]` or decorators, in C and C++ the first line of the whole
declaration, after its doc comment); `code_below` in the
answer names the code it is above, and a `note` the macro right above it that may be a part of
that code: look, and move the item above the macro if so; several in one call with `items`, every `line` as in the
file before the call. To refer to another item in text, write its
key and run `tyr_ref {from, to: [KEY]}`: the mention becomes a `<tyr-ref>` with its id and
a link (`show: "key-title"` adds the title); `list: true` lists the items in a `<tyr-list>`
instead, which documents show as blocks; a new list or table for a document (`from` a
file) goes at its end, or `before`/`after` an item or a heading (after a heading: at the
end of its section). `remove: true` takes references out again: with `to`, those naming
the items (a mention keeps its text, a list entry goes, a list left empty too), with
`line` too only from the list or table on that line; with `line` alone, that list or
table, whole (`tyr_doc {file}` gives its line). A list can also hold
`<tyr-query q='type == "sw_req" && asil == "D"' sort="key"/>`: its items are those the
query finds now. A table shows chosen columns of the items its references name and its
queries find, one row each:

```
<tyr-table columns="key, title, asil">
<tyr-query q='type == "sw_req"' sort="key"/>
</tyr-table>
```

Columns are the names `select` takes and the fields of the projects whose items it lists. Write them with
`tyr_ref {from, query, sort: "key"}` (a list) or `tyr_ref {from, query, columns: ["key",
"title"]}` (a table; `to` adds named rows, `table: true` adds to the last table). Elsewhere
in a text, a list or table is written as its tags with `tyr_set {item, replace, with}` or
`tyr_edit_doc`, and `tyr_assign_ids` writes its content. tyr writes
what they find into the file (a pipe table in Markdown, plain ASCII in a source comment,
in a text fence in a documentation comment such as `///`)
and `tyr_assign_ids` keeps it up to date, unless `write_results: false` (model-wide or per
file type) keeps it out (the rows of a selection item are always written). Never write between their tags yourself. In a documentation
comment (`///`, `/**`) tyr writes empty tags paired (`<tyr-link …></tyr-link>`), which
rustdoc accepts; write them so too, or let `tyr_assign_ids` do it. For the prose afterwards,
`tyr_edit_doc {file, edits: [{replace, with}, {add, after: KEY}, …]}` makes several changes
in one call, all or nothing.

Documents have fields of their own when the model declares them under `documents:` (an
owner, a status): `tyr_set {item: "requirements/brakes.md", fields: ["owner=ana"]}` writes
them into the document's `<tyr-doc>` tag. `tyr_list {type: ["tyr-doc"], select: ["key",
"owner"]}` lists documents; a query of items reads the document as `doc`
(`doc.owner == "ana"`). Documents are not link targets. `tyr_log`, `tyr_diff` and `tyr_impact`
list a document whose own fields changed as type `tyr-doc`; it makes no link suspect.

### Bringing in an existing document

A specification that exists already (a customer's document converted to Markdown, a
design document) becomes items where its text stands, its wording unchanged:

1. Read it: `tyr_doc {file}` gives its prose in parts, each with its `line`
   and `hash`.
2. Choose the items: one requirement per item (two `shall`s in separate paragraphs are
   two items); a note, rationale or list that explains a requirement goes with it, in the
   same item; headings stay the document's structure, and a section whose heading names
   one requirement becomes one item, its heading first (the title).
3. Make them in one call, the text copied exactly from the outline, whole paragraphs,
   lists, list entries and tables:
   `tyr_create {type, file, expected: HASH, items: [{prose: "### Parking brake\n\nThe tractor shall …", fields: {key: "REG-#", …}, link: [...]}, …]}`.
   All are written at once, or none; keys count up down the document. `line` picks the
   place where a text stands twice; `title` adds a heading to a paragraph without one.
   Look with `check: true` first, which writes nothing: `left_out` names the text between the
   items that is in none (with and without `check`), `around` how many texts are above and
   below them. Tell the user what you leave out, or make items of it. `number` says that a text starts with another
   number than its key: when the document numbers its requirements, give those as the keys.
4. Keep the wording: change it afterwards with `tyr_set {item, replace, with}`, so that the
   review sees the change; `tyr_diff` marks each item made from the text (`prose`, with
   the words changed) and shows only those words. A traceability field (`clause`, `source`) is the project's
   choice; the document's own fields (`<tyr-doc>`) describe the source.

## Editing files by hand

The command line has the same operations (`tyr create`, `tyr set`, `tyr link`, `tyr ref`,
`tyr --help`). Editing a file directly, write in a Markdown file:

````
```xml tyr
<tyr-item type="sw_req" status="draft">
```

### Pedal to actuator latency

The controller shall command the actuator within 10 ms of a pedal press.

```xml tyr
<tyr-field name="key">SW-BRK-1</tyr-field>
<tyr-link type="refines" target="SYS-BRK-1"/>
</tyr-item>
```
````

- Tags go in `xml tyr` fenced blocks: the opening tag in one above the text, fields, links
  and the closing tag in one below it. In a source comment, write the tags on comment
  lines without a fence (`/// <tyr-item …>` … `/// </tyr-item>`), paired in `///` and `/**`
  comments: `<tyr-link …></tyr-link>`.
- Fields are attributes of `<tyr-item>` (`asil="D"`) or `<tyr-field name="…">value</tyr-field>`;
  `obsolete="true"` retires an item. The first heading (or line; in a comment the first
  sentence) is the title, as Markdown shows it: escape a character that is markup and should
  stay (`\*`); `tyr_set`'s `title` takes Markdown, so give `title_source` back, where
  `tyr_show` has it, rather than `title`. A field with `multiple: true` holds its values separated by
  commas: `market="eu, uk"`. A `markdown` field in a Markdown file stands between two tag
  blocks after the text; write it with `tyr_set` rather than by hand. A derived field is
  never written.
- `unknown-tag` in `tyr check` is a misspelt tag (`<tyr-lnik>`, `<TYR-ITEM>`), or one of a newer tyr: what it
  should say is not read. Correct the name; put a tag that is only an example in backticks
  within a line.
- `item-not-read` is an item in a code block that is not a tag block (```` ```xml ````): write
  ```` ```xml tyr ```` at both of its blocks. In a source file it is one that tyr takes for text
  of a string, opened by a quote above it (``/`/``): move the item above that quote.
- Where to edit: `tyr show KEY` (`tyr_show`) gives the item's place. An MCP server started
  with `--files` gives it as `file:line-end`, the lines from the opening to the closing
  tag; in Markdown the ```` ```xml tyr ```` fences lie just outside them. Read those lines,
  edit them, and keep the tags' order: the opening tag, the text, then fields, links and
  the closing tag. tyr reads fields and links in any order and reports none; this one is
  how it writes them.
- A new item goes in a file its type allows (the model's `files` and `paths` for it), with
  an extension the model reads: an item in any other file is ignored without a word.
  `tyr check --unscanned` names the files tyr skipped that hold a tag.
- Then run `tyr check --fix` (`tyr_assign_ids` over MCP). It gives a new item its `id`, turns a link `target` written by
  key, unique field value or short id into the target's id (adding `project="…"` for another
  project's item; not one that two items share or that is no UUID: settle that first), writes what references, lists and tables show, and with `link_text: true`
  each link's target key between its tags. Never write an id or a `reviewed="v2:sha256:…"`
  yourself: a fingerprint is written by `tyr review` after someone read both items.
- To mention an item in text, write `<tyr-ref target="SW-BRK-1"/>`; `--fix` writes its id
  and its key between the tags. With `plain_keys: fix` in the model, a key written as plain
  text is enough: `--fix` makes it a reference (`plain_keys: warn` only reports it).
- A list or a table: write the tags with references or a query and nothing between them
  but those; `--fix` writes what they show (never write that part yourself):

  ```
  <tyr-list>
  <tyr-ref target="SW-BRK-1"/>
  <tyr-ref target="SW-BRK-2"/>
  </tyr-list>

  <tyr-table columns="key, title, status">
  <tyr-query q='type == "sw_req"' sort="key"/>
  </tyr-table>
  ```

  In Markdown they stand in the prose, not in a fence: tyr writes their rows as Markdown.
- `tyr check` afterwards: its messages name the line and the command that fixes each problem.
