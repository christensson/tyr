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
  editors and git), keyed by a hash of the project root. Editors ignore it: what protects
  a text they save is said below (Saves by programs without the lock).
- **`hash`**: `show`, `list` with `full`, and `doc` return a hash of each item's source
  slice (and of each text part of a document); `model` with `raw` returns the model
  file's hash. `doc` also gives the `list_hash` of each list and table (2026-12-31), which
  `ref --remove --line N` takes as `expected` for a document: the one that reads so goes.
- **`expected`** (optional) on writes that change an item (`set`, `link`, `unlink`,
  `ref`, `obsolete`, `review`, `delete`, `move`), on `edit_doc` (the part's hash) and on
  `edit_model` (the file's hash). Batches take it per entry. An item's hash is taken
  from its file as it is when the write runs, not from the snapshot, which a
  long-running front end refreshes from the files' times (ADR 0030). A mismatch fails
  with `Conflict`, the current hash and the current text, and writes nothing. CLI:
  `--expected HASH`. Where nothing can be compared with it (a document in `set` and `ref`), it is
  refused: left unread, it would promise a check that nobody made.
- **Rollbacks write atomically**, as edits do; `link` and `unlink` refresh their
  snapshot after writing.
- **Revisions** belong to the server (ADR 0020): a counter per project raised when its
  snapshot changes, sent with every response and event.
- **Changes** between two snapshots are computed by item id and hash
  (`Delta::between`): added, changed (also moved to another file), removed, and the files
  that changed, whoever refreshed them.

## What the user saw, in the terminal UI

Added 2026-12-27. `expected` protects what the caller read, if the caller says so; the terminal
UI's writes did so one by one, and a new dialog could forget it. Its `App::locked`, which every
write runs in, now takes a `Seen`: `Hash`, what was read, given to the operation as `expected`;
`Value`, one value that was shown, compared under the lock; or `NotAsked` with the reason. A
write that says none of them does not compile. A field, a title and the obsolete mark are
compared as a value, not by the item's hash: another's change of another field of the item is no
reason to refuse the user's. `Linked` (2026-12-31) is a dialog that adds links: the hash of each
target is kept with the answer that chose it, and a target changed since refuses nothing but gets
its link unreviewed (ADR 0006).

## Saves by programs without the lock

Added 2026-12-27. This record said that `expected` and the atomic rename protect the files of
editors. The rename protects a reader from half a file, not a text saved meanwhile: between
tyr's read of a file and its rename (1.5 to 3 ms in a small file, 20 to 50 ms in one of 1,250
items) another program's save was lost, without a word and with exit status 0.

- **Each protects its own part.** `expected` protects the item or the text the caller read
  earlier. The one function that replaces a file (`edit::write_atomic`; `edit::remove_file`
  removes one) is told what the edit read, compares the file with it just before the rename,
  and refuses with `FILE changed meanwhile` (kind `conflict`). An edit that was not told is an
  internal error, never a write without the comparison.
- **A read-only file is refused.** The rename asks only for the right to write the folder, so
  a file marked read-only was replaced all the same. `edit::writable` refuses it, by name.
- **An undo touches only tyr's own writes.** Each write tells `edit::together`, which holds the
  writes of one change, what stood there and what it left. When the change fails, a file that
  holds what tyr left is given back, with its permissions; one that holds anything else was
  saved by another program meanwhile, stays, and is named in the error. What such a program
  saved between two of the writes is what the undo gives back.
- **What is left.** The time between the comparison and the rename, well under 1 ms, cannot be
  closed with files alone. A file held open in an editor is not protected from the editor,
  which writes its own text over the change when it saves. Nor is a change undone when tyr is
  killed, or the power goes, between two of its writes; that it was cut off is told (below).
- **No second try.** tyr could read the file again and make the change anew. That waits until
  someone has met the refusal: running the command again does the same.

## A write cut off

*2026-12-28.* A process killed between two of a change's files left them half changed without
a word: the lock is free again, and `tyr check` may find nothing, as in a chapter moved that is
in both files.

- **A note before the first file.** `lock/cut_off.rs` writes, under the lock, which files the
  change writes, with a hash of each as it was and as it is to be (by `cut_off::planned` where
  all are known before the first is written, else as each comes), and what was asked for. It
  goes when the change ends, by success, by an error after its undo, or by a panic before the
  first file. It is flushed to the disk once, when it names a second file: a change of one file
  is whole anyway.
- **In the state directory**, not beside the lock in `.holder`: on Linux the runtime directory
  is in memory, and gone after a power cut. Its name holds the project's root, the computer and
  the lock's path, so a home directory on several computers, or another `TYR_RUNTIME_DIR`, never
  takes the note of a write it cannot see the lock of for one that was cut off.
- **Judged by the files.** The note is read only by who holds the lock, or finds it free. Each
  file is compared with its hashes: written, not written, or changed since. All as before: the
  change was undone, and nothing is said.
- **Told, never repaired.** Going on or going back would write over what the user did since the
  kill, or guess what the files would have held: the note has no text. The next write says it
  (first in its result), and then its own note takes the place. `tyr check` says it each time,
  on standard error: its report and exit status are made of the project's files alone, so that
  the same files give the same report on every computer, and so that evidence does not depend on
  a file outside the project. Over MCP, where nobody reads standard error, it is beside the
  report, as `note`. The UIs' Check says it above its rows and counts it as no problem. They look
  for it with the files, every 2 s, since a process may be killed after its last file was read;
  while a write is under way they keep what they found (`cut_off::look`).
- **Only the dead process's temporary files are removed**, by the next writer, beside the files
  noted: their names hold its pid.
- **Without it** (a state directory that cannot be written) writes go on as before.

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
- **A waiter says whom it waits for and gives up.** It waits for its turn (below); after
  1.5 s it says `waiting for another tyr writing to this project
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
  `publish`), per read of MCP over HTTP that waited for the gate to read a change
  (`look`) and per write queued at a server's gate, with the front end it came from.
  `cargo xtask bench locks` runs writers of several front ends at once and reads it
  (added 2026-12).
- **No lock, no write** (2026-12-24). When the lock file cannot be used, the write fails
  with the kind `Io` and changes nothing: the runtime directory cannot be created, is a
  link or can be written by others, the lock file in it cannot be opened, or its file
  system has no locks. The error names the path, the reason and the way out (`chmod 700`,
  or `TYR_RUNTIME_DIR`). Until then a runtime directory that could not be used left only
  the lock within the process, and nothing said so: a second tyr could write at the same
  time. Only the `.holder` file may be missing, since it is information, not the lock.
  Reads take no lock and need no runtime directory, nor does a `tyr create` that only
  prints its item; a server needs it for its registration or the token it keeps, also
  `--readonly`. `tyr init` on the command line takes the lock as over MCP, and so do
  `tyr projects add` and `remove` with `--local`; they took none.
  Where no variable places the directory (`env -i`, a container), it is `tyr-USER` in the
  temporary directory, so that a plain write works there; since 2026-12-26 `tyr-uid-N`
  without `USER`, with the number of the account, since every such account shared
  `tyr-user`, which only the first of them could write.
- **An absolute runtime directory** (2026-12-26). A relative `TYR_RUNTIME_DIR` was taken from
  the directory tyr started in: two writers of one project started in different directories
  held different locks. It is refused as a directory that cannot be used is, and a
  relative path in the platform's own variable is ignored, as the XDG specification says.
- **Two projects in one write** (2026-12-26). `tyr init --index DIR` writes here and in DIR,
  and holds both locks, this directory's first. Every write that needs two takes the outer
  one first, so that no two wait for each other.
- **Same runtime directory.** The lock is only shared by writers that use the same
  runtime directory: every writer of a project must run with the same `TYR_RUNTIME_DIR`
  (or none). Two front ends started with different ones do not see each other's lock.

## Writers in the order they came

Added 2026-12. A waiter first tried the lock without blocking, again and again, its pause
doubling from 5 ms to 100 ms. A writer that had waited a while looked only every 100 ms,
and a newcomer, looking first after 5 ms, took the lock before it: on a project of
55,000 paths with seven writers (each holding the lock ~190 ms) waits were 0 for most
writes and 10-20 s for some; one writer waited 19.5 s while 86 others took the lock. The
writers of one process (a server) were woken all at once by a condition variable, and
the first to run won.

- **In a process**, each write takes a ticket and waits until it is the first of its
  project's queue; the first holds the lock or takes it across processes. One that gives
  up at its limit leaves the queue, and the next moves up.
- **Across processes**, the first of a process tries the lock file once, and when it is
  held waits for it with a blocking lock (`File::lock`: `flock` on Linux and macOS,
  `LockFileEx` on Windows) on a thread of its own, the system keeping the waiters until
  the holder lets go. The writer's own thread keeps the time limit and the message: at
  its limit it fails with `busy` as before and leaves the thread behind, which lets the
  lock go at once if it gets it (nobody to hand it to; a process that ends releases it
  anyway). A holder closes the lock file before the next write of its own process
  is woken, so that a writer of another process already waiting has its chance too.
- **What the system guarantees.** Neither `flock` nor `LockFileEx` promises a strict
  order among the waiters of several processes (Linux and macOS wake every waiter of a
  `flock` when it is let go, and the first to run takes it), so across processes the
  order is the system's. But a waiter asleep in the system is woken at once, and a
  newcomer can get in first only in that moment, not during a pause of up to 100 ms.
  Measured with `cargo xtask bench locks` (3 command lines, 3 MCP servers on standard
  input and a web UI writing to the project above, 20 writes each, a machine with 16
  cores under a load of 11-26): the longest wait went from 17-27 s to 2.6-3.3 s, about
  the sum of the six other writers' holds (~350 ms each), and the median from 0 to
  ~2 s, as each writer now waits its turn; on 9,500 paths, from 3.1-7.9 s to
  0.6-0.9 s. The throughput stayed the same.

Considered: a queue of ticket files in the runtime directory (strict order across
processes, but a crashed waiter's ticket must be found and removed, and every waiter
must look at the others' tickets again and again); a lock file per writer in a chain
(the same, with more files). The system's queue is simpler and releases a dead holder's
lock by itself.

Known limitation, not fixed: a runtime directory on a network drive. The thread a writer
leaves behind at its limit keeps its lock request pending. On a local file system that
is harmless: a `flock` belongs to the open file, so when the thread gets the lock and
closes its file, only its own lock goes. On NFS, Linux emulates `flock` with byte-range
locks on the server. Should such a lock belong to the process rather than to the open
file (as `fcntl` locks do), the left thread's request would be granted while another
writer of the same process holds the lock, and closing its file would release that
writer's lock too: a writer of another process could then write at the same time. As
far as we read the kernel, the emulated lock keeps the open file as its owner, so this
may not happen; it is not tested on a real mount. Keep `TYR_RUNTIME_DIR` on a local
disk (`/run/user/…`, Linux's default, is in memory); macOS's `~/Library/Caches` is on a
network home if the home is.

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
- **Writing without the lock, with a warning**, when the runtime directory cannot be used.
  Rejected: a script or an agent does not act on a warning, and the write may already have
  taken a key another writer took.
- **Another directory by itself** when the usual one cannot be used. Rejected: a tyr that
  can use the usual one takes another lock, and neither sees the other's.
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
- Every front end can show what changed and who changed it: in the server, the name of
  the principal the request authenticated as (ADR 0020, "Who asks, as built").
- A writer held up by another says by whom, and fails in time with an error naming it:
  a stuck holder is found by its pid.
