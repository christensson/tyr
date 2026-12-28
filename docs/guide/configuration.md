# Your configuration, pins and environment

What belongs to you rather than to a project: your settings and editor, your pinned
items, how tyr writes beside other writers, and the environment variables it reads.

## Your configuration: `tyr-config.yml`

Settings that belong to you rather than to a project live in `tyr-config.yml`: the editor
that `tyr edit`, `tyr create --edit` and `e` in the terminal UI open at the item's line,
whether the terminal UI starts with the mouse on, how often the web UI, `tyr mcp --port` and
the terminal UI walk the whole tree, and the web UI's port and browser:

```yaml
editor:
  command: code --wait --goto {file}:{line}:{column}   # or: nvim +{line} {file}
  windows_paths: auto      # WSL: Windows editors (.exe) get Windows paths; always | never
tui:
  mouse: true              # the terminal UI starts with the mouse on (M toggles it while it runs)
watch:
  walk_every: 15           # seconds between walks through the whole tree (1 to 86400)
webui:
  port: 7878               # the port tyr webui serves on; else a free one
  browser: firefox --new-tab   # the browser it opens; else $TYR_BROWSER, $BROWSER, the system's
```

The UIs that stay open look at the model, the directories and the files with tags every 2 s,
so an edit, or a file added, removed or renamed, shows within 2 s. A file without tags that
gains its first one in place (appended to, or saved by an editor that writes in place) is
found by the walk every `walk_every` seconds; `r` in the terminal UI walks at once, and the
web UI's file watcher reports most such edits at once. A walk costs one look per file in the
tree: raise the period for a very large tree on a slow or network drive. The Markdown file
without items that the terminal UI shows is looked at every 2 s too; a hidden or ignored
one, which no walk visits, shows a change in the web UI after `r`.

`{file}`, `{line}` and `{column}` are filled in; without `{file}` the file is appended
(with the line, for editors tyr knows). The command is split into words like a shell
would, or given as a list, and runs without a shell. Without the setting tyr uses
`$VISUAL`, then `$EDITOR`, then vi (notepad on Windows).

| System | Place (the first that applies) |
|---|---|
| any | `$TYR_CONFIG` |
| Linux, WSL | `$XDG_CONFIG_HOME/tyr/tyr-config.yml`, else `~/.config/tyr/tyr-config.yml` |
| macOS | `~/.config/tyr/tyr-config.yml` if it exists, else `~/Library/Application Support/tyr/tyr-config.yml` |
| Windows | `%APPDATA%\tyr\tyr-config.yml` |

`tyr config` shows the place, the editor in use, the mouse setting and the walk's period;
`tyr config --init` writes a commented file there.

## Pinned items

Pin the items and documents you work on, and every front end keeps them at hand: the
web UI shows them above the tree, the terminal UI lists them with `'`, and both offer
them first in Go to (`/`); `p` pins or unpins the focused item in either, `tyr pins` lists
them. The list is yours, in the order you choose: it is kept
in your state directory, one file per project root, not in the project, so pinning
changes no project file, needs no write lock and works on a read-only project too. A pin
keeps the item's id, and the key and title it last had: a pin whose item was deleted stays
until you unpin it, named by that key. Items of external projects and documents can be
pinned too.

Pins are kept per project opened: the items and documents of its external projects pinned
there, or while looking at one of them (a UI navigated to it, `--project`), are in the
same list, which every project of that session shows, each pin named from the project
looked at (`PROJECT:KEY` for another project's). An external project opened on its own
(`tyr -C DIR`, a UI started in it) has its own list. Pins made while looking at an
external project before this was so are in that project's own list: `tyr -C DIR pins`
shows them, and `tyr pin PROJECT:KEY` in the project opened pins them there.

Where they are kept: `$TYR_STATE_DIR` when set; else `$XDG_STATE_HOME/tyr` or
`~/.local/state/tyr` on Linux, `~/Library/Application Support/tyr` on macOS, and
`%LOCALAPPDATA%\tyr-state` on Windows; in it `pins/KEY.json`, KEY a hash of the project's
root (`tyr pins --format json` names the file). The same project reached by another path
(a link, another case of its letters on macOS and Windows) is the same file; a project
moved to another directory starts with no pins. Every UI open on the project shows a pin
made in another within 2 s.

In the web UI the pins are a section at the top of the tree, there from the first pin:
the same list in every project of the session, another project's pins named `PROJECT:KEY`
or `PROJECT:path`; a click goes where the item's row in the tree goes (another project's
item or document in that project), the grip or `J` `K` reorders them, ×
or Delete unpins one, the header folds them and its ⋯ unpins them all. A separator under
them sets how much of the tree's height they may take. Where the tree is closed, its rail
shows how many are pinned and opens the tree. The palette (`/`) offers your pins first
while nothing is typed.
The item pane's pin button pins or unpins its item, **Pin chosen** in Search pins the
chosen items, and **Pin these** on an assistant's request pins the places it points at
(each place has its own pin too). **Read together in Search** (the ⋯ of the pinned items)
shows all your pins one under the other in Search.

An assistant reads your pins (`tyr_pins`) but does not pin: it shows you places with
`tyr point`, and you pin what you want to keep.

## Editing behaviour

Every command that changes the project (the [Change](commands.md) commands, `doc` and
`model` with an edit, `check --fix`), over MCP too, and the UIs' actions, which go through
the same operations, re-read the file they change, keep its line endings (LF or CRLF),
byte-order mark, indentation and comment style, change nothing else, check that the result
parses back to the intended change (the model: that it is a valid model), and replace the
file atomically (`tyr edit` is the exception: see the known issue below). A link is written in
the style of the item it is added to: into the tag block of its closing tag, or as a plain
tag.

A file that is a link, or lies in a folder that is one (a symbolic link; on Windows a
junction too), is not changed, since tyr does not read what is behind a link: the command is
refused and names the real file, `'reqs/l.md' is a link to 'reqs/b.md': change that file
instead`. That holds for `tyr-model.yaml` too. The project's own folder may be reached through
a link, and `tyr-projects.yml` may be one: the file it leads to is written.

A file whose permissions mark it read-only is not changed or removed either: `'reqs/a.md' is
read-only (its file permissions); make it writable to change it`.

A change of several files, or of several writes to one, is made as a whole or not at all: when a
part fails, the files are put back as they were, with their permissions, and the error ends with
`nothing was changed`. A file that another program saved meanwhile keeps what that program wrote,
and the error names it: `reqs/a.md was changed meanwhile and is left as it is now; every other
file is as it was`.

When tyr is killed or the computer goes off between two files of a change, some are written and
some are not. tyr says so the next time, `tyr check` and the next write alike:

```text
warning: the last write (tyr set SW-7 key=SW-12) was cut off: reqs/a.md is written, reqs/b.md is not; look at these files, then finish the change or undo it
```

It is told by what the files hold now: a file you changed since is named so, and once all are as
they were nothing is said. tyr does not repair them, since it could write over what you did in
between. A `set`, `check --fix` or a `review` is finished by the same command again; a new key
too, unless the item has it already (then `tyr check --fix` rewrites the references left). A
move has written the text where it goes and not yet taken it away, so it is in both files: remove
it from one (`tyr check` names items that are there twice, but not prose), and do not run the
move again. With version control, putting the files back undoes it. `tyr check` says it on
standard error, its report and exit status are as without it; Check in the terminal UI and the web
UI says it above its rows, also when it happens while they are open; the next write that changes
something says it the last time. For this tyr keeps a small file in your
[state directory](#environment) while it writes: the command (its first 100 characters), the
paths and hashes. Where it cannot, it writes all the same.

Several programs may write at once (an assistant over MCP, the terminal UI, the command line):
each write holds the project's write lock, in the user's runtime directory, never in the
project, so two writers never take the same key. Editors ignore that lock; for them,
`show --format json` (and `list --full`) gives each item's `hash`, and `set`, `link`,
`unlink`, `ref`, `obsolete`, `delete` and `move` take `--expected HASH` (MCP `expected`):
the write is refused with a conflict, and nothing written, when the item changed since it
was read. `review ITEM --to TARGET` takes it too, as the hash of the target: a link is confirmed
only for the text that was read. `model --raw` gives the model file's hash for `model --expected`, and `doc FILE
--format json` each prose part's for `doc FILE --replace … --expected`. `create FILE --line N`
takes the code of that line instead, as it was read, and `move --line N` as `--expected-line`.

Without `--expected` too, a file that another program saves while tyr changes it, between
tyr's read and its replacing the file (a few milliseconds), is not written over: the command
is refused with `requirements/a.md changed meanwhile` and what was saved stays. Run it again.
A file that is open in your editor is another matter: the editor knows nothing of tyr's
change, and writes its own text over it when you save, unless it warns you first.

A write holds the lock only while it writes: standard input (`--text -`, `--from -`,
`NAME=@-`, `model --content -`) is read before the lock is taken, and `create --edit`
releases it before your editor opens. A writer that finds the lock held waits for its turn
(in the order they came within a program, in the system's queue across programs: never
passed by one that came later while it pauses), and after 1.5 s says whom it waits for:
`waiting for another tyr writing to this project (pid 4242: tyr check --fix)`. It gives up
with an error of kind `busy` naming that pid:

| Where | Says it waits | Gives up after |
|---|---|---|
| command line | on standard error | 60 s |
| MCP | | 30 s |
| web UI | as a notice | 30 s |
| terminal UI | in its status line | 3 s (it waits on the thread that draws) |

`TYR_LOCK_WAIT=SECONDS` sets the limit for all of them (the terminal UI's only to less). A
stuck holder can be ended by its pid; the lock is released when its process ends, however it
ends.

The lock and the registrations of running UIs live in the user's runtime directory
(`$XDG_RUNTIME_DIR/tyr` on Linux, `~/Library/Caches/tyr` on macOS, `%LOCALAPPDATA%\tyr`
on Windows, or `TYR_RUNTIME_DIR`). Every program writing to a project must use the same
one: a tyr started with another `TYR_RUNTIME_DIR` (or under another user) takes another
lock and does not wait for the others. Keep it on a local disk: on a network drive (NFS)
two writers might write at once ([ADR 0022](../adr/0022-concurrent-writes.md)). Where the
variable that places it is not set (`XDG_RUNTIME_DIR` on Linux, `HOME` on macOS,
`LOCALAPPDATA` on Windows) or names a relative path, as in many containers and CI jobs, it is
`tyr-USER` in the temporary directory, or `tyr-uid-N` with the number of your account when
`USER` is not set either. So a tyr started without that variable (from cron, or by a program that
passes on few variables) takes another lock than one started with it: set `TYR_RUNTIME_DIR`
to the same absolute path for both. A relative `TYR_RUNTIME_DIR` is refused by every write:
it would be another directory, with a lock of its own, wherever tyr starts.

A write is never made without the lock. When the runtime directory cannot be used, every
write is refused with the reason and nothing is changed: `error: nothing written, no write
lock: /run/user/1000/tyr is not a private directory (writable by others): …`. Make the
directory yours alone with the `chmod 700` command the error names, or set
`TYR_RUNTIME_DIR` to a private directory, the same for every tyr that writes to the
project. Commands that only read work without one; `tyr webui` needs it to start, and
`tyr mcp --port` for the token it keeps.

Known issue: `tyr edit`, `tyr create --edit` and `e` in the terminal UI open the whole file
in your editor, and the editor's save replaces the file. A change written to that file
meanwhile (by an assistant over MCP, the command line or another window) is lost when you
save, and tyr does not say so; some editors warn that the file changed on disk. Don't let an
assistant write to a file you have open in your editor, or reload it there before saving.
The web UI's editor does not have this problem: it refuses a save over a change made
meanwhile.

## Environment

| Variable | What it does |
|---|---|
| `TYR_CONFIG` | Your configuration file, instead of the usual place ([Your configuration](#your-configuration-tyr-configyml)). |
| `TYR_PROJECTS` | Where external projects are, for the session: `ID=PATH` entries ([Several projects](several-projects.md)). |
| `TYR_RUNTIME_DIR` | The runtime directory, an absolute path: the write lock, the registrations of running UIs, MCP tokens ([Editing behaviour](#editing-behaviour)). |
| `TYR_STATE_DIR` | Your state directory, where your [pinned items](#pinned-items) are kept, and the record of a write under way ([Editing behaviour](#editing-behaviour)), instead of the platform's. |
| `TYR_LOCK_WAIT` | How long a writer waits for the write lock, in seconds, before it gives up as `busy`. |
| `TYR_LOCK_TRACE` | A file to which every tyr appends a line per write lock requested, acquired and released and per phase of a write (below). |
| `TYR_MCP_TOKEN` | The bearer token of MCP over HTTP when `--token` is not given. |
| `TYR_WATCH` | `poll` turns the server's file watcher off (`tyr webui`, `tyr mcp --port`, `tyr tui --mcp`): it then looks every 2 s and walks as configured. |
| `TYR_BROWSER`, `BROWSER` | The program that opens a web address (`tyr webui`, links in the terminal UI), unless `webui.browser` in your configuration names one. |
| `VISUAL`, `EDITOR` | Your editor (`tyr edit`, `create --edit`, `e` in the terminal UI). |
| `NO_COLOR` | No colours, as `--color never`. |

`TYR_LOCK_TRACE=FILE` finds out which writers wait for which, and for how long: every tyr
started with it appends to `FILE` lines `TIME PID THREAD FRONT-END EVENT VALUE…`. `TIME` is
in microseconds since 1970; the front end is `cli`, `stdio` (MCP on standard input),
`tui`, `web` or `http` (a write through the web UI or the MCP endpoint of a server), or
`server`. The events are `requested KEY`, `acquired MS KEY` (how long it waited),
`released MS KEY` (how long it held the lock) and `busy MS KEY` (it gave up), `KEY` naming
the project as its lock file does; the phases of a write with their milliseconds: `open`
(a scan of the whole project), `walk`, `read` (the files changed since), `op`,
`refresh_written`, `findings` and `publish`, and `look`, a read of MCP over HTTP that
waited for the server to read a change first; and `queue N`, the writes a server has
waiting for one another. `cargo xtask bench locks` reads it.
