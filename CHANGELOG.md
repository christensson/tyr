# Changelog

What changed in each version of tyr. A version's section starts with **Classified uses**:
for each use a team may classify (U2 structure and fields, U3 coverage, U4 suspect links, U5
reports, U7 outcomes from events; see [docs/validation.md](docs/validation.md)), what changed in a decision, the
validation cases whose expected report changed and why (by their directory name in
`validation/cases`, in backticks), and the [known issues](docs/known-issues.md) found and fixed, or that
nothing changed. Then Added, Changed, Fixed and Removed, as in
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[Semantic Versioning](https://semver.org/); before 1.0 a minor version may change behaviour.
A release is refused when a case's expected report changed since the previous release and
its section does not name the case (`cargo xtask release-check`).

Every version before the first release was development without releases: the `dev`
pre-release and builds from source.

## [Unreleased]

### Classified uses

- U2, U3, U4, U5: the first release; every decision is new. The cases in
  `validation/cases` pin each one, `tyr self-test` runs them, and the known issues are
  KI-1 to KI-24 and KI-26 to KI-31, of which KI-4, KI-8, KI-12, KI-15 to KI-19, KI-21 to KI-24,
  KI-26 to KI-28, KI-30 and KI-31 are fixed in this version.
- U5, U7: two versions that one tyr reads at the same moment never mix. A server asked for two
  reports or judged runs with `--head` at once, or for any earlier version whose ignore files
  differ, could write both versions into one temporary directory and answer from the wrong one,
  mostly with an error, but not always (KI-30, found and fixed in 0.2.0). No case changed.
- U2: a project can ask `check` for ordinary links that lead nowhere (`broken_links: warn` in the
  model): the new warning `broken-link`, on which `--strict` fails, in documents that hold items.
  Without the key no verdict and no report changes. New cases `broken-link`, `broken-link-anchors`,
  `broken-link-not-judged`, `broken-link-letter-case`, `links-not-looked-at` and
  `report-change-broken-link`.
- U2, U3, U5: a project can list the gaps it knows, in `tyr-known-gaps.yaml`: links and required
  fields that old items still lack when a rule comes. `check` gives no error or warning for them
  and `coverage --strict` passes when no other gap is left; both count them with their reasons,
  and no rule reads covered by them. `report --base` names each one accepted, among the weakened
  rules, and never as closed. A closed one left on the list gives the new warning
  `stale-known-gap`; a mistake in the file the new error `invalid-known-gaps`, and accepts
  nothing. Without that file no verdict and no report changes. New cases `known-gaps`,
  `known-gaps-strict`, `known-gaps-two-rules`, `known-gaps-field`, `known-gaps-stale`,
  `known-gaps-from-users`, `known-gaps-unavailable`, `known-gaps-external`, `known-gaps-shared`,
  `invalid-known-gaps`, `events-known-gaps` and `report-change-known-gaps`; no other case changed.
- U3: `tyr move` never takes code out of a source file. Where code stood between an item's tags,
  such as a closing tag below the test function, a move deleted it without a word, and the item
  went on counting as a test of its requirement (KI-27, found and fixed in 0.2.0). No verdict of
  `check` or `coverage` changed, and no case.
- U5: `tyr report --events` says of each test whose result an item takes which commit recorded the
  review of its link, or that the link is `suspect` or `unreviewed`, where the model reviews that
  link (`review` and `reviewed_in` of a target in JSON). Where the commit is not known it says why.
  No verdict changed. New case `events-change-recorded`; `events-outdated` and
  `events-outdated-strict` have these new members, everything else as before.
- U4: `tyr review --list` gives no command that confirms or removes a link into another project
  while the copy found is not the version the model names, and puts it in no group: it says to get
  that version first, as `check` does. Which links wait for a review is as before. No case changed.
- U2, U3: the message of `link-to-obsolete` names the one step that points the link at the item that
  replaced the target, `tyr link … --instead-of`; no finding, count or verdict changed. Cases
  `link-to-obsolete`, `coverage-obsolete-target` and `coverage-external-target`.
- U2: a new warning `no-test-function` (SW-CHECK-38), only for item types that the model marks
  `test_function: true`: an item in source code that stands at no test function, such as one whose
  test was deleted, so that its requirement still counted as tested. It fails `check --strict`.
  `tyr report --base` names a type that no longer asks for it among the weakened rules. New case
  `no-test-function`; without the key no verdict of `check`, `coverage` or `events` changed, and
  no other case.
- U5, U7: a change in a file that git was told not to look at is seen: one marked `assume-unchanged`
  or `skip-worktree`, marked as binary by an attribute, or hidden by a setting of git
  (KI-28, found and fixed in 0.2.0). A pass from before such a change was a `pass` and is an
  `outdated_pass` now, and for a run on the last commit `tyr events` notes that there are
  uncommitted changes; `tyr diff`, `impact`, `log` and `report --base` list the item, and a stamp says `uncommitted changes`, also for items
  in a file that only your own ignore rules hide. Items that leave the project by a model or an
  ignore file added in their directory are listed as removed. A file that a sparse checkout
  leaves out is no longer listed as removed: one line says how many differ, `events` says that
  their items are not judged, and a stamp counts them (`left_out` in JSON). In a clean, full
  checkout nothing changes. New cases `report-change-nested-model` and `run-time/hidden-changes`; no other case
  changed.
- U3: no edit changes the code of a source file. Where code stood between two tags, such as
  `</tyr-link>` below the test function, `tyr unlink`, `tyr set`, a changed key and `tyr check
  --fix` deleted it without a word, and the item went on counting as a test of its requirement
  (KI-31, found and fixed in 0.2.0). Such an edit is refused now, and `check --fix` leaves
  that fix out, with a note. No verdict of `check` or `coverage` changed, and no case.
- U5: `tyr report --base` and `--since` list a document whose own fields changed, such as `status:
  draft` to `approved`, as one changed item of type `tyr-doc`, with the old and new values and the
  derived fields of its items that read them. Such a change was in no report. It makes no link
  suspect and changes no verdict; projects without `documents:` fields see nothing new. New case
  `report-change-document`; no other case changed.
- U5: an item's title keeps the characters it is written with. `[`, `]`, `*` and `_` were left
  out also where they are no markup, and the backslash of an escaped character was shown:
  `Range [°C]` read `Range °C` in reports and lists, `Multiplies 2 * 3` read `Multiplies 2 3`,
  `t_max_` read `t_max` (KI-26, found and fixed in 0.2.0). A title is now the line as rendered
  Markdown shows it, and what tyr writes into Markdown is escaped so that it reads the same.
  `check` gives `stale-ref`, `stale-query` or `stale-table` once for each reference, list or table
  that shows such a title, so `check --strict` can fail now for a project it passed: run `tyr check
  --fix` once after the update. No link becomes suspect, since a fingerprint never held the title,
  and links to such headings still lead there. New case `title-as-written`; no other case changed.
- U5, U7: `tyr events --head REV`, and `tyr report --head REV` without `--base`, judge a run by the
  project as version REV has it, and each other project at the version that stood for it then. A
  gate can pass there that fails now, for a requirement added or reworded since; results committed
  by themselves, also in the commit that is tagged, are of that version (as in
  `events-change-results-only`). What is not known gives the new warning `external-version-unnamed`, and a version that cannot be
  read whole is refused. Without `--head` every verdict is as before; the `events-other-commit`
  warning now ends with the command that judges the run at its version, in the reports of
  `events-change-reworded`, `events-change-other-items` and `events-change-results-and-code`. New
  cases `events-change-at-version` and `events-change-external-unnamed`; no other case changed.
- U4: `review --list` groups the suspect links whose targets have only the same small change since
  their review (a value, a field or a type renamed in the model, the key, the heading level, line
  breaks), each proven by the fingerprint the link records, and `review --group ID` confirms a
  group as it was listed. Every link stays suspect until then, and `check` gives the same
  warnings. In JSON a list has `groups`, and a link `changed` and `group`. New cases
  `review-same-change` and `review-same-layout`, and `run-time/review-group-changed`;
  `review-renamed-value` has these new members, its links and states as before.
- U2, U5: a model may name the `version` of another project it needs; `check` then warns
  `external-version-differs` when the copy found is another one, or cannot be compared, and while
  it is, messages about links and values judged against it say to get that version first. A report
  on a change reads a project in another repository at the version the base's model names, where
  it said "not known". Nothing changes without `version:`. New cases `external-version-differs`
  and `report-change-external-version`; no other case changed.
- U2, U3: `check` gives an `unknown-tag` error for a tag whose name starts with `tyr-` and is none
  of tyr's: a misspelt `<tyr-itme>` or `<tyr-lnik>`, or a tag of a newer tyr, was read as text, so
  that `check --strict` passed and coverage counted without the item or link (KI-23, found and
  fixed in 0.2.0). Run `tyr check` once after the update: each new error is a tag that was not
  read before; put one that is only an example in backticks. Where one tag of a pair is misspelt,
  that error takes the place of `stray-close`, `unterminated-item` or `unterminated-node`. New
  cases `unknown-tag` and `unknown-tag-item`; no other case changed.
- U2, U5: `check` warns `unknown-key` when a `<tyr-query>` names an item by a key that no item
  of its project has (`key == "N-8"`, `key in ["N-7", "N-8"]`): the list silently lacked an item
  whose key changed or that was deleted, and `check --strict` passed (KI-21, found and fixed in
  0.2.0). `check --strict` can fail now for a project it passed. An obsolete item's key counts
  as there; a key only left out (`!=`), a prefix and a project that is not available are not
  reported. New case `unknown-key`; no other case changed.
- U4: `tyr review --list` finds the version a suspect link was reviewed against also after the
  model changed: a renamed value of a field with several values, a renamed number field, a
  renamed item type with a field that is `suspect: false`. It named none, and Review in both UIs
  said that it was not among the target's commits, which was not true (KI-24, found and fixed
  in 0.2.0). Where none is found they now say what may have happened. Which links are suspect
  is as before. New case `review-renamed-value`; no other case changed.
- U4: `tyr review --list` names a commit that changed the target as the version a suspect link
  was reviewed against; it could be one that only moved a chapter around it, or none after the
  target moved to another file (KI-19, found and fixed in 0.2.0). Which links are suspect is as
  before. No case changed.
- U4, U5, U7: five known issues of events and reports are named, met in a trial and behaving so
  since events were added: a run that stopped or never came is not missed (KI-13), a pass did
  not say that its requirement changed since (KI-14), the report's last line said ok over a
  run that failed (KI-15), `tyr report --events a b` read only `a` (KI-16), and a result out of
  scope of its run counted without a word (KI-17). No case changed.
- U4: a link is marked reviewed only for the text that was read. A target changed while a person
  looked at it in the terminal UI or the browser was confirmed as it then was, unseen, and
  `tyr check` was green (KI-18, found and fixed in 0.2.0). Both UIs now mark nothing, say
  `K-1 changed while you read it: look again, then R` and show the new text; `tyr review ITEM
  --to TARGET --expected HASH` (MCP `expected`) does the same for scripts and assistants, HASH
  being the target's from `tyr show`. Without `--expected` the command confirms the target as it
  is, as before. New case `run-time/review-as-read`; no other case changed.
- U2, U3, U5: words only. Following the advice of `check` no longer costs a link that is
  right. `dangling-link` and `dangling-ref` said "remove it" also when an item was lost in an
  edit or another project's copy was older than the link: they now ask for that first (for
  another project, whether its copy is up to date), then for what took the item's place, and
  name removing the link last, as the end of its trace. `link-to-obsolete` says to link the
  replacement before it says to remove the link, and of an item of another project asks for its
  copy first, as `tyr review` does under `not reviewed:`. `missing-outgoing-link` names a link of the
  rule that leads to no item, in place of the command that would add it again. No code, count,
  severity or verdict changed. Cases `dangling-link`, `dangling-ref`, `link-to-obsolete`,
  `coverage-external-target` and `coverage-obsolete-target` changed accordingly; new case
  `dangling-link-external`.
- U2, U4: while a merge conflict is open, `check` names the file to resolve in place of a
  command for a link or a reference that the conflict may break (`dangling-link`,
  `dangling-ref`, `link-to-obsolete`, `suspect-link`, `unreviewed-link`, a fingerprint it cannot
  read; also when the conflict is in the file that holds the link): an item inside a
  conflict is not read, and the command removed the link to it. Every finding stays. `tyr
  review` refuses to confirm a link to an item whose file holds a conflict, whose fingerprint
  was taken of a text with both sides in it; `tyr review .` leaves such links out and says so
  (`skipped`, `conflict` in JSON). The command of a suspect link into another project names
  that project (`--to PROJECT:KEY`), since the key alone may name an item here. New case
  `dangling-in-conflict`; cases `fingerprint-across-projects` and `report-change-input` changed
  in that command only.
- U4, U5: words only. The messages of suspect and unreviewed links lead to what changed before
  they lead to confirming: `suspect-link` gives `tyr review --list --to TARGET` first, and for a
  target of another project asks whether the copy found here is up to date; `unreviewed-link`
  gives the command for that one link, where it confirmed every link of the item. The hint after
  suspect links names three items and how many more. Cases `coverage-strict`,
  `fingerprint-across-projects`, `fingerprint-differs`, `old-fingerprint`, `reviewed-links`,
  `report-change-findings` and `report-change-input` changed in these texts, in no code, count or
  verdict.
- U2: without the project a model takes a field type from, an event type or event source that
  uses it is no fault of its own any more, nor is what names it (`'result' is not an event
  type`); other faults show as before. The case `shared-unavailable` has both now.
- U2: words only. `duplicate-id` says in what the two items differ and which links only one of
  them has, before the commands that delete one. With three items of one id it gives the
  command for the later one alone, since following both messages could delete an item that has
  nothing to do with it, and while the file of either holds a merge conflict it gives none. No
  code, count or verdict changed. Cases `duplicate-id` and `duplicate-id-copied` changed in
  this text.
- U2: words only. `conflict-marker` says how to resolve a conflict by what its sides hold.
  "Keep both joined" made one item of two that two branches added at one place, since git keeps
  the lines both have, such as a shared link and the closing tag, only once: the message now
  names both items and the lines to copy. For an item changed on both sides, or one that a
  branch moved, it says how to keep it once. In an item it names the item both sides are read
  as, since a branch may have moved or replaced the one the lines were written for. No code,
  count or verdict changed. New case `conflict-marker-items`; cases `conflict-marker` and
  `dangling-in-conflict` changed in this text.
- U2: a second conflict below one whose two sides each open a code fence is reported too; it
  was taken for an example in that code until the first was resolved. No case changed.
- U4: a new link to an item whose file holds an unresolved merge conflict is written without a
  fingerprint, by `tyr link` and `tyr create`, and so waits for its review: the fingerprint
  was of a text with both sides in it. No case changed.
- U2 to U5: a known issue is named, a limit: links and values are judged against the copy of
  another project that is there, of whatever version (KI-20). No case changed.
- U5, U7: the last line of `tyr report --events` starts with the worst of the check's verdict and
  the run's (`failed`, `no events`, `not all pass`, `ok`) and names both; it was the check's
  alone, `ok:` also below a failed test (KI-15, found and fixed in 0.2.0). Files without any
  event read `none found in 1 file`, no longer `ok`, there, and `no events:` in the last line of
  `tyr events`. A script that looks for `ok:` at the start of the last line now sees the
  failure. Without `--events` the line is as before, and so is every exit status and JSON
  value. No case changed.
- U5, U7: `tyr report --events` with an unquoted pattern (`--events logs/*.log`) is refused with
  exit status 2 where the shell made several files of it: only the first was read as events, the
  others were taken as the paths to report on, and the exit status was 0 (KI-16, found and fixed
  in 0.2.0). Quote the pattern, or repeat `--events`. No case changed.
- U5: `tyr report --base` says when the version of an external project at the base is not known
  (`not known: what changed in …`, `inputs_unknown` in JSON), where it said that no external
  project's version moved; also of one that is not available. The manifest says of each external project's commit whether its
  files are the commit's (`clean`) or not (`uncommitted changes`), as JSON did. No case changed.
- U5, U7: the model's changes in `tyr report --base` and `--since` name weaker rules for a run's
  events (a value more that passes, one fewer that fails, a link no longer followed, a new
  `out_of_scope` rule, an outcome gone); they stood only among the changed lines. An exception
  whose query changed is no longer called weaker, which it was also when made narrower: how
  many more and fewer items it excuses is said apart (`exceptions_changed` in JSON), and a
  changed `out_of_scope` rule is named there too, uncounted. New cases
  `report-change-event-rules` and `report-change-exceptions`; no other case changed.
- U5: reports of one project count its items alike. The last line of `tyr check` says how many of
  its items are obsolete (`102 items (1 obsolete)`, `obsolete` in JSON), and
  `tyr report --base` and `--since` both count an item whose only change is a review apart
  (`67 items changed and 3 with only a review`, `only_reviewed` in JSON): `--since` counted
  it as changed and `--base` left it out. The counts that JSON had are as before. Cases
  `coverage-obsolete-ends`, `coverage-obsolete-target`, `event-target-obsolete`,
  `invalid-obsolete`, `link-to-obsolete`, `ref-to-obsolete` (`obsolete`) and
  `report-change-findings` (`only_reviewed`) changed accordingly, by a number added.
- U5: `tyr report --base` writes a long field's change as a word diff below the field's name, as
  it does the item's text, where it wrote the old and the new value whole on one line. A value
  only wrapped anew says so. Words only: JSON is as before. No case changed.
- U3: `tyr coverage --strict` that fails with no link missing (a rule without items or without
  one that needs the link, a project not available, no rule) says so in its last line
  (`failed: 1 rule holds for no item yet, and --strict asks for at least one`), which read
  `covered: …`. Words only: the exit status and JSON are as before. No case changed.
- `tyr self-test --cases DIR --bless` no longer writes the expected report of a case of yours
  whose every command gives an error: a mistyped path in its `args` was pinned as what tyr must
  say, and passed from then on. The case fails with the error; `"expects": "error"` in its
  `expected.json` accepts it. Cases blessed before still pass, and the verdict names those
  that expect an error: look at them once.
- U2, U3: the later of two items with one id is reported as `duplicate-id` only. It is no
  coverage rule's subject (links to the id reach the first item), so `check` no longer
  also reports it as missing its links, and `coverage`, `info` and `report` no longer
  count it (KI-8, found and fixed in 0.2.0). Case `duplicate-id` changed accordingly, with
  a near miss added: an item with an id of its own and no link is still reported.
- U2: `duplicate-id` says whether the two items differ and both ways out: delete one, with the
  `tyr delete FILE:LINE` for each, or give the later one an id of its own. A copy that also has the key of the item it copies is reported as
  `duplicate-id` only, no longer as `duplicate-unique-value` too, whose hint named the
  original. Case `duplicate-id` changed accordingly, new case `duplicate-id-copied`.
- U2, U5: `check` warns `item-in-quote` for an item in a Markdown blockquote, whose title and
  text are read with the quote's marks (KI-11, a limit, found in 0.2.0); nothing said so
  before. `check --strict` fails for a project with such an item. New case `item-in-quote`;
  no other case changed.
- U2: `check` reports an unresolved merge conflict (`<<<<<<<`, `=======`, `>>>>>>>`, each at
  the start of a line) in a file that holds tyr tags as a `conflict-marker` error. Such a file
  passed before, also with `--strict`, both sides read as one text (KI-12, a limit until now,
  found and fixed in 0.2.0). An example in a code fence, indented or in a string literal is
  none. New cases `conflict-marker` and `no-conflict-marker`; no other case changed.
- U5: `tyr report --since` and `--base` list the items a change affects in the other
  projects the model lists too, such as a product's customers, by `PROJECT:KEY`, and apart
  from them the upstream items whose own link goes down to a changed one. They were left
  out without a word. No case changed.
- U7: `tyr events --query` (ADR 0050) lists only the items a query matches and the targets
  linking to them; every status, the counts, `ok` and the exit status stay the whole run's.
  New cases `events-query`, `events-query-strict`, `events-query-tests`,
  `events-query-external`, `events-query-fails` and `events-query-value`; no other case changed.
- U5, U7: `tyr events --group-by` and `tyr report --events … --group-by` (ADR 0050) count
  the statuses per value of a field, items without one in a row of their own. Without the
  argument nothing changes. New cases `events-group-by`, `events-group-by-external`,
  `events-group-by-query` and `events-group-by-targets`; no other case changed.
- U2, U7: words only. The last line of `tyr events` starts with `not all pass:` in place of
  `ok:` where a target or item is not pass and the exit status is 0 all the same, as it is
  without `--strict`, and names `--strict`; the report's verdict line reads `not all pass`
  likewise. `tyr check --errors` leaves the warnings out of the list and counts them, and
  `--summary` words its rows as `25 items, each needs …`. `dangling-ref` names the listed
  project that has the item. Every verdict, exit status and JSON value is as before. No case
  changed.
- U2: `check` reports a `<tyr-query>` that can never match as an `invalid-query` error: a
  name that is no field, a value its enum does not have, an item type the model lacks.
  Such a query passed before, with an empty list or, for a negation, every item. New case
  `invalid-query-value`; no other case changed.
- U3, U4: `tyr coverage --strict` and `tyr review --list --strict` are gates: exit status
  1 unless every rule shown is met in full (no rule, a rule with no items, an item without
  its link, of a `warn` rule too, or a rule not checked fail it) and no link waits for
  review (KI-4, a limit until now, found and fixed in 0.2.0); in a model that reviews no
  link type nothing waits, and `review --list` says so rather than failing. The self-test
  gives a case's `--strict` to them too and compares their exit status; new cases
  `coverage-strict` and `coverage-strict-met` pin both ways.
- U7 outcomes from events: a new use. `tyr events` judges each target of a run's events
  and, through the outcome's links, each item (no pass where an event failed, was not
  concluded or is missing), and `tyr report --events` adds it to a baseline. New cases:
  `event-no-source`, `event-no-type`, `event-source-nested`, `event-source-unclosed`,
  `event-target-missing`, `event-target-obsolete`, `event-target-type`,
  `event-unknown-source`, `event-unknown-type`, `event-wrong-source`, `events-fields`,
  `events-outcomes`, `events-strict` and `events-xml-forms`; `events-other-commit` is
  pinned by a unit test. The other cases' reports did not change.
- U7: out-of-scope rules for events (SW-EVT-9, ADR 0046): an event type's `out_of_scope`
  rules say which items a run is not meant to judge; a missing result they excuse is
  `out of scope`, never a failed or not concluded one, and `--strict` accepts it. New
  cases `events-out-of-scope`, `events-out-of-scope-union`, `events-out-of-scope-strict`
  and `events-out-of-scope-tests`; no expected report of an existing case changes.
- U7: events on an external project's items (SW-EVT-10, ADR 0047): `through:
  [PROJECT:LINK]` follows that project's links and finds by its rules the items none
  reaches; a run's commit is compared with that project's. New case `events-external`;
  no expected report of an existing case changes.
- U7: selections (SW-LIST-15, ADR 0047): an item type marked `selection: true` selects
  the items its lists and tables name, and `selected("TYPE")` in an `out_of_scope` rule
  puts what a project does not select out of scope; a failure stays a failure. A query
  in a selection item that calls `selected` lists nothing: `tyr check --fix` writes no
  rows for it and `tyr ref` refuses it. New case `events-selection`; no expected report
  of an existing case changes.
- U2: a new warning `link-outside-selection` (SW-CHECK-27): a link into a project that
  the opened project's selections select from, to an item none selects. New case
  `link-outside-selection`; no expected report of an existing case changes.
- U7: a selection out of date (SW-EVT-11): `tyr events` and `tyr report --events` warn
  `stale-selection` for a selection a rule reads whose rows are not written as its
  queries find them now, naming the items added and removed. New case
  `events-selection-stale`; no expected report of an existing case changes.
- U2, U7: definitions taken from another project (SW-MODEL-20 to 22, ADR 0048): a model
  takes field types, event sources and event types from an external with `uses:` or
  `from:`, read live from that project's model; one that cannot be found, or that leads
  back to itself, stops the model. New cases `shared-field-type`, `events-shared`,
  `shared-unavailable` and `shared-circle`; no expected report of an existing case changes.
- U2: item types taken from another project (SW-MODEL-27, ADR 0048): `uses: {items: […]}` or
  `from:` on an item type takes its fields, title, wording rules and `selection`; the
  project gives where its items are, and may add fields and give the key's type. Models
  that take none are checked as before. New cases `shared-item-type` and
  `shared-item-type-missing`; no expected report of an existing case changes.
- U3: link types taken from another project (SW-MODEL-28, ADR 0048): `uses: {links: […]}`
  takes every rule of a link type, so that `check` and `coverage` ask this project's items
  for the links the other project's rules require. A rule that starts at an item type not
  taken is left out and shown by `tyr model`, never dropped unseen. Models that take none
  are checked as before. New cases `shared-link-type` and `shared-link-type-split`; no
  expected report of an existing case changes.
- U3, U5, U7: links written in the projects that use this one count for its required links
  (SW-PROJ-11, ADR 0048). What counts now: `check`, `coverage`, `info` and `report` take a
  link from a loaded project the model lists as met when that project has taken the link type
  and the item type from this model, by where they are defined. Before, every such item was
  reported as missing its link. An item only such a project's test links to is `none` in
  `tyr events`, not `no link`.

  While a listed project is not available, an item without the link here is missing it as
  before (SW-PROJ-12), and `check`, `coverage`, `info`, `report` and `events` name that
  project as where the link may be. A missing link's message names a link of another project
  that does not count, with the reason.

  `report --base` takes a missing incoming link for the same finding when only what its
  message says of other projects changed. It reads the base with the projects the base's
  model lists, so that a gap opened by no longer listing one is introduced, and notes a
  project not available whose links at the base are not known. New cases
  `coverage-from-users`, `coverage-from-users-unavailable` and `events-from-users`; no
  expected report of an existing case changes.
- U7: a taken event type whose target type is taken too judges this project's items, through
  this project's links (SW-MODEL-29, ADR 0048); without the target type the other project's,
  as before. New case `events-shared-own`; no expected report of an existing case changes.
- U3: exceptions from a required link (SW-MODEL-25, SW-CHECK-28, ADR 0049): `except` on
  `require_incoming` or `require_outgoing` names the items that need no such link, each
  with a reason; `check` does not report them, and `coverage`, `info` and `report` count
  them apart. New cases `coverage-except`, `coverage-except-multiple`,
  `coverage-except-outgoing`, `coverage-except-external`, `coverage-except-linked`,
  `coverage-except-all-strict`, `coverage-except-two-rules`, `coverage-except-mixed`, `invalid-exception` and
  `invalid-exception-external`; no expected report of an existing case changes.
- U7: `no link needed` (SW-EVT-12, ADR 0049): `tyr events` gives an item that no target
  links to this status in place of `no link` when the link's rules except it, and
  `--strict` accepts it. New cases `events-except`, `events-except-strict`,
  `events-except-off`, `events-except-two-rules`, `events-except-shared` and
  `events-except-failing`; no expected
  report of an existing case changes.
- U7: two silent faults of `out_of_scope` rules (SW-EVT-9, ADR 0046), found before the first
  release. A misspelled field, enum value or item type in `items` excused nothing, or
  with a negation everything; now the model is refused, and over another project's items `tyr check` and
  `tyr events` report `invalid-query` and the rule excuses nothing. An item without a value
  for a field of several values read as an empty list, so that `!("x" in field)` excused it;
  now it stays in scope, and `field + doc.field` has no value where one of them is not set
  (write `"x" in field || "x" in doc.field`). New cases `invalid-out-of-scope`,
  `invalid-out-of-scope-type`, `invalid-out-of-scope-external` and `events-out-of-scope-unset`; no expected report of an
  existing case changes.
- U2, U3, U7: the known issues say more, no decision changed. KI-2: no check notices a nested
  project whose model loads. KI-3 also holds for binary files and for what follows a file's
  first MiB, where no file type reads the file. KI-6: the workaround's script needs
  `tyr list --full --format json`. KI-9 affects U7 too: `tyr events` reads the same
  exception. KI-10: when both directories hold the linked item, no check reports it.
- U2: two messages of `check` say more, no decision changed. The hint of a project to take
  definitions from that cannot be read is a command that works where a location is there but
  wrong, too; case `shared-unavailable` changed accordingly. `link-by-key` says that the item has
  no id yet instead of naming an empty one; no case changed.
- U2: a model that defines a field type named `text` or `markdown` is refused, as one named
  `string`, `url` or another built-in type was: it replaced the built-in type without a word.
  Give it another name, also in the fields that use it. New case `built-in-field-type-name`;
  no other case changed.
- U5: the change report (`tyr report --base`, `--since`) names what a change affects also after
  the reviews. An item whose link was reviewed since, or of which only fields that need no
  review changed, was left out, so that a branch that had done its reviews read `0 items
  affected` (KI-22, found and fixed in 0.2.0). Each item affected now says `(suspect)`,
  `(unreviewed)` or `(reviewed since)` (`review`, `reviewed` in JSON), and the heading counts
  those that changed themselves (`also_changed`). The links made suspect, the findings, gaps and
  reviews are as before. New case `report-change-reviewed`; `report-change-findings` and
  `report-change-input` changed: the item affected is marked; `report-change-base-model` changed:
  the item that changed itself is counted.
- U2, U3, U5, U7: a query that takes too many steps is refused: 10 million, and 1,000 more
  for each item asked, a step being an element that `exists`, `all`, `filter` or `map` looks
  at. `check` reports `invalid-query` for such a `<tyr-query>`, `except` or `out_of_scope`
  (the rule then excuses nothing), `events` for the `sources` of an `out_of_scope` too, and
  `derive-failed` for a derived value of more than 100,000 steps, where it computed for
  minutes before. Only lists inside lists come near it: ask with fewer of them, one inside
  the other. The limit counts steps, not time, so the verdict is the same on every machine.
  No case changed, and none is new: one would take a minute.
- U7: **a result expected in each run** (SW-EVT-16, ADR 0055): `expect_each: [machine]` on an event
  source names what makes runs different. A test then passes only with a pass in each run, and is
  `partly` with the others named (`missing in bench-1`), so that a machine that stopped halfway,
  wrote an empty file or never came is missed (KI-13, which stands for a model without the key);
  a test skipped on one machine is not concluded; one without any result fails `--strict` also
  when it links to nothing. One machine's file alone then never passes `--strict`: judge all files
  together. `out_of_scope` rules excuse a test from the runs they hold for, and nothing they excuse
  is asked for. A project that takes the event source from another names its own `expect_each`. A
  model without the key is judged as before. New cases `events-runs`, `events-runs-missing`,
  `events-runs-scope`, `events-runs-strict`, `events-runs-unlinked`, `events-runs-query`,
  `events-runs-shared` and `invalid-expect-each`; no other case changed.
- U5, U7: `tyr report --base` and `--since` name as weaker rules that fewer runs are expected: an
  event source, a field of `expect_each`, a value of such a field, or an event type's source with
  the key dropped. No case changed.
- U4, U7: **a run whose results alone were committed since passes `tyr events --strict` now**
  (SW-EVT-17, ADR 0055). A project that keeps its results in the repository always had
  `events-other-commit`, as a commit cannot name itself. When every commit since the run's added
  or wrote only results that the command read, the run counts as one on the last commit, and a
  `note:` names both. Any other change in one of them (one more file anywhere in the repository, a
  file only named like a result, one renamed or removed, a merge) is another version, as before.
  New cases `events-change-results-only` and `events-change-results-and-code`; no other case
  changed.
- U5, U7: `tyr events` says what each run holds (`3 events on 3 targets` at each source) and how
  many targets have no result at all, naming those that link to nothing, which showed nowhere (`1
  without a result, linked to nothing: T-4`). JSON has `events` and `targets` of each source,
  `without_result` and `all_pass`: `ok` is the exit status, true over a failed test without
  `--strict`. No outcome, status, count or exit status changed. Every case with a run's events
  gained these values and changed in nothing else: `event-no-source`, `event-no-type`,
  `event-source-nested`, `event-source-unclosed`, `event-target-missing`,
  `event-target-obsolete`, `event-target-type`, `event-unknown-source`, `event-unknown-type`,
  `event-wrong-source`, `events-except-failing`, `events-except-off`, `events-except-shared`,
  `events-except-strict`, `events-except-two-rules`, `events-except`, `events-external`,
  `events-fields`, `events-from-users`, `events-group-by-external`, `events-group-by-query`,
  `events-group-by-targets`, `events-group-by`, `events-out-of-scope-strict`,
  `events-out-of-scope-tests`, `events-out-of-scope-union`, `events-out-of-scope-unset`,
  `events-out-of-scope`, `events-outcomes`, `events-query-external`, `events-query-fails`,
  `events-query-strict`, `events-query-tests`, `events-query-value`, `events-query`,
  `events-selection-stale`, `events-selection`, `events-shared-own`, `events-shared`,
  `events-strict`, `events-xml-forms` and `invalid-out-of-scope-external`.
- U4, U7: **`tyr events --strict` can fail now for a run it passed.** A requirement that every
  test passed is an `outdated pass` (`outdated_pass` in JSON) where a pass is not of the present
  wording (KI-14, which names what stays unknown). Either the link of the test is suspect: the
  requirement was reworded after the link was reviewed, in a model with `review: true` on it
  (`tyr check --strict` was red for the same link before). Or the requirement or the test reads
  otherwise than at the commit the run names (`role: commit`; such a run failed `--strict` before
  too, by `events-other-commit`). When it turns red: judge the test against the new wording,
  change it if it no longer fits, confirm a suspect link with the command `tyr events` gives
  (`tyr review TEST --to ITEM`), and run the test again if one of the two changed since. A link
  never reviewed, a failure and a run on the last commit are as before. New cases
  `events-outdated`, `events-outdated-strict`, `events-change-reworded` and
  `events-change-other-items`; no status in another case changed.
- U7: `tyr events` says what it cannot know of a run: `notes` (a `note:` line, no warning) where
  the model has no `vcs: git`, where no source names its commit, and where the project has
  uncommitted changes. The two sentences are in every earlier case with events, all named in the
  entry on counts above, and nothing else in them changed. `events-other-commit` is reported once
  for each commit, at the first source that names it and with the number of the others, no longer
  once per source, and says when that commit cannot be read. New cases `events-change-reworded`
  and `events-change-other-items`.
- U7: **A result out of scope of its own run is a warning now**, `event-out-of-scope`, which
  fails `tyr events --strict`: a passed or failed event of a target that an `out_of_scope` rule
  with `sources` excuses for the event's source, or whose every item is out of scope, one of them
  by such a rule (KI-17). The result counts as before. When it turns red: correct the source's
  fields (the runner names another rig or system than it is), or narrow the rule. A rule without
  `sources`, which leaves items out for the whole project, gives no warning, so a project can
  judge the whole results of a product it uses, as before. New case `event-out-of-scope`;
  `events-out-of-scope` and `events-out-of-scope-union` gain one warning each, and their statuses
  and `ok` are as before.
- U2: where a project is not found that the model takes definitions from, the error says that
  first ("this project needs the project demo/lib, which tyr can't find on this machine"), then
  the command that says where it is, where it said "invalid model" and put the command last. What is
  wrong with the model itself comes after it. It is an error as before, with exit status 2; only the words
  and the error's kind changed (`unavailable`; `model` with a fault of the model's own). Of more than
  four projects that are not available, a `missing-incoming-link` message names three and counts the rest.
  Case `shared-unavailable` changed accordingly.
- U2: `invalid-field-value` says whose type refused the value when the field type is taken from
  another project: "(values from demo/lib as found here)", since that copy may be older than the
  value. Only the words changed. Case `shared-field-type` changed accordingly.
- U7: words only. `tyr events --summary` starts with what the run leaves open, in groups, each
  item with its failing tests and their results by run, place and note, and counts the rest: the
  sources too, with those that hold the fewest events. Files without an event are named, with
  and without `--summary`. `tyr report --events` starts with the same in a line for each item
  (`The run in short`), and counts a test's results that only pass, with their sources
  (`7 pass: sources 1, 3 to 8`). Every verdict, exit status, last line and JSON value is as before. No
  case changed.
- U5, U7: a result file outside the project is named as it was given (`../results/a.log`), in text
  and in the `file` fields of JSON, where it had its whole path, which in an archived report was
  that of the build machine. Two files that would share a name keep it, on Windows as
  `C:/out/a.log`, without the `\\?\` of a resolved path; a file given with it is found. No case
  changed.
- U7: words only. A target that no item has the id of (`event-target-missing`) is named, with its
  title and file, when the run's commit still has it: a test deleted since the run is told from a
  mistyped id. Severity and verdict stay. New case `events-change-deleted`; no other case changed.
- U7: words only. When every target of a wrong type (`event-target-type`) is of one listed
  project whose own model judges it, a line after the errors names that project and the command
  that judges the files there. No case changed.
- U2, U5: an item's `hash` in reports counts the attributes tyr does not know on its fields and
  links, which `check` warns of (`unknown-attribute`), so that a write with `--expected` sees them
  changed; two copies of an id that differ only there are now said to differ (`duplicate-id`), and
  a report on a change lists an item of another project as modified for them. The hash of every
  item without such an attribute is as before, and no fingerprint changes: no link becomes
  suspect. The one recorded hash of the case `unknown-attribute` changed; no other case did.
- U5: `tyr info` counts the warning `no-items` too, as `tyr check` does for the same paths: over
  paths or a project without an item it said `0 warnings` where `check` gave one. No other
  number changed. Cases `no-items` and `coverage-none-written` changed in this count.
- U2, U5: an enum type may say with `done` which of its values mean that an item is decided, and
  the changes of the model in `tyr report --base` and `--since` name it as weaker when more values
  do, or items are no longer counted, also of a type taken from another project. A model without
  `done` reads and reports as before. New case `report-change-done`; no other case changed.
- U5: `tyr info` counts the items per value of each field whose enum type says with `done` which
  values mean that an item is decided; obsolete items and those of other projects are not counted, and
  a missing or unknown value never counts as done. Without `done` nothing changes. New cases
  `info-done` and `info-done-shared`; no other case changed.
- U5, U7: `tyr info --events` counts the items and targets of a run per status, from the judgement
  of `tyr events` and with the counts of `tyr report --events`. No verdict changed; the `info`
  report of the cases with a run has them now, as `tested`, and nothing else changed in them:
  `event-no-source`, `event-no-type`, `event-out-of-scope`, `event-source-nested`,
  `event-source-unclosed`, `event-target-missing`, `event-target-obsolete`, `event-target-type`,
  `event-unknown-source`, `event-unknown-type`, `event-wrong-source`, `events-except`,
  `events-except-failing`, `events-except-off`, `events-except-shared`, `events-except-strict`,
  `events-except-two-rules`, `events-external`, `events-fields`, `events-from-users`,
  `events-group-by`, `events-group-by-external`, `events-group-by-query`, `events-group-by-targets`,
  `events-out-of-scope`, `events-out-of-scope-strict`, `events-out-of-scope-tests`,
  `events-out-of-scope-union`, `events-out-of-scope-unset`, `events-outcomes`, `events-outdated`,
  `events-outdated-strict`, `events-query`, `events-query-external`, `events-query-fails`,
  `events-query-strict`, `events-query-tests`, `events-query-value`, `events-runs`,
  `events-runs-missing`, `events-runs-query`, `events-runs-scope`, `events-runs-shared`,
  `events-runs-strict`, `events-runs-unlinked`, `events-selection`, `events-selection-stale`,
  `events-shared`, `events-shared-own`, `events-strict`, `events-xml-forms` and
  `invalid-out-of-scope-external`.
- U5: the verdict of `tyr report` says how many items are decided, as `tyr info` counts them, over
  its paths and at the version of `--head`. A model without `done` gives the same report. New cases
  `info-done`, `info-done-shared` and `report-change-done`; no other case changed.

### Added

- `broken_links: warn` in the model has `tyr check` name each ordinary link and picture that leads
  nowhere, in the Markdown files that hold items and in no other: the file or heading that is not
  there, a near one, and the command that changes this link alone. A link that works on GitHub or
  GitLab is not told, nor one that another copy of the project may see otherwise. `tyr init` writes
  the key; without it nothing changes (ADR 0067). Both UIs list them as **Broken links**.
- `tyr diff -q QUERY` (MCP `query`) shows what changed for one variant or customer: the items the
  query finds in the old or the new version, also those that came in or went out without a change of
  their own, with the reason. What is not shown is always counted; what could not be asked is said
  first, and `--exit-code` answers for the whole diff (ADR 0066). `--markdown` writes it as a draft of
  release notes.
- `tyr known-gaps` lists the gaps a project accepts for now, in `tyr-known-gaps.yaml` beside its
  model, and `--add --reason` accepts today's of the rules and fields named, so that a new rule
  can start without an error for every old item. `--strict` is for a release that may have none.
  `check`, `coverage`, `info` and `report` count them; `check --fix` takes the closed ones out.
- The web UI draws formulas (`$v^2$`, ``$`v^2`$``, `$$` and ```` ```math ````): a stated part of LaTeX,
  named in the guide. One with anything that tyr doesn't know shows its source and says why, never a
  part of it. Copying gives the source; the text editor and diffs show it.
- The web UI reads Markdown as the terminal UI and the code hosts do where it did not: bare web
  addresses are links, a code block has its language and title above it, footnotes are numbered and
  listed at the end of the text with links there and back, and two spaces at a line's end break it in
  a document's prose (an item's text is read without them, as before).
  Both UIs list them in Check, in its coverage and at the item, with the reason, and count them in the
  top bar, never as a problem nor as linked.
- `tyr create --like SW-1` (MCP `like`) makes an item like another one, right after it: with its
  type, short field values and links upstream, and what you give in place of them. It names what it
  took and what not, with the reason: never the key, title or text, a status, or what excuses SW-1
  from a link. Each link taken needs a review, and no test comes along: the answer names the items
  that link to SW-1 and how to point one at the new item (ADR 0064).
- The web UI makes an item like another one: **New like this…** in the item pane, or **Fill in as
  SW-1** in the form of New after. What is filled in is marked `as SW-1` until you change it, a
  link `to review`, and the form says what was not taken, why, and how many items link to SW-1.
- The terminal UI makes one with `space` `N`: it asks for the title and the key, then shows what is
  taken and what not before it writes. `e` there writes the text first, from SW-1's.
- The web UI splits a requirement in two: **Split…** in the item pane, or on text selected in
  Document. One form deals out the sentences and list entries, and the links to the item with
  their tests' text and code (stays, new one, both), shows both texts to edit and says how many
  links will need a review. All is written at once or nothing.
- The terminal UI splits one with `space` `S`: the same form as questions, one key for each answer,
  and both items on the last page before anything is written.
- In both UIs a split makes one item of each piece on asking (**One per piece**, `o`), such as of the
  conditions in a list, each with a title of its own; for every link one says which of them it is about.
- In both UIs a split can be undone, **Undo the split** and `space` `U`: every file is as it was, the
  reviews of the links included, until one of those files changes or tyr is closed.
- `tyr create --like SW-1 --prose TEXT --title T` splits a piece off SW-1's text: the new item gets
  it and SW-1 loses it, both or neither. Refused is a piece that stands twice or would cut a word,
  list entry, table, formula, link or reference in two. The answer says how many links to
  SW-1 now need a review, and when words that led a list are left without it. `--text` gives the
  new item other words than the piece, and the answer names those in neither text then.
- `tyr create --from FILE` needs no TYPE where each item names its own, and list items next to the
  same item (`after`, `before`, `like`) stand in the order of the list; they came out in reverse,
  each said to be right after it. `tyr create FILE --like ITEM` reads a single word that is a
  file, and no type, as the file.
- The web UI shows the project's images (PNG, JPEG, GIF, WebP, SVG) where a text names them, in
  Browse, Document and Search; a click opens one in full size. One that is missing says so. An image
  of another website is still a label with a link, never loaded. A changed picture makes no link
  suspect (ADR 0020 "Images"). `doc` with `item_text` also gives each item's `file`.
- Both UIs point links at another item: one link of an item (terminal `space` `i`, web the pencil beside
  it), links of the items chosen in Search, where they are now also removed together, and as an answer in
  Review to a link that does not hold. What would change is shown first, with how many of the items
  have the link; the link always needs a review after it. The web UI names the item a finding is about after a change of
  many items, and offers only targets that every chosen item's type may link to.
- Links point at another item in one step: `tyr link T-1 T-2 SW-9 --instead-of SW-1` (MCP
  `instead_of`), or `-q QUERY` for the sources. Each link is changed in its place, keeps its type and
  **always needs a review afterwards**, whatever the old one had. All or nothing: a source without
  a link to SW-1 is named and nothing is written (ADR 0064). `tyr unlink` takes `-q QUERY` too.
  What a write of many items reports that is new names the item, and one missing link in place of
  another is reported.
- `tyr review --list --all` (MCP `all`) lists the reviewed links too, each with the commit that
  recorded its review, how many it recorded at once, and why where that is not known. Both UIs show
  the commit in Review beside the other links to the target, and `tyr report --events` beside each
  test.
- Two people can change the model in the web UI at once: a change that somebody else made to the
  file is merged into the text being edited where the two don't touch, as in an item's text, with
  **Compare** to see the lines of each. Before, the whole other file was shown and **Keep mine**
  undid their change without a word; now it says of how many lines, until the text is saved.
- The model's Source has numbered lines in the web UI, also while it is edited, and an error of the
  model leads to the lines it is about. **Source** on an item type, link type, event type or event
  source in the Summary opens the file at that entry, and so does `v` in the terminal UI's Model at
  the rule or type under the cursor or the section chosen.
- `tyr model --replace`, `--from` and `--content` say how many lines they add and remove
  (`lines_added`, `lines_removed` in JSON), and `--content` over a file without `--expected` how to
  have it refused when somebody else changed it.
- A test that is gone from the code is told: mark an item type `test_function: true` in the model,
  and `tyr check` warns (`no-test-function`) of its items in source code that stand neither above a
  test function nor first in its body, with the commands that move or delete the item. Looked for
  in Rust, C, C++, Python, Java, Kotlin, C#, Swift, Go, JavaScript and TypeScript; the guide says
  what it does not see. `tyr model` and both UIs' Model show the key.
- The Model in both UIs shows the model's event types and event sources, in the words of `tyr
  model`: what is judged, which values pass and fail, where a result counts and what is out of
  scope. In the web UI the diagram has a rounded box for each event type, with dotted lines to the
  types it judges, and the matrix a table under it; in the terminal UI a type in the trace says
  `judged by Test results`. They show the rules, no results. A project without events sees nothing new.
- `tyr log`, `diff`, `impact` and the reports on a change list a document whose own fields changed,
  with the old and new values and which derived fields of its items change; both UIs' Log and
  Impact show it and open the document. `tyr diff --exit-code` exits 1 for such a change too. In
  JSON it is a row of type `tyr-doc` whose `id` is its path, without `short_id` when the tag has no
  id, and `log` and `impact` rows of documents have `fields`, `moved` and `derived`.
- The terminal UI shows the results of a test run, in Check (`z e`): what the run leaves open and
  why, each requirement and test beside its rows, `e` for the log at the line. Start it with `tyr
  events 'logs/*.log' --tui` or `tyr tui --events 'logs/*.log'`. The files are judged again when they
  or the project change; the view says when and by what they were judged, and that it is not the
  evidence. No count, mark or check changes with them.
- The web UI shows them too: `tyr webui --events 'logs/*.log'` opens Check on **Results**, with the
  rows, words and rules of the terminal UI, and copies the place in the log. It shows them for the
  project it was started in alone.
- Both UIs show what the run says of the item you read, in the item pane: a requirement's status, its
  tests with their outcome, runs and lines of the log; for a test its own results and the requirements
  it counts for. And the files can be named without a restart, in one line quoted as in a shell: `z f`
  in Check in the terminal UI, **Change** in Results in the web UI, there for that browser tab alone.
- `--head REV` for `tyr events`, and for `tyr report` without `--base` (`head` over MCP): the results
  of a release are judged by the requirements, tests and model of that release, with each other
  project at the version its model named, so that the same evidence gives the same answer later.
- `tyr review --list` puts links with the same small change in groups, says of each other link what
  changed in its target (`(suspect: grade, text)`), and takes `--query` and `--limit`; `tyr review
  --group ID` confirms a group after one look at its change. `tyr set` over many items names the
  list when links turn suspect. The same over MCP (`group`, `query`, `limit`).
- `version:` on an entry under `externals` names the version of that project this one needs, a tag
  or a commit. `tyr check` warns when your copy is another one, `tyr projects` and a report's
  manifest show both, and `tyr report --base`, `diff` and `impact` compare a project in another
  repository between the versions named.
- `url:` on an entry under `externals` says where to get a copy of that project. tyr shows it where the
  project is missing and never opens it.
- In the browser a line over Browse and Document names the texts and fields you typed and did not
  save ("Text of SW-7: not saved."), with **Continue** and **Drop it**, also after a reload.
- `tyr doc --move` and `--add` take `--under HEADING` (MCP `under`): a chapter becomes that
  heading's last subchapter, added text goes after the heading's own text.
- `tyr doc --move`, `--replace` and `--add` name the ordinary links (`kettle.md#heating`) that
  lead nowhere, or to another heading, after the change, and a move the derived fields that
  change with the document.
- Everything in the [user guide](docs/guide/README.md): this is the first release. The rest
  of this section is what changed since 13 December 2026, for users of the development
  builds.
- Both UIs start a new item in a source file above the next test function that has no item yet, say
  which one it is and offer the others: `n`, `c` and `n` on the file in the terminal UI (`New test:
  place in test_probe.c`), **New after**, **New downstream** and **New item** in the web UI. A
  function that is gone or got an item meanwhile is asked for again, nothing written. Source files
  without any items are offered too, after the others.
- `tyr delete FILE:LINE` (MCP `tyr_delete`) deletes the one of two items with the same id
  that is there, such as a merge leaves of an item both branches moved; the other keeps the
  links to it.
- `tyr set ITEM key=PREFIX-#` (MCP `tyr_set`) gives an item its next free key, as `tyr create`
  does; in a field that is not unique a `#` is written as it is.
- An item `tyr create` writes without a key, where its type leaves it optional, says so with
  the `tyr set` that adds one (`no_key` in JSON). A refused key names the next free one.
- `--under HEADING` for `tyr create` and `tyr move` (MCP `under`): an item goes under a
  heading of a document, also one with nothing below it; `--first` right below the heading,
  `--line N` for one of several equal headings. The answer says where the item went
  (`place` in JSON), and when its title is not at the level of the item beside it (ADR 0051).
- `tyr move ITEM --line N --expected-line CODE` (MCP `expected_line`) moves only where line N still
  holds that code, as `create --expected` does; the web UI's Move sends it.
- `tyr move ITEM --line N` (MCP `line`) puts a test's item above the function on that line, of
  its own source file or of `--to`'s, as `tyr create --line` places a new one. In both UIs Move
  offers each test function without an item, and the answer names the function an item is
  above now. **New downstream** in the web UI offers the same places in a source file.
- **New item** in the web UI's Document: beside every heading, also one with nothing below
  it, and in the document's bar. The form opens where the item will be and says where; what
  is typed is kept when the file changes, when the write is refused and on the first Escape.
- **New item** in the web UI where no document is shown: it makes a document with its title and
  first item, so that an empty project can be started in the browser. New downstream asks for
  the title of a new document too.
- **More fields** in the web UI's form of a new item: every field the type does not require, to
  fill in at once instead of after **Create**.
- An item's key can be changed in the web UI, with its other fields: **Next free**, what the
  new key affects before it is saved. A field's value
  that is refused is said at the field.
- **Move…** in the web UI, at the item in Document, in the item pane and in Go to: an item under
  another heading, beside another item or into another file, from three lists.
- **Move…** for a chapter in the web UI, in the ⋯ menu beside its heading, with `m` on a
  chosen heading and in Go to: to another place of the document, another file or a new one.
  The form offers only places that work and says why others do not, what the move changes and
  which links it breaks, before it is made.
- **New chapter…** in the web UI, in the ⋯ menu of a heading and of the document's bar and in Go
  to: a heading at the place you choose, at the level of that place. **Rename…** there gives a
  heading or the title another name and lists the links that lose it, and **Write text…** opens the
  text editor for text under a heading or beside an item where there is none.
- Terminal UI: `n` on a heading makes an item under it (`Ctrl+T`: right below it), on a
  document's row or in a document without items at its end, each question saying where.
  `e` on a heading opens its line.
- Terminal UI: on a heading or a document, `space` `h` makes a new chapter at a place you choose,
  `space` `T` renames the heading (or the title), showing first the links that lose it, and
  `space` `i` writes text there in your editor.
- Terminal UI: `space` `m` on a heading of a document moves its chapter with everything in it, to
  a place in the document, another document or a new file. It shows first what goes along, the
  level the chapter gets and the links that lose the heading. `e` on a document's row opens that
  document in your editor instead of the item in focus.
- Terminal UI: `/` finds in the help (`?`).
- Terminal UI: Move (`space` `m`) lists the places of the item's own document in their order
  and opens on the one the item has; other files are behind its last row.
- `tyr events --group-by FIELD`, and the same for `tyr report --events` (MCP `group_by`): how
  many requirements pass, fail, … per safety level or any other field (ADR 0050).
- `tyr list --group-by` counts an item once per value: one that repeats a value, or a field
  named twice, no longer counts it more than once.
- `tyr events -q QUERY` (MCP `query`): look at part of a run, such as the requirements of
  one safety level; it says what it does not show and judges the run as a whole (ADR 0050).
- Exceptions from a required link: `except` on a link rule's `require_incoming` or
  `require_outgoing` says which items need no such link, by a query and a reason, such as
  requirements verified by a review; with `severity: off` only `tyr events` reads them
  (ADR 0049).
- Definitions taken from another project (ADR 0048): `uses:` on an external, or `from:` on
  a field type, event source or event type, takes it from that project's model as it is
  now; `tyr model` says what each external gives.
- Item types taken from another project: `uses: {items: [test]}`, or `from:` on an item type
  to give its own `files`, `paths` and `template`, more fields and a key pattern with its
  own prefix (ADR 0048).
- Link types taken from another project with `uses: {links: [verifies]}`: its rules, read for
  this project's items, and more rules written here under the same name (ADR 0048). An event
  type taken with its target type and links judges this project's tests.
- Coverage in a project that others use: `check`, `coverage`, `info`, `report` and both UIs
  count the links written in the projects it lists that take its types, and say which project
  covers how many items (`covered_from` in JSON).
- `tyr model` and the Model perspective of both UIs show where a taken item type and link
  rule come from, the fields added here, and what was left out of a taken link type.
- `tyr self-test`: the validation cases built into the binary and run against it, with a
  report per use, requirement and case.
- `--stamp` on `check`, `coverage`, `info` and `review --list`: reports name the tyr, model
  and commit that made them.
- `tyr report`: the evidence of a baseline (`--since`) or of a change (`--base`) in one
  report, Markdown or JSON.
- Known issues as items (`docs/known-issues.md`), listed by the self-test for its version.
- Events (`<tyr-event>`, `<tyr-event-source>`): what a run says of the items, such as test
  results, written into its logs or XML and typed by the model's `event_sources:` and
  `events:`; `tyr events PATH…` (MCP `tyr_events`) gives each target's outcome and each
  item's status through links, `tyr report --events` puts them in a baseline with each
  file's SHA-256. See `docs/guide/events.md`.
- `out_of_scope` rules on an event type: what a run that covers part of the project (one
  system, variant or rig) is not meant to judge, and why, shown in `tyr events`,
  `tyr report --events` and `tyr model` (ADR 0046).
- Events on another project's items: `through: [PROJECT:LINK]` judges an external's
  requirements by its tests and links, and a run's commit is compared with that
  project's last commit (ADR 0047).
- Selections: an item type marked `selection: true` selects the items its lists and
  tables name, and `selected("TYPE")` in a query reads it (ADR 0047). `tyr ref
  --query-project ID` writes a query over an external project.
- `docs/guide/product-lines.md`: one configurable product, several projects, each
  judged on its part.
- Examples `wiper-platform` and `wiper-vehicle`: a configurable product with test
  results of two rigs, and a vehicle judged on its part of it.
- `--strict` on `tyr coverage` and `tyr review --list`: exit status 1 while coverage is
  incomplete or links wait for review, for CI (KI-4). `tyr review --list` in a model that
  reviews no link type lists nothing and says why (`note` in JSON) instead of failing.
- `tyr self-test --events FILE`: the run's results also as events, one per case of tyr's,
  for `tyr events` with tyr's own model (as in a validation bundle).
- The MCP tool `tyr_guide`: the guide of `tyr guide`, for an assistant that cannot open the
  prompt `tyr-guide`. Without arguments it lists the sections; `section` gives one by its
  title, or `all` of it.
- `tyr events --summary` (MCP `summary`): the counts, and only the targets and items that
  do not pass, and in the text only the `out_of_scope` rules that put something out of scope or
  that a warning names, with the number of the others.
- `tyr events` and `tyr report --events` show a table of the runs a result is expected in, and
  `--group-by` with a field of the run says where its results are.
- Releases publish tyr's own test results on their commit: the events of every test and
  case (`tyr-test-events-VERSION.tar.gz`), judged per requirement
  (`tyr-evidence-VERSION.md` and `.json`); CI gates on them (ADR 0045).
- `tyr log` and the Log of both UIs list the commits that changed a definition the
  model takes from another project, in this repository or its own (SW-MODEL-26).
- `tyr set` changes many items at once: several ITEMs, or all that `-q QUERY` finds (MCP
  `items`, `query`), all or nothing. `--check` says first what would change and how many
  reviewed links would turn suspect, and writes nothing (ADR 0052). An answer about one item
  is as before.
- Web UI: **Change 32 items…** in Search sets, adds to or removes a field of all the chosen
  items together, or links them to one item or moves them, and shows first how many change, from which value, and how many reviewed
  links turn suspect.
- Terminal UI: with several rows chosen in Search, `space` sets a field of all of them, adds a
  link to them or moves them. What would change is shown first, with the reviewed links that
  turn suspect; all of it is written or nothing.
- Terminal UI: `space` `T` changes the title of the item and `space` `D` deletes it, after
  showing where it is named; both needed your editor.
- Terminal UI: the file of a new item downstream (`c`) is chosen from those its type may be in,
  and a path that is refused names the allowed ones. The list and the table of the items a query
  finds (`space` `w` and `t`) ask for their order and a limit, as the web UI does.
- Terminal UI: Move can put an item into a new file (**a new file…**, after the other files).
- `tyr set` says, when a key changes, how many references show the old one, where it stays in
  plain words, queries or the model, and which other projects show it.
- `tyr link` and `tyr unlink` take several targets, `tyr link -q QUERY` its sources from a query
  (MCP `from`, `to`, `query`), all or nothing. A link that the model allows only the other
  way round is refused with the command for that one.
- `tyr move -q QUERY` moves all that a query finds.
- `tyr list` finds a value that the model has dropped while items still have it, with a note
  saying how many (`notes` in JSON), so that `tyr set -q` can rename it. It was refused as
  unknown; in a `<tyr-query>` it still is.
- `--line N` tells equal headings apart for `tyr doc --add` and `--move` and for `tyr ref`
  (MCP `line`), as `tyr create` and `tyr move` have it; the web UI's list builder sends it.
- `tyr check --errors` (MCP `errors`) lists the errors only and counts the warnings, such as
  for a commit hook in a project with known gaps.
- `tyr log --since` (MCP `since`) lists the commits since a date (`2026-12-19`, `1 week ago`)
  or a version, and names the commit a date became.
- Both UIs offer to make items of a document's list **one per list entry**, first where two or
  more entries hold the type's required words; `tyr create --prose` takes a list entry.
- Check in both UIs lists what `tyr check --strict` reports beyond `tyr check` (an item without a
  title, a text that breaks its type's wording rules) in a last, muted group **Only with
  --strict**, and the header says how many there are. A project could be all green there and red in
  a CI that runs `--strict`. They count as no problem and mark no item.
- `done: [approved]` on an enum type of the model names the values that mean an item is decided.
  `tyr model` and the Model view of both UIs show it, and say why a field with such a type is not
  counted. A tyr that does not know `done` refuses a model with it, and every project that takes
  definitions from it: update tyr there first.
- `tyr info` starts with how far the project is: `Decided` (`sw_req: 41, 25 draft, 12 approved, 4
  without a status`), `Linked` (`38 of 41 sw_req have a test`), `To review` and `To repair`. The last
  two take the place of its lines `Review` and `Check`; in JSON those stay as they are, and `progress`
  is new.
- `tyr info --events PATH` (MCP `events`) adds what a run says: `Tested 41 sw_req: 35 pass, 4 fail, 2
  not run`, with the run's commit and the command that lists them.
- `tyr report` says how many items are decided: `Decided: sw_req 12 of 41 approved` in its first
  line, per value at the head of its Items (JSON: `verdict.progress`), where the model names with
  `done` which values mean that. A rule's count reads `38 of 41 linked`, no longer `covered`: a link
  is no test result.
- The terminal UI's Browse starts with a row for the project, also without external projects. Its
  page says how far the project is, in the lines of `tyr info`: `Decided`, `Linked`, `Tested` (with
  a run's files named: `tyr events FILE… --tui`, or `z f` in Check), `To review`, `To repair`.
  `Enter` goes to its numbers and opens the list of what one counts, `Esc` comes back; `g` or `P`
  selects the row. tyr still starts on an item.
- The web UI's first page starts with how far the project is: the lines of `tyr info`, each number a
  link to what it counts, such as `4 without a status` to those in Search. `Tested` is there once the
  browser tab has the files of a run, with when they were judged and what may be out of date.
- Below that it lists the projects that use this one, such as a product's variants, one row each: `38
  of 41 linked, 2 to review, 1 error`. One that is not available is there too, with why.
- Coverage in the web UI's Check has an address (`?view=coverage`): a reload stays on it.

### Changed

- Alerts in the web UI have a colour and an icon for each kind, as the terminal UI has the colours:
  Note blue, Tip green, Important violet, Warning yellow, Caution red. Before, Note, Tip and
  Important were all blue, and Warning and Caution yellow. In a diff the bar has the colour.
- Commands, MCP tools and the server's operations start `git` far less often: each question is asked
  once per command, so that all parts of a report speak of the same commit, the one at its start. `tyr
  report --base` on a product with five linked projects starts it 60 times, not 160. A
  `tyr webui` or `tyr mcp --port` where nothing changes starts it no more at all; it did twice every 2 s
  for each project with `vcs: git`.
- Both UIs say `Linked` and `Not linked` of a rule's items in Check's coverage and in the Model, no
  longer `Covered` and `not covered`, and the terminal UI marks a rule met in full neither green nor
  with `✓`: a link is no test result. `tyr coverage`, its JSON and the view Coverage keep their names.
- `P` in the terminal UI selects the project's row also without external projects; it only said that
  there are none.
- `tyr unlink` (MCP `tyr_unlink`) removes every link it is asked to, or none: a TO that FROM has no
  link to is an error naming both, and nothing is written. `tyr unlink T-1 T-2 SW-1`, meant as both
  tests' link to SW-1, removed one, said "1 pair without such a link" and ended with 0; now it
  gives the two commands that were meant. **A script that relied on exit code 0 when some of the links
  were gone already gets 2.** `unchanged` in the JSON of several links stays, and is 0 for `unlink`.
  Its messages name items by key or as you typed them, no longer by an id you did not type. It also
  removes a link that is written with its target's key, and one to an item that is gone or in a project
  that is not available when named as `PROJECT:ID`, as the terminal UI does, which could not remove
  it. For a link to a key that another project lacks, `tyr check` gives the command with the project.
- The web UI's notices stand at the top right, in a narrow window at its top, and no longer cover the
  item just made or a form's Create button. Three show at most, each with **Close**; one you point at
  stays, and a warning or an error that gave way to newer ones shows again once there is room. After
  Create and Make items the document scrolls so that the new item stands well inside the window.
- Notices and the activity of both UIs give a number where a change on disk or by an agent touched
  more than three items or files ("added 7 items"), count added items without a key, and name a
  changed model first. The terminal UI also tells of a change of the model alone.
- The line over a document that says what became of a chapter goes with your next change. The links
  to change that it lists stay, each until it is mended.
- In C and C++, `--line N` of `tyr create` and `tyr move` (MCP `line`) puts the item above the
  whole declaration or statement that line N belongs to, with its return type, template head,
  attributes and arguments, whichever of its lines is given; `code_below`, `place` and the
  places both UIs offer name it by all of its lines. Before, a line inside a call's arguments or
  between a type and its name got the item there, in the middle of the statement. A line whose
  declaration starts inside an `#if` that has ended is refused, saying which line to give; a
  macro right above the code that may be a part of it is named in a `note`. In every language
  a line below one that ends in `\` is refused.
- `tyr delete` removes the item of a test from its source file: only the item's own comment lines,
  never code. It names the test function that stays without an item, and for every deleted item says
  how many others still link so to what it linked to (`code_left`, `links_gone`, `files_empty` in
  JSON). Where the item shares its lines with code or other text it is refused, naming the line, as
  `tyr move` does. Before, it refused every item in a source file. The terminal and web UIs show all
  this before they delete, and why where it cannot be. `duplicate-id` gives the command for copies
  in source files too, and for two of them says first to give one an id of its own.
- `tyr show` of an item in a source file names the code it stands above (`code_below` in JSON).
- Searching for words also looks in text fields such as acceptance criteria: `tyr list --search`,
  `tyr_list`, and Search in both UIs. Such items come after those with the words in the title, key
  or text, and say where: a row ends with `in acceptance`, JSON has `found_in`, and the UIs count
  them beside the matches and before a change of the chosen items. Values of a fixed set, numbers
  and derived fields are not searched. A script that counts what `tyr list -s` gives can get more.
  Queries, rules of the model and lists in documents find what they did. Where nothing in the
  project has the words but a project it lists does, the answer names it (`elsewhere`).
- The web UI's pickers of items to link or refer to offer one with a key before one without where both
  match alike, and every picker leaves
  out what only has the letters typed, scattered, when something holds the words.
- Web UI: an answer that a later search, choice or closed view made old is dropped with its request,
  so that the server stops working on it. In Search it can no longer change what is chosen, and
  the item pane shows the item chosen last without waiting for those stepped over.
- An assistant gets a long document in parts instead of a refusal: `tyr_doc` ends each part with the
  `from_line` of the next, and the first lists the headings. `tyr doc FILE --from-line N` reads
  from a line on. A file of a linked project is refused with the command that reads it there.
- When only the data of an answer to an assistant is over 40 kB, the text comes alone, saying so;
  it was refused before. What is refused still says how to ask that very tool for less.
- `tyr set --check` takes `--title`, `--text` and `--replace` too, and says what `tyr check` would
  then report.
- An argument of the wrong type is named, with what it takes (`` `depth`: expected a number, got
  "x" ``), one given to the wrong tool names the right one, and one text will do where a list of
  texts is expected.
- `tyr create --from` and `tyr_create` with several items show what became out of date beside them
  once, apart from the items; `tyr delete` offers to delete linking items along only where it can;
  `tyr_point` finds a link by its two ends.
- `tyr move` leaves a source file it emptied where it is, since a build may name it
  (`__init__.py`), and says so (`files_empty` in JSON); it removed the file. Of the blank lines
  around a comment that goes, none more stay than stood on one side of it.
- `tyr diff`, `log` and a change report name a changed entry of `externals` by its id
  (`externals[demo/lib].path: ../lib → ../lib2`) instead of showing the whole list.
- `tyr webui`, `tyr mcp --port` and `tyr tui --mcp` load each linked project once, however many of
  the projects use it. Where a product lists the projects that use it, memory grew with the square
  of their number: 20 projects of 1,000 items took 1.5 GB at the start and over 3 GB after a few
  writes, and now take 170 MB and 200 MB; 50 needed more than 5.8 GB, and now take 500 MB. The
  command line and the terminal UI are as before.
- The terminal UI's Review shows both sides of a link whole: the item, a test with the code below
  its comment, and the target with what changed since the review, what did not (its acceptance, for
  one) and the other links to it with their state. The rows name the items by title, the edges say how
  much is out of sight and where in the list you are, and under 90 columns the list stands above.
  The list is shown at first at every width; it started hidden under 120 columns.
- `x` in the terminal UI's Review offers what to do about a link that does not hold: change the
  title or text of its item, change the target, remove the link, or leave it suspect and go on.
- The terminal UI's Review shows links whose targets have only the same small change, such as a value
  renamed in the model, as one row, with every item and link of it beside the list; `R` marks them
  together after asking, `→` shows them to be judged one by one. `f` narrows the list to a type, a
  folder, a document or a query, `F` shows all again, and the list counts what you marked.
- The web UI's Review shows both sides of a link whole too, and has the same answers (**No…**, `x`): a test's code, what did
  not change in the target and the other links to it stand in the cards, no longer the target folded
  under its diff, and the list names each link by its item's title and says where in it you are. Both
  answers are whole at every width, and after the last link none is left on the page.
- The web UI's Review shows links whose targets have only the same small change, such as a value
  renamed in the model, as one row over the others, as the terminal UI does: **Mark 300 reviewed**
  (`R`) marks them together after a question that `Enter` alone doesn't answer, and `→` opens the
  group to judge its links one by one. **Show only…** (`f`) shortens the list to the items of a type,
  a folder, a document or a query, and the list says how many links were marked. When another
  window or program marks what you were looking at, your first answer marks nothing and says so.
  Going to the next of a thousand links takes a tenth of the time. The browser's own find
  sees only the rows on the screen of a list of more than 200.
- The same servers look at each linked project's files once, not once for each project that uses it.
  With 20 listed projects the idle server took 17 % of a processor and now takes under 1 %, with 50
  it took 57 % and takes 6 %; a write in the product is shown everywhere after 0.7 s instead of 2 s
  with 20, and after 2.5 s instead of 20 s with 50. The guide says what to expect
  ([How many projects](docs/guide/several-projects.md#how-many-projects)).
- A change in a linked project is listed once in the web UI's activity: it gave a row for every
  project that uses the changed one too, so that with 20 of them five changes filled the list. A
  window that shows another project names the changed one and its files in that row, and a click
  opens the first item it changed there. A change elsewhere that made the check of the project shown worse is said
  in both UIs: "A change in Pump: check finds 2 more warnings". In a server's `changed` event
  `files` holds the project's own files only; `externals` names the projects it uses that changed,
  and `model` says that its model reads otherwise.
- `tyr projects` (MCP `tyr_projects`) answers also where the project cannot be read since one it takes
  definitions from is missing: each project with its place, and for the missing one what is taken
  from it and what to run. `tyr projects add` records a project that needs a missing one itself, so
  that two projects that take from each other can be recorded.
- `tyr check` says in one line that more than four listed projects are absent, where it printed one
  line for each: a product that lists 20 projects filled the screen with them. A project that something
  here points into, or that is there and cannot be read, keeps its own line. The counts and the JSON
  are as before.
- For scripts: the error of a missing project no longer starts with `invalid model`. Its kind, over
  MCP and HTTP, is `unavailable` instead of `model` (HTTP status 503 instead of 500).
- In the browser **Cancel** asks once more before it drops what you typed, as `Escape` does, in
  every form; and `Escape` leaves the text editor too, where it did nothing. `Ctrl+Enter` saves
  every form, also the fields, **Add link** and **Insert reference…**.
- `tyr impact`, also in the terminal and web UI, lists the items a change affects whose links
  were reviewed since, marks each with what its link needs (`suspect`, `unreviewed`, `reviewed
  since`), names what refers to a modified item in its text ("Refer to a change", `refers` in
  JSON), and counts those that changed themselves instead of passing over them. Changed items
  with another text come first, each modified one with what changed in it (`parts` in JSON:
  `text`, `fields`, `links`, `file`); both UIs put Modified before Added. With nothing changed,
  it names the command for a change not yet made: `tyr trace ITEM --down`. In the browser the
  address keeps the version Impact compares with (`?base=main`).
- `tyr check` names two comparisons on standard error while a git merge is resolved and not
  committed yet (`tyr diff --base HEAD`, `--base MERGE_HEAD`): a side taken whole can drop what
  the other branch wrote, and pass. The guide has recipes for
  [resolving a merge](docs/guide/review-and-history.md#after-a-merge).
- In the browser, typing in a long document, or in the tree's filter beside one, no longer lays
  out the whole document for each letter.
- `tyr projects` shows the version of each project's copy that has version control
  (`at v1.0 (0427f7fd), uncommitted changes`; `vcs` and `describe` in JSON): where to look when
  `check` asks whether a copy is up to date.
- `tyr review ITEM` whose own links are current says when links *to* it wait
  (``nothing to review in R-1's own links; 2 links to it are suspect
  (`tyr review --list --to R-1`)``, `to_these` in JSON), where it said `nothing to review`; the
  terminal UI's actions menu says it too. The hints after `tyr review` and after turning
  `review: true` on no longer suggest confirming everything unread.
- A change inside a long value can be read wherever a diff is shown. A field with a line break or
  more than 40 characters is compared as the item's text is, its changed words marked, in
  `tyr diff`, `tyr log -p`, over MCP, in the change report and in both UIs' Log, Impact and
  Review; the terminal UI cut it at the pane's edge, often before the change. The terminal UI
  also wraps short fields and links, and its `n` stops at a changed word far down a long
  paragraph. JSON is as before.
- A diff in the terminal keeps its columns with wide characters (Chinese, emoji), which ran out
  of them, and never parts an accent from its letter. In the terminal UI a long table cell that
  changed no longer marks every row of its table.
- The web UI's filter **Changed** is named **New since you looked**: it keeps the items that an
  agent or a change on disk touched since you looked. The terminal UI's **Changed since …**
  keeps those changed since a version, and keeps its name.
- `space` `r` in the terminal UI opens Review on the focused item's first link that waits; it
  marked all of the item's links without showing what changed. `tyr review ITEM` still does.
- Over MCP the `project` argument is described once, in the server's instructions, and no longer in
  each tool: the tool list is about 1 kB smaller. A read-only server's instructions now say
  what `project` does too.
- A change refused because the item belongs to another project says how to make it there:
  `tyr --project ID`, over MCP `project: ID`. A project name that fits several projects is refused
  with their ids, and a `project` that is no text with what to give.
- `--readonly` and `--no-mouse`, which go with `--tui`, are refused beside a change (`tyr doc
  --add`, `tyr model --replace`): they were accepted, and the file was written.
- Flags that did nothing are refused: `--all`, `--plain`, `--rendered` and `--containing`, which
  choose what `tyr doc` shows, beside a change of its prose (`--replace`, `--add`, `--move`,
  `--from`), and `tyr model --expected` without a change or `--check`.
- The `next` that a log cut short gives (`tyr log --next NEXT`) is 43 characters for a project, and
  that plus the item's files for an item, where it was 160 to 380. One from before is refused:
  run `tyr log` again.
- A chapter moved with `tyr doc --move` takes the level of its place, its subheadings with it:
  after a heading of level 2 it has level 2, in a new file it is the title. Before, it
  kept its level wherever it went, and a new file had no title. Its items stay as they are; a
  place where one would stand under another heading is refused, with one that works. The answer
  says what went along, what stayed behind and where the chapter was.
- A heading can be named with its line, `Tests:38`, wherever a heading is named (`tyr doc
  --move`, `--before`, `--after`, `tyr create --under` and the others): of two equal headings
  the chapter to move and the one beside it can both be said.
- Over MCP `tyr_assign_ids` answers with what it fixed and the check's counts per code, no longer
  with every finding of the project: the full check comes from `tyr_check`. `tyr check --fix` is
  as before. File mode's instructions name an item's `line` and `end_line` in the data beside
  `file:line-end` in the text.
- A changed key is written where it shows in the same write: `tyr set ITEM key=…` (also of many
  items, over MCP and in both UIs) rewrites the references, lists, tables and link texts that
  showed the old one, all files or none, and `--check` says how many in which files. This took
  a `tyr check --fix` before; a key changed by hand in an editor still does.
- Refusals name what was meant: a key in the wrong case or a letter off (`did you mean
  'SW-BRK-1'?`, also one of another project), an item given where paths are taken (`tyr show`,
  and for `tyr impact` `tyr trace ITEM --down`), words given to `tyr list` as a path or a
  query (`--search`), a single `=` in a query, and a link rule's `to` naming a type that a
  listed project defines (`PROJECT:TYPE`). On the command line an argument is named as its
  flag (`--before`).
- `tyr link` says when the type for these two items goes the other way round and it wrote a
  link of a type open to all (`hint` in JSON), with the command for the one and to undo the
  other.
- What a write reports has the severity `tyr check` gives it, and says when only `tyr check
  --strict` reports it.
- `tyr doc --add` and `--move` say where the text stands now (`line`, `place` in JSON), and
  how to give a title to a new file that has none.
- `tyr review --list` ends with one hint for the changes since the reviewed versions, not one
  for each target.
- `tyr list --select --format json` gives the number of items as `count`. MCP: descriptions
  name the other tools as they are called, and `tyr_create` refuses an empty `items`.
- `tyr log` and the Log of both UIs list a merge that changed items itself, such as a
  conflict resolved by hand, with those items; before, such a change was in no entry. The
  merges looked at count for `--depth`.
- The web UI lists and counts missing links as gaps, apart from errors and warnings, as the
  terminal UI does. `tyr check` counts them by their severity, as before.
- The model `tyr init` writes requires the key of `sys_req` and `sw_req` items
  (`required: true`). Models that are there keep what they say.
- `tyr create` and `tyr move` answer with the place in a Markdown document:
  `created SW-PED-2 after SW-PED-1, reqs/brakes.md:36`, where `create` gave the id, key and
  place in the file, and `move` a line starting with `moved:`. The id is in the JSON.
- A new item put `--after` or `--before` another in a Markdown document (`n` in the terminal
  UI, New after in the web UI) gets a title of that item's level, not the template's.
- The web UI's New after and New downstream open the form of New item, in the document or
  below the item in Browse instead of in the item pane: with the place to choose, the text
  written in the item editor (rich text or Markdown) and the command shown. What is typed is
  kept when the project changes meanwhile, also when the item it was opened from goes.
- In the web UI's Make items Escape and Cancel ask once more when something was given in the
  form.
- README is an overview of tyr; the user guide is in `docs/guide/`, and the release
  archives carry it.
- `tyr link` refuses a link from an item to itself; it was written and then reported as a
  `link-cycle`. `tyr check` still reports one written by hand.
- `tyr move` of many items scans the project once, not after every item.
- The web UI's Review groups the links to review as the terminal UI does: the suspect ones under
  the item that changed, the unreviewed ones last.
- The web UI's **Mark obsolete** asks first when active items link to the item, naming them.
- In the web UI's rich text, `**x**` and `` `x` `` become bold and code as you type the closing
  mark; Ctrl+Z gives back what was typed.
- The title of an item whose text starts with a list entry is shown without its bullet (`- `, `+ `).
- A new item in the web UI, and items made of a document's text there, start without a link that
  nobody chose: what the nearest item of the type links to is first in the list and says so
  (`N-1 Show the time (as R-2)`), and **Create** waits for the choice. It was chosen already, so
  that a requirement counted as traced to a need its author had not looked at. **New
  downstream** still starts on the item it was asked for from.
- A new item in the terminal UI gets no link that nobody chose either: `n` after an item asks for
  the links where it took over all of that item's, and under a heading and for items made of a
  document's text nothing is chosen. What the neighbour links to is first (`as SW-BRK-1`).
- `tyr create FILE --line N --expected CODE` (MCP `expected`) writes above the code of line N
  only while that line reads as it was read; else it is refused with what stands there now and
  the line that code is on. The web UI's **New downstream** sends it: a test put above a function
  while the file changed could go above another one. Where several lines read the same, CODE starts
  with the lines it stands in, such as its class; the line alone is refused then, as it is for
  `tyr move --expected-line`, and the UIs no longer take one of two equal functions for the other.
- A new item downstream (`c`, the web UI's **New downstream**) offers the likeliest type first, the
  same in both UIs: one whose link the item lacks, then the one most such items have below them.
  It was the model's order, so that a type just added to the model came first for everyone.
- `c` in the terminal UI starts on the file that holds the type, as the web UI does, where it
  started on the item's own file until a first item of the type stood below it; the files with
  most items of the type are listed first, in the web UI too.
- After `e` the terminal UI says what the edit changed and what `tyr check` says now that it did
  not before (`changed SW-3 · warning[suspect-link]: the link from T-7 to SW-3 is suspect now …`),
  or "no change". It said "rescanned after editing", whatever had happened.

### Fixed

- The web UI's top bar takes a second line where the window is too narrow for it, also above 760 px. With
  three-digit counts the whole page scrolled sideways up to about 925 px, and Live, the theme and the
  help stood outside.
- The terminal UI's top line never cuts a count: `76 warnings` could read `7`, or be missing without a word.
  The tabs' names and the project's name give way first, then whole counts, the errors last, and `…`
  stands for what is left out.
- An SVG opened in its own tab shows the pictures and fonts its file holds. As before, no script in it runs
  and nothing is loaded from elsewhere.
- A link to an anchor that a document writes itself (`<a id="x"></a>`, `## Title {#x}`), or to a heading in
  HTML, a list or a quote, goes there in both UIs, and a rename or move that takes such an anchor away
  names the links to it.
- The headings after a line that starts with code in three backticks (```` ```a``` is shown ````), and those
  after a comment that holds a fence, are read: they were missing from the outline, from the places a text
  or chapter can go to, and from the links that a rename names. A heading in a comment no longer counts in
  the numbered anchors of equal headings, as on GitHub and GitLab.
- One word changed in a list as rich text changes one line: the web UI numbered `1. 1. 1.` anew, wrote
  `*   ` as `* `, gave nested lists the outer one's bullet, and started a nested list from 3 at 1.
- Two browser windows with the same form open each keep what is typed in them. One text took the place of
  the other's in the browser: after a reload, "Your unsaved text from before is back" stood over what had been typed in the
  other window, and Cancel in one dropped the text of both.
- Rich text keeps two spaces between words, as after a full stop, when a word beside them is edited.
- `tyr diff --field NAME` and `tyr log --field NAME` take a field that only another project they compare has;
  it was refused.
- A report limited to paths says `Only` and the paths beside its verdict; before, only the folded manifest
  named them. Its verdict is of those paths, not of the project.
- `tyr log`, `impact`, `check` and others that take no query no longer advise `-q` for one given as a path:
  they name `tyr diff -q` or `tyr list -q`.
- Both UIs read a link's address with parentheses or, in `<…>`, spaces whole, and a mail address in
  angle brackets as a link; emphasis no longer ends inside an address, code or a formula; a link's
  text holds no second link. A shell's variables (`${HOME}/bin:${PATH}`) are no formula. A text with
  thousands of dollars or backticks that never end is shown at once.
- The web UI's Source of the model keeps the file's line ends: saving a `tyr-model.yaml` with
  CR LF changed every line of it to LF.
- Merging somebody else's change into a text being edited asks where lines repeat so that it isn't
  sure which of them was changed. An entry added between two that start alike could take over a
  change made to the one below it.
- The web UI's rich text keeps formulas and `\$` when the text around them is edited. It took the
  backslashes out: `$S = \{1, 2\}$` was saved as `$S = {1, 2}$`, `$5\,\%$` as `$5,%$`, and `\$5 and
  x\$` as `$5 and x$`, which can read as a formula. Look through formulas in texts edited as rich text
  before. A formula is one piece in the editor now, changed as Markdown. Other
  backslashes stay too, `<`, `+5 V` and the number of a heading (`## 1. Scope`) get none, and an edited list
  keeps its line breaks.
- In the web UI's rich text, End in a paragraph that ends with a reference stays in that paragraph, Enter
  before a reference leaves no line break, and Backspace or Delete between two paragraphs joins them
  where a reference stands. Delete took the reference out instead. A paragraph with a reference
  first in a line is edited as text, not as source.
- The web UI shows an alert with a title (`> [!warning] Safety review`) as an alert, "Warning:
  Safety review", as the terminal UI does. It was a plain quote with the brackets in its text.
- Both UIs notice a tag or a branch that was moved, one fetched too, also in a folder
  (`release/v1`), and in a further work tree: Impact against a tag kept showing what it had been.
- The terminal UI notices a commit made while it computes Impact. What Impact and the list of
  changed items showed stayed as before the commit, until the next one.
- The web UI's editors make one notice of a save with new references, lists or tables. It said to
  run `tyr check --fix`, which was just being done, and a second notice then covered what was left,
  such as a link that became suspect. **Fix what tyr can** says when there was nothing to fix.
- The web UI shows a page opened by its address as when you go there in the app. A document showed
  references to existing items as missing and kept doing so, the item pane's links to other items led to the
  document shown, and 2 (Document) pressed before the items were read opened the list of documents.
  A reference to an item that does not exist is still marked.
- In the web UI's Document opened by its address, the next document chosen, by a link, Go to or Back,
  is shown. The first one after opening the page was not read, and the old one stayed under the new address.
- A letter typed as soon as a form of the web UI is there (Add link, the fields, a text, a new item, a list
  of choices, the query builder, Ctrl+F) goes into it. The first ones were lost. New item and New
  chapter ask the server for their places first; what is typed before that is still not theirs.
- ↑ ↓ in the web UI's Search start at the focused item also when the page is opened by its address with a
  query of more than 200 matches; they started at the first match. They go on
  from it, too, when another item is focused from outside the list, such as by a link in the item pane.
- A `*/` in a text, title or field for a block comment is refused by its name before anything is
  written; `tyr create` spoke of a tyr tag and `tyr set --title` of a full stop. So is a `/*`
  without its end in Rust, whose comments nest.
- A `/*` in an item's text or in a string above it (`/dev/*`) was taken for the start of the
  comment: tags in a `/** */` comment were then written self-closing, and `tyr check` did not
  report it.
- `tyr check --fix` of a query's or table's rows stopped with an internal error where every
  line of the item is a `/** … */` comment of its own.
- `tyr move` out of a source file deleted code that stood between an item's tags. It now takes
  comment lines and blank lines only, and refuses, naming the line, where an item shares its lines
  with code, other text or another item, below a line that ends in `\`, and in a text of a YAML
  file (`run: |`). Comments in a language declared in the model (`%`, `'`, `REM`) can be moved.
- The places above a test function that Move and New downstream offer in a source file are test
  functions: many were lines in a function's body, below a `);`, or an argument of a decorator
  over several lines. `--line` on such an argument puts the item above the decorator.
- `tyr move` into or out of a source file lost the attributes tyr does not know on an item's fields
  and links (another tool's `<tyr-link … x-seen="1"/>`), and a link without a target or a field
  without a name, without a word. The attributes now move along, and what the file cannot hold,
  such as a value of several lines in `//` comments, is named and the move refused. An item whose
  link into another project stands before one into its own can be moved too: it was refused.
- The web UI followed a change of a definition that the project shown takes from another project's
  model only after a reload of the page: its forms offered the values from before. A document that
  shows a linked project's items stayed as it was read, too.
- A write of several files that is cut off in the middle (tyr killed, the computer off) no longer
  goes without a word: `tyr check`, a check over MCP, the UIs and servers when they start and the
  next write say what was being written, which files are written and which are not, by what they
  hold now, and what to do; Check in both UIs says it for as long as it is so. Nothing is repaired;
  the killed process's temporary files are removed by the next write. The report and the exit status of `check` are the same.
- A linked project that was missing when it was needed, its directory gone or its model invalid,
  is joined in the web UI and in MCP over HTTP within a few seconds once it is there. The projects using it
  went on without it, their check included, until another of their files changed. While one is
  missing, each change and each write reads only what changed, in the terminal UI and in a write
  from the command line too; it read every linked project again.
- Both UIs read a change in a linked project also after the model listed its projects in another
  order, or lost one: the change could be taken for another project's, and never shown.
- What is typed in the web UI's New item while the model changes on disk stays where it is typed.
  The form was drawn again with the keyboard in its title, so that the end of a sentence went
  there, or ran as shortcuts.
- A value chosen in the web UI's New item that the model loses meanwhile, renamed by a
  colleague, stays shown as `ccc: no longer in the model`, and **Create** waits for another. The
  form showed the first value of the list, the command below it the lost one, and Create was
  refused. A link whose item may not be its target any more is asked for again.
- The forms that change a title, in the terminal UI and in the browser, offer it as it is written:
  a title such as `Keep \*all\*` lost its stars or its backslashes when another word in it was
  changed. `tyr show --format json` (MCP `tyr_show`) gives it as `title_source` where it differs
  from `title`.
- A title given with `#`s at its end (`Fix #`) keeps them in Markdown, where they closed the
  heading and were lost; a code span in a title written into a list or a table keeps its brackets
  and `<` without a backslash or `&lt;`.
- A task box (`- [ ] `) at the start of an item's text is not part of its title.
- In the browser's rich text, a paragraph selected with a triple click is changed alone. What was
  typed or pasted over it went into the list, quote or paragraph after it, or, before a table or
  a code block, into the paragraph above; **Quote** took the next block along and **Inline
  code** did nothing.
- A read of the web UI or of an MCP client stops when nobody waits for it any more: the page
  was closed or reloaded, or the assistant cancelled its call. Before, it went on to its end,
  for minutes with a query of lists inside lists, and stopping the server waited for it; now
  the server ends its reads 2 s after it is told to stop.
- A change saved in the web UI while another was being written is made though its page is
  closed at once; it was lost while it waited for its turn.
- In the browser an answer that comes late no longer replaces a newer one. When the project
  changed while the tree's filter was being answered, the tree could keep the items of the
  older answer; pins read as another window pinned, or two pins made at once, could hide the
  new pin; and in Search an
  item changed while its added columns were read kept the old value until the list was
  scrolled. A view opened while something else is chosen now reads the later choice.
- In the browser the forms that move an item or a chapter, make an item or change many no
  longer take an answer that was overtaken: a file chosen in Move… while another program
  changed it could offer places by its old lines. The last form asked for is the one that
  opens, also of a new item and a chapter. Change N items… says which file or item changed when its write is refused, not only
  that one did.
- `tyr report --base` took time that grew with the square of the items in a project with a
  finding on many of them: 11 s for 20,000 items with a finding each, now half a second. The
  report is the same.
- `tyr doc FILE --add TEXT --under HEADING` (MCP `tyr_edit_doc`) whose text holds a heading that
  ends the chapter said that the text is under HEADING, though what followed was not. The answer
  names that heading now; it is written as before, and both UIs still refuse it.
- `tyr webui --host` and `tyr mcp --port --host` print, open and register the address they
  listen on. With another than 127.0.0.1 they named that one, which the server refused or
  nothing answered on, and a second `tyr webui` or a `tyr point` did not find the server. An
  `--allowed-host` that is a URL is refused: it never matched.
- A folder among a project's files that is laid out as a git repository (`HEAD`, `objects` and
  `refs`, no `.git` folder), as a clone can bring one, could start a program that its settings
  name when tyr read the history. With git 2.38 or later tyr now starts nothing there, and says
  why there is no history.
- `tyr review ITEM --to TARGET`, the command `check` gives for a fingerprint it cannot read,
  confirms that link; it said that there was nothing to review.
- `tyr mcp` with a model it cannot read (a typo, or a project it takes definitions from that is
  not found) said that there was none and offered `tyr_init`, whose refusal named `force`:
  followed, the starter model replaced the team's. Its instructions and standard error now give
  the reason and how to repair it. `tyr init` over a model says that nothing was written and how
  to change it; `--force` is named on the command line only.
- In the web UI, what you typed after a form was saved, closed or drawn again could run as
  commands. The keyboard is now back where you were, what you type while a form is open goes
  to it after a click on its heading too, and a word typed on the page runs nothing (`e` and
  `R` wait 150 ms for a next letter). Search opened with nothing searched starts in its box.
- Setting a field in the terminal UI wrote over what somebody else had set while the question was
  open, without a word: of an item or a document, from a list, a checklist or typed. Nothing is
  written now; the question says `its Status was changed meanwhile, to draft: nothing written`,
  shows the new value and keeps your answer, and `Enter` again writes it. A change of another
  field does not stop the write.
- `/` in Document of the terminal UI to the item already in focus did nothing: the heading selected
  stayed so, and `space` acted on that. It now selects and shows the item.
- `b` in Impact of the terminal UI lists tags and branches too. A tag's name typed there offered
  only commits that mention it, and `Enter` compared with one of those. A name typed in full now
  comes first, the last row compares with what is typed (`HEAD~3`), and the status line names
  what was taken: `3 items changed since v1.2 (tag, bfd50c4e)`.
- "Mark K-1 obsolete?" in the terminal UI brought the item back when somebody else had marked it
  while the question was open, and the other way round. It now does what it asked, or says
  `K-1 is already obsolete: nothing written`.
- `space` `d` in the terminal UI chose the list again when it wrote: once another program had
  changed the document, another list could go, or a whole one without asking where only an entry
  was meant. A list that changed meanwhile now stays, and the status line says so.
- Where the place chosen for a new chapter or an item was gone when it was written, the terminal
  UI selected another one in the list it opened again, so that a second `Enter` wrote there. Now
  nothing is selected.
- Making items of a document's text in the terminal UI (`V`, `c`) made them of whatever the text
  said by then, when it was saved anew during the questions. It is refused now, and the last
  question lists the items of the new text.
- What another program saved in a file while tyr was changing it (between tyr's read and its
  replacing the file, a few milliseconds) was lost without a word. Such a write is now refused
  with `requirements/a.md changed meanwhile` (kind `conflict`), as a change of many items was
  already; run it again.
- A change of several files that failed put the old text back over what another program had saved
  in one of them meanwhile, without a word. Such a file now keeps what that program wrote, and
  the error names it: `reqs/a.md was changed meanwhile and is left as it is now; every other file
  is as it was`. A file that was emptied and put back also gets its permissions back: one with
  mode 600 became readable by others.
- `tyr ref --list`, `--query` and `--table` whose second write was refused left the first; a
  refused `tyr move` left the folders it had made. Now nothing stays of either.
- `tyr move` to another file, killed between its two writes, lost the item: it was in neither
  file. The file it goes to is written first now, so that it is in both at worst, which
  `tyr check` reports as `duplicate-id`.
- `tyr create --from` (MCP `items`) that failed at an item kept those before it, so that the list,
  repaired, could not be given again. Now all are created or none:
  `item 2 of 2: …; nothing was changed`.
- A write that failed half-way (a full disk) left a temporary file beside the file, and the
  error named that one. It is removed now, and the error names the file.
- A file whose permissions mark it read-only was replaced all the same. Changing, moving or
  deleting something in it is now refused, naming the file. `tyr check --fix` leaves such a file,
  repairs the others and names it in a note. On Windows it was refused already, but as held by
  another program.
- A write to a file that is a link, or behind a linked folder, replaced the link by a file (the
  items of a linked document then stood twice) or changed a file outside the project that no
  scan reads. It is now refused, naming the real file: documents, source files, `tyr-model.yaml`
  and `tyr-index.yaml`. A linked `tyr-projects.yml` stays a link, and the file it leads to is
  written.
- An assistant's request to look at a link that was reviewed meanwhile opened Review with another
  link selected, ready to be marked. Both UIs now open the link's item in Browse and say that the
  link no longer waits for review, or is no longer there.
- `tyr log ITEM`, the Log of both UIs and MCP `tyr_log` list every commit that changed the item and no
  other. They followed line numbers, so they left commits out, or named some that changed
  another item, once a chapter moved, an item went to another file, a file was split or a branch
  was merged: in tyr's own repository for one item in six. The item is found by its id in each
  commit, so more commits may show than before: a renamed file, both copies of a commit picked
  onto another branch. "Uncommitted changes" and the last change that `tyr diff ITEM` names are
  told the same way: a chapter moved around the item is none.
- `tyr review --list` is quicker with many suspect links: 150 of them to items of one file of
  5,000 took 34 s, now less than one. It started git three times for each target.
- `tyr log`, `tyr diff` and `tyr impact`, and with them `tyr report --base`, went through a file
  from its first line for every item in it: about 45 s for the log of nine commits to one file
  of 5,000 items, now one second. A commit that adds or removes an item in a long Markdown file
  is compared faster too. Their answers are the same.
- The web UI's tree by trace shows items that link in a circle (two that refine each other), as
  the terminal UI does: they were missing from it. In both, an item that only hangs below a
  circle is no longer at the top as well.
- The filter of the web UI's tree takes text with brackets, a dot or `&` in it (`Brake (front)`,
  `v1.2`, `R&D`) as text, as Search does; it answered that the query is invalid.
- The web UI shows an item's status also when the model spells the field otherwise (`Status`),
  as the terminal UI does.
- The web UI's tree by trace says where it ends: below its 13th level a row "More below: show
  its trace" shows the trace of the item above it. A longer chain ended there without a word.
- A list of edits (`tyr doc --from FILE`, MCP `tyr_edit_doc` with `edits`) that named a file
  tyr could not read as text (one in Latin-1, a picture, a file without the right to read it),
  as `file` or `to`, deleted that file and said that nothing was changed. Such a file is
  refused before anything is written, with the reason, and a refused list removes only files
  it made itself.
- A refused `tyr move ITEM --to FILE` (MCP `tyr_move`) deleted FILE where it is a symbolic link
  that leads nowhere, though nothing had been moved yet.
- Terminal UI: a field of several lines that your editor saved in another encoding than UTF-8 was
  deleted with what you typed. Its file is kept, and the status line names it.
- `tyr doc --move`, `--replace` and `--add` refuse a file in a folder that is a link out of the
  project, which `tyr doc` refuses to read; they changed it before.
- `tyr doc FILE --move HEADING` moves a chapter whose last item shares a tag block with the item
  after it: the block is taken apart. It was refused with "would change its items unexpectedly",
  as was a chapter with the document's own tag into a document that has one, which now gets a
  clear reason. A move over two files is checked before the first is written, and made in both
  or in none.
- The web UI's form of a new item no longer offers obsolete items to link to, and, when the heading
  or item it was opened at is gone, offers every heading as the place, not the document's end alone.
- A tyr tag typed as text in the web UI's rich text stays text: `<tyr-ref …/>` became a live
  reference after a stray backslash, `<tyr-item>` was refused. `&lt;` reads as `<` in both UIs.
- `tyr set` and `tyr doc` take a text that names a tyr tag as code within a line (between backticks);
  such a text could not be changed.
- A relative `TYR_RUNTIME_DIR` gave each directory tyr was started in a write lock of its own, so
  that two tyrs could write to a project at the same time. Every write refuses it now, saying what
  to set. A relative path in `XDG_RUNTIME_DIR` (`HOME` on macOS, `LOCALAPPDATA` on Windows) is
  ignored.
- `tyr init --index DIR` takes the write lock of the project in DIR too, not only this directory's.
- Accounts without a `USER` variable no longer share one runtime directory in the temporary
  directory, which only the first of them could write to.
- `tyr create --heading` (MCP `tyr_create`) writes nothing when the heading cannot be written: the
  item stayed in the document without it.
- Messages that did not help: the hint for a project to take definitions from that is not found
  is a command that works where a location is there but wrong, too, such as `--local` for a `path:`
  of the model; `link-by-key` says that the target has no id yet, instead of an empty id; what a write says of text out of date has the codes of `tyr check`
  (`stale-ref`, `stale-query`, `stale-table`), not `stale`; of two equal headings, the command line
  names `--line`, and the web UI no flag.
- The command that the error about two checkouts of one project gives, for a project that a model takes
  definitions from, did not help where a model's `path:` led to one of them. It records the
  first checkout for the project that names the second, and can be run as it stands.
- Terminal UI: started in a folder of the project, `n` on a heading or document and Move said that
  they cannot read the document. Move stays at the place chosen, when it is gone back to or a
  document changed, also where the next heading under the same one reads the same: it went to the
  first of them.
- `tyr doc --add` refuses a text whose comment (`<!--`) or code fence is left open, where it would
  hide a heading below it, and an item then stood under another one; text added at the end of a
  document without headings is said to be there, not at the start.
- Terminal UI: the heading selected in the outline of Document stays selected when a file changes;
  the next key went to the item in focus. A field of several lines saved in an editor that then
  fails is kept in its file, and a value kept there before is not written over.
- `?` in Check and Impact of the terminal UI opens the help at a section of their own.
- The terminal UI closed the question of a field whose value was refused, and what was typed was
  gone. It stays open with the value and the reason.
- Terminal UI: a question closed on some errors, and what was typed was gone: a list or table by
  a query that fails, an unknown column, a link that is refused, an unknown version. It stays open
  with the reason. `Backspace` where nothing is typed goes back to the question before, and the
  question for a title says what an empty one becomes (`TODO: title`).
- Terminal UI: when the item a new one goes after is deleted meanwhile, the new item goes to
  the end of that chapter after another Enter, instead of `item not found`.
- Terminal UI: when the item in focus is gone from the disk (a branch switched for a moment),
  the focus goes to the next item of its document instead of the first of the project, the
  status says so, and it returns when the item comes back. An open Move list follows the
  files.
- Terminal UI: a link that an item writes to an obsolete item was missing from its links while
  obsolete items are hidden. It is listed, faint and `(obsolete)`, and the pickers say so too.
- Terminal UI: Go to and the other pickers of items say how many obsolete items that are not
  shown match, instead of only finding nothing.
- Terminal UI: a missing link that the model requires has the same mark (`✗`) in the panes as in
  the tree; it was `!` there.
- `tyr create` (MCP `tyr_create`) refuses a new file in a folder that is a link to one outside the
  project: it wrote there, where tyr reads no items.
- New downstream in the web UI reads the places of a file typed in its **File**: a new document
  is said to be one.
- `tyr create` with `--doc-title` or `--intro` (MCP `tyr_create`) leaves no file with the title
  alone when the item cannot be written.
- A click in a required text field of the web UI's form of a new item no longer looks for an item
  of the field's name.
- `tyr review` of many links in one file writes the file once: 2,000 links in a file of
  800 kB took 27 s and now take 0.1 s. While it ran, every other write to the project waited, and
  gave up after 30 s. The bytes it writes are the same.
- A link or shown field added after another one in a file with CRLF line endings left one line
  ending of the wrong kind on either side of it.
- Add link in the web UI says that the link is there already; it said "Linked".
- Move… in the web UI also moves into a new file.
- Enter in the web UI's Go to no longer also presses the button that was used before it.
- `tyr impact`, also in the terminal and web UI, lists the affected items of the other
  projects the model lists, sums them up per project, and says when some may be in a
  project that is not available. In a product that its customers' projects link to it left
  their items out and didn't say so. It no longer lists changed items of a project that
  only an external lists.
- `tyr obsolete` lists the items of the other projects the model lists that still link to the
  retired item, with a finding per project; it named only the project's own. `tyr obsolete`
  and `tyr delete` say when links may be in a project that is not available, and a refused
  `delete` names another project's item as `PROJECT:KEY`.
- The web UI offers a project the model gains while the server runs, and one that becomes
  available; it took a new start.
- Current in the web UI shows a link made in another project at once: it kept the trace from
  before until something else changed.
- The web UI's Add link, the links in the form of a new item and the builder of references,
  lists and tables offer the items of other projects the model lists. Add link offered none
  for a link into another project and cut off a `PROJECT:KEY` typed in full, and the form
  said "no item to link to yet".
- The terminal UI's pickers no longer choose something you did not name: a key typed for an
  item that is not offered (obsolete, say) says why instead of choosing another item, and a
  new item's required choice, `Set field` and Search's builder open on the value there is, or
  on none.
- An argument that an operation does not take, such as a misspelt one, is refused by name over
  MCP and HTTP and in the lists `--from` reads; it was ignored, so that `links` in a list for
  `create` made items without their links.
- Several items with a `line` each in one `tyr_create` or `create --from` go above the code
  that stood there before the call. Each line was read in the file as the items before it had
  left it, which put an item above other code, even inside a function. A line that no item can
  go to is refused before anything is written.
- tyr refuses to write to an item in a blockquote, or to put anything next to it: `move`,
  `create --after` and `delete` split its tag blocks, and a link was written outside the quote.
- tyr no longer writes around an unresolved merge conflict: a write to such a file is refused,
  naming its line, unless it takes the conflict away (`tyr set ITEM --text`, `check --fix` of a
  generated table).
- An id that two items have, as after copying one, is refused, with both places, where an
  item is asked for: `set`, `move`, `obsolete`, `delete` and `show` took the first of the two
  without a word. A write refuses the copy by a key of its own too, also as a link's target.
- `tyr set --text` and `--replace`, and the web UI's editors, change a text whose lines end
  in spaces or that has several blank lines in a row: such a text could not be saved. Lines
  that stay keep their bytes; a changed line is written without the spaces at its end, so
  a line break made of two spaces goes with it.
- A heading that ends in `C#` keeps its `#` in outlines and in the web UI.
- In the web UI's Document, **Edit** on the text between items can be clicked (the text lay
  over it), the text of a new item wraps, and the lists at the caret stay inside the editor.
- The web UI's forms open with the keyboard in them, so that letters typed at once are
  text, not shortcuts: an item's text and fields, a link, the query builder, **Insert
  reference…** and the model's text. On a form's buttons letters are no shortcuts either, and a refusal about a new
  item's file puts the keyboard there.
- The web UI's **Rich text** keeps what it damaged when saving: the paragraphs of a quote
  (written as one, without a space between them), a list item's second paragraph and a list
  under it after a blank line (put after the list, or under the wrong item), the line break
  of Shift+Enter (dropped; written as a backslash at the line's end, which the web UI now
  also draws as a break), and code in several backticks (split over two lines). A line of a
  paragraph whose first word is changed stays a line.
- Ctrl+Z in the web UI's rich text takes back every change, also what a button, the block
  menu or a rule such as `- ` made: the browser's undo stopped at those, or left an empty
  list. Ctrl+Shift+Z and Ctrl+Y bring it back.
- Text pasted into the web UI's rich text is put in as it will be saved: a table becomes a
  Markdown table (its cells ran together into one word), paragraphs and lines pasted in a
  list become items (they were joined), and an image left out is said. HTML dropped into
  the editor goes the same way.
- A text the web UI's rich text can't keep as written opens as Markdown, with the reason
  above it, and a change it would not write as shown turns it to Markdown with a warning,
  where such text was damaged without a word. Text both bold and italic (`***a***`) can be
  edited as rich text and is drawn so. Bold and italic also stay on code, links and
  references when a text is edited (code that was all of a bold text lost its bold).
- The web UI's `@` finds the items of the other projects the model lists too, and says which
  of these are not available. A reference to one no longer shows as missing.
- The web UI's `@` finds items by their titles in any case (only lower-case words matched),
  and says when none does.
- Creating an item asks for its key wherever it is made. Where the model leaves the key
  optional, the terminal UI and the web UI's Make items wrote none without asking, and the web
  UI's New after and New downstream wrote one without showing it. Now each shows it, filled
  in with the same next free key; clear it for none. A key taken meanwhile is refused at its
  question, the other answers kept.
- A form open in the web UI's item pane is no longer closed, with what was typed in it, by a
  write elsewhere in the project.
- The web UI says when the model can't be read any more (left invalid on disk), in every
  perspective and with the error: it showed the old items as live and checked. An assistant
  over MCP is given the error too, not what was read before, and `tyr tui --mcp` says it.
- A web UI page left open while `tyr webui` was started again shows the project as it is: it
  kept the old content, also through later changes, while its notices reported them. Until
  the new address is opened, it says that it is signed out.
- The web UI's keys work after an entry of a list the browser offers under an input is taken
  in Chrome (a file in New downstream, say): the form took no Escape or Ctrl+Enter any more.
- The web UI's Make items form no longer loses what was typed when the document changes
  meanwhile.
- The web UI's New after and New downstream no longer fail for a type whose first unique
  field is derived.
- `tyr diff`, `tyr log` and `tyr report --base` compare link rules that share a name one by
  one (`links[verifies#2].require_incoming`). The second was compared with the first, so
  changes nobody made were listed and the real one was not.
- `tyr move` within a Markdown document keeps the blank line between the text above and the
  text below the item it takes out (the two could become one underlined heading), and a
  byte order mark at the start of the file.
- `tyr move` there and back leaves a file laid out as tyr does as it was: out of a source file
  no empty comment line, empty comment or blank line at the end stays behind, and in a Markdown
  document no blank line is added or lost after an item in a list's entry or right above text,
  at the end of the file or at its top. Of several blank lines above a heading, an item created
  or moved under the one before now keeps all but the first below it. An item put after one
  whose comment stands above a function no longer takes the function from it.
- Terminal UI: Move no longer says that an item alone above its function stands after the item
  of the function before; that is a place of its own.
- Web UI: Move and the form of a new item name the title of the item a place is beside, not
  only its id, and New downstream starts with the file of the nearest item that has one of the
  type, not with the first file.
- `tyr move` takes an item out of a tag block it shares with another: each gets blocks of its
  own (it was refused with "would change it unexpectedly"), also where `tyr create` or
  `tyr move` puts an item next to it. Tags that share a line are refused with what to do.
- `tyr delete`, also with `--keep-text`, of an item that shares a tag block with the one before
  it took that one's closing tag along; with the one after it, it was refused. Now the others
  keep every byte. It refuses, with what to do, an item with other tags or text on a line with
  its tags (it deleted them too) and one that another item opens in, and keeps a blank line
  between the text above and below the item, as `tyr move` does. `delete`, `obsolete`, `link`, `unlink` and
  `set` of a field write nothing if another item of the file would lose its closing tag.
- A heading in an HTML comment no longer ends a section that `tyr doc --move` moves, or takes
  what goes next to a heading.
- A write went on without the project's write lock, without a word, when tyr could not use
  its runtime directory (writable by others, not possible to create), so that two programs
  could write at once. Now it is refused, saying what is wrong with the directory and how
  to make it right; commands that only read still work. `tyr init`
  and `tyr projects add|remove --local` take the lock too.
- The copy of a duplicate id was also reported as missing its links, and counted by
  `coverage` (KI-8).
- `tyr report --base` failed when an external project is in a git repository of its own;
  it now leaves that project out of the comparison and says so.
- A table whose query fails says why in a document and in the terminal UI, as a list does.
- The web UI says it too where an item's text holds the table or list, which was an empty frame.
- The web UI shows the commands in its error messages, notices and problems as code instead of
  between backticks.
- The terminal UI shows a message longer than its line on up to three rows: it was cut, so on a
  narrow terminal the note on a new or moved item's title level could not be read.
- The terminal UI's Impact says which external projects the comparison leaves out.
- Going to the changes of an item an agent pointed at, when Impact does not list it, shows
  the first change and says so in both UIs; the web UI waited for the item.
- `tyr diff -c COMMIT` shows the changes of definitions taken from another project, as
  `tyr diff --base` does.
- A rule this project adds to an event type taken from another project is no longer shown
  a second time as the other project's change, by `diff` and `report --base`.
- `tyr log` no longer says "No commit changed an item." under an uncommitted change of the
  model.
- The terminal UI's Log compares a commit of an external project's own repository also when
  that project's model sets no `vcs:`.
- The web UI's Log shows what a commit or an uncommitted change did to the model (it said
  "0 items"), and compares a commit of an external project's own repository in that project
  (it said "unknown revision").
- `tyr log` lists a commit of a repository that two external projects share once, also when
  another commit has the same date; after a commit, the web UI's Log chooses the new one.
- `tyr doc --move HEADING` left the chapter's items behind, and `tyr doc --add` and
  `tyr ref` with `--after HEADING` wrote before them, when a code block of an item held a
  line such as `# comment`: it was read as a heading that ends the chapter.
- The same three stopped at an item without a title whose text has a heading further down, such
  as `## Notes`. Only a heading the item's text starts with ends the chapter now.
- `/` in the terminal UI, and a pin, did not open a file without items while an item of
  another file had the focus: that item's document came back at once. `/` lists the documents
  that hold only references or lists too.
- `n` in the terminal UI, with a heading, a file or a folder selected or a document without items
  open, wrote the new item after the item focused before, in another chapter or file. It now
  goes where the row is (Added, above); on a folder or a project nothing is written, and the
  status says what to do instead, as `a` and `c` do on every such row.
- An error threw away every answer given for a new item in the terminal UI. A key that is
  taken, or a value the model refuses, is now refused at its own question, and any other
  error reopens the last question with the reason, where `Enter` tries again.
- What is typed in the web UI and not saved stays, in every form, also after a reload,
  another document or another perspective: the text between items, a new item and the
  model's text were lost, mostly without a word. A new item not finished is offered with
  **Continue** over Browse and Document. The form of the fields and Add link closed when
  the item or the model changed: they stay open, and a field changed on both sides is asked
  about. Escape in the model's text asks once more, and a change of the file
  while it is edited is said at once. A draft nobody goes on with is dropped after 30 days.
- The web UI shows what is there now in more places: the item pane names the document an item was
  moved to and that document's changed fields; a key changed elsewhere is said (R-2 is now R-20)
  and leaves an open text editor alone; `2` with no item selected opens the document that was open;
  Esc empties Search's matches with its box; an item's unsaved text shows in Document and Search
  too; **Keep mine** counts every line it drops; a save that waits for another tyr says so until
  it is done.
- `tyr point` at an item of another project opens it there in the web UI, and no longer counts
  windows the browser only keeps for going back.
- The web UI gives the keyboard back to **Edit** after the fields are saved or cancelled, shows
  typed values as text rather than as placeholders, and offers the handle for **Make items…** at
  tables too.
- Errors in the web UI no longer name `tyr doc … --outline` and other commands that are of no use
  in a browser.
- Quitting `tyr tui --mcp` while the assistant's write was under way cut it off, between two files
  or before its answer. `q` gives the terminal back and waits until the write is made and
  answered, 30 s at most.
- `kill PID` (SIGTERM) left the terminal in the terminal UI's screen with the mouse on, until
  `reset`. On Linux and macOS it now ends the UI as `q` does.
