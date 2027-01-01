# ADR 0007: Optional version control behind one trait

Status: accepted (2026-12). Extended by ADR 0061 (what git was told not to look at) and
ADR 0068 (what a merge did not keep: `Vcs::made_on`, `joining`, `common`).

## Context

Engineers want to know what a change affects (`tyr impact`) and when an item changed
(`tyr log`). Both need history, which today means git. But tyr's promise is plain text:
projects keep requirements in git, in another VCS, in a document store or in no VCS at all,
and tyr must work the same for all of them. tyr also runs natively on Windows, macOS, Linux
and in WSL.

## Decision

- Version control is **optional and configured in the model**: `vcs: git` or `vcs: none`
  (the default). Commands that need history fail with `NotAllowed` and say how to set it;
  everything else ignores it. `tyr init` fills it in from the directory.
- The core reaches version control **only through the `tyr_core::vcs::Vcs` trait**:
  changed files with hunks between two versions, a file's text at a version, the
  commits that touched some files, and the commits under some paths with their changed files
  (for `tyr log` without an item, which diffs each commit's items as `impact` does). Operations (`api/history.rs`) are written against the trait.
- The git backend **runs the `git` program** rather than linking a git library: no new
  dependency, the user's installed git (with its credential helpers, worktrees and
  partial clones) does the work, and `git.exe` on Windows behaves like git elsewhere. It
  passes paths relative to the project root and neutralises user settings that change
  output (pager, colour, diff prefixes, external diffs, path quoting).
- Items are followed through history **by their id**, by tyr itself: version control only
  lists the commits that touched the files the item was in (`Vcs::touching`), and each of
  them is a change of the item when the item, found by its id before and after, differs by
  the rule of the project's log (`api/history/item.rs`). Where the item was not in these
  files before, it is looked for in all the commit changed, and followed into that file too.
  A merge changed it when it differs from every version joined. (Amended 2026-12; see "An
  item's history" below.)

## Consequences

- A new VCS is one more trait implementation and one more `vcs:` name; see
  `docs/architecture.md`, "Add a version control system".
- tyr never commits, stages or changes history; the VCS layer only reads.
- Running a program costs a millisecond or more per call, so the git backend keeps one
  `git cat-file --batch` process for all file contents and reads history from one
  `git log --raw` as it runs, stopping it once the caller has enough. `impact` is one
  diff plus that process; `log` without an item is one log plus that process, whatever
  the history's length.
- For a reviewed version, `git log -S` on the link's file first finds the commit that wrote
  the fingerprint (`-n1`, the fingerprints of one file in one `--pickaxe-regex` search), and
  the target's commits are read from there (amended 2026-12).
- Changes carry opaque content handles (blob ids for git); the core caches scanned
  versions by handle and never builds revision names itself.
- `tyr diff` asks the VCS only for file contents (the two versions of the files that
  changed, or one commit with its content handles through `Vcs::show`). The comparison is
  tyr's own, on the scanned items: fields by name, links as a set, text by lines and words
  (`tyr-core/src/diff.rs`, over the `similar` crate). No VCS diff output is parsed for it,
  so a new backend needs no diff of its own and every frontend shows the same result.
- Suspect links (ADR 0006) need no VCS: they compare fingerprints in the files. `impact` is
  the VCS-based complement.
- `Vcs::revision` gives the last commit and whether the files under the project's root
  differ from it (`git rev-parse` and `git status --porcelain --untracked-files=normal -- .`),
  a file not added yet only when the project reads something in it: a tag, its model, or what is
  scanned (`FileChange::beside` is any other). A `notes.txt` does not make a baseline unclean;
  requirements that are in no commit do (amended 2027-01),
  for a report's stamp (`--stamp`, SW-CLI-23). It is asked only with `--stamp`,
  by `tyr projects`, and by `tyr events` for results that name a commit: `git status` reads
  the whole tree's index, which costs time on a large one; without `vcs:` the stamp names no
  commit (amended 2026-12). `tyr report` always gives it (ADR 0041).
- For `tyr report --base` (ADR 0041) the core reads the base version as the head's files
  with those that differ read at the base (`Vcs::changed`, `Vcs::read_at`); when an ignore
  file differs, `Vcs::export` writes the version out whole into a temporary directory
  (`git read-tree` into an index of its own and `git checkout-index`: the repository's index
  and work tree are not touched). `Vcs::nested_commit` gives the commit a version records
  for a nested repository (a submodule), for an external project's base (amended 2026-12).

## An item's history (amended 2026-12)

Until 2026-12 an item was followed by `git log -L/tyr-item[^>]*ID/,/<\/tyr-item>/:FILE`.
Git looks for that pattern in the newest version only and carries line numbers back from
there, through its own diffs. Where a diff shows the item as the part that moved (a chapter
moved over it), the lines followed are another item's, and in another file (`tyr move`, a
file split) the trail ends. In tyr's own repository the log of 340 of 1,953 items left out
commits or named wrong ones; "uncommitted changes", the last change that `tyr diff` names
and the version a link was reviewed against came from the same lines.

Compared by id, none of them differs from the project's log, nor do the items of random
histories with moves, renames and merges (but for the order named below). `-L` reads each
version of the file too: in tyr's repository `tyr log ITEM` takes 0.08 to 0.27 s, where it
took 0.07 to 0.15 s, and in one document of 5,000 items 0.7 s, not 1.5 s (4.3 s, not 3.8 s,
when 1,500 commits changed that document). What costs is reading the versions, so:

- A quick look over each version's text (the lines of each `<tyr-item`, hashed) tells most
  commits that leave the item alone; a file is parsed only where these lines differ. The look
  takes an item's lines rather too long than too short, and looks for the tags where the
  parser does, not in code and strings: it may only ever say "unchanged".
- When the item turns out to come from another file, the commits passed already are looked at
  again if they touched that file: a side branch may have gone on with the item there. Such a
  commit is listed with the one that led to the file, so it can stand below an older one
  that was listed before.
- `tyr review --list` shares what it read between its links: 150 suspect links to items of
  that document take 0.7 s, not 34 s, with one list of commits per start and file.

Turned down: to filter the project's log to the item. It gives the same answers with less
code, but reads and parses every changed file of every commit.

The limit: an item that moved over **two** commits (copied first and deleted later, or
deleted first and put back in another file later) begins anew at the second. `tyr move` and
any move in one commit are followed; `tyr log` of the project shows the rest. To look further
would cost a search through all files (`git log -S`, 1 to 3 s) for every item's first commit.

**Amended 2027-01: two items with one id.** Two items may have one id for a while
(`duplicate-id`). A comparison then takes those with the same key, or else in the same file, as one
item, and each other one as added or removed. Before, the first changed file of each version won, and
a removal was told as a change of the item that stayed. An item that has its id alone in both versions
is one item, whatever changed in it, its key too. Whatever links to the id is told as affected, since
the link may have meant either. The log of one item follows its key where its id is shared, and stops
where it was added beside the other one.

**Amended 2026-12: one search for an item that is gone.** `tyr log S-3`, when nothing here is called
`S-3`, runs `git log -S` for the key, and once more for the id of the item that had it: one question
for an item that somebody asks for by name, not one for every item. It is stopped after 2 s together
(`Vcs::wrote`, a thread that ends git), and the answer says so. A walk over the history without
`-S` would read and parse every version of every file. Only `log` searches: `show` and `trace` stay
quick, and a typing error in them is told at once.

## Each question once (amended 2026-12)

`report --base` of a product with five linked projects started git 160 times and asked 60 different
questions. Within one command each is now asked once (`vcs::once()`, SW-VCS-23): `Git::run_raw` keeps
git's output by folder and arguments for as long as the guard lives, and the `git cat-file` of a
folder is shared. The dangerous error is an answer kept too long, such as a pass that is out of date
counted as current. So:

| Answer | Kept | Ended by |
|---|---|---|
| Where the repository is, whether it is cut off | one command | its end |
| The commit that `HEAD`, a branch or a tag names | one command, so that all parts speak of one commit | its end, never across commands, looks or requests |
| What a commit holds or changed | one command | its end |
| The work tree: `diff`, `ls-files`, `status` | one command | its end, or a file tyr writes in it |
| All of them | | the write lock gained: another writer may have been there while it was waited for; results read from a pipe (`tests \| tyr events /dev/stdin`): the tests ran meanwhile |
| git that could not be started; a comparison with an index of tyr's own | never | |

- **Why a command.** The items come from a snapshot read before the first question. The first
  answer is the nearest to it: a third `git diff` a second later saw a change that the other parts
  had not, and the report contradicted itself. A report describes the state at its start.
- **A commit between two questions.** `HEAD~1` is counted from the commit that `HEAD` was first.
  `git status` compares with the commit that `HEAD` is by then, and says which: is that another
  one, tyr compares the files with the commit it has, so that a change committed meanwhile is not
  taken for no change. Two names of one branch (`HEAD` and `main`) are still two questions.
- **A name is resolved once**, then git is asked by the commit's id, also for a file.
- **Git's output is kept, not what tyr made of it.** The looks past git's word (ADR 0061) are made
  each time, with the files that the caller reads.
- **Without a guard nothing is kept**: a caller that forgets it is slow, not wrong. The guard is
  held by `Operation::run` (the server and MCP: one for each call), by the command line for a command
  that ends by itself, by each judgement of results and each Impact of the terminal UI. What a UI
  keeps an answer by, the state of the history (ADR 0030), is noted before the guard begins. A
  terminal UI drops any guard around it when it starts.
- At most 32 MB of answers and 16 `git cat-file` are kept; what is more is asked as before.

Turned down: one `git diff` for all projects of a repository, split by tyr (a wrong split is a missed
change); answers kept in the server between requests, by the time of `HEAD` (the dangerous error,
for what this saves already); one `git log -S` for all files of a review (only long lists of
suspect links would gain).
