# ADR 0032: Pinned items, a personal list per user and project

Status: accepted (2026-12), amended 2026-12 (Externals).

## Context

People working on requirements go back and forth between a handful of items spread over
several documents, and over an external project's items: the requirement being changed,
the one it refines, a test, a regulation's clause. The tree, the palette and Back reach
any item, but none keeps the handful at hand across a restart or between the terminal UI,
the web UI and the command line. Bookmarks in a browser cover one UI only. The list is
the person's, not the project's: a team member's working set is not a team artifact, and
writing it into the project would add version control noise and take the project's write
lock for nothing.

## Decision

- **A list per user and project root.** The user's pinned items and documents of a
  project, in the user's order, kept in one JSON file per project root in the user's state
  directory, never in the project. Three registry operations (ADR 0003): `pins` (read),
  `pin ITEM… [--at N]` and `unpin ITEM…|--all`. They are *personal*
  (`Operation::personal`): they change no project file, take no project write lock, run on
  a read-only workspace too (read-only protects the project's files) and are never
  followed by a rescan. Not opt-in (ADR 0006): nothing in the model; the list is absent
  until the first pin.
- **The state directory** (`lock::state_dir`, beside `lock::runtime_dir`):
  `$TYR_STATE_DIR` when set; else on Linux and other Unix systems `$XDG_STATE_HOME/tyr`, or
  `~/.local/state/tyr` (an empty or relative value ignored, as the XDG base directory
  specification says); on macOS `~/Library/Application Support/tyr`; on Windows
  `%LOCALAPPDATA%\tyr-state` (or the same under `%USERPROFILE%\AppData\Local`). It is
  never inside the runtime directory nor the other way round (`~/Library/Caches/tyr` on
  macOS, `$XDG_RUNTIME_DIR/tyr` on Linux, `%LOCALAPPDATA%\tyr` on Windows): the runtime
  directory holds what may go at any time (a tmpfs emptied at logout, caches the system
  purges, a directory a user clears), and clearing it must not lose the pins. Nothing in
  tyr removes either directory. The state directory is created on the first write, private
  on Unix; unlike the runtime directory, which may sit in a shared temporary directory, it
  may be a link and writable by the user's group (umask 002), and only a directory everyone
  may write is refused. Without the variables, reading gives no pins with a note, and a
  write is an I/O error saying to set `TYR_STATE_DIR`; no other command and no UI's start
  depends on it.
- **The file** is `pins/KEY.json`, KEY the project root's key as the write lock names it
  (`lock::root_key`: the first 8 bytes of the SHA-256 of the canonical path). The same
  directory reached by a link, `..`, a relative path, another case of its letters where
  the file system ignores case (macOS, Windows), a `\\?\` prefix, an 8.3 name, a `subst` or
  mapped network drive (`\\?\UNC\server\share`) is one file; not folded are case on Linux's
  case-insensitive directories and one share named by two servers. A project moved to
  another directory starts with no pins; worktrees are separate.
  `{"tyr": "pins", "version": 1, "root": …, "lists": [{"name": "pinned", "items": […]}]}`:
  named lists, of which tyr uses one, so that named sets can come without a migration. An
  item keeps its id (and its external project's id), a document its path, and both the key
  and title last seen, refreshed on each write, so that a pin whose item was deleted stays,
  named by them, until the user unpins it. An item without an id is refused (`tyr check
  --fix` first).
- **Versions.** A file of a newer version is shown as far as understood and never
  written: a write is refused with a message to update tyr. A file that cannot be read
  gives no pins and a note; the next write keeps it beside the new one as `….json.bad`.
- **Writes** read, change and write the file under a lock file of its own,
  `pins-KEY.lock` in the runtime directory (std's `File::try_lock`, at most 2 s, then
  `busy`; a file system without locks is written without one), never the project's write
  lock; the file is written to a temporary file in its directory and renamed over it, which
  replaces it on Windows too, retried briefly while another program holds it. It is not
  recorded as a project file's write, so no rescan reads it. Two front ends pinning at once
  lose nothing.
- **Live.** A long-running front end looks at the file with the files (every 2 s,
  `pins::Watch`): its time and length, and its contents while its time is recent (a write
  within a file system's time granularity may keep both). The server (ADR 0020) sends
  `pins` events with the list, at once when a window pins and after the look when another
  front end did, without a revision; the terminal UI looks itself, also with `--mcp`.
- **Agents point, people pin** (ADR 0023). The MCP server offers `tyr_pins` (what the user
  works on is a useful hint) but neither `pin` nor `unpin`: a call naming them is refused
  as not allowed, pointing at `tyr_point`. A request card offers "Pin these", so the
  person takes the agent's suggestion in one click.
- **Several people on one server, later.** `pins::file(root, who)` names the file of a
  principal: empty for the local user, `KEY-HASH.json` for another; a server serving
  several people would pass the principal its `Authenticator` gives and send `pins`
  events per principal.

## Externals (amended 2026-12)

- **One list for the project opened and its external projects.** The list is the opened
  project's (`tyr`, a UI or `tyr mcp` started on it; `tyr-index.yaml` opens one project,
  so nothing changes there). An external reached through it (`--project`, MCP's
  `project`, a UI navigated to it) reads and writes that list; its pins name their
  project (an item's and, since version 2 of the file, a document's). Answers name pins
  relative to the project looked at: its own without a project, the opened project's as
  `ID:KEY` (`_` without an id), and `opened` says whose list it is. An external opened on
  its own (`-C`, a UI started in it) has its own list: a library has many users and no
  way to know whose working set is meant. Rejected: a file per project shown as a union
  (two orders, a library's list shared by every project using it), one list per user.
- Items of a project the opened one does not use (an external's own external) are
  refused with the command that pins them in their own project (`tyr -C DIR pin`).
- **Version 2** of the file is written only while the list holds a document of an
  external project, which a tyr reading version 1 would take for the opened project's;
  otherwise version 1, so that an older tyr keeps writing the list.
- The server watches the opened project's file only and sends `pins` for every served
  project, each named as that project names them.
- Consequences: a pin's place in the list no longer depends on where it was pinned; pins
  made in an external's view before this change remain in the external's own list (not
  imported: `tyr -C DIR pins` shows them).

## Consequences

- Every front end shows one list: `tyr pins`, the TUI's `p` and `'`, the web UI's Pinned
  section above the tree; `/` and the palette offer the pins first.
- "Read-only" now means "the project's files are not changed": pinning works in a
  read-only session.
- An agent can still run `tyr pin` in a shell; the MCP tools only make the rule plain.
- A project reached through two names that canonicalisation does not unify (a case on a
  Linux case-folding directory) has two lists, as it has two write locks.
- Only a test copy of the environment checks the platforms' paths
  (`state_dir_of(Platform, env)`); CI runs the file system tests on Linux, macOS and
  Windows.
