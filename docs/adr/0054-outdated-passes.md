# ADR 0054: Outdated passes

Status: accepted (2026-12). Adds to ADR 0044 (events), whose list of things left for later
named the target's fingerprint per event; uses ADR 0006 (reviewed links) and ADR 0041 (the
project as another version holds it).

## Context

`tyr events` said `pass` for a requirement whose tests passed, whatever happened to the
requirement since. A requirement reworded from 9 s to 5 s kept the pass of a test that had
measured 7 s, and a gate on `tyr events --strict` let the release through. Two things in the
project can say that a pass is of another wording: a reviewed link that is suspect, and the
commit the run names.

## Decision

- **A status, `outdated_pass`** (`outdated pass`), for an item whose every linking target passed
  but where one of those passes is not of the present wording. `--strict` does not accept it.
  Only a pass becomes one: a failure, a result not concluded and a missing one stay, and an
  item out of scope of the run (ADR 0046) stays out of scope.
- **The target keeps its own outcome.** It did pass; what is in question is what that shows
  of the item. The mark stands at the item, beside the target's name.
- **A suspect link marks a pass**, found by the rule `tyr check` has. A link never reviewed
  does not: it says nothing of a change.
- **A pass over a link with no review recorded stays a pass and is told as one** (added
  2026-12-30): beside the number that passes and at the test, only where the model reviews the
  link type. No gate of a run fails on it; `tyr check --strict` fails on the link. One doubt stands
  beside a count, no more: a line of six is read by nobody.
- **A change since the run marks a pass**, where the run's source names a commit (`role:
  commit`) other than the last one: tyr reads the items as that commit holds them and compares
  the item and the test with the present ones by what a review counts (the fingerprint), so
  that a line ending, a moved item or a new link is no change. It needs no `review: true`. One
  run in which both read as they do now is enough.
- **Only what is known marks a pass.** Without version control, without a commit in the source,
  with a commit that is not in the repository (a shallow clone) or cannot be read, for an item
  of another project than the commit's, and for a test that the commit does not hold (so the
  run's files were not that commit's), the result counts as always, and tyr says that it is
  not known. An item that the commit lacks counts as new since the run only where version
  control holds its file now, and every file that differs there could be read: else it may
  have been there (a submodule, an ignored file, one that Git LFS keeps elsewhere). Every run on another commit warns (`events-other-commit`) and so fails
  `--strict` in any case.
- **A run on the last commit is compared with nothing**, so how its files were checked out
  cannot matter: line endings, a shallow clone, a merge commit. So is a run whose results alone
  were committed since (ADR 0055).

## Alternatives turned down

- **A flag beside `pass`** for an outdated one. A script that counts `pass` would count too many. With a status it
  counts too few, which somebody notices.
- **Making the test `not concluded`.** It hides that the test ran and passed, and the way out
  (judge the test, run it again) is another than for a result that is missing.
- **A warning for uncommitted changes.** Most teams test before they commit, so the run saw
  the changes; tyr cannot tell. It is said in a line, which names the items of the run's passes
  that differ (added 2026-12-30: with every edit of code it was the same line, and nobody read
  it), and fails nothing.
- **Comparing texts.** A new line ending or a moved tag would mark passes, and a mark that is
  often wrong is soon ignored.
- **Asking git for each item.** The cost would grow with the results. One scan per commit does
  not, and what a commit holds never changes, so it can be kept.

## Consequences

- A gate can turn red with a new version of tyr: with `review: true`, `tyr events --strict` now
  fails where only `tyr check --strict` did.
- A change of the code under test, or of a test's code below its item, marks nothing. That the
  run was on another commit is said by `events-other-commit`.
