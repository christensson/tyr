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

- **A lock per write operation**, not per file edit: `Operation::run`, `run_from` and
  `run_in` take it for every operation that is not a read, **refresh the snapshot inside
  it** (a long-running front end from a walk compared with the state its snapshot was
  read at, reading only the known and changed files, `run_from`, ADR 0030; a one-shot
  front end by opening the project inside the lock), check `expected` against the file,
  then run. After the write only the files it wrote are read again. Key allocation,
  duplicate checks and multi-file rollbacks (`move`, `delete`) are covered as a whole.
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

## Waiting for the lock

Added 2026-12. A writer that waited for a person while it held the lock (`create --edit`
with its editor open, `--text -` with standard input still open), or a holder stopped with
Ctrl+Z, held every other writer up without a word and for ever: the TUI froze, the web
UI's writes queued behind it.

- **No lock while waiting for a person.** The command line reads standard input
  (`--text -`, `--from -`, `NAME=@-`, `model --content -`) before it takes the lock;
  `create --edit` releases it once the item is written, before the editor opens (it writes
  nothing after the editor closes; a later write takes the lock again and checks
  `expected` as any other).
- **The holder says who it is.** Once it holds the lock it writes its pid and command line
  (shortened to 100 characters) into `<project>.holder` beside the lock file, readable by
  the user only, and removes it before releasing the lock. A file of its own, because on
  Windows a locked file cannot be read by others.
- **A waiter says whom it waits for and gives up.** It tries the lock without blocking,
  again and again; after 1.5 s it says `waiting for another tyr writing to this project
  (pid N: COMMAND)`, and at its time limit it fails with the new error kind `Busy`
  (`busy`, HTTP 503; ADR 0002) naming the holder, writing nothing. The limits: 30 s for an
  MCP call and a write of the web UI's server (the message is sent to its windows as a
  `waiting` event); 60 s for the command line, which prints the message on standard error
  (a person can press Ctrl+C at any time, so the limit is for scripts and agents: longer
  than any real write, shorter than the two minutes an agent's shell often allows, so that
  the error naming the holder reaches it); 3 s for the TUI, whose writes run on the thread
  that draws and reads keys, which says the message in its status line at once and then
  refuses. Stopping the TUI once its terminal went away waits at most 30 s for a write
  under way, whatever `TYR_LOCK_WAIT` says. `TYR_LOCK_WAIT` (seconds) sets the other
  limits (the TUI's only to less), for tests and unusual setups.
- **The same process** (a server running two writes, a TUI beside its MCP server) waits on
  its own write; the message says `another write of this tyr` instead of naming it as
  another tyr to end. A holder killed with SIGKILL leaves its `.holder` file behind: the
  next holder overwrites it, so a waiter can name a dead pid only in the moment before
  that, or when the next holder is an older tyr that writes none.
- **Tracing.** `TYR_LOCK_TRACE=FILE` makes every process append a line to `FILE` per
  lock requested, acquired (with its wait), released (with its hold) and given up, per
  phase of a write (`open`, `walk`, `read`, `op`, `refresh_written`, `findings`,
  `publish`) and per write queued at a server's gate, with the front end it came from.
  `cargo xtask bench locks` runs writers of several front ends at once and reads it
  (added 2026-12).
- **Same runtime directory.** The lock is only shared by writers that use the same
  runtime directory: every writer of a project must run with the same `TYR_RUNTIME_DIR`
  (or none). Two front ends started with different ones do not see each other's lock.

## Alternatives considered

- **A lock per file.** Rejected: a key allocation reads every file, and `move` writes
  several.
- **A lock file in the project.** Rejected: mandatory locks on Windows, and a stray file
  in every repository.
- **Hashing whole files for `expected`.** Rejected: an assistant editing another item in
  the same file would make every draft in that file conflict.
- **Waiting without a limit** (as at first). Rejected: one stuck holder stops every
  writer, silently, and the TUI with them.
- **The holder's pid in the lock file itself.** Rejected: on Windows the locked file
  cannot be read by the writers that wait for it.
- **Waiting off the TUI's thread.** Possible, but every TUI write would become a
  request answered later; a short limit and a message keep the TUI simple and responsive.

## Consequences

- Two writers never allocate the same key, and a stale draft is refused instead of
  silently overwriting.
- A long-running front end trusts the files' times before a write. A rewrite that keeps
  a file's length within the clock's grain is caught by reading files stamped within
  2 s of a look again; on a network share whose clock is off by more, a write may miss a
  key written there in place in the last seconds, and give it again: `tyr check`
  reports the duplicate. `expected` is checked against the file, so no edit is lost.
- Every front end can show what changed and who changed it.
- A writer held up by another says by whom, and fails in time with an error naming it:
  a stuck holder is found by its pid.
