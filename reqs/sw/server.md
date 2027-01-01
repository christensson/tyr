# Software requirements: the server of the web UI and of MCP over HTTP

The server (`crates/tyr-server`, ADR 0020) serves the web UI and MCP over HTTP from one
hub of workspaces.

```xml tyr
<tyr-item id="4d1d97cd-c582-4e78-987d-e9a1cd8e7645" type="sw-req" status="implemented">
```

### Every operation over HTTP

The server shall run any registry operation at `POST /api/v1/projects/{project}/ops/{name}` with its arguments as a JSON object (a list, which names none, refused), in the opened project (`_` or its id) or an external one by id or the id's last part, refuse a write on a project served read-only, and on every project one that accepts known gaps, which is for the command line (ADR 0065), and an `init` with `force` (SW-MCP-3), answer `{result, revision}` or `{error: {kind, message}, revision}` with the HTTP status of the error kind, the message of an error about a heading without the flag the command line names (of several equal headings, `say which by its line` for `--line`), nor a command that is of no use in a browser as it stands (a listing with `--outline`, one with `ITEM` for a name, one to read again what the page shows), and raise the project's revision when a write changed it. `ops/places` with `{file}`, a read for the web UI alone and in no registry, shall answer so with the places an item can go to in a file: in a Markdown document (SW-CREATE-11) its headings with the items and text under each, in a source file (SW-CREATE-13) its code with the items above it. `ops/chapter`, a read likewise, shall take the arguments of `edit_doc` and answer what they would do to a chapter (SW-EDIT-30), writing nothing.

```xml tyr
<tyr-field name="key">SW-SRV-1</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aefe026c-e036-40fa-a917-3f0f3938b36f" type="sw-req" status="implemented">
```

### Local security

The server shall listen on loopback unless told another address together with the host names clients use, refuse a request whose `Host` is not one of them, print, open and register only addresses whose host it accepts (the address listened on, loopback's of the same family for every address, else the first host allowed, one that is not loopback's if there is any, with the address listened on beside it; none is opened in a browser that cannot lead there from the same machine), let a browser in only with a one-time code exchanged for an HttpOnly, SameSite=Strict session cookie named per port (a used code opened in a browser that already has a session goes on to the page, without a new cookie; the page to go on to shall be a path of this server, else its first page: one that starts with `//`, or holds a backslash or a control character, which a browser reads as another server's, is not), accept API clients with a bearer token and MCP clients with the MCP token, each request then known as its principal (the user for the browser and the API, the agent for MCP), neither token accepted on the other's routes, and refuse a browser's write, or a WebSocket, whose `Origin` is not the server's own (or that has neither `Origin` nor `Sec-Fetch-Site: same-origin`), and an operation sent without a JSON content type.

```xml tyr
<tyr-field name="key">SW-SRV-2</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="27b9779e-95d4-4bd4-8825-831c90ad179c" type="sw-req" status="implemented">
```

### Changes as events

The server shall send each change of a served project on the WebSocket `/api/v1/events` as `changed` with the project, its new revision, where it came from (the web, MCP or the disk), who made it (the name of the principal the request authenticated as; nothing for the disk), the project's own files that changed and the items added, changed and removed, the projects it uses that it reads otherwise now, whether its model says something else than before (its own, or a definition it takes from another project), and the check's counts; a change in a project shall be sent so for every project that uses it too, whose links and check may differ by it, with no files and no items unless its own changed; it shall watch the directories the scan reads, woken by changes and not by files or directories opened or read, read at once a file a watcher's event names, look every 2 s at the model, the directories and the files known to hold tags (SW-SCAN-2), and walk the whole tree every 15 s (or as often as `watch.walk_every` in tyr-config.yml says, from 1 s to a day), whenever a look finds a directory or an ignore file changed, after a write through MCP that it did not run itself and when the watcher lost events, send a write it made as coming from its window or MCP, with the files it wrote, also when no item changed, and nothing for a rescan that finds the files as tyr last wrote them, read again on the next look a file changed while the server was reading the files, raise the revision of every project that loads a changed file, start the revisions of a server started again above those the one before gave, send `vcs` when the version control's state changes, send `projects`, once, when a project's files can't be read any more (a model left invalid, or gone: SW-ARCH-13; what was read before is served on), with the error, whether and how it is gone (its paths in the project from there, those of a command to run whole) and since when, as `hello` then says too, and again when the error changes or they can be read, also when they are again as they were before, and try an external project that was unavailable again on every look, reading again on the next look a file of it changed while it was being opened.

```xml tyr
<tyr-field name="key">SW-SRV-3</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="12984bd1-3098-423d-aba2-551023104653" type="sw-req" status="implemented">
```

### A write costs as much on a large project

A write through the server shall cost little more than the same write from the command line, also in a project of tens of thousands of files: comparing the files' times shall not compare every file with every other, a read shall not wait while a change is published, nor for the writes: a read that looks at the files first (MCP over HTTP, SW-MCP-9) shall pass over the server's own temporary files, and finding a change while a write holds the server's gate (the files it wrote and has not yet published) wait only until that write lets the gate go and look again, waiting for the gate only when the change is still there; a write shall read again only the files known to hold tags, those changed since the last rescan and those it wrote, mark again as known or not only the files whose mark changed, not every path, and publishing it shall not walk the tree again unless the write added a file or changed what is walked (a model or an ignore file): the state a write leaves shall be the walk before it with the files it wrote, and the directories it wrote them in when nothing else was added or removed there, taken as read, so that the next rescan reads nothing; and while no file or directory comes or goes, the watcher shall not look at every file again to know which directories to watch; a rescan shall read only the files that changed, reusing what it found in the others (SW-SCAN-2).

```xml tyr
<tyr-field name="key">SW-SRV-4</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="968627a8-cf9e-4104-bc7a-e4ac76f8c148" type="sw-req" status="implemented">
```

### A write waiting for the lock

A write through the server shall wait at most 30 s for the project's write lock; when it still waits after 1.5 s, the server shall send a `waiting` event naming the project and whom it waits for, which every window of the project shows as a notice. A write past the limit shall fail with the error kind `busy` (HTTP 503); a call of an MCP tool alike.

```xml tyr
<tyr-field name="key">SW-SRV-5</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c7238a1-f62f-4e70-83de-aac6670f91f1" type="sw-req" status="implemented">
```

### Windows told when the pins change

The server shall run `pins`, `pin` and `unpin` for the web UI on the project's workspace, outside its write gate and on a read-only server too, and shall send every window a `pins` event for every served project, each with the opened project's list as that project names it, without a new revision, when one of its windows pins or unpins in any served project, and within its 2 s look when another front end changed the opened project's pins file (an external's own file is not watched) (its time and length, and its contents while the time is recent); a look that finds the file as it was shall send nothing.

```xml tyr
<tyr-field name="key">SW-SRV-6</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de1bb4bc-60d4-4a50-8bc8-e608134b5634" type="sw-req" status="implemented">
```

### A read ends with its client

The server shall stop a read whose client is gone (its request dropped, or cancelled over MCP, over HTTP as on standard input), at the next item, commit or version of a file it looks at, or after a thousand steps of a query, so that it holds up no other read; reads still running 2 s after the server was told to stop shall be stopped too and answered as `busy` (`tyr is stopping`). A read stopped shall leave nothing in the state its server keeps, so that the next one answers as if it had not been. A write shall never be stopped: one whose client is gone is finished and published.

```xml tyr
<tyr-field name="key">SW-SRV-7</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102" type="sw-req" status="implemented">
```

### Linked projects loaded once

The server shall hold one copy of each project directory, however many of the projects it serves use that project, and read a project once each time it opens, looks at or walks the files, so that its memory and the reading grow with the number of projects and not with its square. What it answers for a project shall be what a fresh load of that project answers: a copy shall stand for a read only when it was read in the same look with the same model, the models it takes definitions from included, and of files that had the same times before it was read, or when what was read again is the same; a file changed while the server looks shall be read on the next look. In one look or walk, or each part of one that a write interrupted (SW-SRV-11), it shall read the time of each file, and list each directory, once, however many of its projects use them. A project that others use and that could not be loaded (its directory gone, its model invalid) shall be looked for by all of them on every look, joined on the first that can load it though no other file changed, and be the only one read then; a change shall read only what changed also while a project is missing. Two directories that hold a project of one id shall stay apart, each answered for the projects that use it, and a project opened through a `tyr-index.yaml`, read at another version or read while an operation tries a change in memory shall not be shared. A write shall be seen at once in the project it was made in. A query that asks another project shall read the copy the state it is asked in holds, and what is kept for the next query shall hold no project, neither a copy of its own nor the one before a change, so that no project's items are held once more for each project that asks it. A copy nobody holds any more shall be freed.

```xml tyr
<tyr-field name="key">SW-SRV-8</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="76bea085-b95e-479e-9dfc-dd2706620ade" type="sw-req" status="implemented">
```

### Images of the project

The server shall hand out the project's images, for the web UI (SW-WEB-72), and no other file of it: `GET /api/v1/projects/{project}/images/{file}` gives one by its path in that project, and `ops/images`, a read for the web UI alone, says for addresses as a file's text has them which file each is, relative to that file, with its size in CSS pixels and a version that changes with the file, or in words why it can't be shown.

- Only to a request that is signed in, as every other of the API.
- Only PNG, JPEG, GIF, WebP and SVG, when the ending of the name and the content say the same one, and up to 20 MB.
- Only a file whose real path, links followed, lies inside the project that is asked: never by `..`, a path from a root, a drive, a device's name or another stream of a file, however they are written.
- With its type, not to be guessed otherwise, not for a page of another site, and with a policy under which, opened by itself, also an SVG with a script, it runs nothing and loads nothing but what the file itself holds: the pictures and fonts written into it.

```xml tyr
<tyr-field name="key">SW-SRV-9</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="676f0548-8910-41a6-a576-40d8eddfee89" type="sw-req" status="implemented">
```

### Items held of a folder that went

When the folder of a served project goes (SW-ARCH-13), the server shall hold the project's items as last read, in memory only, and once the project is back those that its folder lacks or has otherwise, until they are back as they were, the user lets them go, or the server ends.

- A slow delete is seen halfway: items removed on disk before the folder was found gone shall be held too, as they were last, when no more than 30 s lie between one removal seen and the next, and before the folder's. A folder that went again before all were back adds to what is held and replaces nothing; of an item with several versions, each is held.
- The project shall count as gone when its folder is, when another project stands there, when the model file is gone with every file that held an item, and when the folder was made anew between two looks, where the file system tells. In a folder that stays, a change is an edit, also a checkout of another branch: nothing shall be held for it.
- Items are compared by their id and what they hold (text, fields, links, review marks), not by their file. An item that was there when the project came back and differs later was edited.
- What is not back shall be told to every window once nothing has come back for 4 s, since a clone writes its files one after another.
- `GET /api/v1/projects/{project}/kept/{name}` shall give what is held as one Markdown file, only to a request that is signed in and not from a page of another site or port: each item whole, with its id, fields, links and review marks, under the file it stood in, so that tyr reads the same item from it; one for which that can't be done, and a second version of an item, as text. It shall begin by saying that it has the items only. The server shall write no file.
- `ops/let_go` shall forget what is held, only when it is what the user saw, and never while the project is gone.
- Of a project that is back, nothing but those items shall stay in memory.

```xml tyr
<tyr-field name="key">SW-SRV-10</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7ab11d94-0f46-49e8-91d8-bd699dd3a42d" type="sw-req" status="implemented">
```

### A write before a look

A write that waits while the server looks at its projects' files shall be made after the project being looked at, not after all of them. The look shall then go on with the projects left, each as new as its files are when its turn comes: nothing read before the write shall stand for a read after it. It shall come to each project once, and end however many writes come; writes shall be made one at a time, in the order they came. A project looked at before the write shall show it with the next look, as after any write.

```xml tyr
<tyr-field name="key">SW-SRV-11</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7c626dbb-2ce6-493c-b6c4-c0a9561ad6da" type="sw-req" status="implemented">
```

### A report for the browser to save

The server shall make the baseline or change report of a project it serves as the text of a file (SW-REP-26), of the version, strictness and files of a run the browser asks for. An option that cannot be met (no files of a run named, files named for another project, a version that does not exist) shall be refused, never left out. Beside the text it shall give a name for the file, the last line of the report, whether it holds uncommitted changes, and the command that writes the same file where the server was started.

The report shall be of the files as they are when it is asked for, and of one state: when files of the project or of one it uses, or a history, change while it is made, it shall be made once more, and refused as busy when they change again. A project whose model cannot be read shall be refused, never reported as it was before.

No address of the server shall serve a report as a page: it is JSON, neither stored nor taken for another type, under the same checks as every other request. It shall be given for a project that may only be read too, hold up no other request, and stop when who asked is gone.

```xml tyr
<tyr-field name="key">SW-SRV-12</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```
