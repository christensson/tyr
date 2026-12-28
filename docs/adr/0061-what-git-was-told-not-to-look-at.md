# ADR 0061: What git was told not to look at

Status: accepted (2026-12). Extends ADR 0007 (version control behind a trait); ADR 0059 solved it for
a version judged with `--head`.

## Context

Whatever compares the working tree with a commit asked `git diff` which files differ. Git's
answer leaves out what the user, a tool or a setting told it to: files marked
`assume-unchanged` or `skip-worktree`, the lines of a text marked as binary, a file the user's own
ignore rules hide, a changed file whose times look the same to a git set to compare less, or that
a file monitor does not name. For git that is a convenience. For tyr it was a wrong answer: a pass
older than the requirement counted as current, a report on a change was empty, a stamp
said `clean`.

## Decision

- **One place.** `Vcs::changed`, `differing` and `revision` take what the project reads (`Reads`: the
  types of files it scans, the files it found tags in, its model and ignore files) and look
  past git's word for those alone. A local settings file marked `assume-unchanged`, the usual use of
  the mark, stays unseen. No command does it by itself.
- **Git compares.** The marked files that are there are given to `git diff` with an index of its
  own, in a temporary directory, without the mark. So line endings, filters and attributes are
  git's, and a file that differs only in what git converts is no change. The user's index is
  only read. It costs two or three runs of git, only when there is such a file; the marks come from the
  `git ls-files` that listed the untracked files before.
- **Files, not lines, decide.** The comparison is `git diff --raw`, which names each file with its
  contents whatever the attributes say. The lines of the patch only tell line endings that git
  converts from a change, and where there are none the texts are compared.
- **Settings.** tyr runs git with `core.fsmonitor=false`, `core.checkStat=default` and
  `core.trustctime=true`. A file whose times git does not know is compared by its content: that costs
  time in a repository used with such a setting, never an answer.
- **Left out is not deleted.** `skip-worktree` on a file that is not there is a sparse checkout: a
  status of its own (`LeftOut`), which no comparison takes for a change. Its items are in
  neither version, one line names what differs from the base, and `--head` reads it. A file marked
  `assume-unchanged` that is gone was deleted. In `events` the note does not fail `--strict`, as with
  a submodule that is not checked out: the user chose what is there, and the items in it are
  those that `check` and `coverage` count. A stamp counts the files, so that evidence made
  there does not pass for that of the whole commit.
- **The project's own rules are part of a version.** When an ignore file or a nested model differs
  between two versions, each version is read by its own, and an item that only one of them
  reads is added or removed. `diff`, `impact` and `log` walk empty files of the version's names for
  that; the reports on a change, which check the base whole, write it out. This was so for a report on a change with an ignore file that git
  named; now also for a nested model, for an ignore file that ignores itself, and for `diff`,
  `impact` and the uncommitted changes of `log`.

## Not covered

- Files of a submodule without a model of its own (KI-29): another repository's history.
- A text of the same size with its time put back, on Windows or within one second: git keeps
  nothing that shows it, and reading every file for each comparison is too slow.
- `git replace`: tyr reads what git gives for the commit, as `git show` does. It is how a joined
  history is made, and a clone does not get it.
- `core.fileMode`: tyr does not look at modes; a changed one is an uncommitted change in a stamp, as
  in `git status`. `core.untrackedCache`: git does not use it for what tyr asks.
- The commits of `tyr log`: a commit that only changes an ignore file or adds a model does not list
  the items that left by it; `tyr diff --base REV^ --head REV` does. In a
  sparse checkout it can list items of a project in a directory that is left out.
