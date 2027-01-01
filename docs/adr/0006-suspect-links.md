# ADR 0006: Suspect links

Status: accepted (2026-12): the model settings, the fingerprint, the checks,
`tyr review` with the reviewed version, the marks and the review action in `show`, `trace`
and the TUI, and the TUI's Review perspective. The brake example uses them; tyr's own
requirements do not (yet). Amended 2026-12: the version reviewed is found from the
commit that wrote the fingerprint; the UIs look up one link's. Amended 2026-12 again: the
fingerprint counts the item type and carries the version of its calculation (`v2:`);
`check --fix` writes an older one that still matches in the current form. Amended 2026-12
once more: a review confirms what was read (`expected`). Amended 2027-01: what of the link's
own item changed since its review is told. Extended by ADR 0057 (one
confirmation for the same small change) and ADR 0064 (links pointed at another item).

## Context

In safety standards (ISO 26262, IEC 62304, DO-178C) a trace link is only as good as the
review behind it. When an upstream item's text changes, every link to it must be reviewed
again: the downstream item may no longer satisfy the changed requirement. Tools mark such
links as *suspect* until someone confirms them.

## Decision

- Opt-in per link type: `review: true` on a link type in the model is the whole switch.
  Without it nothing is checked, shown or written, and a `reviewed` attribute in a file is
  kept and ignored.
- A link records what its author reviewed: a fingerprint of the target,
  `<tyr-link type="refines" target="…" reviewed="v2:sha256:…"/>`: the first 16 hex digits
  of a SHA-256 over the target's item type, its cleaned text (`formats::clean_block`
  output, which ignores comment markers, indentation and line endings) and its field
  values in name order, so that reformatting does not make links suspect. A field marked
  `suspect: false` in the target's own model (such as a status) is left out. A longer
  fingerprint written by another tool is compared by its first digits. The item's own
  links, its place (file, line) and whether it is obsolete are not part of it.
- **The fingerprint carries the version of its calculation** (`v2:` before `sha256:`), so
  that a change of what it counts never turns every reviewed link suspect at once. The
  first form, written without a version (`sha256:…`), did not count the item type: a
  type changed with no word or counted field changed went unnoticed where the rules allow
  the new type. A link holding a fingerprint of an older form is compared by that form's
  calculation: one that no longer matches is `suspect-link`; one that still matches
  stays reviewed and is an `old-fingerprint` warning, and `tyr check --fix` writes it in
  the current form. That records the same review, not a new one: the target is what the
  reviewer saw by everything the old fingerprint counted. A changed target stays suspect
  and asks for `tyr review`, which writes the current form. Rejected: a blanket `tyr
  review` after the upgrade (it would confirm the links that were really suspect), and a
  separate `tyr review --migrate` (a second command for what `--fix` does for text tyr
  owns).
- `tyr check` reports a link of a reviewed type whose target's fingerprint differs as
  `suspect-link`, and one without a fingerprint as `unreviewed-link` (both warnings;
  `--strict` makes CI fail on them). `check --fix` writes no fingerprint of its own: one
  asserts that someone looked. It only records again what was reviewed, where its own
  fix changed the target's text but not what it says (a plain key made a reference, ADR
  0018), or writes a fingerprint of an older form that still matches in the current form
  (above).
- `tyr review ITEM|PATH… [--link TYPE] [--to ITEM]` (and a TUI action) writes the
  current fingerprint after a review; `tyr review --list` lists what needs review. `tyr
  create` and `tyr link` write a fingerprint for a reviewed type, but never for a link that
  `--instead-of` points at another item ([ADR 0064](0064-links-pointed-at-another-item.md)), nor
  for several written at once ([ADR 0052](0052-many-items-in-one-change.md)). (Chosen over `tyr link
  --review`, which has no bulk form for adopting the feature.)
- **What was read is what is confirmed.** A fingerprint asserts that someone read the
  target, so a review may name what was read: `expected`, the target's hash as `show` gives
  it (ADR 0022). A target changed since is refused as a conflict and nothing is written; the
  link stays suspect. Both UIs always send it, read before the change they show, so a change
  made between the two is refused, never missed; then they show the new text and ask again.
  On the command line and over MCP it is optional, as in the other operations: `tyr review
  PATH` confirms many links as they are. The hash covers the whole item, so a change of a
  field that does not count (`suspect: false`) asks once more too. (Until 2026-12 `review`
  had no `expected`, and the UIs confirmed what the file held at that moment.)
  Rejected: giving the hash in `review --list` (`show` has it, and the list's reports are
  compared by teams), and recording the version read in the link (the fingerprint is it).
- **No review of a text that is not written** (2026-12-31). `create` writes no fingerprint while the
  new item's title or text is its template's placeholder. Its price: whoever creates first and writes later
  reviews that link once.
- **A review is of two texts** (2026-12-31). The source is not watched: a later change of it asks
  for no review. But at the moment of a review the person judges a pair, so the UIs also send
  what they showed of the link's own item (`expected_item`), and a change of it since is refused
  as one of the target is. It is compared by its fingerprint, not its hash: another of its links
  marked or added, or a line moved, asks nothing.
- **The source is still not watched, but told** (2027-01-01). Where the reviews are listed with their
  commit, a link says when its own item changed since, and in what; a change report counts the
  reviews that stand though their item changed since the base, and names a link that had another
  type when it was reviewed. It is no warning, and no link waits by it: in a trial half of the
  reviews were older than their item's last change, most for a new rationale. So it is said only
  where somebody asks for the reviews or for a change, not at the write. Rejected: making a
  review suspect when its link's type changes (the user's decision of 2027-01-01: the review goes
  on counting). What is kept of the commit is the item as it was, not the answer: the item can
  change again without a commit.
- **A change under the reader asks once more** (2027-01-01). Both UIs draw a change by another
  writer as it comes, and the hash they send is then the new text's: `R` pressed a moment after
  would confirm a text nobody read. So the first `R` after such a change of the target or of the
  link's own item, while the link is shown, marks nothing and says so; the next one marks. What
  the same UI wrote itself asks nothing. It uses no clock: how long a text must be on the screen
  to be read depends on the reader, the text and the machine, and a key pressed just before the
  change is drawn is as wrong as one just after. Its price: who has read the new text at leisure
  presses `R` twice, also after a change of a field that does not count, as for the refusal.
- **A new link from a form records what the form showed** (2026-12-31). Whoever links one item
  to one other has read that one as it is: true of a command and of an assistant's call. In a
  form time passes between the choice and the write, and a target changed meanwhile was recorded
  as reviewed. The forms now give the target's hash as it was when it was chosen (`to_read` of
  `link`, `links_read` of `create`); if it differs the link is written unreviewed and the answer
  says why. A call that gives no hash is taken as a command's, except from a form (the terminal
  UI, a browser's session known by its cookie), whose link then waits for a review: a form that
  forgets it can only ask once too often. Rejected: refusing the write (the list the target is
  chosen from again shows only its key and title, so the second Enter is a habit), and never
  recording a review from a form (every link confirmed twice). The hash also covers the target's
  own links and their marks, so in those seconds a link too many may wait.
- The fingerprint names no version of the target, but with version control the version a link was
  reviewed against is found from it (`api::history::reviewed_version`): the newest
  commit that changed the target at or before the newest commit that wrote the link's
  fingerprint into its file, when the target has that fingerprint there. Failing that
  (not committed, history rewritten, the target renamed or not as reviewed there), the
  newest commit that changed the target after which it had that fingerprint, looked for
  from the last commit back to the target's first. `tyr review --list` gives it, and the
  `tyr diff --base` that shows what changed since; the TUI's Review perspective shows
  that diff beside each link. A link reviewed before its target was committed has no
  such commit, and is shown with its target as it is now. The target's commits are found by
  its id (ADR 0007), so none of them only moved the lines around it.
- Amended 2026-12: until then the version was always the newest commit after which the
  target had the fingerprint, from the last commit. The two differ only when the target
  came back to the reviewed text after the review, then changed again; the diff is the
  same, and "Reviewed at" now names the version reviewed. Naming the newest one again is
  open for a future version: `reviewed_from` chooses where the walk starts, and starting
  it at the last commit gives that answer.
- Each version is compared by the model as it is now, then by the models of its time (added
  2026-12): a fingerprint depends on the model, which says what a field's values are
  and which fields count. After a value was renamed the model of today does not give an old
  version the fingerprint it had. The models are those of the commit that changed the target,
  of the one that wrote the fingerprint (the model may have changed where the target did not)
  and of the last commit; when none of these gives it, every other model the history holds
  (the link was moved to another file since its review, so that the commit of the review is
  not known). Reading by more than one model names no wrong version: equal
  fingerprints mean equal content. One that does not load is passed over, and then the reason
  given for a version not found says what may have happened, not what did.
- Links whose targets have only the same small change since their review (a value renamed in the
  model, a key, a heading level, line breaks) are listed as a group and confirmed together, after
  one look ([ADR 0057](0057-one-confirmation-for-the-same-small-change.md)). They are suspect
  until then.
- When a link was reviewed is not in the file: the fingerprint says of which text, and the history
  says in which commit it was recorded. `review --list --all` and a report with events name that
  commit: the one after which the item has the review and before which it has not, on every line
  of history it came by, compared item by item (id, target, fingerprint) and never by lines of
  text, since two links in a file can hold the same fingerprint, and a file renamed or an item
  moved records nothing. It is called what it is, the commit that recorded the review, never the
  person or the day that judged; where it is not known, the reason stands there and no commit.
  The history is read once for all links of a project.
- The source is not watched. A change of the item a link starts from, or of the code of a
  test, marks nothing: each edited sentence and each repaired test would ask for a review of
  links nobody doubts, and people would learn to confirm unread (in 200 commits of tyr, 142 of
  1,620 tests had other code below an unchanged item). The report of a change says it instead:
  what each review followed, which reviews stand though their item changed, and which tests have other code below an item that stayed.
- Amended 2027-01: a review can be taken back (`--undo`), by a person or an assistant, since it only
  makes more links wait. The link gets the mark it had before, read from the history, so that what is
  to be judged again is the change since then; a mark is never guessed, and none that holds for
  the target's text of now is written: the link must wait afterwards. A UI takes back only the mark
  it made, while the files hold it.
- `tyr impact` (git) already lists what a change touches and what lies downstream. It is the
  reporting half of this design and works without fingerprints.

## Constraints on other features

- Edits keep attributes tyr does not know, on every tag, byte for byte (SW-EDIT-2, tested
  in `edit.rs`). A fingerprint added by a later version or another tool survives.
- Link attributes are free for this use: the parser accepts unknown attributes on
  `<tyr-link>` without a diagnostic.
- Text normalization lives in one place (`clean_block`), which a fingerprint would use.
- Diagnostic codes are an enum with a reference page; a `suspect-link` code fits in.
- Marking an item obsolete (`tyr obsolete`) only adds or removes the `obsolete` attribute
  on its open tag and leaves its links, with any attributes on them, untouched. A link to
  an obsolete item is already reported (`link-to-obsolete`); a fingerprint would not need to
  change for it.

- Links into external projects (ADR 0009) carry a `project` attribute beside `target`. A
  fingerprint fits beside both, and matters most there: the other project changes on its
  own schedule.

## Consequences

- Suspect links need no change to the file format beyond one attribute, and no storage
  outside the files.
- `tyr impact` still covers "what does this change affect" for projects in git; suspect
  links cover "what has not been confirmed since", with or without version control.
