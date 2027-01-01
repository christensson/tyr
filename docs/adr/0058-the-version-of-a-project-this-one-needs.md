# ADR 0058: The version of a project this one needs

Status: accepted (2026-12). Amends ADR 0009 (the version of an external project may be named)
and ADR 0048 (a taken definition at an old commit). Builds on ADR 0013 and 0056.
Extended by ADR 0066 (a diff narrowed by a query).

## Context

A link into another project is judged against the copy of it found on this machine, whatever
version that is (KI-20). With an older or newer copy a right link reads as dangling or
suspect, and the advice of the message, followed, costs the link or a review. A submodule pins
the version, but not everybody uses one: a product used by twenty projects, each perhaps on
another version of it, is one clone with one checkout out. And a report on a change said of a
project in another repository that what changed in it is not known, as nothing recorded which
version the base was made for.

ADR 0009 turned down a lock file listing the external items: a second source of truth, with
merge conflicts. One line in the model, written by a person, is neither.

## Decision

- **An entry of `externals` may name a `version`**: a tag or a commit of that project's
  repository. It is optional. Without it no version control runs for it, and every verdict
  is as before.
- **What is compared is the content**, not the commit: the model file and every file with a tyr
  tag, line ends aside, the files here that are untracked or missing included. A later commit
  that changed the README is still v2.0; an uncommitted change is not. A submodule is compared
  with the commit the version records for it, in the same way.
- **A match is never claimed that was not checked.** The states are the same, another, not in
  the copy's history, and not compared, with the reason (no `vcs`, no repository, a name that
  can move). All but the first give one warning, `external-version-differs`, at the model; an
  error with `--require-externals`, as for a project that is not there.
- **A message judged against another version gives no command**: it says to get the version
  first, and `check --fix` writes no text taken from that copy, nor empties a list or table that
  finds nothing in it. The severity stays, as nobody knows yet whether the link is right.
- **A version belongs to the project that names it.** The state is kept with the workspace's
  own list of externals, never with the shared copy (ADR 0056); a server's round keeps what it
  compared, so that twenty projects naming one version of a copy cost one comparison. Only the
  opened project's model counts: what another one needs is for that project to say.
- **It is found when the snapshot is made**, since `check` reads nothing outside it, and again
  when the project is read again or the times of the repository's tags, packs and last fetch
  changed.
- **It tells what stands for an old commit.** `report --base`, `diff`, `impact` and the
  definitions a model takes ask one place (`vcs/across.rs`): the same repository is read at the
  commit; a nested one at the commit recorded for it; else the version that the model *at that
  commit* names; without one, the same commit in another copy of this history. Where none is known the project is taken as it
  is now, or left out, saying so, as before.
- **For results, a version is its commit.** A version named is its items for a link and its
  commit for a result: what was tested is the code too. So a run of another project is compared
  with the commit of the version named, not with whatever commit the copy is at, while the copy
  has that version's items and model: a run on a later commit where only code differs is of
  another version, and one on the version stands though the copy has moved on. Where the copy is
  another version, or this is not known, its own items are judged, so its own commit counts, and
  `tyr events` gives the warning of `check`. With `--head`, where a submodule or this repository
  records a later commit with those items, it is the version's commit all the same. A manifest
  calls a copy the version only at that commit without changes to files of its repository, wherever; else
  it says that it has the version's items and model.

- **A coverage counted by another version is not complete.** `coverage` names the version below each
  rule that counts by the copy, and `--strict` fails: 100 % of the requirements of v1.0 says
  nothing of v2.0. A copy that can't be compared counts as another here, as `check --strict` is red
  over it too. A rule the copy takes no part in stays as it is.
- **No review is written against another version** by a file, a directory or an item: `tyr review`
  lists such links as not reviewed, as it does during a merge conflict. The fingerprint would
  confirm a text the project was not made for.

## Alternatives turned down

- **Reading each project at the version it names** from the one clone: the answer would be about
  texts nobody has on disk, no write or editor could follow a link, and a server would hold a
  copy for each version. A work tree for each version does it with plain git.
- **Comparing commits.** Every commit of the product's code would be another version.
- **A range** (`>=2.0`). It says nothing of what a change was judged against, and tags have no
  order that tyr knows.
- **Fetching or checking out the version.** tyr changes no repository.
- **Making the messages of judged links warnings** while the version differs: a check would pass
  because a copy is wrong.

## Consequences

- A project that names versions runs git a few times when it opens; nothing while nothing moved.
- A tag that was moved is compared as what it names now. Naming the commit rules that out.
- `tyr review --list` says to get the version first at each link into such a copy, as `check`
  does, and offers no command and no group for it. `tyr review ITEM --to TARGET`, typed all the
  same, still marks the link, and says that the text was another version's.
- A submodule that is not checked out makes the copy "not compared": what it holds is not known.
- An ignore rule from outside the project's directory, such as the user's own git settings, is
  not compared.
- A tag of the product's code alone still tells two versions apart where evidence is concerned
  (above), so a gate over the product's results needs them made on the version named.
