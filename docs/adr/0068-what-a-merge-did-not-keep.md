# ADR 0068: What a merge did not keep, and what it joined, is told

Status: accepted (2026-12). Amended 2027-01: what it joined is told too. Extends ADR 0007.

## Context

Work goes missing in a merge while everything is green. git joins without a conflict the branch
that made an item obsolete and the one that had just changed its text. A side taken whole
(`git merge -s ours`, `git checkout --ours FILE` at a conflict) drops every value, link and item the
other branch wrote in that file. The project is sound afterwards, so no check can find it, and
nobody reads a merge commit.

git knows both branches and where they went apart. tyr knows items.

## Decision

Each item is compared by its id in the merge, on each branch and at the commit where two branches
went apart, part by part: type, text, each field and each value of a multiple field, each link and
its review, the obsolete mark (`api/merge.rs`).

- **Not kept**: a branch changed a part, and the merge has it as it was, or not at all. An item
  added or removed likewise.
- **Lacking**: every branch has it and the merge has not. No branch did that; the merge did.
- **Retired and changed**: one branch made it obsolete or removed it, another changed what a review
  of it looks at.
- **Joined** (2027-01): a yes and a text that no branch had together: an item decided (`done:`, ADR
  0063) with another content than on any branch that has it decided. Both changes were kept, so
  nothing is lost; but nobody said yes to that. Asked is only whether some branch, or the commit
  they went apart at, had the pair, not who changed what. A value that no branch has is left out: it
  was given in the merge, to what stands there. Likewise a review recorded on one branch in an item
  that another one changed. A review older than the branches is left out: its item may be reworded
  without a word (ADR 0006), and each merge of two edits would name all of them. A target changed on
  the other side needs nothing: the link is suspect.
- **Not told: a choice.** Where both branches changed the same part and the merge has one of the
  two, somebody decided at a conflict. A third value is somebody's too. The exception is a text that
  both changed in different lines, of which the merge has one side alone: nobody needed to choose.
- Moves, white space and what tyr writes itself are no change.
- More than two branches are compared in pairs. Where two went apart at two commits (each
  had joined the other), the start is what both have together, part by part, as git makes one; at
  more, or where these two contradict each other, a change counts only if it is one against each. Without a common commit, the start is empty. Where a clone
  lacks a commit needed for this, the answer is "not known", never "nothing".

It is said beside the check, not in it. A merge cannot be repaired in itself, and it can be meant so,
as when a release branch is joined with `-s ours`; an error nobody can accept would keep the main
branch red until the next commit. So `tyr check` adds a line to standard error while the merge
waits for its commit or is the last one; the report, JSON and the exit status, also of `--strict`,
are the same without it. `tyr diff --commit MERGE` lists it at any time (`not_kept`), for a script
that wants to fail.

A conflict in a code block is told the same way (2026-12): only the branches' versions say whether
it is a guide's example. While the merge waits it can still be resolved in the merge, so there it is
an error of the check; once committed it is a line beside it. Git is asked only where a file holds
such a block.

`check` asks git each time whether the last commit is a merge: one run of git, about 3 ms. At a merge
it takes about seven runs, 12 to 22 ms in a project of 3,600 items and 10,000 commits; the
length of the history does not matter, since only these versions are read, and of them only the files
that differ. Both UIs and the server ask only when the state of the history changed, once for all
projects of a repository.

The log of one item (`tyr log ITEM`) meets each merge that has the item other than one of its
branches, and lists the lossy ones with what is gone. Nearly all of these merges only bring a
change; they are told from the lossy ones by the item at the commits where the branches went apart,
at most two git runs each, and only what is left is compared in full.

## Consequences

- A squash, a rebase, a cherry-pick and a fast-forward leave nothing that tells what was joined:
  nothing lost there is seen (KI-32, and the guide says so).
- One commit later `check` is silent; `diff --commit` still tells.
- Compared with a plain comparison of the versions over random merges, tyr tells just the same.
- `Vcs` gains `made_on` (the commits one was made on, also where a shallow clone hides them),
  `joining`, `common` and `joined_files`.

## Turned down

- *A merge driver* that joins items: it must be set up in each clone, and hosted merges do not
  run it.
- *An error or a diagnostic*: see above. Later, if teams ask, a setting in the model.
- *`git log --remerge-diff`*: lines, not items; a moved item is a loss there, and it needs git 2.35.
- *All merges in the project's log*: each needs its start asked for, to say nothing nearly always.
