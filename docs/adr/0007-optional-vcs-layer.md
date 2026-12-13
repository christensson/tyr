# ADR 0007: Optional version control behind one trait

Status: accepted (2026-12).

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
  commits that changed an item, and the commits under some paths with their changed files
  (for `tyr log` without an item, which diffs each commit's items as `impact` does). Operations (`api/history.rs`) are written against the trait.
- The git backend **runs the `git` program** rather than linking a git library: no new
  dependency, the user's installed git (with its credential helpers, worktrees and
  partial clones) does the work, and `git.exe` on Windows behaves like git elsewhere. It
  passes paths relative to the project root and neutralises user settings that change
  output (pager, colour, diff prefixes, external diffs, path quoting).
- Items are followed through history **by their id** (`git log -L` with a regex range), so
  moving text above an item does not lose its history.

## Consequences

- A new VCS is one more trait implementation and one more `vcs:` name; see
  `docs/architecture.md`, "Add a version control system".
- tyr never commits, stages or changes history; the VCS layer only reads.
- Running a program costs a millisecond or more per call, so the git backend keeps one
  `git cat-file --batch` process for all file contents and reads history from one
  `git log --raw` as it runs, stopping it once the caller has enough. `impact` is one
  diff plus that process; `log` without an item is one log plus that process, whatever
  the history's length.
- `git log -L` writes nothing until its walk ends, so an item's commits are read in pages
  growing 8× (4, 32, 256, 2048, …) and the caller stops when it has enough; a page skips
  (`--skip`) what earlier pages saw, so the growth keeps that re-walk small. For a
  reviewed version, `git log -S` on the link's file first finds the commit that wrote the
  fingerprint (`-n1`, the fingerprints of one file in one `--pickaxe-regex` search), and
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
  differ from it, files not added yet included (`git rev-parse` and `git status
  --porcelain --untracked-files=normal -- .`),
  for a report's stamp (`--stamp`, SW-CLI-23). It is asked only with `--stamp`: `git
  status` reads the whole tree's index, which costs time on a large one; without `vcs:` the
  stamp names no commit (amended 2026-12). `tyr report` always gives it (ADR 0041).
- For `tyr report --base` (ADR 0041) the core reads the base version as the head's files
  with those that differ read at the base (`Vcs::changed`, `Vcs::read_at`); when an ignore
  file differs, `Vcs::export` writes the version out whole into a temporary directory
  (`git read-tree` into an index of its own and `git checkout-index`: the repository's index
  and work tree are not touched). `Vcs::nested_commit` gives the commit a version records
  for a nested repository (a submodule), for an external project's base (amended 2026-12).
