# ADR 0044: Events: records of a run that annotate items

Status: accepted (2026-12). Keeps ADR 0038 (a check reads only the project), ADR 0010 (ids)
and ADR 0003 (one operation, every front end); adds a classified use, U7. Extended by ADR
0045 (tyr's own tests), ADR 0046 (out of scope of a run), ADR 0050 (looking at part of a
run), ADR 0054 (outdated passes), ADR 0055 (runs a result is expected in), ADR 0059 (a run
judged at a version) and ADR 0060 (results in the UIs).

## Context

tyr shows that every requirement has a test that links to it ("covered"), not that the
test passed. ASPICE (SWE.4 to SWE.6) asks for verification results kept as a work
product, traced from requirement to verification measure to result, with a summary passed
on; ISO 26262-8 clause 9 asks the evaluation of results to name the version verified, the
environment and tool configuration, and a clear verdict, and the reason for a step not
run. What is missing is a requirement verification status for one run: per requirement,
untested, not run, failed, not concluded or passed, on an identified version.

Test runners, review tools and analysers already write logs and XML. A result is a
statement about an item in one run: it belongs to the run's files, not to the project.

## Decision

- **Events are evidence about one run, not project content.** A `<tyr-event>` is read
  only from the files a command names (`tyr events PATH…`, `tyr report --events PATH…`).
  The scan and `tyr check` never read them, so a check is the same whatever logs
  lie on disk (ADR 0038); a UI reads those a person names to it (ADR 0060). tyr never writes or edits events. An event has no id: it is
  known by its file and line.
- **One relation, to the `target`, by its full id.** A short id unique today may not be
  tomorrow, and evidence must give the same answer later. The event type in the model says
  which item types it may annotate (`targets`, as a link rule's `to`, externals
  included), so no link name is written and log lines stay short.
- **The run is written once per file, as an event source** with a type of its own in the
  model and its own fields (commit, environment, tool, date). A self-closing
  `<tyr-event-source …/>` applies to the events after it until the next one (a log that
  stops halfway still reads); a wrapping `<tyr-event-source …>…</tyr-event-source>` holds
  its events (a valid XML document). Tags are found anywhere in any text, also escaped
  (`&lt;tyr-event …/&gt;`, as JUnit writers leave `system-out`); in XML files tags in
  comments are skipped and those in CDATA read (amended below). A field with `role: commit` names the
  version: with `vcs: git`, another commit than the project's last is a warning.
- **tyr has no idea built in of what an event means.** The model gives an event type its
  `label` (every heading and message), its fields and, optionally, an `outcome`: the field
  that judges, the values that `pass` and `fail` (every other value is not concluded), and
  the link names it goes `through`. Without `outcome` events are listed and counted.
- **Outcomes are conservative.** A target fails when any event fails, passes when one
  passes and none fails, and is otherwise not concluded. An event that cannot be relied on
  (no source, an unknown, nested or unclosed source, a field not as the model says, a
  source or target type the event type does not list, a malformed tag in its file)
  passes nothing; a failure stands.
  Through a link, an item passes only when every target linking to it (not obsolete)
  passed; one failed makes it fail; some passed and the others have no event is `partly`;
  no target linking is `no link`. It goes one step: no roll-up over `refines`.
- **A classified use, U7 (outcomes from events)**, since a team relying on it trusts
  tyr's pass: every outcome and status rule and every diagnostic has a validation case
  (the cases' `--events` runs `events`, and `report` with it); `events-other-commit`,
  which needs a git repository, is pinned by a unit test.

## Alternatives turned down

- **Result items with ids in the project**: bloat that grows with every run, results kept
  in version control beside what they judge, and a check that changes with every run.
- **Scanning event files under model paths**: `check` would depend on artifacts on disk.
- **Short ids or keys as targets**: not reproducible; a key can be given to another item.
- **Test words built in** (`passed`, "test results"): reviews, analyses and audits are
  events too; the model names them.

## Consequences

- `tyr events` and `tyr_events` judge a run; `tyr report --events` archives it with each
  file's SHA-256 in the manifest.
- Both UIs show a run's results (ADR 0060, amended 2026-12); roll-up over `refines` and
  importing results without tags are left for later. What a pass is of, the present wording
  or an earlier one, came with ADR 0054, and a run judged by an earlier version of the
  project with ADR 0059.

## Amended 2026-12-31: what a file loses is told

A run was ok though a failure stood in its files, in two ways.

- **What is XML.** A file starting with `<` was XML, and so was a log that starts with tyr's
  own self-closing source: a `<!--` that a test printed hid every failure after it. Such a file has
  no single root, so it is a log. So is one whose first `<` starts no tag (`<6> boot`, as a
  kernel's log does). One named `.xml`, or starting with anything else, stays XML, a
  *wrapping* source too: an event commented out there goes on not counting. The price: in a
  log that starts with a tag, an event that somebody commented out by hand counts now, as it always
  did with a line of text before it. In XML a comment never closed is a `malformed-tag`, and so is one
  that another comment starts in, when an event stands between.
- **Tags meant to be tyr's.** `<tyr-evnt …>` was text, as in a document. In a file that somebody
  names as results it is an error (`unknown-tag`), and nothing in the file passes. The guard against
  names of others is the attribute that the tag cannot do without: `<tyr-events>` as a root is
  none. A log quoted inside a log (`&amp;lt;tyr-evnt`) is not looked at: its events mostly stand
  once already. Nor is one with a blank after its `<`, or with the attribute joined to the name.
- **Ids that two items have.** Links and results reach the first of two items with one id, and the
  second was in no list, so a test that never ran, or a requirement copied with its id, was
  not missed. No pass counts for such an id, a failure stands, and `duplicate-id` tells the
  later item, as `check` does; in another project as a warning, since it cannot be mended here.
- **A project that is not there.** The items of a missing project are in no list either:
  ADR 0009, amended the same day.

Turned down: to rely on no file with a `<!--` in it (right JUnit files have comments).
