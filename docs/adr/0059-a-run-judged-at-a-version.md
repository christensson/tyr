# ADR 0059: A run judged at a version

Status: accepted (2026-12). Extends ADR 0044 (events) and ADR 0041 (the baseline report); uses
the version of a project of ADR 0058.

## Context

`tyr events` judged a run by the project as it lies on disk. The results of a release could be
judged only on the day of the release, or in a checkout of it: later a requirement added since
has no result, one reworded since is an outdated pass, and `--strict` fails. A team archives the
results of v0.9 and is asked for them a year later; it needs the answer of that day, and
to be able to show that it is that answer. With another project involved, a checkout of this one is
not enough: its product has to be at the version it had then.

## Decision

- **`--head REV`** for `tyr events`, and for `tyr report` without `--base`: the word that `diff`,
  `impact` and a change report have for the version looked at. The run's files are read as they
  are now, since results are most often made or archived after the commit they are of.
- **All that judges is of that version**: items, links, model, and each external project at the
  version that stood for it then, found as for a change report (`Across::at`, ADR 0058). A run
  is on another version when its commit is not the one judged, and what changed "since the run" is
  what changed up to the version judged.
- **Read from version control only.** The version is written out into a temporary directory, with its
  submodules, and scanned there. The way of a change report, the working tree with what differs
  read at the version, trusts the working tree for the rest, which can hide a difference: a
  file git was told to take as unchanged, a sparse checkout, a model or ignore file added in a
  directory. The other projects are those the version's model lists, where it lists them.
- **What cannot be read is refused or named.** For the project itself, tyr refuses: no version
  control, a revision not in the history, a model that does not load or has no event types there,
  a file whose text git does not hold (Git LFS), a submodule whose recorded commit is not here. A
  change report may leave such a file out and still be of use; here it would be a requirement
  silently not judged. A submodule that is not checked out gets a note, as it does not judge
  now either. An external project is read as it is now, or left out where it is gone, with the warning
  `external-version-unnamed`, so that `--strict` never passes on evidence that cannot be made
  again. One code for every reason, each in its message: what to do is the same. Only for a
  project the run rests on, as twenty others say nothing about it: one whose items or links it is
  judged by, one that definitions come from, and for a rule that follows links those the model
  lists and those that a link of these leads into. Reports name the same ones and the listed
  ones, and never another customer that only the product lists (`users::rests_on`; amended
  2026-12).
- **The baseline of a version is that of its checkout**: the same bytes as `tyr report` in a clean
  checkout of it, with its externals at their versions. The manifest names the commit, and no
  other place says that the report was made from elsewhere. What differs is said in the manifest
  and notes: a project taken as it is now, a template that changed since. Its messages about a run
  say `which this report is of`, not `the last commit`, so that they are true in both (2027-01).
- **Without `--head` nothing changes**, but that the `events-other-commit` warning ends with the
  command that judges the run at its version.

## Alternatives turned down

- **Judging each run at the commit it names, by itself**: one report would mix requirements of
  several versions, and a run on an old commit would pass for a release it is not of.
- **An external project's version as an argument**: a second place that says what the model at
  that version says, and twenty of them.

## Consequences

- Three limits, none of them silent for a run's verdict: a version whose template or `uses:` source
  is gone from the directory now is refused; a project in a directory of a submodule, without a
  `version`, is taken as it is now with the warning; and the section "Since" of a report is
  `tyr diff`'s, which looks for nested projects in the directory as it is now.
- Where a project another one lists in turn is found is taken from that project's model at the version, where
  that is in this repository (2027-01), else from its model as it is now. One in this repository that the
  version lists and does not hold, or could not read, is left out with the warning, as in a checkout of it; it was
  judged as it is now.
- A release made before its model named the `version` of a project in another repository
  keeps the warning: nothing can tell what it was judged with. The remedy is for the next release.
- A shallow clone needs the release's commit (`git fetch --depth 1 origin tag v0.9`).
- The terminal UI judges at a version through the same function (ADR 0060).
