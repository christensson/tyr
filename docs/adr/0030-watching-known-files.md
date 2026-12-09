# ADR 0030: Watching: a quick look at known files, a walk for new ones

Status: accepted (2026-12)

## Context

A long-running front end (the server behind `tyr webui`, `tyr mcp --port` and
`tyr tui --mcp`; the TUI) noticed changes by walking the whole tree every 2 s and looking
at every file of a scanned type, and rescanned by reading every one of them again. On a
project of ten thousand files most hold no tag: each tick cost ~45 ms of CPU and each
rescan ~150 ms, growing with the tree, not with the requirements. On a network drive the
walk alone takes seconds.

## Decision

- The disk state (`tyr_core::disk::DiskState`) lists every path a scan reads, sorted,
  with its modification time and length: the model files, the directories walked with
  their `.gitignore` and `.tyrignore`, the **known** files (those the last scan found
  `<tyr-` in, or could not read) and the others. A **look** stats the model and ignore
  files, the directories and the known files again; a **walk** is the scan's full walk,
  on several threads as the scan's.
- The front ends look every 2 s and walk every 15 s, a period the user sets in
  `tyr-config.yml` (`watch.walk_every`, 1 s to a day), as well as at start and when a
  look finds a directory or an ignore file changed (a file added, removed or renamed).
  The TUI also walks on `r`. The server also looks at once at every file a watcher event
  names, known or not, and walks after a write through MCP and after lost events.
  Watcher events for files merely opened or read are ignored.
- A rescan reads the known files and those whose stamp changed, not the whole tree
  (`Project::scan_files`, `Workspace::refresh_files`); it is the full scan's result.
  A changed model, or an external project that could not be loaded, rescans fully.
- Writes see every file: the server's refresh fully inside the lock (ADR 0022), and the
  TUI walks inside the lock before a write and reads the known and changed files, as
  after any walk. The CLI and MCP over stdio still scan per call (ADR 0005). The web UI
  has no rescan command: the server's events and walks cover it.

## Consequences

- Idle cost follows the requirements, not the tree: ~16× less on a 10,000-file project.
- An untagged file rewritten in place (not by rename) gets its first tag noticed only at
  the next walk (≤ 15 s by default) where no watcher event names it: in the TUI without
  `--mcp`, with `TYR_WATCH=poll`, on network drives. `r` reads it at once. Writes are
  not affected: they see every file. (The TUI first only looked before a write, so a key
  written in place in the last 15 s could be given again; it walks since.) A walk of a
  55,000-path tree takes ~60 ms on 12 threads, against ~200-330 ms on one; on a network
  drive it takes longer, and a TUI write walks twice (before, and with its full rescan
  after).
- Two ways to build a project (full scan, rescan of files) must agree: a test compares
  them after each kind of edit. Only what they count of their own work differs: a
  rescan's bytes read (`tyr info`) are those of the files it read, and its timing has
  no model part.
- A file gone between the walk and its read is left out by either scan, not reported as
  unreadable.
- On Windows a look stats each known file (a handle per file); the walk stats every file
  there too, since a directory listing's times can lag the file's and would make every
  look walk. The gain there is smaller.
