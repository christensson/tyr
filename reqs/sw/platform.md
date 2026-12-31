# Software requirements: platforms

```xml tyr
<tyr-item id="31d12a9c-2409-44c7-90c2-3c47a4949c24" type="sw-req" status="implemented" uses="U2">
```

### Line endings

tyr shall read files with LF or CRLF line endings and keep a file's line endings when editing it.

```xml tyr
<tyr-field name="key">SW-PLAT-1</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="430f6f47-3f8e-48a5-a9b6-d01b99596632" type="sw-req" status="implemented" uses="U5">
```

### Portable paths

Paths that tyr prints, matches against globs and passes to queries shall be relative to the project root and use `/` on every platform.

```xml tyr
<tyr-field name="key">SW-PLAT-2</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f0b2bfdd-bac5-47d3-9524-81c57b778bdf" type="sw-req" status="implemented">
```

### Configuration location per platform

`tyr-config.yml` shall be found at `$TYR_CONFIG` when set; else on Windows in `%APPDATA%\tyr\`; on macOS in `$XDG_CONFIG_HOME/tyr/` or `~/.config/tyr/` when the file exists there, else `~/Library/Application Support/tyr/`; on Linux, WSL and other Unix systems in `$XDG_CONFIG_HOME/tyr/`, else `~/.config/tyr/`. In WSL, a Windows editor (a program ending in `.exe`, or any with `editor.windows_paths: always`) shall get the file as a Windows path (`wslpath -w`), unless `windows_paths: never`.

```xml tyr
<tyr-field name="key">SW-PLAT-3</tyr-field>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="338105a8-f20c-4afb-9622-298371feacdc" type="sw-req" status="implemented">
```

### The same stack on every system

tyr shall run its commands on a thread with an 8 MB stack on every system, as Linux and macOS give a main thread and Windows does not (1 MB), and a debug build shall build and parse its command line within 640 KB of stack, so that no system runs out of stack where another does not.

```xml tyr
<tyr-field name="key">SW-PLAT-4</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16a84ad6-561f-4a15-9361-2968ba3424d1" type="sw-req" status="implemented">
```

### One writer at a time

Every operation that changes files shall hold the project's write lock while it runs: a lock in the process and an advisory lock file in the user's runtime directory (never in the project), keyed by the project's root. One that writes two projects (`init` with `index`) shall hold the lock of both, the outer directory's taken first, so that two writers never wait for each other. A long-running front end shall bring its snapshot up to date inside the lock before the write from a walk of the whole tree, not only a look at the known files, reading again every file whose time or length changed since its last scan and every file whose time lay within 2 s of being looked at then (SW-SCAN-2), so that key allocation, duplicate checks and rollbacks see every write made before, and after the write read again only the files it wrote; a write given `expected` shall compare it with the item as written in its file, not as last scanned.

```xml tyr
<tyr-field name="key">SW-PLAT-5</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34" type="sw-req" status="implemented">
```

### No write without the lock

A write shall never go on without the project's write lock. Where the lock cannot be taken (the runtime directory is a relative path, cannot be created, is a link or is writable by others, its lock file cannot be opened, or its file system has no locks), the write shall fail with the error kind `io` in every front end and change no file, naming the path, what is wrong with it and how to make it right: the `chmod 700` command, or `TYR_RUNTIME_DIR` set to a private directory, the same for every tyr; never that command for a directory meant for everyone (with the sticky bit, as `/tmp`). A holder that cannot write down who it is (SW-PLAT-6) shall hold the lock all the same. A command or an MCP call on standard input that only reads shall need no runtime directory, nor shall a `tyr create` that only prints its item. Without the variable that places the runtime directory on the platform (`XDG_RUNTIME_DIR`, `HOME` or `LOCALAPPDATA`), as in a container, or where it names a relative path, it shall be `tyr-USER` in the temporary directory, and without `USER` and `USERNAME` one with the number of the account (`tyr-uid-N`), so that two accounts never share it; `tyr-user` on Windows, which has no such number.

```xml tyr
<tyr-field name="key">SW-PLAT-9</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="feed83e4-197d-4f1a-affc-ab110a483501" type="sw-req" status="implemented">
```

### Wait for the write lock with a limit, and say who holds it

A writer holding a project's write lock shall write down its pid and command line in the user's runtime directory (readable by the user only), and remove them before it releases the lock. A writer that still waits for the lock after 1.5 s shall say whom it waits for, `waiting for another tyr writing to this project (pid N: COMMAND)` (without the parenthesis when the holder is unknown), and one still waiting at its time limit shall fail with the error kind `busy`, naming the holder's pid and command line. A writer waiting for another write of the same process shall say `another write of this tyr` instead. In the web UI the message shall stay, in every window of the project, until this tyr has written or the window's write is answered (35 s at most). The limit shall be 30 s unless a front end sets another, and `TYR_LOCK_WAIT` (seconds, when a usable number) shall set it for every front end, the terminal UI's only to less. Every writer of a project shall find the lock in the same runtime directory.

```xml tyr
<tyr-field name="key">SW-PLAT-6</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="32b94227-8b94-41a6-8f5a-dc5e9229ee51" type="sw-req" status="implemented">
```

### Writers in the order they came

Writers waiting for a project's write lock shall take their turns so that none waits while many writers that came after it pass: in a process, each write shall wait for its turn behind the writes of the same process that came before it; across processes, a writer shall wait in the system's queue of the lock file (a blocking `flock`, or `LockFileEx` on Windows), on a thread of its own while it keeps its time limit and message (SW-PLAT-6), never by trying the lock again after a pause, which lets a writer that comes later in first. A writer that gives up at its limit shall leave its place to the next. Across processes the order shall be the system's, so that with several writers waiting none waits much longer than the writes of the others take.

```xml tyr
<tyr-field name="key">SW-PLAT-8</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8c8ae6c4-58e9-4fa5-b3af-eda3d4fb0d9e" type="sw-req" status="implemented">
```

### Trace the write lock on request

With `TYR_LOCK_TRACE` set to a file, every tyr process shall append to it one line per write lock requested, acquired (with how long it waited), released (with how long it was held) and given up as busy, naming the project as its lock file does, one line per phase of a write (the walk, the files read before it, the scan of a writer that opens the project, the operation, the files read again after it, its findings, a server's publishing) with its milliseconds, one per read of MCP over HTTP that waits for a server's gate to read a change first, and, from a server, how many writes wait for its gate; each line shall give the time, the process, the thread and the front end (`cli`, `stdio`, `tui`, `web`, `http` for MCP over HTTP, `server`). Without it, nothing shall be traced and no time taken.

```xml tyr
<tyr-field name="key">SW-PLAT-7</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6efbed66-22f5-4283-9184-1008b64c4937" type="sw-req" status="implemented">
```

### A write cut off is told

When the process that writes a project ends between two of the files it changes (killed, or the computer goes off), tyr shall say so the next time: `tyr check` on standard error, with its report and exit status unchanged; a check over MCP; `tyr mcp`, `tyr webui` and the terminal UI when they start; Check in the terminal UI and in the web UI, above what it lists and for as long as it is so, also when the write is cut off while they are open; and the next write, by any front end, with its answer or its error. It shall say what was being written, which of the files are written, which are not and which have changed since, by what they hold now and not by its record alone, so that a change undone or finished meanwhile is not told of, and what to do; of a move, that what it moved is in both files. It shall repair nothing and write no project file for it; the next write shall remove the temporary files of that process beside the files it was writing, and no others.

The record shall be one small file outside the project, in the state directory, there only while a write is under way: the command, cut to 100 characters (of a server or the terminal UI the operation, without its options), paths and hashes, never the text of a file. One of another computer, of another runtime directory or of a copied project, and one of a write under way, shall not be told of. Where it cannot be written, writes shall go on without it and without a word. A project without a cut-off write shall be read as before but for the look for one file.

```xml tyr
<tyr-field name="key">SW-PLAT-10</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="618510f7-9e9f-45d1-83ac-ef499c010883" type="sw-req" status="implemented">
```

### Memory given back on Linux

On Linux tyr shall use an allocator that serves its threads side by side and gives freed memory back, the same in every build, and that asks for no transparent huge pages.

```xml tyr
<tyr-field name="key">SW-PLAT-11</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```
