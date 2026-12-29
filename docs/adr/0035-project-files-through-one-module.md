# ADR 0035: Project files through one module

Status: accepted (2026-12). Keeps ADR 0005 (a sync core), ADR 0022 (the write lock), ADR
0030 (racy stamps) and ADR 0032 (the pins in the state directory).

## Context

On 2026-12-12 the core made 147 file-system calls outside `#[cfg(test)]`, in 27
files. A third were already in one place: the scan's reads, `disk.rs`'s stamps and
listing, and `edit::io`'s atomic write and remove, which record each written path for the
read after a write (`Workspace::refresh_after_write`). The rest were around them: 23
reads, writes and `create_dir_all` calls (rollback copies before a write, the model, the
index, templates, the projects file, `init`'s writes, four copies of creating a file's
directory), 36 path looks (`exists`, `is_file`, `is_dir`, `canonicalize`,
`symlink_metadata`) and two `ignore` walk builders. `lock.rs` (`lock/cut_off.rs`) and `pins.rs` have their
own files, in the user's runtime and state directories. Storing a project anywhere but
on a local disk would have to find all of them, and a new write outside `edit::io` would
silently not be read back.

## Decision

- **`tyr-core/src/store.rs` holds every read, write, look and walk the core makes in a
  project**, its model, index, templates and projects file: free functions, each the one
  `std` or `ignore` call it wraps (`read`, `read_string`, `read_utf8`, `read_stamped`,
  `read_if_present`; `create_parent`, `create_dir`, `replace_atomic`, `remove`; `exists`,
  `is_file`, `is_dir`, `canonical`, `present`, `modified`, `stamp`, `entry_stamp`,
  `list_dir`; `walker`, `walk_down`). Callers keep their own error text. No look is
  added or dropped (but for `init`'s, below): a walk entry's stamp is taken from the
  entry, an open file's from the file.
- **The journal stays in `edit::io`.** A project file is written with
  `edit::write_atomic(model, path, was, now)` and removed with
  `edit::remove_file(model, path, was)`, which compare the file with `was`, what the writer
  read (amended 2026-12-27, ADR 0022), record the write and call the store.
  An operation of several writes runs them in `edit::together` (`Workspace::together`), to
  which each write tells what it changed: no operation lists its files for an undo, so none
  can be forgotten. A `together` inside another leaves the undo to the outer one.
  `store::replace_atomic` and `store::remove` write unrecorded, and only `edit::io`, `pins.rs`
  (the user's pins, outside every project) and `api/init.rs` (the project is read whole after
  `init`) call them. `init` writes atomically too: a
  `--force` overwrite is never left half written, a model or index that is a symbolic
  link is refused (amended 2026-12-27; it was replaced by a file), and a failed write leaves no
  temporary file beside it.
- **An operation can run in memory** (`store::in_memory`; amended 2026-12): what it writes
  on its thread is kept, and read back by its own reads and scans, until
  `Workspace::all_or_nothing` writes each file once, or none, or `Workspace::tried` drops
  it. For a write whose later parts read what the earlier ones wrote (a key and the
  references that show it, ADR 0015; a split, ADR 0064). A new file is read there without a
  walk; whether tyr reads it is looked at once it is written, and the write undone if not.
- **`disk.rs` keeps its logic** (the racy rule, `look`, `changes`, `after_write`): it
  compares stamps and paths, and calls the store for its stamps, listing and real paths.
- **`lock.rs` and `pins.rs` keep `std::fs`**: their files are the user's, not the
  project's.
- **A test holds it** (`project_files_only_through_the_store`, in `lib.rs`): outside
  `store.rs`, `lock.rs` and `pins.rs` no code line names `fs::` (or `fs` in a
  `use std::{…}`), `File::open`, `OpenOptions`, `read_dir(`, `.metadata(`,
  `symlink_metadata(`, `canonicalize`, `.exists()`, `.try_exists(`, `.is_file()`,
  `.is_dir()`, `Path::exists`, `Path::is_file`, `Path::is_dir`, `WalkBuilder` or
  `walkdir`; comments, strings and test code left out. Outside `edit::io`, `pins.rs` and
  `api/init.rs` none names `replace_atomic` or `store::remove`. Its exemption list
  names the lines that call `is_file`/`is_dir` on a walk entry's file type or a
  `disk::Entry`, each with why; an entry no line matches fails, so the list stays
  current. It names each file and line it finds.
- The projects file (`tyr-projects.yml`) is written through `edit::write_own`, compared and
  recorded as a project file is, though it lies outside the project: a write recorded
  outside the project only makes the read after it fall back to a walk, and it is written by
  the CLI alone. Where it is a link, the file it leads to is written: it is the user's own
  setting, which people keep elsewhere and link to.
- Front ends are out of scope: they read project files through the core's operations,
  except `tyr edit` and the TUI's `e`, which hand a file to `$EDITOR`. Their own files
  (the configuration, the server's registry and assets) are not the project's.

## Alternatives

- **A `Store` trait now.** Rejected: there is one implementation, and a call through a
  trait object on the scan's hot path costs indirection for nothing yet.
- **Only the content I/O, leaving the path looks.** Rejected: a second storage would
  still have to find 36 scattered looks.
- **An own walker in place of `ignore`.** Rejected: no gain, and `.gitignore` rules to
  keep in step.

## Consequences

- A new file access in the core is a store call; the test says so otherwise.
- Another storage implements the store module, and the walk that `disk.rs` and the scan
  run over `ignore::DirEntry` (the `ignore` types appear in the store's signatures).
- `lock` and `pins` stay on the local disk whatever the project's storage.
- The wrappers are `#[inline]` and the walk builders are the same builders: the system
  calls of `tyr info` and `tyr set` stay the same, call for call. Only `init` adds one
  look, at the file it replaces, to keep its permissions.
