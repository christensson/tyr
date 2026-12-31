# ADR 0030: Watching: a quick look at known files, a walk for new ones

Status: accepted (2026-12). Amended by ADR 0056 (in a server a rescan takes a project another
workspace read in the same look).

## Context

A long-running front end (the server behind `tyr webui`, `tyr mcp --port` and
`tyr tui --mcp`; the TUI) noticed changes by walking the whole tree every 2 s and looking
at every file of a scanned type, and rescanned by reading every one of them again. On a
project of ten thousand files most hold no tag: each tick cost ~45 ms of CPU and each
rescan ~150 ms, growing with the tree, not with the requirements. On a network drive the
walk alone takes seconds.

Reading only the known files (below) still parsed every one of them on each rescan: on a
project of 400 tagged files among 8,500 a rescan after one edit cost about 45 ms of CPU,
on one of 1,500 among 50,000 about 220 ms, most of it parsing. Reusing the parses of the
files that did not change cut that about 5× (to 8 ms and 41 ms), and the server's CPU
per edit 1.8× and 1.7× (108 to 60 ms, 419 to 244 ms).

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
  names, known or not, and walks after lost events and after an MCP write it could not
  run itself (MCP over HTTP runs its writes in the server, which publishes them without a
  walk, ADR 0020; its reads look at the known files first).
  Watcher events for files merely opened or read are ignored. The TUI's look also
  stats the document it shows, so that a file without items (one no walk may visit,
  ADR 0039) shows a change within a look too.
- A rescan reads the known files and those whose stamp changed, not the whole tree
  (`Project::scan_files`, `Workspace::refresh_files`); it is the full scan's result.
  A changed model, or an external project that could not be loaded, rescans fully.
- A long-running front end keeps each tagged file's parse with the time and length it
  was read at (`Project::parses`, opt-in through `Workspace::watched`). A rescan reads
  only the files whose stamp differs from their parse's, or whose time was within 2 s
  of being read; it reuses the others' parses and assembles the project as a full scan
  does. The CLI and MCP over stdio keep nothing for a read: keeping costs a full scan
  about 10 %, most of it hashing every item for later rescans.
- A parse is reused for the bytes it was made of, compared whole, wherever no stamp
  stands for them (`scan::Keep`; added 2026-12). A one-shot write (the CLI and MCP over
  stdio, inside the lock) opens keeping every tagged file's parse whole, with its raw
  tags and text, unhashed (`Workspace::open_for_write`): its edit takes the parse of the
  file it edits, and the read after the write reads every known file but parses only
  those whose bytes differ, trusting no stamp. A long-running front end keeps whole only
  the parse a write's check handed over (the files it wrote, until another program
  changes them or a full rescan): a racy read of such a file compares its bytes with
  that text instead of parsing it. Either offers its parses
  to the edits of the operation it runs (`Workspace::offer_parses`, a guard per thread,
  as servers run several projects at once). A parse is a pure function of the model,
  the path and the text, as the parse an edit hands to the read after it already assumes.
- A stamp is **racy** when the file's time lay within 2 s of the moment it was taken, or
  after it (git's rule): a rewrite then may keep the time and length on a clock counting
  in 2 s (FAT, some file servers). Before a write, a racy file, model or ignore file
  counts as changed whatever its stamp then, and is read again; a rescan trusts it, or
  a tree just checked out would be read again at every rescan until the next walk.
- Writes see every file: the server walks the tree inside the lock before a write and
  reads only the known and changed files, then reads again only what the write wrote
  (`Operation::run_from`, ADR 0022), and publishes it without walking; the TUI walks
  inside the lock before a write and reads the changed files, as after any walk, and
  after it reads only what the write wrote. Either takes the files written as read in
  the state of the walk before (`DiskState::after_write`,
  `Workspace::refresh_after_write`): no walk after a write, but for one into a new file
  or one that changes what is walked (a model or an ignore file), which walks again and
  reads what differs. Its stamps are taken before the files are read, so a change landing
  while it reads is read at the next look, never hidden behind a newer stamp. Every front end, the CLI and MCP over stdio too, reads again
  after a write only the known files and those it wrote (`Workspace::refresh_written`);
  those two still scan per call (ADR 0005). The web UI
  has no rescan command: the server's events and walks cover it.
- Which files are known is marked again after each rescan and write. A write marks only
  the files whose mark changed between the snapshots before and after it (gained their
  first tag, lost their last: `DiskState::know_since`), not every path; added 2026-12,
  when marking every path of a 55,000-path tree (~30 ms, twice per write) took about a
  third of a server write's hold of the lock. It gives what marking every path gives,
  which a test checks after each kind of write.
- A read of MCP over HTTP that looks first passes over the server's own temporary files
  (`.NAME.tyr-PID.tmp`, hidden, as a rescan does); a change it finds while a write holds
  the server's gate, which is that write's own files until it publishes them, makes it
  wait only for that write to let the gate go and look again, not for the writes queued
  behind it (added 2026-12: such reads took ~0.9 s on the project above, against 12 ms
  alone).
- **A look starts no program** (added 2026-12, SW-VCS-24). To notice a commit, the front ends look
  at the times and lengths of the files git writes then. Where these are was asked of git at every look, twice for
  each project every 2 s. It is asked once now (`vcs::Watched`), and again when the repository may be
  another: the nearest `.git` that git can use, a folder or a file with its text, differs, or the
  model's `vcs:`. The time of the `.git` folder does not count, as every commit changes it. Where
  git gave no answer (no repository, one it does not trust), a walk asks again. The folders of
  tags and branches (`refs/tags`, `refs/heads`, `refs/remotes`, below the directory the work trees
  share) count with every folder below them, which are listed again when the time of one
  changed or lay within 2 s of the listing. A front end notes these times before it reads the
  history, never after: a commit landing meanwhile then shows at the next look.
  Projects of one repository share the looks. The limit: a tag moved twice within one tick of the
  file system's clock (1 to 2 s on FAT and some network drives) shows with the next change.

- **The project's own folder** (amended 2026-12-29): a look that misses the model reads it again
  in that folder only, never above it; what was read stays until it is back ([ADR
  0020](0020-web-ui.md#a-front-end-stays-with-its-project)). What the folder lacks then is held on
  (amended 2026-12-31, [ADR 0020](0020-web-ui.md#items-of-a-folder-that-went)).

## Consequences

- Idle cost follows the requirements, not the tree: ~16× less on a 10,000-file project.
  In the server it also follows the number of linked projects: each served project keeps and
  looks at the files of every project it reaches, so among projects that list each other the
  cost grows with the square of their number.
- An untagged file rewritten in place (not by rename) gets its first tag noticed only at
  the next walk (≤ 15 s by default) where no watcher event names it: in the TUI without
  `--mcp`, with `TYR_WATCH=poll`, on network drives. `r` reads it at once. Writes are
  not affected: they see every file. (The TUI first only looked before a write, so a key
  written in place in the last 15 s could be given again; it walks since.) A walk of a
  55,000-path tree takes ~60 ms on 12 threads, against ~200-330 ms on one; on a network
  drive it takes longer, once per write.
- A write costs about half what it did. On a project of 55,000 paths (1,500 tagged
  files), a web write held the server's gate 820-1,020 ms, now 420-490 ms (median 862 to
  427 ms: the refreshes and the op 543 to 318 ms, the publish 302 to 109 ms, the rest
  of it the check); a TUI write took 663-839 ms, now 457-547 ms. On 9,500 paths: 171 to
  115 ms and 160 to 103 ms (release builds, 16 cores).
- A file a write wrote is racy until it is read again after 2 s: the next write reads
  it once more, ~50 ms in the server and ~130 ms in the TUI (which recomputes its views)
  on the large project above, though nothing changed. Since 2026-12 it compares the
  bytes with the text the last write checked instead of parsing them, and the edit
  takes that parse: a write to a file written before parses it once, to check it (a
  second write to a file of 20,000 items: 4 parses to 1). The first write to a file
  still parses it to edit it; keeping every file's raw tags and text for that (+50 % of
  the kept parses' memory, and the texts) was not chosen.
- A one-shot write parses the file it writes twice, counting the scan that opens it (a
  field set at 20,000 items: 4 parses to 2, about a fifth less time), and the read
  after it parses no other file (an ordinary project's write about 30 % faster). It
  holds every tagged text and raw tags while it runs; its peak memory still fell, as
  fewer copies of the edited file are alive.
- Three ways to build a project (full scan, rescan reading files, rescan reusing parses,
  by stamp or by bytes) must agree; they share one assembly, and a test compares a rescan that reuses parses
  with a full scan after each kind of edit. Only what they count of their own work
  differs: a rescan's bytes read (`tyr info`) are those of the files it read, and its
  timing has no model part.
- A rescan whose files read back as the kept parses held them (a racy file read again
  before a write, an editor's save of the same bytes) keeps the state: the new snapshot
  shares the old one's check, query answers and graphs, so the write that follows does
  not check the project again and the server's delta is empty. Parses are compared whole,
  not by a hash, but for the raw tags a parse kept whole has and others not
  (`FileScan::same_kept`); with `plain_keys`, whose check reads prose, the files' text too, which
  the parses then keep and the check reads. A template read again (a Markdown one the
  walk sees) is never kept: the check reads it.
- A file gone between the walk and its read is left out by either scan, not reported as
  unreadable.
- Each open UI holds every tagged file's parse: the server's memory grew by about 10 MB
  for 2,000 items, 35 MB for 7,500. The first rescan after start reads the known files
  once, as the opening scan keeps nothing.
- A rescan trusts the stamps of the look or walk that called for it: a known file
  changed or removed after it, while the rescan reuses its parse, shows at the next look
  (2 s), where it was read as it was before.
- A same-length rewrite of a known file with the same time, on a clock coarser than 2 s
  or against a file server's skewed clock, stays unseen until that file changes again,
  `r`, a write or a model change (before: until any rescan). A TUI write, which reads
  only the changed files after its walk, reads a file racy at the last scan, so a key
  written there in place just after a scan is not given again; against a clock off by
  more than 2 s it may still miss one: `check` reports the duplicate. A file whose time
  lies in the future is never settled: it is read at every rescan and before every
  write.
- On Windows a look stats each known file (a handle per file); the walk stats every file
  there too, since a directory listing's times can lag the file's and would make every
  look walk. The gain there is smaller.
