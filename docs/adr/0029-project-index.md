# ADR 0029: tyr-index.yaml opens a project in a sub-directory

Status: accepted (2026-12).

## Context

tyr finds its project by walking up from where it starts (or `-C DIR`) to the first
`tyr-model.yaml`. Many repositories keep their requirements in a sub-directory
(`software/reqs`), so from the repository's top, where developers and their assistants
usually work, tyr found no project: every command needed `-C software/reqs`, and an MCP
server or a UI had to be started there. Everything downstream follows the model's
directory (output paths, the `files` globs, git, the write lock, the UIs' registry key),
so only discovery needed to change.

## Decision

- **A file of its own.** A `tyr-index.yaml` at the top names the project's directory:

  ```yaml
  projects:
    - software/reqs
  ```

  A mode inside `tyr-model.yaml` was rejected: every check for a model file would then
  see a project, and the model's schema would get a second shape. A separate file is
  ignored by older tyr versions, and the scan and the resolver of externals never see it.
  Searching downward for a model by default was rejected too: slow in big repositories,
  ambiguous with example projects, and its meaning would change when someone adds one.
- **Discovery.** Walking up, in each directory a model file wins, then an index; both in
  one directory is an error. The index's entry must hold a model, so indexes do not chain
  and cannot loop. `model::index::locate` returns the model file and the index that led to
  it; `Model::find` and `Model::discover` use it, so every front end follows. `Model`
  carries the index (`index`), which `tyr info` shows ("via tyr-index.yaml (DIR)").
- **Only below.** An entry is a relative path with `/` or `\`; `..`, an absolute path or
  a drive is refused, and its real path (symbolic links followed, as far as it exists)
  must lie below the index's directory. An untrusted clone cannot point tyr outside its
  tree.
- **As `-C`.** Opened through an index, the workspace resolves relative path arguments
  under the project root, then in the directory it was opened from, then where the program
  started; the root key is the project root's, so `tyr point` from the top reaches a UI
  started with `-C`. A new file goes under the first of these where its folder exists
  inside the project (a fix `-C` needed as well: `tyr -C sub create T sub/reqs/x.md` made
  `sub/sub/reqs/x.md`). MCP keeps resolving against the root.
- **init.** `tyr init` beside an index is refused with the `tyr -C PATH init` hint.
  `tyr init --index PATH` (`tyr_init {index}`) writes the index, after a starter model in
  PATH when it has none (both named in the answer); an existing index needs `--force`, and
  a directory holding a model is refused, as is one inside a project (the index would
  open another project from that project's directories).
- **The no-model error** names up to three projects found at most three directories
  below, with `tyr -C PATH` (the path as typed where the program runs) and
  `tyr init --index PATH`. Callers that drop the error (MCP's instructions, the write
  lock) use `locate_plain`, which does not look below. The walk uses the `ignore` crate
  the scan uses, so `.gitignore` is honoured with or without git, and skips hidden
  directories, `target` and `node_modules`, and the inside of a project.
- **One project, no version key.** A second entry is an error ("keep one, or use
  `tyr -C PATH`"); unknown keys are refused. A later version may allow an entry to be an
  object (`{path, id, default}`) beside a plain path, which stays valid; an older tyr then
  refuses what it does not know, with a hint that a newer tyr may read more. No JSON
  schema: one key with clear errors is enough.

## Consequences

- From a repository's top, the CLI, the TUI, `tyr webui` and `tyr mcp` work on the
  project below without `-C`.
- An edit to the index takes effect when tyr starts again (a running UI keeps its project).
- Serving several projects at once is not part of this; links between projects still
  come from `externals:`.
