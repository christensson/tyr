# ADR 0022: Concurrent writes: a lock per operation, expected hashes, revisions

Status: accepted (2026-12). Replaces "One writer at a time" and "Optimistic concurrency"
in the former "Long-running frontends" design of `docs/architecture.md`.

## Context

Until now each CLI command and MCP call ran alone, and the TUI wrote seldom. With a web
UI open, an assistant writing through MCP and a person in an editor, three writers touch
the same files. Writes had no lock: two processes could both allocate `SW-12` with
`key: SW-#`. Nothing told a writer that the text it based an edit on had changed: the
web UI would overwrite an assistant's edit with a stale draft.

## Decision

- **A lock per write operation**, not per file edit: `Operation::run` and `run_in` take
  it for every operation that is not a read, **refresh the snapshot inside it**, check
  `expected`, then run. Key allocation, duplicate checks and multi-file rollbacks
  (`move`, `delete`) are covered as a whole.
- **The lock** is a mutex in the process and an advisory lock file across processes, in
  the user's runtime directory (never in the project: on Windows a lock there would block
  editors and git), keyed by a hash of the project root. Editors ignore it; `expected`
  and the atomic rename are what protect their files.
- **`hash`**: `show`, `list` with `full`, and `doc` return a hash of each item's source
  slice (and of each text part of a document); `model` with `raw` returns the model
  file's hash.
- **`expected`** (optional) on writes that change an item (`set`, `link`, `unlink`,
  `ref`, `obsolete`, `review`, `delete`, `move`), on `edit_doc` (the part's hash) and on
  `edit_model` (the file's hash). Batches take it per entry. An item's hash is taken
  from its file as it is when the write runs, not from the snapshot, which a
  long-running front end refreshes from the files' times (ADR 0030). A mismatch fails
  with `Conflict`, the current hash and the current text, and writes nothing. CLI:
  `--expected HASH`.
- **Rollbacks write atomically**, as edits do; `link` and `unlink` refresh their
  snapshot after writing.
- **Revisions** belong to the server (ADR 0020): a counter per project raised when its
  snapshot changes, sent with every response and event.
- **Changes** between two snapshots are computed by item id and hash
  (`Delta::between`): added, changed (also moved to another file), removed, and the files
  that changed, whoever refreshed them.

## Alternatives considered

- **A lock per file.** Rejected: a key allocation reads every file, and `move` writes
  several.
- **A lock file in the project.** Rejected: mandatory locks on Windows, and a stray file
  in every repository.
- **Hashing whole files for `expected`.** Rejected: an assistant editing another item in
  the same file would make every draft in that file conflict.

## Consequences

- Two writers never allocate the same key, and a stale draft is refused instead of
  silently overwriting.
- Every front end can show what changed and who changed it.
