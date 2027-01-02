# Software requirements: the web UI

The browser front end (`tyr webui`, `crates/tyr-web`, ADR 0020).

```xml tyr
<tyr-item id="5ded177a-0d27-44d4-8ba6-7502ce45ff48" type="sw-req" status="implemented">
```

### Start the web UI

`tyr webui [ITEM]` shall serve the project and its externals on loopback (`--port`, else `webui.port` in tyr-config.yml, else a free port), print a one-time login address and open it in the browser (`webui.browser`, else `TYR_BROWSER`, `BROWSER`, the system's) unless `--no-open`, on the item when one is given; `--readonly` serves the browser and the assistant (`--mcp`) without any write (SW-CLI-33); `--write-externals`, only with `--mcp`, lets the agent change the external projects too (the web UI changes them without it, SW-WEB-40). It shall register itself (SW-WEB-32), so that a second `tyr webui` for the same project opens the running server with a new login address instead of starting another, saying `(read-only)` where that one is, and remove its registration when stopped with Ctrl+C or, on Unix, SIGTERM. Where the running server does not serve as the flags of the second ask (`--readonly`, `--mcp`, `--mcp-readonly`, `--mcp-files`, `--write-externals`, `--port`, `--host`, `--allowed-host`), or is of an older tyr that does not say, the second shall be refused with exit status 2, naming the address, each difference (`it changes files`) and the flags to start again with, those of the running one among them (its `--readonly` kept unless a flag asks for a write, which is said), and open nothing; a flag not given and the port of tyr-config.yml ask for nothing. A runtime directory (`TYR_RUNTIME_DIR`) that others can write shall be refused with the `chmod 700` command that makes it private. A build without the browser app shall serve a page that says how to build it. The app's files shall be checked again on each use (an unchanged one answering 304 by its ETag), so that after an upgrade a browser never runs code of two versions. The app's text files and wasm shall be sent gzipped to a browser that accepts gzip and uncompressed to a client that does not; fonts and images never compressed.

```xml tyr
<tyr-field name="key">SW-WEB-1</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="794bcaef-dc60-4495-aa11-1a26044c7173" type="sw-req" status="implemented">
```

### Read the project in the browser

The web UI shall show the served project as the TUI does, from the same operations: a navigator with the tree by trace (in the TUI's order: roots by the model's order of types, then children by link type, each in file order) or by files, a filter that takes text or a query as in `tyr list` (told apart as in Search, so that brackets, a dot or `&` make no query of words, but a comparison without spaces such as `risk>3` is one), and ready-made filters for the items with a problem (**Problems**) and the items changed by an agent or on disk since the user looked (**New since you looked**, not the TUI's **Changed since …**, which is since a version), each with the number of items it keeps, as the TUI's (toggles at the filter box's right end; a set of items, not a query, shown in the box with its count and let go with its × or Esc), and the marks ✗ (an error, or a missing link the model requires) and ! (a warning, or a missing link it only wants); an inspector with what `tyr show` gives (fields, ← Upstream and Downstream → with (suspect) and (unreviewed), references); and the perspectives Browse, Document, Search, Check (with Coverage; its problems grouped as errors, gaps and warnings, a missing link being a gap whatever its severity, as the TUI counts it, the links that lead nowhere (SW-CHECK-42) after the gaps as **Broken links**, one outside items leading to its line in its document, then the known gaps (SW-CHECK-41) and what only the strict check finds (SW-CHECK-34); above them what a write cut off left (SW-PLAT-10)), Review, Impact and Log, the last three with the word diff of the change (Impact's changed items grouped as in the TUI: modified, added, removed, reviewed, each modified one with what changed in it; the affected ones marked as suspect, unreviewed or reviewed since, with how many more changed themselves, those of other projects named with their project), Review only with a `review: true` link type and Impact and Log only with `vcs:`, saying why when absent. Review's list shall be grouped as the TUI's (SW-TUI-31): the suspect links under the item that changed, the unreviewed last. Document, chosen again with no item selected, shall open the document it showed last. Esc in Search's box shall empty it, its matches and the address together, and again leave it. Every view shall have its own address, Impact's with the version it compares with (`base=`), so that the browser's back and forward and bookmarks work, and opened by it shall show what it shows when one goes there in the app, whichever is read first, the view or the project's items: what is drawn from the items (references, autolinks, the addresses of links, what may be done with an item) shall follow them when they come, and a reference shall be shown as missing only once the items are read and lack it, before that neither as missing nor as found; Ctrl+K or / (**Go to…** in the top bar) shall find any item, document by its path, or command to go to, and 1–8 (Browse, Document, Search, Check, Review, Impact, Log, Model), ↑ ↓, y, Y, f, a, r and ? work as in the TUI (in Search, ↑ ↓ move through the matches and f goes to the search box; in Log, Impact and Review, ↑ ↓ and j k choose the next row of the list or the one before, as a click on the row does, also with the tree closed). A project of thousands of items shall stay responsive: the tree shall build only the rows in view, so that a change on disk shows within a second for 6000 items.

```xml tyr
<tyr-field name="key">SW-WEB-2</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3133a565-3715-4c43-a89f-cb0713e577e3" type="sw-req" status="implemented">
```

### Follow changes live

The web UI shall follow the project over the server's event stream: a change by an agent (MCP), on disk or in another window shall update every view without reloading the page (a model change also the perspectives it turns on or off: Review with a `review: true` link type, Impact and Log with `vcs:`), one in a project used here also the documents that may show its items and the definitions taken from it. A change by an agent or on disk shall show a notice saying who changed which items, in the words of the activity (SW-TUI-40) and once the items added are read, so that they are named, and mark them ● until the user looks at them; an item removed, by anyone, loses its mark, as do another project's items when the user switches projects. The item pane shall also follow the focused item's move to another document and a change of its document's title or fields. An activity list (A, as in the terminal UI, or a) shall keep the last 100 changes since the page opened with their source and how long ago (now, N s, N min, N h, N d, as in the terminal UI), a change by an agent or on disk shown as new (bold, ●) until the user opens its row, looks at its items or marks all seen; a change shall make one row, in the project it changed, however many projects use that one: an event with no items and no files shall make no row and mark nothing, but when it made the check of the project shown worse, a notice shall say how many more (and then how many fewer) errors, gaps and warnings check finds and which project changed; a row of another project than the one shown shall name that project and its files, and open the first item it changed there, if any, by its key; Clear shall empty the list and keep the items' marks. A dropped connection shall be shown as Offline and, once back, the project, its model and its history read again, also when the server was started again meanwhile: nothing from before shall stay in a view, and an open editor or form shall keep what is typed. When the server started again does not know the window's session, a banner over every perspective shall say that what is shown is old and to open the address `tyr webui` printed, after which the page goes on. While the model of the project shown can't be read (left invalid on disk), or its folder or model file is gone (SW-ARCH-13), for 2 s, that banner shall say so with the error, from before when what is shown is, and, where there is a model to repair, **Open the model**, and go by itself once it can be read; the check chip shall then say **Check is old** at once, and Check shall not say there are no problems; the project selector shall mark such a project.

```xml tyr
<tyr-field name="key">SW-WEB-3</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31a3708f-56db-43ba-a54a-816b9f210fea" type="sw-req" status="implemented">
```

### Render Markdown safely

The web UI shall render items and documents from Markdown (headings, paragraphs, lists, quotes and alerts, code, tables, footnotes; every heading level, 1–6, in the serif and never smaller than the text around it, the same in the rich editor) with tyr's own renderer, reading lists as CommonMark does (a change of bullet character or number delimiter starts a new list, a numbered list keeps its first number, and a list indented under an item nests in it), escaping all text taken from files so that no markup or script in a file reaches the page; a `<tyr-ref>` or a link whose text starts with a key shall become a link to the item, and `<tyr-list>`, `<tyr-query>` and `<tyr-table>` shall be drawn as framed blocks naming their query, a query that fails with the reason below its rows or in their place. A web or mail address, bare or in angle brackets, a link's address with its own parentheses and what is a formula or a footnote shall be read by the core's rules, one for both UIs (SW-TUI-22, SW-TUI-23, SW-TUI-24); no link shall stand in another link's or a reference's text, in code or in a formula, and only `https`, `http` and `mailto` addresses and the project's own items and documents be led to. A backslash at a line's end shall break the line, and so shall two spaces in a document's prose (an item's text is read without them). Where a text is read, not in the text editor or a diff, a code block shall show its language and title above it, a footnote's number shall lead to its note, listed at the text's end by number, and the note back; in a document that can be edited the notes shall stay where they are written, numbered alike. An alert shall show its kind by its label, by an icon before it that is hidden from screen readers and by a colour of its own, the terminal UI's for each of the five kinds (SW-TUI-21), and a title after the label (`Warning: Safety review`), its text in the colour of the text around it. A message of tyr's (an error, a notice, a problem) shall show what stands between two backticks, such as a command, as code, all of it escaped and no other Markdown read. As a second line of defence, every page shall be served with a Content-Security-Policy that runs only the app's own script files (no inline script) and connects only to its own server, refuses to be framed by other sites, and with `Referrer-Policy: no-referrer`.

```xml tyr
<tyr-field name="key">SW-WEB-4</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31" type="sw-req" status="implemented">
```

### Edit items in the browser

Unless served read-only, the web UI shall edit items through the operations the CLI has: the fields and the title with a widget per field from the model (`set`; an empty one saying in words what it takes), the text as written in the file (`set --text`, Ctrl+Enter saves), in place where the item is shown in Browse, Document and Search, else in Browse, opened by Edit text at the top right of Browse's item (beside its first line, where it stays when that line wraps, above its title, text and fields), by Edit beside the item's text in Document and Search, by Edit text in the item pane, and by e on the focused item in every perspective, links of the types the model allows from the item's type, the target chosen among the items the link may reach, in this project or another one (SW-WEB-52; `link`, `unlink`; a link written in another project offers no remove; one that is there already is said to be), a new item after the item or downstream of it, linked (`create`; the new item is focused), in the one form a new item has (SW-WEB-49), with its key shown filled in with the next free one (SW-CREATE-4; empty: no key, where it is optional; a taken one refused there with the next offered and the form kept): after it, starting on its type and offering the places beside it and under its heading; downstream, starting on the likeliest type and offering the types and files in the core's order (SW-CREATE-14), asking for the file, which starts as the first of that order and may be a new one, with the link to the item chosen (no such type: the button says so), marking it obsolete, asked first only while active items link to it, naming them (the first five and how many more), or bringing it back (`obsolete`; the item pane's header then says obsolete), deleting it after a confirmation that says, in the same words as the terminal UI, what goes, the test function that stays without a test item, each target that no other item links so to, the places of the references, lists and tables that name it, which then dangle, the queries that then leave it out, and the release that holds it (SW-EDIT-33) (`delete`, forced once confirmed; one that cannot be deleted says why in place of the question; the focus then goes to the item before it in its file that is not obsolete, else the one after, else to none), marking a suspect link reviewed (`review`, R) and `check --fix`. A write elsewhere in the project shall leave a form open in the item pane as it is. Escape and Cancel shall leave a form in the same way: at once when nothing was typed in it, else by the second one, the first asking; an Escape of a list, a menu or a popup open in the form closes only that. What is only chosen, a link's or a move's, asks nothing. Ctrl+Enter shall save every form from wherever the keyboard is in it, an open list of choices taking it first, and the saving button's tooltip shall say so; Enter in a box of one line shall save a form that has no other place to write. When the form of the fields closes, or a question is answered with Keep or Escape, the keyboard shall go back to the button that opened it, so that no letter typed next runs as a shortcut. Each write shall be followed by a notice naming the item and the first line of what the check now finds about it (`findings`), with how many more, shown as a warning, not an error, when the check finds something.

```xml tyr
<tyr-field name="key">SW-WEB-5</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b83aaa98-f91c-4af6-bb1f-dcf77872eab5" type="sw-req" status="implemented">
```

### Never overwrite another writer's change

Every write of an item from the web UI shall carry the item's hash as read (`expected`), and so shall marking a link reviewed (its target's, and its own item as it was read), removing a list or table of a document or taking an item out of one (the hash of what is shown there), and turning an item back into text, so that a change made meanwhile by an agent, the command line or another window is refused instead of overwritten. A link added, alone or with a new item, shall name the hash its target had when it was chosen (SW-EDIT-6), kept with the draft; the first one shall stay however often the target is chosen or the write refused, and a draft of an earlier tyr, which has none, shall make a link that waits for a review. The notice after the write shall say which links wait and why, and that Review has them. These compare nothing: a document's fields (a document has no hash; the form follows its changes), what only adds to a document (a reference, list or table put into it, a new chapter, text or item beside a heading or item that is named), the removal of one link, which is named, **Fix what tyr can**, and the user's own pins. A document that a form writes into, for items or a chapter moved, a new item, a new chapter or a text, shall not be made anew when it is gone by the write, but the write be refused, saying so, with the form kept; a new file shall be made only where its path was given as one, and what another program made there meanwhile be written into only when the user asks again. What is typed shall be kept in the browser until it is saved or cancelled, in every form: an item's text and a Markdown field, its fields and title, a link being added, the text between a document's items, a new item, an item being split, a chapter's move, name or text, a change of many items, and the model's text. It shall come back when the item, the text or the Model is opened again, also after a reload, another document or another perspective, and be said to be from before; the button that opens an item's text or fields again shall say that it waits, in every perspective, and lines over Browse and Document shall name each text and the fields not saved ("Text of SW-7: not saved."), more than three as one line with their number that opens to them, each to go on with (Continue) or to drop after a second press, but not those open on the page nor a text of the document shown, which says so itself; of an item that is gone the text shall be copied instead; a draft nobody goes on with shall go after 30 days, and where the browser keeps nothing the user shall be told once. A form of an item's or a document's fields shall stay open, with the caret, while the item changes: a field not typed in shall follow, one both changed shall be shown with what it is now, **Keep mine** and **Use theirs**, and **Save** shall wait for that choice; Add link and Insert reference… shall stay open likewise. When the item is deleted meanwhile, an open form of it shall stay and say so. What is typed while a save is on its way shall stay, the form going on from the text saved. Each window shall keep what is typed in it: of two with the same form open, also one duplicated from the other, neither shall take, change or drop the other's text by typing, saving or cancelling, and each shall have its own back after a reload; that both have it open shall be said once. A form opened shall go on with the draft typed in its window, else with one waiting from another or from before, which stays where it is until something is typed and then goes on here, without a second one left behind; of several for the same text, fields or split each shall have its line ("Another text of SW-7: not saved."), and another link being added or text of the model shall be offered when this window's own is saved or cancelled. A draft shall be offered for its own item, field, document and project alone. While an item's text is edited and the item changes, the editor shall follow the change if nothing was typed; take it in silently if it left the edited text as it was; merge it into the typed text by lines when the two changed different lines, saying so with how many lines of theirs it took, but not where lines repeat so that it is not sure which of them was changed; and else show who changed it with Compare (both texts side by side), Keep mine (save over theirs, saying how many of their changed lines it drops) and Use theirs, or, if it was deleted, keep the text for copying.

```xml tyr
<tyr-field name="key">SW-WEB-6</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0e77bf56-2dee-4c6f-9e77-08018d1bb815" type="sw-req" status="implemented">
```

### Point the user at places

`tyr point [ITEM] [--file PATH [--line N]] [--perspective NAME] [--targets JSON] [--message TEXT] [--project ID] [--status REQUEST] [--withdraw REQUEST]` and the MCP tool `tyr_point` with the same arguments shall ask every UI running for the project (the web UI and the terminal UI started with `tyr tui --mcp`, found by their registrations, SW-WEB-32) to point the user at up to 20 places in order, each with a note of at most 300 characters, with a Markdown message of at most 2000. The places are of the kinds item, document (a file and line), perspective, link (written in an item, to review; by its two ends, its type only where several join them), change (an item's diff since a base) and problems (in an item or a file), listed once in the core, from which come the MCP schema, `tyr point --help` and the label every UI shows; ITEM, `--file` and `--perspective` make one place before the listed ones. It shall refuse arguments that contradict each other (an item and a file, a line without a file, `--status` or `--withdraw` with places), an unknown kind (listing the kinds), an unknown item, perspective or file, a link the item does not have, a change without `vcs:`, more than 20 places and a request naming nothing, and say, when no UI runs, that the user should start it with `tyr webui`. The first UI that answers makes the request's id, and the others get the request under it. The answer shall give the request's id, how many windows are open in all (those that still answer: a window silent for a minute is no longer counted, nor is a page the browser keeps for going back to it) and in each UI, name the UIs with a window open ("the web UI (1 window) and the terminal UI", or that no window is open), and say not to wait. The same places from the same sender replace its open request. `--status` shall say, without waiting and from what every UI knows of it (the strongest answer: done, dismissed, later, open; withdrawn if any UI says so, stale only if all do; a place seen in any UI is seen; the windows summed), whether the request is open, kept for later, dismissed, done, withdrawn or stale, in how many windows it was shown (none: the user cannot have seen it), when it was answered and which places were seen or changed since; `--withdraw` takes an open request back from every UI. The server keeps the last 50 requests in memory and sends the open ones to a window that opens later; a place whose item changed since is marked so, a link reviewed elsewhere or removed is settled, and a request whose places are all settled before the user saw any becomes stale (and open again should one come back).

```xml tyr
<tyr-field name="key">SW-WEB-7</tyr-field>
<tyr-link type="refines" target="df1875e7-2c9c-4833-bf15-49a1c3ba35a0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8b504b1a-1af5-4b8f-b9cc-f5356bed3e1d" type="sw-req" status="implemented">
```

### Every serving UI registers itself

Each process serving a UI of a project (`tyr webui`, `tyr tui --mcp`) shall write a registration of its own in the private runtime directory (`ui-<project>-<pid>-<port>.json`: which UI, the address and the host it is reached by, its token; its port only when it is reached on 127.0.0.1, where an older tyr looks), readable by the user only, and remove it when it stops. `tyr webui` shall open a web UI found there instead of starting another, and `tyr point` shall ask the UIs found there. A registration shall also name the server's instance. A reader shall remove a registration whose process no longer runs, whose port refuses the connection, answers its token with 401 or answers as another program (without the registered instance: a UI that was killed and its port taken), and keep one that does not answer in time; it shall send the token only after the port answered with the registered instance, and take an answer only when it carries that instance. A place seen and an answer given in one UI shall be passed on to every other registered UI, marked as relayed so that it is not passed on again, naming the request also by the ids the others know it by.

```xml tyr
<tyr-field name="key">SW-WEB-32</tyr-field>
<tyr-link type="refines" target="df1875e7-2c9c-4833-bf15-49a1c3ba35a0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a0f4f068-acc1-4971-9247-dcebd3d1561e" type="sw-req" status="implemented">
```

### Write references, lists and tables from a builder

Unless served read-only, the web UI shall offer a builder that writes, into an item or into a Markdown document's text outside items, a reference, a list or a table with one `ref` call: the items chosen by key, or a query (CEL, as `tyr list -q` takes it, its example naming the first item type of the project asked) whose items it finds shown while it is typed, with the project whose items it asks for where the model lists others (this one, unless every query there asks one other project already), the order, the limit, the columns and whether the title is shown, and, in a document, the heading whose section a new list or table ends (else the document's end), equal headings told apart by their line. In the Document perspective it shall offer to remove a table whole and a list found by a query whole (after a second click that names how many written references go with it), and to take an item named in a list, or a table's row a reference names, out of it alone (`ref` with `remove`). What it finds shall be shown of the project chosen only, and a mistake in it by the first line of its message. The builder shall show the `tyr ref` command that writes the same, and say what is missing instead of writing. Opened from the text editor, it shall insert the list or table at the caret instead (Insert), showing the Markdown it inserts and that `tyr check --fix` fills it when the text is saved (no rows where `write_results` is false), and refusing a column that is no field of the projects asked (SW-TREF-28) nor one `tyr list --select` names, or a query that fails, before anything is inserted.

```xml tyr
<tyr-field name="key">SW-WEB-8</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="48a3b6d2-41ca-4520-9ff0-8249d2aefea5" type="sw-req" status="implemented">
```

### Edit a document's text between items

Unless served read-only, the Document perspective of a Markdown file shall edit the text between items in place (`edit_doc` with the text as read replaced, Ctrl+Enter saves, Escape and Cancel leave it as SW-WEB-5 has it), so that a change made meanwhile is refused instead of overwritten: as rich text besides Markdown, as an item's text is edited (SW-WEB-10, the same choice), its toolbar offering headings of levels 1 to 4 (the level at the caret shown pressed) where an item's offers one. Blocks left alone shall keep their bytes and the file its line ends, CRLF too. A text typed and not saved (SW-WEB-6) shall be offered where it was typed, **Edit (unsaved)**, found by the text it started from wherever that stands now; when that was changed meanwhile, both shall be shown to choose from. Where that text is gone the draft shall be offered to copy, never to be written over another text.

```xml tyr
<tyr-field name="key">SW-WEB-9</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9c81582d-9ad6-49a8-a8b2-9796a012f478" type="sw-req" status="implemented">
```

### Edit text as rich text

Unless served read-only, the web UI's text editor shall offer an item's text and a document's prose as rich text besides Markdown (the choice kept in the browser; Markdown alone for text with CR line ends): paragraphs, headings, lists (nested too) and quotes edited as they look, with bold, italic, code and links, `/` for a block menu, a toolbar with these blocks too, whose Code block turns the paragraphs or headings at the caret or selection into one code block of their text as shown (a link or reference as its label; in a list, a quote or another block adding an empty one after it), the caret then at the end of its opening fence for a language, Ctrl+K or `@` to insert a reference to an item of the project or of one the model lists, whose id stands after its title (found by key and title in any case, saying so when none matches, how many more match and which listed projects are not available; Enter taking the best match of what is typed; Ctrl+K on selected text searching for it; with nothing typed, items with keys first), and `# ` to `#### `, `- `, `1. `, `> ` at the start of a line making that block, whatever the line holds after it, and ```` ``` ```` alone in a top-level paragraph, then Enter or a space, making a code block, text typed after the fence its language. `**x**` and `` `x` `` shall become bold and code when their closing mark is typed, also with a dead key, and what is typed next shall have no mark: not inside code or a link, nor for marks beside a space or inside a word (`2 * 3 * 4`), nor while a character is being composed; Ctrl+Z shall bring back what was typed. A tyr tag typed as text shall stay text, written `&lt;tyr-`, which the views draw as `<`. In a list, Tab shall nest the item in the one above, and Shift+Tab, Enter on an empty item and Backspace at an item's start shall move it out a level, at the top level ending the list with a paragraph; elsewhere Tab moves the focus. A quote shall hold paragraphs: Enter starts another, on an empty one it leaves the quote, and Quote pressed in a quote takes its paragraphs out. Shift+Enter shall break the line in a paragraph, a quote or a list item, kept as a backslash at the line's end; the views shall draw such a break. A paragraph, heading or list item selected whole with the place after it, as a triple click selects it, shall be changed alone, whatever changes it (typing, a dead key, Backspace, Delete, Enter, cutting, pasting, a button of the toolbar): the block after it stays as it is. Ctrl+Z shall take back each change made in the editor, whichever key, button, menu or rule made it (typing without a pause in one block at once), the caret where it was, and Ctrl+Shift+Z and Ctrl+Y bring it back; a text taken from elsewhere (Use theirs, a merge) starts anew. What is pasted shall become Markdown before it is put in, so that the editor shows what will be written: HTML by its headings, paragraphs, lists, quotes, code, links and marks, a table (HTML, or lines with the same number of tabs) as a Markdown table, other text as the Markdown it is; one paragraph goes into the line, several blocks into the text at the caret, and in a list lines, paragraphs and items become items, what cannot be an item going after the list. A cell over several rows or columns shall keep the others in their columns. An image or other text left out, and struck-out text made plain, shall be said. HTML dropped from elsewhere is taken as pasted. A text the rich text would not keep (a word added to one of its paragraphs or items would change how the rest reads, or drawn and read back it is not the same) shall open as Markdown, with the reason and the line shown and the kept choice unchanged; and when a change leaves a word that is shown out of what is written, the editor shall go over to Markdown at once, the caret where it was, and say near which word. An edited list shall keep its items' markers as written (number, bullet, the spaces after it, what it is indented by) and its blank lines: a word changed in an item changes that item's lines alone; where an item is added, taken out or nested, the numbers after it shall go on in order, or be alike where all were (`1. 1. 1.`), a list keep the number it starts at, a new item be written as those beside it, and what is written read as the items shown, each at its depth. A block made above or between others (Enter at a block's start, the new line made a heading, say) is written as a block of its own, a blank line from the block after it. What it cannot show as written (tables, code blocks, HTML, footnotes, tyr tags other than references, a list with an item of several paragraphs) shall stay as it is, shown as a block whose Markdown can be edited, and a block left unchanged shall keep its bytes; an edited paragraph, quote or list shall keep the line breaks and the spaces between words that stayed (two after a full stop), wrapping only a line grown past the width the text was wrapped at, and the backslashes the user wrote before the characters that stayed. A formula (`$…$`, ``$`…`$``, `$$…$$` in a line; no letter, digit or `$` beside it, no space inside a single `$`, so that `$5 or $10` and `$HOME/bin:$PATH` are text) and a `\$` shall keep their bytes whatever is edited around them: each shown in the style of code as one piece, not edited inside, deleted and moved as a whole, with text typed right before and after it, and End, Enter, Backspace and Delete beside it (or beside a reference) doing what they do in text; a formula typed as text shall be written as typed, and a `$$` block be a block of source. The references it inserts shall get their text after the save (`assign_ids` on that file). `/`'s List of items… and Table of items… shall put a list or table, by the builder's choices, where the caret is, also in text not saved yet, shown there as a block saying that `tyr check --fix` fills it when the text is saved; its references and rows shall be written after the save by the same `assign_ids`. When the item changed meanwhile, the editor shall show word by word what each side changed from the text both started from. No key of the editor shall need AltGr on a Nordic keyboard, except `@`, which Ctrl+K stands in for, and the typed fence, which the toolbar's Code block stands in for.

```xml tyr
<tyr-field name="key">SW-WEB-10</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3fe418d2-e53a-45b8-bd80-f78464408c56" type="sw-req" status="implemented">
```

### Show and edit the model

The web UI shall show the model in a perspective of its own (Model, key 8) in two views, each with its own address: a Summary (SW-WEB-43), the default, and the Source (`?view=source`), switched by **Summary | Source** or `v`. The Summary shall show each item type as a card: its number of items as a link to Search ("no items yet" when there are none), the files and paths its items are written in, its key pattern, the links it makes and receives with whether they are required or wanted, its template and wording rules, and its fields with their values (enum values, a pattern, a derive template, a number's range) and marks (required, unique, shown, several, not in review fingerprints, derived, autolinks); then each link type with its direction, source and target types, coverage, review and number of links; the external projects with their path, items, links from here and whether they are read-only or unavailable; the documents' fields, the autolinks and the layouts. The Source shows tyr-model.yaml as written, its lines numbered, also while it is edited. Unless served read-only, **Edit** shall open the Source and edit the file as text with `edit_model`: **Check** validates without writing and shows the error with the lines of the file it is about (SW-MODEL-32), each a way there, also for a mistake that is valid YAML, **Save** writes only a valid model and is refused when the file changed since it was opened. Edit shall start from the file as it is on disk, and an edit not saved shall be kept (SW-WEB-6): opened again, Model shall show it in the Source, and a dot on the perspective's tab shall say so meanwhile. Escape and Cancel shall leave it as SW-WEB-5 has it. When the file changes while it is edited, both changes are kept or the user chooses (SW-WEB-71). A model left invalid on disk shall be shown as written in the Source and be repairable there; the Summary shall then show the error with those lines and a link to the Source. `tyr point --perspective model` shall open its Summary. The perspective shall scroll on its own, the page not at all (below 760 px, where the panes are stacked, the page scrolls).

```xml tyr
<tyr-field name="key">SW-WEB-11</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7db55cd7-720e-4f7a-b2b4-9b006a0bde18" type="sw-req" status="implemented">
```

### Read the model's traceability and coverage rules

The Model perspective's Summary shall open with a contents row that goes to each of its sections, then show the trace schema (SW-CHECK-23) as a matrix of the item types that write links (rows) and those they link to (columns), both in trace order, the most upstream first, another project's types named with the project; each cell shall name the link types allowed between the two, rules of one name merged, with whether a coverage rule makes the link required or wanted and whether it is reviewed, in words naming the other links that also meet the rule (`any_of`), and an empty cell shall read as no link; the link types allowed from or to any type shall be named under it, and the item types no rule names as not traced. It shall then show each coverage rule as a sentence, required or wanted, with how many of its items have the link out of how many and a bar, none written yet when there are none, and how many are not linked as a link to Search with the rule's query (SW-CHECK-23), which takes a link from an obsolete item as given, how many of these are known gaps, with the reasons (SW-CHECK-41), and what the rule's exceptions excuse, with their counts and reasons (SW-CHECK-28), as Check's coverage table also shows; a requirement that is `off` shall be named with its exceptions after the rules; without coverage rules it shall say that `tyr check` reports no missing links. Under the coverage rules it shall name the reviewed link types and the fields whose changes do not make a link suspect. Each item type, link rule, event type and event source written in this file shall lead to its own entry in the Source, its line marked (SW-MODEL-32), where Edit then starts; one taken from another project shall not.

```xml tyr
<tyr-field name="key">SW-WEB-43</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7ef9c381-2dec-4e25-8917-f25a2838e3d2" type="sw-req" status="implemented">
```

### Draw the model's trace schema as a diagram

The Model perspective's Summary shall draw the trace schema (SW-WEB-43) as a diagram: a box per item type with its number of items ("no items yet" for none) in layers, the most upstream at the top, another project's types in a dashed box captioned with the project, the types no rule names in a dimmed last row; one edge per pair of types naming its link types, solid in the accent when a coverage rule makes a link required, dashed in the warning colour when wanted, plain otherwise, marked when its links are reviewed, a link from a type to itself as a loop. Each box of this project shall lead to its item type's card and be reachable by Tab. The matrix shall be its text alternative, chosen with **Diagram | Matrix** (the Diagram at first in a window of 760 px or more, else the Matrix) and remembered in the browser; the diagram shall have a title and a description naming every edge in words. Lines shall cross as few others as the layout finds, pass no box and no other line's label, run through the layers they skip, and keep upstream types above the types that link to them, a cycle broken where few links turn; the links of one pair of types shall be one line, and lines into one type with the same names and look shall join under it with one label. A line under the pointer, or the lines of a focused box, shall be shown stronger and the rest fainter, and a tap shall do so on a touch screen; each box shall name its lines for a screen reader.

```xml tyr
<tyr-field name="key">SW-WEB-44</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="357ce465-e96d-44fd-a180-384d08801101" type="sw-req" status="implemented">
```

### The model's events in the Model perspective

The model's event types and sources (SW-EVT-2) shall stand in the Model perspective, in the words of `tyr model`. The Summary shall have a section for each, after the link types and in the contents row: each event type with its label, the types it targets, the sources it comes from, its outcome, the types its results count for and by which links, what is out of scope of a run with the reasons, and its fields; each event source with its default event, the field that holds the commit, the runs a result is expected in, and its fields. The diagram (SW-WEB-44) shall have a rounded box per event type in a row of its own at the bottom, with the links its results follow under its label (`through verifies`), or what its events do where they follow none, and no number, joined by thin dotted lines without a label to each type it is about, another project's in its dashed box; the box shall lead to its section, and its tooltip and its name for a screen reader shall say what it judges and what it counts for. Pointing at the box or focusing it shall also light the links its results follow and the types those lead to. A line of an event type shall cross no box and no label. An event type without an outcome shall say that it annotates, not that it judges. Under the matrix a table shall say the same: what each event type judges, what it counts for and which sources it comes from. All of it is the rule and no result: it shall show no counts of results and no colour of a verdict, and the legend shall say so. A model without event types and sources shall show nothing of it.

```xml tyr
<tyr-field name="key">SW-WEB-70</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7e9e35f-4f97-4b39-9ea1-54efe54e0585" type="sw-req" status="implemented">
```

### Keep both changes of the model

When the model file changes while it is edited in the web UI, the change shall be taken in at once and said: into a text nothing was typed in as it is; into a typed text by merging it by lines, as an item's text is (SW-WEB-6), where both changed different lines that do not touch. The notice shall say how many of their lines were taken and that Save writes both; the caret, the selection and the lines in sight shall stay at the same text. Where both changed the same or neighbouring lines, or where the text the typing started from is not known, nothing typed shall change and **Save** shall wait until the user chose **Keep mine**, which shall say how many of their lines it drops, or **Use theirs**. After Keep mine the editor shall say, until the text is saved or dropped, that saving undoes their change, and of how many lines.

**Compare** shall show, for the choice, after a merge and after Keep mine, the lines each side changed with the lines around them and the changed words marked; where the start is not known, mine compared with theirs.

A save refused because the file changed shall do the same and write nothing by itself: the user saves again. A merged text is a text like any other: Save writes it only when the whole of it is a valid model.

A text kept from before (SW-WEB-6) shall know what it started from, what was merged into it and what saving it undoes. The lines nobody changed shall keep their bytes: line ends, a byte order mark, comments, and whether the last line has an end.

```xml tyr
<tyr-field name="key">SW-WEB-71</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5" type="sw-req" status="implemented">
```

### Use the web UI by keyboard and screen reader

Every control of the web UI shall have an accessible name, and the keys of the help shall reach every perspective and item: a skip link to the perspective, the focused tree row reachable by Tab with its level and whether it is open, the search and the editor's pickers as comboboxes announcing the chosen option, and the search, the help, the activity and the find bar giving the keyboard back where it was, in a text at its caret, when they close without a choice; what is chosen in the search has it. Taking an entry of a list the browser offers under an input shall leave the keys working. A form the user opens (an item's text, its fields, a link, a new item, the query builder, the model's text) shall take the keyboard: an item's text at its start, below the title, a new item at its title, another form at its first field; so shall the text again after a switch between Rich text and Markdown, and after Keep mine or Use theirs. The form shall have the keyboard before the next key is heard after it is drawn, so that no letter typed into an opening form or list of choices is lost. One drawn again for another reason, such as the model changed on disk, shall leave the keyboard where it is, at the same letter: in the same control, also under another name; where that is gone, in the field that took its place; at the text's end where its place in the text is gone; never in another control for what is typed on. When anything the user opened closes, is saved or is drawn again, the keyboard shall be on, in this order: what the user has gone on to; the control that opened it, if it is shown; the item or chapter it was about; the perspective. While the keyboard is in a form, on its buttons too, a letter shall run no shortcut. While a form is open and was the last thing used, a key pressed on the bare page (its heading clicked, a control drawn again) shall go to it, at the caret of the text last written in, but Tab, the paging and function keys and every Ctrl key except Ctrl+Enter; a press of the mouse outside every form, Go to and another place shown end that. A word typed on the page shall run no command: a letter within 200 ms of another, different letter is dropped, and what follows at that pace, which is said once; `e` and `R` wait 150 ms for a next letter and then act only on the item or the link that was shown when they were pressed, once if pressed again meanwhile; `j`, `k`, digits, arrows, the same key again, a held key and those with Ctrl, Alt or Meta are never held back. The window's title shall name the item or file, the perspective and the project. Text shall have a contrast of at least 4.5:1 against its background, and the edges of inputs and buttons at least 3:1, in the light and the dark theme.

```xml tyr
<tyr-field name="key">SW-WEB-12</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3d5bc707-93fa-47c1-97ad-f61df4b60144" type="sw-req" status="implemented">
```

### Enter in Go to runs the choice only

Enter in Go to shall run the chosen row and nothing else: the control that had the focus before Go to opened, and gets it back, shall not be pressed by the same key.

```xml tyr
<tyr-field name="key">SW-WEB-51</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7d348254-1b51-4055-bcef-460d2086f97b" type="sw-req" status="implemented">
```

### Look and work as one consistent app

The web UI shall use one icon set (Lucide, shipped with tyr) beside or instead of text, every icon-only control named by an aria-label and a tooltip, and the fonts of its design (IBM Plex Sans and Mono, Source Serif 4) served by tyr itself. Its own icon (tyr's mark, the rune ᛏ drawn as a parent item and three items refining it) shall show in the browser's tab on every page tyr serves, also before signing in and in a build without the app, and beside the name in the top bar. A row or card that stands for an item (in the tree, the document, the inspector's links, the check, coverage, impact and the activity) shall select it when clicked anywhere, except on its own controls and after selecting text; a file row opens its document. Rows meant as one line shall stay one line and cut long text with an ellipsis, the full text in a tooltip. A web link field shall show as its title, opening its address. Removing a link shall ask first. In the Document perspective the margin shall be as wide as the widest of the document's left values, the key by default (within a limit, cutting longer ones), the same for every item, so that nothing in it overlaps the item. The help shall show each alternative key or combination as a key of its own, the words between them as muted text and a row's context (such as Tree:) as a label above its keys, its key column only as wide as the keys need (at most 11em) and wrapping between keys, never inside one, the key above its text under 760 px.

```xml tyr
<tyr-field name="key">SW-WEB-13</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="11e7a6f3-13a7-4b65-bba1-164bbacd179c" type="sw-req" status="implemented">
```

### Resize the panes

The web UI shall let the user set the width of the tree, the item pane and the Document perspective's outline by dragging the pane's edge, or with ← and → on it (a separator with its value, as screen readers know it), a double-click or Home giving the default width back. Each width shall stay within its bounds and leave the perspective the room it needs (SW-WEB-17), and shall be kept for the next visit in that browser. The border between the list and the diff beside it in the Log (its commits), Impact (its changes) and Review (its links, beside the two cards) shall be dragged likewise, or moved with ← and →, to share the width between them: the list from 20 % to 70 % of it (40 % at first) and never narrower than 300 px, a row of Impact's list going on in a second line where its title would have no room, each perspective's share kept on its own for the next visit; a double-click or Home sets it back. The list and what is beside it shall each scroll on its own, the perspective not at all (below 760 px, where they are stacked, the page scrolls, and only Review's list still scrolls on its own, so that the cards stay near): choosing another row shall show its diff from the top and keep the list where it is, and a click in either part, or Tab to it, lets Page Up, Page Down, Home and End scroll that part; the switches above a diff shall stay in view as it scrolls.

```xml tyr
<tyr-field name="key">SW-WEB-14</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1272fa10-0145-45ed-927c-01ffd8ca78a4" type="sw-req" status="implemented">
```

### Go through an agent's request

Each open window of the web UI shall show a request to point the user at places as a card: who asks and how long ago in the activity's words (now, N s, N min, N h, N d), the message rendered as Markdown, and the places in order, each with its kind, its label, its note, what happened to it since ("changed since", "already reviewed", "no longer there") and a tick once seen. A click on a place goes there; **Start**, **Next** (the first place not seen) or **Go there** (a single place), **Done**, **Later** (kept behind the header's ⚑ count, named in words, one in the singular: "1 request from an agent"; a click on it lists every request kept, answered and stale ones too) and **Dismiss** answer it. While the user goes through a request its card folds to a bar with how many places are seen, **Next**, **Done** and **Show**. A place seen and each answer shall go to the server and to every other window. Going to a place shows: an item in Browse or Document, a file at its line in Document, a perspective, a link chosen in Review with its diff and **Mark reviewed** at hand (one that waits for review no more: its item in Browse, saying that it no longer waits or is no longer there, never another link in Review), an item's changes chosen in Impact since the given base, and the problems of an item or file in Check behind a filter chip that removes the filter; without a reviewed link type or without `vcs:` it shows the item in Browse and says why. An item of another project served here, its changes and its problems open in that project. Nothing moves without the user's click.

```xml tyr
<tyr-field name="key">SW-WEB-15</tyr-field>
<tyr-link type="refines" target="df1875e7-2c9c-4833-bf15-49a1c3ba35a0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b610156-48e7-4330-97e2-b59112328280" type="sw-req" status="implemented">
```

### Find in an item or a document

Ctrl+F (or the palette's "Find in this item or document") shall open a find bar over the view in Browse and Document; elsewhere, and a second time while the bar has focus, Ctrl+F is the browser's own find. Typing shall mark every match of the text, ignoring case, in what the view shows as it shows it: in Browse the item's fields, title and text, in Document the items, their titles and the text between them, a match spanning bold or a link within one paragraph, but not what the view hides ("Items only") nor its buttons. The bar shall name what is searched and say "k of n" or "No matches"; the view scrolls to the first match below where the reader is, Enter goes to the next match and Shift+Enter to the previous (wrapping around), the current match standing out, and Esc closes the bar and its marks. The marks shall follow the view when it changes (a revision, Items only), and change nothing in the page.

```xml tyr
<tyr-field name="key">SW-WEB-16</tyr-field>
<tyr-link type="refines" target="0d77b594-c5ba-4935-8d0d-80121334d26e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9e392d94-7d34-4330-a2ee-efde650d912e" type="sw-req" status="implemented">
```

### Close the panes

The web UI shall let the user close and open the tree, the item pane and the Document perspective's outline with `t`, `i` and `o`, a button in the pane's header and the palette; a closed pane shall be a narrow rail with its name that opens it. The choice shall be kept for the next visit in that browser, the tree's in Review, Search, Impact and Log each apart from the other perspectives', these starting with the tree closed, as the TUI shows there only the list and what it changed; Model shall keep its own choice of both the tree and the item pane, both closed at first, as it needs the width and uses neither. A window too narrow to give the perspective room shall close panes on its own, the item pane first, then the tree, then the outline, without keeping that, and open them again when it widens; in Review and Impact the item pane shall leave twice the room, for the list and what is compared beside it; a pane opened from its rail then opens as a drawer over the perspective, closed by Esc or a click outside it. The keyboard shall go from a pane that closes to its rail, and back into the pane when it opens again; a pane with a field being typed in shall stay, as a drawer, when the window narrows. The key that goes to the tree's filter shall show a closed tree as a drawer, without keeping that. A window narrower than 760 px (a phone) shall show the panes one above the other, each no wider than the window, the tree closed to its rail unless the user chose to have it open.

```xml tyr
<tyr-field name="key">SW-WEB-17</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d826fd83-c647-4e0b-99dd-97a1f7065882" type="sw-req" status="implemented">
```

### Review a link with both items in view

The web UI's Review perspective shall show, beside the list of links to review, the chosen link's item and its target one above the other, as the TUI does: a card with the item as Browse shows it, for a test in a source file with the code below its comment and where the rest of it is, and a card with the target in the parts of SW-CHECK-32: its word diff since the link was reviewed, naming the version reviewed, then what did not change and the other links to it, each leading to the item it is written in, with **No… (x)** and **Mark reviewed (R)** at hand, both whole at every width, beside the question whether the link holds; once marked, the next link below it in the list, or the first row when it was last, shall be chosen as soon as the write answers, before the links are read again, as in the TUI; after the last one no pair and no button is left, and `R` does nothing. Each row of the list shall name the item the link is written in by its key, else its short id, and its title, an unreviewed one its target too, and the link's type; of more than one link, the list's lower edge shall say which one is chosen (`412 of 1000`). A link shall stay the one chosen when what is read of it changes. What stands beside the change shall be read at once with the target's hash, again with every change of the project. It shall be marked only for the target as it was read before its change was shown (`expected`): when the target changed since, nothing shall be written, a message say so in the TUI's words, and what changed be read again; likewise when the text or a field that counts of the link's own item changed since it was read with the target (`expected_item`); when another writer changes one of the two while the link is shown and the new text is drawn, the first `R` or click after it shall write nothing and say the same, naming the target before the item, and the next one shall mark the link, while a write of this window itself asks nothing; an answer read for another state of the target shall not be shown as the one to mark. The border between the cards shall be dragged (or moved with ↑ ↓) to share the height between them, the item's card from 15 % to 85 % (40 % at first), kept by the browser; a double-click sets it back. However large the item's share, the target's card shall keep room for both answers and the start of what changed. Its heading shall say from the link's state whether the target was not reviewed yet or changed since the review, also for a target in another project, whose diff is read through its history. When the target's diff since the review has no change, its card shall say so over the target as it is now. When no change can be shown (a link never reviewed, a project without version control, a version reviewed that is not in the target's history, the reason for a target of another project outside any repository being no version control, as `review --list` says of its history), the card shall show the target as it is now under the reason, in the TUI's words, instead of an error. **No…** (`x`) shall open the answers of SW-CHECK-33 between the head and the body of the target's card, each given by a click or its letter, `Esc` closing them: the title's opens the form of the fields in the item pane, the text's its editor, the target's the target in Browse, in its own project for one of another; removing the link asks first, in the menu's place. The answers shall close when another link is chosen or the one shown is being marked, and none shall open meanwhile. The list and each card shall scroll on their own, so that the cards stay in view while the list scrolls. Below its intro (or its empty state) the list shall say, for each external project with links to this project's items waiting for review there, `N links from NAME wait for review there.` with a link **Review there →** to that project's Review with its first such link chosen, its title the command that lists them (SW-PROJ-9). In the item pane a link's `suspect` or `unreviewed` state shall go to the link's row in Review, in the project it is written in: this one for its own links, another served one for a link written there. In Check, a suspect-link or unreviewed-link warning shall offer **Review**, which opens Review at the warning's item (its button title naming 5, which does the same once the row is chosen), while a click elsewhere on the row still focuses the item.

```xml tyr
<tyr-field name="key">SW-WEB-18</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="341fe634-bb24-4a69-a1a4-34a2e44e5d09" type="sw-req" status="implemented">
```

### Links with the same small change in the browser

The web UI's Review shall show each group of links with the same small change (SW-CLI-26) as one row, with its change in words and the number of its links, above the links to judge one by one, each part under the heading `tyr review --list` gives it; without a group there shall be no such headings. The heading over the links to a target shall say what changed in it, where that is known. The list shall appear without waiting for the groups, saying that they are looked for (`looking for equal changes…`); until they are found, or when they cannot be, every link shall stand by itself, and what cannot be read be said. For a chosen group one card shall stand in place of the two of a link: the change in words, then every item it was made to, with the key it had, and under each the links to it. A click or a key shall open the group, its links standing below it as rows that name item and target, to be judged one by one as any link, and close it. A link the user chose shall stay chosen when its group is found, the group opened, so that an answer meant for the link never goes to the group; Review opened on one link, from another view or a request, shall open its group. An open group shall stay open while its links are marked. What is open, chosen and shown shall be kept while another perspective is looked at.

Going to the next row of a list of thousands of links shall take no longer than in a short one: only the rows in sight, and some on either side, shall be drawn.

```xml tyr
<tyr-field name="key">SW-WEB-62</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="52ec8eaa-4bcb-48d7-abab-1a6620db741e" type="sw-req" status="implemented">
```

### Mark a group in the browser

Marking a chosen group, by its button or the key that marks a link, shall ask first, in the core's words, naming the change, the number of links and of items and that nothing else changed. Only the button of that question shall mark them: the keyboard shall go to the question, not to the button, the key or the first button pressed again shall do nothing more, and the second click of a double click shall answer nothing. It shall mark the group that was shown, as `tyr review --group ID` does with what narrows the list (SW-CLI-27): when one of its links or targets changed since, nothing shall be written, a message say so in the core's words, and the list be read again; when the group changes while the question is open, the question shall close and say so. A group whose links are not all in the list shown, or while groups are looked for, shall answer nothing and say why. Once marked, its links shall leave the list at once and a message say what was marked and how many are left. When what was chosen is gone from the list by another's write, the first answer shall answer nothing for what is chosen in its place, and say so, also for a single link. **No…** (`x`) on a group shall offer to judge its links one by one, which opens it on the first, and to leave them suspect and go on, which writes nothing. In a read-only project groups shall be listed, and marking say why it cannot be done. The list shall say how many links were marked since the page opened.

```xml tyr
<tyr-field name="key">SW-WEB-63</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="40b61202-92bd-4e24-a37c-7c5177bd5f03" type="sw-req" status="implemented">
```

### Narrow the links to review in the browser

**Show only…** (`f`) in Review shall narrow its list to the links written in items of a type, in a folder or in a document, each offered with the number of its links where it leaves some out, or in the items a CEL query finds, and **Show all** (`F`) shall show all links again. The heading shall say how many of all links to review are shown and which (`42 of 1287 links to review, in tests/pump/`). The groups shall be those of the links shown, so that marking one marks no link left out, and after each change of the project the list shall hold the links found then. An empty narrowed list shall say how to show all. A query with a mistake shall stay in its field with what is wrong; one that a later model refuses shall be dropped, saying so. Review opened on a link that is left out shall show all links.

```xml tyr
<tyr-field name="key">SW-WEB-64</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d0eaa33-09e6-4148-9eb4-6c26a5956964" type="sw-req" status="implemented">
```

### Say why a read-only project is not written

Where a project is served read-only, the web UI shall say why instead of leaving a write control out: in Review's card, Read-only in the head where Mark reviewed (R) would be and, under it, the reason (for an external marked `readonly: true`, with the command that marks that link reviewed in its own directory); in the item pane's actions; and Read-only, the reason as its tooltip, in place of Browse's Edit text, Check's Fix what tyr can and the Model's Edit. `e`, and `R` in Review, shall show the reason in a notice instead of doing nothing; Review's intro shall then leave out (R). The reason shall be "Read-only: started with --readonly." for a server started with `--readonly`, and for an external the opened project's model marks `readonly: true` that the model marks it so, with the command in its own directory (`tyr -C DIR webui`; for a link in Review, `tyr -C DIR review ITEM --to TARGET`). The server's list of projects shall mark each project served read-only (`readonly`): every one with `--readonly`, and an external so marked, with its directory (`maintained_in`).

```xml tyr
<tyr-field name="key">SW-WEB-39</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde" type="sw-req" status="implemented">
```

### Edit an external project in the browser

Unless served read-only (`--readonly`, or an external the opened project's model marks `readonly: true`), the web UI shall edit an external project chosen in the top bar as it edits the opened one, with that project's model, lock and hashes, without `--write-externals`, which only lets the MCP endpoint write there too. The project selector shall mark an external with ↗, and " · read-only" only one the model marks so or no longer lists, and its tooltip shall say whose project the chosen one is and that changes are written to its files (or why it is read-only). A project that the opened one's model gains while the server runs shall be served from then on as one listed at its start, and one that was not available as soon as it is; every open window shall offer it in the selector without loading again. One whose `path` changes shall be served from the new place, and nothing written at the old one; one no longer listed shall stay in the selector, read-only, until the server ends. A window shall follow each of these, and a changed `readonly` or `name`, without loading again, and keep the text typed in an open form; the notice of the save shall say which project can be edited now, or no longer. A write in an external project shall name the project in its notice, after what it changed and before the findings, which include the opened project's links it made suspect or left pointing to an obsolete or deleted item. An item of another project shown in the opened project's item pane shall offer no write of its own, nor an Edit of one of its fields, but a link to it in its project ("KEY is in PROJECT: edit it there"), and a link written in another project no remove control. That shall hold whether or not the project shown can write to the other one, has a type and a field of the same names, or holds an item with the same id: an editor shall open only for an item of the project shown. Such an item shall keep its Edit on each of its Markdown fields.

```xml tyr
<tyr-field name="key">SW-WEB-40</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe" type="sw-req" status="implemented">
```

### Lay out and fit the top bar

The web UI's top bar shall hold the navigation at its left (the project, the perspectives and, apart from them, Go to) and the status and settings at its right end (the check chip, the agents' requests, Live or Offline with the activity, the theme and help), so that a status or count that comes or changes there never moves Go to or the tabs. It shall never cut a label: when what it holds is wider than the window gives it, first the words on what only the strict check finds shall go (SW-CHECK-34), then the search and the status chips shall show only their icons, then the perspective tabs (keeping their count, but for Check's beside known gaps, since the chip has it, name on hover and accessible name). It shall measure what it needs rather than give way at fixed window widths, and show the labels again only once they fit with a margin, so that they do not flicker at the edge. When that is not enough, by the same measure and with the same margin, and always in a window narrower than 760 px, the bar shall wrap onto further lines, the status and settings together (and, narrower than 760 px, the tabs among themselves), so that every control stays in view, none reaches past the window's edge, and the bar covers nothing below it. The check chip's name on hover shall give the counts in words, in the singular for one (`The check: 1 error, 1 gap, 2 warnings`), and after them the known gaps (`; 10 known gaps`), whose number the chip shall show in a bar of any width, and what only the strict check finds (`; 2 only with --strict`), if anything.

```xml tyr
<tyr-field name="key">SW-WEB-19</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="564fca5a-b875-4ae6-b964-78ac0527c9f2" type="sw-req" status="implemented">
```

### Read the log a page at a time

The web UI's Log shall read the history a page at a time, each page looking at a limited number of commits, as the TUI does. Entered with no row chosen, it shall choose the first: the uncommitted changes when there are any (to items or to the model), else the last commit, and show its diff, what changed in the model first. A commit of another project's own repository shall be compared in that project, as in the TUI; when that project is not served, the Log shall show what it knows of the commit and the command that compares it. Under the list, a button "Show older history" shall add the next page, and a note beside it say how far back the history was read and how many items the commits listed changed ("History read back to DATE · N changed items"), or "The beginning of the history." when it was read to its start. While a page is read the button shall say "Reading older history…". A change of files shall read only the uncommitted changes (a log of depth 0), and the history shall be read again only when it changes (a commit, a checkout). The pages read shall stay when the project's files or history change but the history starts with the same commits; an answer that arrives after the view was left, or after the pages were read again, shall be dropped.

```xml tyr
<tyr-field name="key">SW-WEB-20</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3d76b149-97b0-4937-88ef-cd7c5bf5799c" type="sw-req" status="implemented">
```

### The tree folded around the focus

The web UI's tree shall start folded, as the TUI's does, and unfold the path to the focused item wherever the focus moves (the tree, search, a link, a document, a point request), and also when the tree is laid out anew (by trace or by files, a filter started or cleared, obsolete items shown or hidden), scrolling it into view at once; nothing else shall scroll the tree, nor the browser move it to follow a row. A row clicked shall stay where it is: an item shown in several places shall be kept at the place clicked, not moved to its first, and ↑ ↓ shall step the tree from that row. By files the documents shall sit in their directories, as the TUI shows them (subdirectories first, then files, each by name), and a document opened shall unfold its directories and its file. A filter shall unfold what matches, except a group the user folded since the filter was started. Beside "Show obsolete", "Unfold all" shall unfold every group, and "Fold all" fold every group but the path to the focused item, showing there only the row that leads to it and a row "N more" for the others, which shows them again; by files every directory and document shall stay listed, folded, the focused item's file showing only its row and "N more". Unfolding the path to the focused item shall be temporary: when the focus moves on from outside the tree (search, a link, a document, a pin, a point request), the groups unfolded only for it shall fold again, unless the user unfolded them. A group the user folds shall stay folded until the user unfolds it, or the focus is revealed inside it as above; one the user unfolds shall stay unfolded until folded. An item shown under several parents shall be folded and unfolded in each place on its own, as in the TUI, so that unfolding a row moves nothing above it. With obsolete items hidden they shall not be in the tree, as in the TUI: an item whose upstream items are all obsolete shall be a root, its key's tooltip saying why. The tree shall be one tab stop, as Current and the TUI's tree: ↑ ↓ (j k) shall go to the next or previous row, an item row focusing its item, Home and End to the first and last, PgUp and PgDn a page on, → unfold a folded group or go to its first row, ← fold an unfolded one or go to the row above it, Enter focus the item, open the file or show the rows of "N more", and Space fold or unfold a group. Another project shown shall start folded.

```xml tyr
<tyr-field name="key">SW-WEB-21</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="01d3d017-7030-4914-92ed-b18fc00fa541" type="sw-req" status="implemented">
```

### Every item is in the trace tree

The web UI's tree by trace shall hold every item shown, by the terminal UI's rule: the items with nothing shown above them are its roots, then, for each circle of links that none of these reaches (two items that refine each other), its first item by the model's order of types and then in file order, the row's tooltip saying why it is a root. An item that only hangs below a circle shall not be a root, and a link from an item to itself shall not count, nor one into another project, whose item may have the id of one here. Two items with one id (`duplicate-id`) shall each be a row with its own key and title, links to the id leading to the earlier one's. This shall hold with obsolete items shown and hidden, and the focused item shall be unfolded to through the same roots. The tree shall unfold 13 levels; below an item of the last level with more below it, a row "More below: show its trace" shall say so and, chosen, focus that item and show its trace in Current (SW-WEB-38), and an item only further down, focused, shall be unfolded to that row.

```xml tyr
<tyr-field name="key">SW-WEB-59</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b92279e5-0e7c-40f3-87e4-993234475a0e" type="sw-req" status="implemented">
```

### The item pane follows the chosen row

In every list perspective of the web UI the item pane shall show the focused item, the one the address names. Choosing a row about one item shall focus that item: in Review the item being reviewed (the link's source), in Impact the changed or affected item, in Check the problem's item; a row about no item (a commit in the Log, a problem of a file, a changed document in Impact) shall leave the focus as it is, and a document's name in Impact and Log shall open it in Document, also in another project served. Entering Review or Impact, or moving the focus while in it, shall choose the focused item's row when it has one; otherwise a list with no row chosen shall choose its first row and focus its item. An address naming an item, by key, id or id prefix, shall choose that item's row whichever is read first, the list or the project's items; while the items are not read, no other row shall be chosen, unless their read failed. An item an agent pointed at that the list since the given base does not hold, once that list is read, shall not be waited for: the first row shall be chosen and a note above the list shall say so until the user chooses. A row chosen shall replace the browser's history entry rather than add one. Links to items (chips, references in text) shall carry the address they go to.

```xml tyr
<tyr-field name="key">SW-WEB-22</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c47dec7-15d8-4789-8108-12d9561ce6c3" type="sw-req" status="implemented">
```

### Go to a linked item of another project

A link to an item of another project shall go there in the web UI, in Browse's lanes as in the item pane: when that project is served, its card and its row shall be marked as in that project and open the item in Browse of that project; when the project is not available the card shall say "in PROJECT, not available", and for a target that does not exist "missing", and neither shall go anywhere. Browse shall take these links from what the item pane read, without asking the server again.

```xml tyr
<tyr-field name="key">SW-WEB-23</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e72c5cf6-4170-4602-a52a-011b97346c04" type="sw-req" status="implemented">
```

### Documents in the web UI

The tree by files and the list of documents shall show every document of the project, also one without items (a file row without items has nothing to fold), unless a filter is on. The Document view shall show the document's id and `tyr-layout` when its tag writes them and, when the model declares fields for documents, its fields with an Edit button that sets them through `set` (no title: it is the file's). The item pane shall name the item's document with the document's fields, when it has any. Go to shall also list every other Markdown file of the project (`doc` with `all`), opened in Document. A relative link of a document's prose to a Markdown file of the project shall open it in Document at the heading its `#anchor` names, the browser's Back coming back; one leaving the project, or to a file of another kind, shall stay inert with its address as the tip. A document's front matter shall be shown as written and dimmed, never as a rule and a heading, and an image as SW-WEB-72 says.

```xml tyr
<tyr-field name="key">SW-WEB-24</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5ed62838-ec45-43da-8ea4-27a9af1d722d" type="sw-req" status="implemented">
```

### The Document view by the layout

The web UI's Document perspective shall show each item as the TUI's does, by the layout chosen for the document (an item a list shows: the list's layout, if the model has it): the item's text with its own heading at its level, so that it lines up with the document's other headings, and no type unless the layout names `type`; the layout's left values in the margin (else the short id), its right values at the right edge of the first line, a status as its pill, and its before and after values as `name value` on a line above and below the text. The key in the margin shall name the item's type in its tooltip. It shall show a table (`<tyr-table>`) as its rows are now, as the TUI does: a heading per column, each row's key a link to its item, a reference to no item marked as broken, and a note when no item matches; Find (Ctrl+F) shall find text in its cells. The `doc` operation with `item_text` shall give each item these values by place, each with its name. Unless served read-only, the Document view shall offer the Edit buttons of its items, of the text between them and of its fields however the Document was reached, also when it is the first page loaded.

```xml tyr
<tyr-field name="key">SW-WEB-25</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8633f4ef-283a-49ea-aa8e-af513237c834" type="sw-req" status="implemented">
```

### Read the project small, follow changes by what they touched

The web UI shall read the project's items for its index with `list --select`, only what its tree, lists and cards show (id, key, type, title, file, lines, obsolete, hash, the links as `type ID`, and the status where the model has one: the field `status`, in any case, as the TUI marks it), and an item's text and fields with `show` when it is shown, kept by the item's hash; Review shall read its target's diff again only when the target's hash or file changed or after a commit, not for every change to the project (a target in another project, with every change). On a `changed` event that follows the revision it holds, it shall read again only the items of the files the event names, drop the removed ones and read the list of documents, and with them the check and the links to review; when a revision was missed (a reconnection), or such a read fails, it shall read the whole project. Reads shall not overlap: changes that come during a read are read together after it. On start it shall read the project once, the views at the revision the server's hello gave.

```xml tyr
<tyr-field name="key">SW-WEB-26</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3e4e7733-905e-47d0-85b7-97109207041d" type="sw-req" status="implemented">
```

### A document read once

The web UI shall keep the documents it read lately (eight) and show one again, after another perspective or document, without reading it again. It shall read a document again only when a change concerns it: the change names its file (also for the document's own fields, id or layout), or the document lists or tabulates items and the change touched items; and, while prose is edited or a reference is built, only when that ends.

```xml tyr
<tyr-field name="key">SW-WEB-27</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd" type="sw-req" status="implemented">
```

### The Search perspective

The web UI shall have a Search perspective, third after Browse and Document (key 3, Lucide `search`), with the tree closed at first and its own choice of it kept. At the top a search box, having the keyboard when Search is opened with nothing searched (else the matches have the keys): words, matched as typed against the titles and keys in the index the app holds (no request), then, once typing rests, also the items whose text holds them, after those, and last the items that hold them in a text field alone, each saying in which (`list` with `search`), their number beside the count and in the form that changes the chosen items, and, where none matches, the listed projects that have the words, or a CEL query, told apart as `tyr_core::query::classify` does and run on Enter or Run, checked as it is typed (by CEL's parser alone, accepting what the server would parse: the interpreter stays out of the app), one that can never match refused by the server when it is run, with why under the box and in place of an empty list; a chip says Words or CEL and switches it. Below, the matches as a list of Key and Title and the columns added from the model's fields and `type`, `status`, `file`, `line`, `links`, `linked_from` and `obsolete` (kept per project), from a menu beside its button drawn over the matches and the panes around them, never cut off by the list; a query's matches are read 200 at a time (`list` with `offset` and `limit`) as the list nears its end, the list draws only the rows in view and reads the added columns only for those, again for an item that changed, also while it was read. Rows are chosen as in a file manager: a click one alone, Ctrl (Cmd) or the box adds or takes away, Shift a range, ↑ ↓ (j k) the next row alone, Shift+↑ ↓ more, Space adds or takes away, Ctrl+A or the header's box every match. The focused item's row, where it is among the matches read, shall be marked and be the row the keys go on from, also when the page is opened by its address, whichever is read last, the matches or the items, and however many match. Below, taking most of the height (the border dragged or moved with ↑ ↓, 15 % to 85 %, kept), the chosen items in the order of the matches, each as Document shows it by its own document's layout (one `list` reads the text and the placed values of all), the first 50 and the rest on asking; an item read there is edited in place as in Document (its text by Edit beside it, and its fields), the editor kept while the project changes or other items are chosen. A click on one focuses it: the item pane shows it, and another perspective opens on it. A new search keeps chosen the items it still finds and no others (words let go only by the server's answer for the words still in the box, which finds the items through their text and fields too: nothing when the request fails, which the status then says (the matches are of titles and keys only), and an answer for words since switched to CEL is not shown); when the box returns to a search that had items chosen (the same text, or words each part of its words, as when words typed after it are deleted again; a query only as the same text), those of them it finds are chosen again, until a row is chosen alone, the selection is cleared or another project is shown. **Change 32 items…**, from two on, changes them together (SW-WEB-54). Clear selection (Lucide `list-x`, beside the count) and Esc in the matches let every chosen item go. A change to the project searches again. The address keeps what is searched (`q=`).

```xml tyr
<tyr-field name="key">SW-WEB-28</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="031db0d1-3758-488a-8f72-c084b1ab4078" type="sw-req" status="implemented">
```

### Search's columns sorted, moved and resized

In Search's matches, a click on a heading (Key, Title or an added column but the links) shall sort the matches by it through `list`'s `sort`, again descending, a third time back to the list's order, the heading marked with the direction and the count line naming the sort with a way back; the address shall keep it (`sort=`), and the chosen items shall be read in the sorted order. Words matched in the index shall be put in that order at once when the index holds the column's values, else when the server answers. The added columns shall be reordered by dragging a heading by its name or by the columns menu, which lists the shown columns first in their order with buttons moving each left or right, the focus kept on what was pressed; Key and each added column shall be resized by dragging the heading's edge or with ← → on it (Shift: further; Home: the first width, a double-click: as wide as the cells drawn and the heading need), within limits, Title taking the rest and the list scrolling sideways as one when wider than its pane. Order and widths shall be kept per project in the browser, not in the address.

```xml tyr
<tyr-field name="key">SW-WEB-48</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c7b272e-8e63-428a-b8c7-128e7b2c13c8" type="sw-req" status="implemented">
```

### Build a query, and help on searching

Search shall offer a builder of queries (Build, or b): rows of field, comparison and value chosen from the model as `tyr_core::query_builder` offers them, the fields in its sections (optgroups), in groups drawn as boxes with a guide line and a quantifier (All of, Any of, None of, Not all of), each row with its joiner (and, or; rows of one and-run among ors marked by a bracket) and a not chip, moved by a menu (up, down, into the group above or below, out of its group, wrapped in a new group, removed; reachable by keys, Esc closing only the menu; opened above its button when there is no room for it below in the builder's visible part) or by dragging its handle with a line where it lands, four levels at most; the query told in plain words as it is built, a value chosen from the field's values or typed (an item's key from the index for reaches), the query shown as it is built and written into the box on Apply. Opened on a query of its conditions, `&&`, `||`, `!( )` and parentheses, it shows its tree and says when applying would write it otherwise, and on words a group for each, any of the title, the key and the text containing it (the key first, for a word shaped like one: `SW-12`), in the TUI too; on any other query it says so and starts over. A help (?) shall show what `query_builder::help` gives for the model, its examples searched for on a click.

```xml tyr
<tyr-field name="key">SW-WEB-29</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ad2e29f1-5c63-4741-b20a-9c0929f9b23a" type="sw-req" status="implemented">
```

### Diffs side by side

The web UI shall show the text of a diff (Log, Impact, Review) inline or side by side, as the TUI does: side by side, the old text left and the new right, an unchanged line on both sides, a run of removed lines beside the run of added lines that follows it, row by row, with nothing beside the longer run's rest, both sides scrolling together; as Markdown, the changed words marked on each side within the line's text, wrapping with it. It shall start side by side when the diff is at least 900 px wide and inline when narrower; a switch Inline | Side by side above the diff, the key s and a command in the palette shall choose, and the choice shall be kept. Under 760 px the diff shall always be inline and its layout switch hidden. Long fields (SW-VCS-7) are shown so too, each whole under its name below the text; short fields and links stay as they are, below them.

```xml tyr
<tyr-field name="key">SW-WEB-30</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d8f9809b-7aa3-4bac-9585-f5ee5656897e" type="sw-req" status="implemented">
```

### Diffs as rich text or as Markdown

The web UI shall show the text of a diff (Log, Impact, Review) as rich text, as the item's text reads in Browse, or as Markdown, as written, in either layout, as the TUI's rendered and plain diffs: as rich text each heading, paragraph, list item, quote paragraph, table row and line of code compared as it reads, before it wraps, so that a changed word marks that word inside the rendered text, a block added or removed is shown whole, a list's numbers are no change, and each side shows its own version. A long field (SW-VCS-7) that holds Markdown shall read so too, so that a list item added to it is one added block; another long value shall be shown as written in both; whether it does is said by the model, as it is now, of the project the item belongs to. A change only to the Markdown shall be no change in the rich text, the block marked with ≈ as changed only in its Markdown (beyond the TUI, which notes such a change only when nothing else changed), and when nothing else changed the diff shall say "Only the Markdown changed, not what it shows." with a button Markdown that shows it. A switch Rich text | Markdown above the diff (the editor's words), left of Inline | Side by side, the key v and a command in the palette shall choose, the choice kept for every diff, rich text at first; it stays under 760 px. As rich text, an added or removed block's tint and its changed words' marks shall show through the inline code in it as through the rest of its text. An alert's bar shall have the colour of its kind there and name the kind, with no background, which would read as added or removed text, and a changed title shall be a change.

```xml tyr
<tyr-field name="key">SW-WEB-37</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cfcae4ef-91bc-4c34-a123-8003d1dfecdf" type="sw-req" status="implemented">
```

### Derived and multi-line fields in the web UI

The web UI shall mark a derived field in the item pane with a sigma icon and its template as the tooltip, never offer it in the field form (the form names the derived fields as never set), and show a derived field without a value as a dash saying which of the item's fields it needs. A field of several lines shall be shown below its name across the item pane, Markdown drawn as the item's text is and plain text with its line breaks, cut to 8 lines with Show all and Show less when it is taller. The field form shall give it a text box of several lines; a Markdown field shall also have an Edit that opens the text editor of the item's text (Rich text or Markdown, drafts, Compare, Keep mine, Use theirs, Ctrl+Enter) for the field in the main pane: in place in Document and Search, else in Browse. A change to the item that leaves the field as it was shall not ask to choose. Browse shall show the fields of several lines below the item's text, and Document and Search those the layout places before or after the text as blocks under their names, each Markdown one with its own Edit. The Model perspective shall show a derived field's template.

```xml tyr
<tyr-field name="key">SW-WEB-31</tyr-field>
<tyr-link type="refines" target="324e8fac-eb01-4a84-8867-5f94dacf38a1"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0f11b69d-248f-4b34-9d83-cb2f12cb833c" type="sw-req" status="implemented">
```

### Showing what the web UI waits for

While the web UI reads something the user waits for (the app starting, an item, a document, a list, a diff, the history), it shall show a loading icon (tyr's mark) with what it reads, in the TUI's words where the TUI has them (Comparing…, Reading links to review…, Reading history…), only after a short delay (200 ms), so that a quick read shows nothing; from the page's first paint until the server has answered, the page shall show the mark and the name tyr, turning one after another and resting, with Loading tyr…, and say why when the app cannot be loaded; the icon shall turn about its vertical axis and rest, starting with the turn, and pulse instead of turning when the system asks for reduced motion (the mark and the name: each part fades in its turn); the words shall be announced as a status. While any request to the server is on its way, the top bar's mark and name shall turn as the page loader's do, after the same delay, and when the requests end finish the turn in progress and stop at rest rather than jump back. Nothing shall be said to be absent before it is read: the empty tree shall say Reading items… while the project is read, and Check and the check chip shall say Checking until the check is read, not No problems or Checked; a read or a check that failed shall say why instead. A diff (Review, Impact, Log) shall say Comparing… until the diff of the row now chosen is read, never showing meanwhile the diff of the row chosen before. While Search's words match no title or key and the server has not yet said which items' text holds them, the matches shall say Searching… rather than No items match. A button that writes (Save, Create, Write, the model's Check and Save, Mark reviewed, Fix what tyr can) shall show the icon in place of its leading icon and be marked busy while its write is on its way.

```xml tyr
<tyr-field name="key">SW-WEB-33</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b5711e78-3faa-474d-b910-83d2c96cb53d" type="sw-req" status="implemented">
```

### Autolinks in the web UI

The web UI shall show autolinks, from the model it reads, as links that open in a new tab (`target="_blank"`, `rel="noreferrer"`) where it renders text for reading: an item's text in the item pane, Document and Search, a document's prose, `markdown` fields, and the matches in a `text` field that names rules, by the rules that apply there; an external project's items and document parts shall show as written (the web UI reads only its own project's rules). A match that names an item of this project or of a served one its model lists shall stay as written by the same rule as in the CLI and the TUI (SW-TREF-24): the index shall read the values of the model's unique fields with each item, and the ids, keys and unique values of those projects' items shall be read once per revision of each, only while the project shown has autolinks. Its editors (the rich text editor, the prose editor, forms) and agents' messages shall never show them, so that saving unchanged text writes the same bytes. The Model perspective shall list the rules, and the lists item types and fields name.

```xml tyr
<tyr-field name="key">SW-WEB-34</tyr-field>
<tyr-link type="refines" target="55d703e7-576b-433a-b522-3a2cb8230092"/>
</tyr-item>
```

```xml tyr
<tyr-item id="44c909e4-ecc2-4993-b474-429a81e5337d" type="sw-req" status="implemented">
```

### Pinned items above the tree

The web UI shall show the user's pinned items in a section "Pinned" at the top of the navigator, above the tree, absent while nothing is pinned: a row for each in the user's order with its key, title and the tree's marks, a document by its path, another project's item and document as PROJECT:KEY and PROJECT:path going to that project, a pin no longer in the project muted with "— no longer in the project" and one of a project not available saying so, each with × to unpin; a click on a row goes where a click on its tree row goes. Rows shall move by dragging their grip or with `J` `K` (not a pin no longer there), and on a row ↑ ↓ (`j` `k`), Home and End shall move between rows, Enter go and Delete or `p` unpin, as in the terminal UI's list. The section shall fold to its header and fit its rows up to a share of the navigator's height set by a separator (10–50 %, 30 % at first; with Current at most 60 % together, Current giving way first), both kept; its ⋯ menu shall unpin all after asking. A closed navigator's rail shall show a pin with the count, opening the navigator as a drawer. `p` shall pin or unpin the focused item (in Document without one, the document) through the core's `pin` and `unpin`, a notice saying what changed, how many are pinned and the core's note; `'` shall open the palette on the pins alone, and the palette shall list the pins first while nothing is typed. The section shall show the same list in every served project. The pins shall be read with the core's `pins` after the server's hello and on a switch of projects, and replaced when the server says they changed.

```xml tyr
<tyr-field name="key">SW-WEB-35</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4024fe83-ca04-46b5-977c-e57a6d4ba31e" type="sw-req" status="implemented">
```

### Pin from the item pane, Search and requests

The item pane's header shall have a toggle that pins or unpins its item (a document by its path), pressed while it is pinned (for a pinned item of another project too, such as one shown in the Log), named "Pinned" for a screen reader, its tooltip "Pin (p)" or "Unpin (p)". Search shall offer "Pin chosen" beside Clear selection, pinning the chosen items in the order of the matches. An agent's request card shall offer "Pin these", pinning every item and document its places name in their order, and a pin on each such place. The pinned items' menu and the palette shall offer "Read together in Search", which searches for the pinned items of the project with every one chosen, so that they are read one under the other. Each shall pin through the core's `pin`, a notice saying what was pinned, what was pinned already and how many are pinned.

```xml tyr
<tyr-field name="key">SW-WEB-36</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5" type="sw-req" status="implemented">
```

### The focused item's trace above the tree

The web UI's navigator shall show, between the pinned items and the tree, a section Current with the trace of the focused item as `tyr trace` gives it: its upstream items up to the roots, the roots at the top and each chain down to the item as the tree shows it (chains from one root merged), then the item, then its downstream items; each row with the link type to the row it hangs under, its key, title and the tree's marks, another project's item as PROJECT:KEY going to that project (PROJECT the last part of the project's id, the whole id when another project known ends the same, as in the TUI, and the whole id in its tooltip). A link made or removed in the project shown or in the opened one, by whatever front end, shall show in it. It shall follow the focus when the focus moves elsewhere (the tree, a link, the palette, a document, a request); a row chosen in it shall focus that item without changing the section, which then offers to trace from it (a crosshair in its header, `.`, and the palette's Trace from here). Downstream shall show two levels unfolded and deeper groups folded, a group unfolded past the levels read being read then, and a group of more than 20 rows, upstream or downstream, its first 20 and a row "N more" that shows the rest; a first level downstream of more than 20 rows shall leave the second folded, and an item with more than 20 items directly upstream shall show those instead of its chains, nearest it and each folded over its own upstream. On its rows ↑ ↓ (j k), Home and End shall move, ← → fold and unfold, Enter focus the item and `.` trace from it; the row moved to shall stay the one chosen when the trace is read again after a change, also when rows are added above it. The section shall fold to its header and, unfolded, take a share of the navigator's height set by a separator (10–40 %, 25 % at first), both kept, so that the tree under it does not move as the focus does; the tree shall keep at least 30 % of the navigator and never under six rows, Current giving way first; with no item to trace the section shall be one line; under 760 px its rows shall scroll after two to five, the tree keeping at least six rows and its head whole. The trace shall be read with `trace` one read at a time, the latest item asked for winning, and kept per item and revision; while a new item's trace is read the rows before shall stay for 200 ms, then the loading icon with Reading the trace…, shown at once (those 200 ms are its delay); with no item focused it shall say Choose an item: its trace shows here.

```xml tyr
<tyr-field name="key">SW-WEB-38</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="635e3fac-950b-43cd-a262-d4fc7b324ecf" type="sw-req" status="implemented">
```

### The Document outline

The web UI's Document perspective shall show an outline of the document's headings (levels 1–3, as `tyr doc` reads them: also underlined headings, never lines in code or in a comment, and those after a line that starts with code in three backticks), each of which scrolls the document to put its heading at the top, below the document bar, whether or not an item is selected, keeping the selected item and the address as they are; an address naming a line (`#l12`) shall be scrolled to when opened. With Items only, a heading shall scroll to the first part shown after it, and one with none after it shall be dimmed. The document read again after a change (on disk, by an agent, in another window) shall not move the view; it shall scroll to the selected item only when another file or another item is shown. While the selected item is in the document but out of view (less than a line of it below the bar), the document bar shall show at its right end a control naming it and whether it is above or below, hidden while it is in view, which, as `L` and the palette's Show the selected item do, scrolls it into view a third down without changing the selection or the address. Below 760 px the document bar shall stay at the top of the window as the page scrolls.

```xml tyr
<tyr-field name="key">SW-WEB-41</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9d7ec1d1-6475-46d8-b595-906c9ec57c09" type="sw-req" status="implemented">
```

### Review reads no history for a change

The web UI shall read the links to review, also after every change, without their reviewed versions, and look up the version of the chosen link alone, when it is chosen and again when its target changed or a commit was made; until it is known the target's card shall say Finding the version reviewed… rather than a reason that holds only without a version.

```xml tyr
<tyr-field name="key">SW-WEB-42</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="54bc24c9-040d-4004-b714-ebfa9a32a705" type="sw-req" status="implemented">
```

### Plain words in the web UI

The web UI shall show field names and the fixed values of enum and bool fields as the model's `display:` gives them wherever it shows them to be read: item cards and the item pane, the Document perspective, Search's headings and cells and the Model perspective's type cards (the written name beside one that reads otherwise); where the text shown differs from the text written, the written text shall be its tooltip. Diffs shall show names and values as written, being the change made to the file.

```xml tyr
<tyr-field name="key">SW-WEB-45</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="163cb664-bd16-4543-9642-3fb7fd9f8c27" type="sw-req" status="implemented">
```

### Choosing fields and values in plain words

The web UI's edit form, new item form, Search's columns menu and query builder shall name fields and show fixed values as the model's `display:` gives them, with the name or value as written faint beside one that reads otherwise and hidden from screen readers. A single value (an enum or a bool field's, the builder's field and value) shall be chosen in a combobox: opened by a click or by typing, filtered by the text shown or as written, one of the two typed whole first, moved through with the arrow keys and picked with Enter; Esc shall close it alone. Several values of a multiple enum field shall be ticked. What is written to the file and the query the builder writes shall keep the written value.

```xml tyr
<tyr-field name="key">SW-WEB-46</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5aaa4e9a-0433-4081-8b6d-82b67d8b113f" type="sw-req" status="implemented">
```

### Make items of a document's text

In Document, the web UI shall choose blocks of a Markdown document's prose between items (a paragraph, a heading, a list) by the handle beside each block (in the margin, clear of the bar that marks the chosen blocks), by `V` or by a text selection, which snaps to whole blocks: Shift+click, Shift+↑ ↓ / J K or a longer selection choosing more within one text between items, ↑ ↓ / j k the next block alone, Esc letting go; the chosen blocks shall stand out and a bar say what is chosen. **Make items…** or `c` shall open a form right after the last chosen block, the blocks after it below the form, offering the splits with their counts (as `tyr create` proposes them), the types that may be in the file, a title for one item without a heading, the key once, required or not (the numbers of the text or counting up where both can be the keys, else the reason, SW-CREATE-26; the next free one, or `PREFIX-#` for several; SW-CREATE-4; empty: no key, where it is optional), each required enum or bool field with nothing chosen, each required link with nothing chosen, the target that the nearest item of the type in the document has for it first and named as such, and a preview with a row for every chosen block (SW-CREATE-25), each item with its key and the values it needs; **Make** shall stay disabled, saying what is missing, until every choice, value and link is given, then make the items in one `create` (the command shown), a link chosen for several items to be reviewed (SW-EDIT-6), and select the first by its key. While the form is open the document shall wait with changes made meanwhile, as for an editor, and nothing typed in it shall go without a word: Escape and Cancel shall ask once more, a form asked for before it, still on its way, shall not open beside it, what would open another form or an editor of that text shall show this one, another perspective and back shall leave it as it is, and opening another document shall close it, saying so. **Turn back into text**, on the bar after making while the document drawn still has the items made (an item removed in any way, or another document shown, takes it off the bar) and in the item pane, shall run `delete` with `keep_text`, refused with the reason for an item in a source file or one another links to. Go to shall find the Markdown files without items yet that `doc` with `all` lists.

```xml tyr
<tyr-field name="key">SW-WEB-47</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e0a6abde-56e7-4a0a-845b-d53ec5420ef1" type="sw-req" status="implemented">
```

### A new item under a heading

In Document of a Markdown document some item type may be in, unless served read-only, every heading, of any level, shall have a button **New item** beside its words, named after its heading (`New item under Tests (in Limits)`, equal headings told apart), a stop of the keyboard, shown where the heading or the button is pointed at or has the keyboard, and always where no item stands in the heading's own text or nothing can be pointed with. A file that is asked for shall be offered from those the type may be in, in the core's order (SW-CREATE-14). The document's bar shall have **New item** too, for the document's end, and a document with nothing in it shall say so, with the button. With one heading chosen, `c` and the bar shall make a new item under it. New item, and New after and New downstream of an item (SW-WEB-5), shall open the one form of SW-WEB-47 where the item will be: in the document shown, else in Browse below the item it is asked for from; scrolled into view, with the keyboard in its title. It shall ask in this order for the place in the core's words (SW-CREATE-11), where there is a choice (under a heading: there, first under it where that is above its text, and before its first item; in a source file: every place there, starting at the one the core says, SW-CREATE-15, for the type and the file as they are chosen; a place the user chose stays), the type, the title, the text, the key, the fields the type requires and its links, and last, folded under **More fields** with their number, every other field of the type but a derived one, none of them needed: a fixed value chosen or left at none, several of them ticked, text of several lines in an area for them, anything else typed. Whether they are folded shall be remembered; one with a value, or that a refusal is about, shall be shown. The text shall be written in the editor an item's text is edited in (rich text or Markdown), without a heading on its first line, which is the title's: a text pasted with one gives the title while that is empty; none typed leaves the template's, which the form says. A required link shall start on nothing chosen, the target that the nearest item of the type in the document has for it first in the list and named as such (`N-1 Show the time (as R-2)`), and be asked for before **Create**; only New downstream shall start on a link, to the item it was asked for from, and an item like another on that one's (SW-WEB-76). Where a link's rule reaches another project's types, its target shall be chosen as in SW-WEB-52, the neighbour's first there too, one that is not found there not offered. A required link that the model excuses some items from, or that another link can stand in for, shall be offered and may be left out, with what the model asks beside it: that not every item needs it, or that this or the other, by its name, is needed. Where nothing can be linked to, the form shall say so, naming a project that is not available, and not ask for it. **Create** shall write the item in one `create` (the command shown), say where it went and give the item the keyboard; closing the form shall give it back to the button. What is typed shall stay when another type or place is chosen, on the first Escape or Cancel, which asks once more (an Escape of the editor's own lists closes those), when another item, document or perspective is looked at, after a reload (SW-WEB-6), and when the project changes on disk: the form asks what the model asks now, saying so (`The model changed: the form follows it`), with the keyboard where it was (SW-WEB-12); the document waits with the change, as for an editor, the name of a file typed or pasted again as it stood asks for nothing anew, and the places offered follow the file, the same heading found by its text; when the heading or the item it was asked for from is gone, that is said and the place, or the link, chosen again: any heading of the document, or its end where it has none. A link's targets shall be the items that are not obsolete; one chosen that is deleted, made obsolete or of a type the link no longer goes to shall be asked for again. A value chosen or ticked that the model has no longer shall stay shown, said to be so (`ccc: no longer in the model`), never another in its place, and another be asked for before **Create**, also where the field is optional. New downstream of an obsolete item shall be off, saying why. A form left so, or found after a reload, shall be named over Browse and Document (`New item under Vents: not finished, what you typed is kept.`), with **Continue**, which shows it again at its place as that is now, with every answer, and **Drop it**; New item asked for at the same place shall go on with it too. It shall not open by itself. Where its document is gone, its title and text shall be copied. An item put above code shall be refused where the line holds other code by then (SW-CREATE-7), the place then asked for again, as when that code is gone from the file. A refused write shall leave the form as it is, with the reason in it and the keyboard at the field it is about (the file, for a refusal about it), or where it was when it is about none.

```xml tyr
<tyr-field name="key">SW-WEB-49</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="48b73bb8-2068-4f84-b378-bfb086bc5b08" type="sw-req" status="implemented">
```

### A project's first document

Unless served read-only, the web UI shall make a project's first document with its first item: **New item** shall stand where no document is shown, in Browse without an item, on Document's page without a document and in the tree while it is empty, and be a command of Go to. Where the project has no document, that shall be said there ("No documents yet."), and where nothing can be written, why, in place of the button. It shall open the form of a new item (SW-WEB-49) on Document's page without a document, asking first for the file: one that is there, the item going to its end, or a new one. The file shall start as `requirements.md` in the folder the `paths` of the type name, and follow the type while it is not typed; else, or where documents hold the type already, empty. The keyboard shall start in the first of the file, the document's title and the item's title that is empty; **Cancel** shall go back to where the user was. The types offered shall be those that may be in a Markdown document. A file the item may not go in (outside the project, or one its type may not be in by the model's `files` and `paths`) shall be said at the file while it is typed, naming where the type may be and which types may be there, and keep **Create** disabled; so in New downstream too. For a Markdown file that is not there yet, the form, also that of New downstream, shall ask for the document's title. **Create** shall write the document, its title and the item in one `create`, or nothing (SW-EDIT-10), and open the document with the keyboard on the item. What is typed shall be kept as in every form of a new item, asked for again from anywhere.

```xml tyr
<tyr-field name="key">SW-WEB-53</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2d463d5b-b358-4fad-a13b-e273b1a51261" type="sw-req" status="implemented">
```

### Find an item to link to, in other projects too

Where the web UI asks for an item to link or refer to (Add link, a link in the form of a new item, the builder of a reference, list or table), it shall offer the items of the project and of the projects its model lists, found by the server (`POST …/ops/find`, a read in no registry, as the browser holds one project's items): for a link only those its rules allow, from each of several types, never an obsolete one nor the item itself, nor the one a link to be pointed elsewhere leads to now. It shall search as the terminal UI's Go to does (SW-TUI-1), in the key, title, type, short id and data, upper and lower case alike; the item a key, an id or `PROJECT:KEY` names shall come first, then, of items that match alike, those with a key, and the project's own first among equals; where any item holds what is typed, those that only have its letters shall be left out; with nothing typed, those with a key first. Each row shall show the key, the title and, for another project, its id. No more than 50 shall be given, and the list shall say how many more there are, that none matches, and which listed projects are not available and so were not looked in. An answer to anything but what is typed last shall not be shown, and Enter shall choose among the items found for what is typed. What is typed that names, by its key in upper or lower case, its id or `PROJECT:KEY`, an item that is not offered (obsolete, of a type the link may not go to, the item itself or the one the link leads to now) shall offer nothing, and the list say why in the words of the terminal UI's (SW-TUI-2). An item of a project that only another project lists shall never be given, nor anything be said of it: a customer's project finds nothing of another customer's.

```xml tyr
<tyr-field name="key">SW-WEB-52</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4fbc1aad-ac08-4b9d-b31b-002678b3fe08" type="sw-req" status="implemented">
```

### Change a key

Unless served read-only, the field form of an item (SW-WEB-5) shall show the item's key first, where its type has a field for one that can be typed, whatever that field is named. The form shall not open with the keyboard in it. **Next free** beside it shall fill in the next free number: of the prefix that the project's pattern fixes, else of the prefix typed, else of the item's key, else the key a new item there is offered (SW-CREATE-4). While the key typed differs from the item's, the form shall say below it, as `set` with `check` answers (SW-EDIT-27), what it affects: that links stay, how many references in which files get the new key, how many reviewed links turn suspect, the places that keep the old key (plain words, queries, the model, references out of date before), the projects that show it with the command to run there, and that reports and commits made before keep it; or why the key is refused, such as one that is taken or breaks the pattern, what was typed kept. This shall follow changes of the project, so that a key taken meanwhile is said. **Save** shall change the key, the other fields and the references in one write (SW-EDIT-27), the notice saying how many references. The places left to be changed by hand shall stay below the item's fields until dismissed, also while other items are shown. A refused save of any field shall be said at the field it is about, else above the buttons, the form kept. After a change of a key, made here or elsewhere, the address, Current and an open form of a new item on the item's page shall name the new key, a notice shall say both when the change was made elsewhere (R-2 is now R-20), an open text editor shall stay as it is, the keyboard in it, headed by the new key, Current's trace staying as it is, open forms keep what is typed, and the old key still find the item in the browser's history while the page is open, unless another item has it.

```xml tyr
<tyr-field name="key">SW-WEB-55</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0c06c093-bf24-4ec5-9251-86704bf66bc3" type="sw-req" status="implemented">
```

### Move an item

Unless served read-only, the web UI shall move an item (SW-EDIT-20) with **Move…**: among its actions in the item pane, in every perspective; in Document at the item itself, beside its **Edit** and shown as that is, as an icon with its name where the margin stands beside the text; and as a command of Go to. The last two shall open the item pane when it is closed, as a drawer where it has no room. It is a form that asks with three lists for the file (those the model lets its type be in, also Markdown files without items yet, or a new file, named in a box, that the model lets the type be in), the chapter (the document's headings in order, stepped in by level, equal ones told apart; none for a source file or a document without headings) and the place under it in the core's words and in the order the places have down the page (SW-CREATE-13), with the title of the item a place names behind it, as in the form of a new item; in a source file after each item, above each test function without one, and at its end. It shall open on where the item stands, with the keyboard in the chapter, say that the item is there already while nothing else is chosen, with **Move** disabled, and in another file with several chapters start with none chosen. Another chapter shall start on its last place. What is chosen shall leave the form's buttons in view. **Move** (Ctrl+Enter) shall run one `move`, shown as its command, with the item's hash as read; the notice says where the item went and when its title is not at the level of the item beside it. The item shall stay the one shown, in Document in its new place scrolled into view, with the keyboard on it. While the form is open it shall follow changes of the file, the chapter by its heading and code by its name; a chapter or place that is gone is chosen again. Escape and Cancel shall give the keyboard back to the button that was used, and close a drawer opened for the form, as a move does too.

```xml tyr
<tyr-field name="key">SW-WEB-50</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="75fa8140-a639-4ff0-b881-65e784e99631" type="sw-req" status="implemented">
```

### Move a chapter

Unless served read-only, the web UI shall move a chapter of a Markdown document with its items (SW-EDIT-14, SW-EDIT-29). Beside each heading of Document a **⋯** button, named after the heading, equal ones told apart, and shown as its **New item** is, shall open a menu with **Move…**, usable with the keyboard alone, for the document's title with the reason why it stays; `m` on a heading chosen as text and a command of Go to shall open the same form, the latter with a list of the document's chapters. The form shall stand below the heading and ask with lists for the file (the Markdown files the model lets every item of the chapter be in, or a new one, named in a box) and the place, in the core's words, down the page and stepped in by level, starting on where the chapter is. Places that do not work shall not be offered, and the core's reason said. It shall say before the write what the core says of it (SW-EDIT-30): the place and level, what goes along, what stays behind, the fields that change, a file made or removed, the links that break, and show the command; again when the project changes. **Move** (Ctrl+Enter) shall be of what was shown: a chapter changed since shall not be moved, but be looked at again, and that be said. While the form is open the document shall wait with changes, no other form open there, and the form follow the files, the chapter and the place by their headings; a place that is gone is chosen again. What is chosen shall be kept as SW-WEB-6 has it, over a reload and a restart of the server, until the chapter is moved or the form cancelled, and the line that says so shall go on with it. After the move the chapter shall be shown where it is now, with the keyboard on its ⋯, and a bar say where it went and was, with the links to change, each leading to its place. The next write of this window shall take the bar away; with links to change only what it says of the chapter, each link staying until it is mended or the bar is closed.

```xml tyr
<tyr-field name="key">SW-WEB-56</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4f5e0626-182c-4d36-b1a0-c6310eca36e8" type="sw-req" status="implemented">
```

### Add and rename a chapter, write its text

Unless served read-only, the web UI shall add a chapter to a Markdown document (SW-EDIT-14, SW-EDIT-29): **New chapter…** in the **⋯** menu of every heading of Document and of the document, which stands in its bar; **New chapter** in a document with nothing in it; and a command of Go to. The form is the one of a chapter's move (SW-WEB-56), and asks for the place, those the core offers for a new chapter, stepped in by level, with what is left out and why, and for the heading, without `#`: it takes the level of the place. It shall start on the place after the heading it was opened at, else on the last, with the keyboard in the heading, show the command, and write with **Create** or Enter. A heading that the core refuses, such as one with a line break or a tag, shall be refused in the form with the reason. What is typed shall be kept as SW-WEB-6 has it, also when the write is refused and when the headings around it change; Escape and Cancel shall drop it only when pressed again. After the write the keyboard shall be on the new chapter's ⋯.

**Rename…** in the same menu of a heading, of the title too, and a command of Go to with a list of the headings shall make the heading a box with its text, in the same form. The ordinary links that would lose the heading are listed below as the core names them (SW-EDIT-30), changed by nobody, and after the write as after a move. Enter or **Rename** shall write the heading at its level, one of equal ones by its line; Enter pressed before the links are known shall write it when there are none, and else show them first. Escape leaves the heading as it is, asking first when the words differ. Another heading chosen in the list shall have its own text, and what was typed for it before.

**Write text…** in the same menu of a heading and of the document, a command of Go to, and the line that says that a chapter was made shall open the text editor (SW-WEB-10) with nothing in it, in the same form, with the places down the page: under each heading, before and after an item, and the document's end; under the heading it was opened at, else the last. **Write** (Ctrl+Enter) shall add the text there. A heading in it that would end the chapter it goes under, or take items below it from their heading, shall be refused with the reason, as what the core refuses is, and a tag of an item, a field or a link be written as text. After the write the text shall be in view, with the keyboard on the ⋯ of its heading.

```xml tyr
<tyr-field name="key">SW-WEB-57</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="12954266-19b4-4c7a-9fa6-4eebe2567ff7" type="sw-req" status="implemented">
```

### Change the chosen items together

Unless served read-only, Search shall offer **Change 32 items…** beside Pin chosen while two or more items are chosen (also as a command of Go to): a form above the matches that sets a field of them, links them to one item, points or removes links they have (SW-WEB-75), or moves them together, all or nothing (SW-EDIT-25, SW-EDIT-26). It shall be about the items chosen when it was opened, in the order of the matches, those of a query not read yet included, and keep them whatever is searched, sorted or chosen after; it shall say how many they are, name them on asking, say when others are chosen in the matches now, with a button to take those instead, in full whatever the window's height, and leave out and count those deleted meanwhile. For a field it asks which and what to do with it: set or remove, and for a field of several values replace, add, take away or remove all. The fields offered are those every chosen item's type has the same way, not the key, another unique, a derived or a long one; where a type lacks a field the others have it shall name the field and the items, with **Leave these out**. As soon as the change is given it shall say, without writing, how many items change, from which value to which, how many have it already, how many reviewed links turn suspect, that new links need a review (SW-EDIT-6), or why it is refused, and show the command; it shall look again when the project changes. The write shall be of what was shown: it carries the items' hashes of then, and an item changed since refuses it, which shall be said beside the new preview of the same items and change, and no more once other items, as many or not, or another change are asked for. There is no undo: the answer shall list the old values and what the check now finds, each finding with the item it is about. A link shall be of a type every chosen item may have, to one item found as in Add link (SW-WEB-52) that every one of their types may link to, saying before how many get it, how many have it already and that each new link of a reviewed type needs a review, also when one item is left of those chosen. Move shall ask as for one item (SW-WEB-50), the items kept in the order of the matches, and name what it did, such as a file it emptied and removed. After a write the form shall keep its items for the next change. What is given (for Move the path of a new file, not the place chosen) shall be kept as SW-WEB-6 has it, Escape shall ask once before it is dropped, and another project shall put the form aside.

```xml tyr
<tyr-field name="key">SW-WEB-54</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a67cc003-1e54-4469-b4a4-9bfe0f117d20" type="sw-req" status="implemented">
```

### Read the results by the names the core gives

The web UI shall read from an answer of the server only what the core puts in it: a field of a result that is renamed or removed in the core while the web UI reads it by name shall fail the web UI's tests or its build, saying the field, the result it was in and the lines that may read it.

```xml tyr
<tyr-field name="key">SW-WEB-58</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a" type="sw-req" status="implemented">
```

### The answer to the latest question counts

Where the web UI asks the server again before it is answered (Search's matches and which chosen items they keep, the items a picker finds, the tree's filter, the preview in the builder of a list or table, the link chosen in Review, the pins, and the forms that move an item or a chapter, make an item or change many), only the answer to the latest question shall be taken: one that comes after a later question, when nothing is asked any more, for a project no longer shown or for a view or form closed shall change nothing shown, nor what a write is based on, nor what is chosen in Search. The request of such a question shall be ended, so that the server stops working on it (SW-SRV-7), never shown as an error; Search opened again asks for an answer dropped meanwhile. So shall the read of an item, a document, a diff or an impact when something else is chosen or its view closes, while one of the same thing, changed meanwhile, is answered before it is read again. The answer to a write shall always be waited for. The pins the server sends when they change, or gives with a write, shall not be replaced by those asked for before. While a query is typed in the builder, one question shall be sent, once typing rests. An item changed while Search reads its added columns shall be read again, and a column added meanwhile be read. A view shall read what is chosen when it opens, also when that changes as it opens, and whatever is chosen after that, also when another part of the page that shows the answer follows the same choice.

A file chosen in a form shall be begun with as it is when it is read last, also when the project changes meanwhile, and what is chosen in it after that be followed. A form asked for while another is on its way to open shall be the one that opens. A form whose write is refused because the project changed shall say so in the core's words, which name the file or item, and keep what was chosen and typed.

```xml tyr
<tyr-field name="key">SW-WEB-60</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="946b0c8f-53a2-40c7-993a-00047cdd6a49" type="sw-req" status="implemented">
```

### Work beside a long document

Typing in the text editor shall lay out the items of the document around it again only when the text needs another height, and typing in the filter of the tree, in a window of 760 px or more, never, so that a letter comes nearly as fast in a document of a thousand items as in a short one. The editor shall be as high as its text, between its least and its greatest height, whatever changes the text. Lists and menus that open over the document, its outline, Find, printing and the page under 760 px shall work as in a short one.

```xml tyr
<tyr-field name="key">SW-WEB-61</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f661a0c5-4366-436f-a282-57280d0dbe1a" type="sw-req" status="implemented">
```

### Results in the web UI

The web UI shall take the files of a test run when it starts (`tyr webui --events PATH`, repeatable) and show in Check, beside the problems and the coverage, what they leave open, with the words, order, states and rows of the terminal UI (SW-TUI-62), from the requirement down to the line in the log, whose place can be copied. It judges nothing itself: verdict, counts, rows and what stands out are the core's. No field of a file that the model does not name stands there, nor in a tooltip (SW-EVT-30).

What is shown shall never be more than it is:

- When the files, the project, its history or that of a project it uses changed since they were judged, when the project can't be read, or when the server does not answer, the view says that it may be out of date and why, until the server's next answer. Files that are gone show the refusal of `tyr events` and nothing else.
- Results are those of the project the files were named for: with another project chosen the view says so and shows none.
- A window gets the results of the files it named itself (SW-WEB-67), else of those named on the command line, and never of those another window named. An argument the request does not have is refused.
- A web UI that runs already is opened again only with the same files, from whatever directory and with whichever separators, `.` and `..` they are named; with others `tyr webui --events` is refused and names those it shows.
- Outside this view, the item pane (SW-WEB-67) and Tested on the first page (SW-WEB-68) nothing of the results is shown, and no count, mark or verdict of the check changes with them.

While a window is open, the files shall be looked at every 2 s and the view follow their change; a run still being written is waited for as in the terminal UI. The selected row stays what it was when they are judged again, and so does the keyboard; no form the user writes in is closed. ↑ ↓ and `j` `k` step the rows. Only the rows in sight are drawn, so that a run of thousands of results opens and scrolls as a short one. The view is in the address, so that a reload stays on it.

Choosing a row (Enter: the selected one), here or in Check's problems and coverage, shall focus its item, which the item pane shows, also one of a project used: the project opened stays opened, and the pane shows of that item what it shows of it elsewhere, follows its changes and offers no write to it. Only a known gap of its leads there (SW-WEB-23). Of two items with the same id in two projects the row's shall be shown. Where the item can't be shown the pane shall say why, never keep another item's actions. Results shall open on the focused item's row, else focus the first row's item as soon as the rows are there; an item that the user focused meanwhile keeps the focus.

```xml tyr
<tyr-field name="key">SW-WEB-65</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47ecdaa5-499a-43c2-af3a-85ff444abc71" type="sw-req" status="implemented">
```

### Results beside the item in the web UI

With result files named, the item pane shall show below the item's problems what the run says of it (SW-EVT-21), whatever perspective is open; without them the pane shall be as it is, and the server not be asked. A click on a test or requirement shall focus it, one on a line of the log copy its place. The rest of the pane shall not wait for a judgement, and going on to another item shall not begin it anew. What is shown shall be of the item and files at hand and of no other, and say that it may be out of date as Results does (SW-WEB-65).

Results shall have a line for the files of a run, for the project the web UI was started in, looked up as on its command line and read with what `tyr events` may read there, nothing more. They shall be kept for that browser tab, also when it is loaded again, and show in no other window; an empty line shall give the files of the start. Files that are refused shall be told so beside the line, which stays as typed, and leave the files shown as they are. The server shall keep and look at the files of a window only while one that named them is open, tell of their changes only those windows, keep the files a window named last though a question about earlier ones arrives later, and refuse a fifth list of files, saying why.

```xml tyr
<tyr-field name="key">SW-WEB-67</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ca6c8fd3-2164-4dfd-8c69-266f73219473" type="sw-req" status="implemented">
```

### Results at a version in the web UI

Beside the files of a run the web UI shall take the version to judge them at: `tyr webui --events PATH --head REV`, which is refused for a revision there is not and against a running web UI that judges the files at another version or none, and a field "At version" in Results where the project has version control, for that browser tab like the files (SW-WEB-67). An empty field shall mean the project as it is now.

- The version shall go with each question for the results, for one item and for the first page, and be judged as `tyr events --head` does (SW-EVT-20). An answer for another version than the one named now shall not be shown.
- Which version the verdicts shown hold for shall be readable beside them: in Results, in the item pane, also while its part is folded, and in Tested on the first page. In the item pane, folded too, it shall be said as a warning that the verdict is for another text than the one shown (SW-EVT-21), with a link to that change in Impact.
- A revision that does not exist, that git could take for an option, or that a project without version control cannot have shall be refused beside the field, and leave what is shown as it is. Once a version named is gone, that shall be said and no verdict shown.
- Files at one version shall be judged once for all windows that name both, and count as one of the lists a server keeps.
- When every source of the run was made on one other commit of the project, and the model there defines event types, Results shall offer to judge it at that commit, with the refusals of the field.

```xml tyr
<tyr-field name="key">SW-WEB-94</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce0fc7af-b4b6-479c-aa79-5b38a0124be2" type="sw-req" status="implemented">
```

### Notices of the web UI

A notice tells what a write did, why one was refused, or what others changed (SW-WEB-3). It shall not hide what the user works on, and none that asks for a look shall go unread:

- Notices stand at the top right under the top bar, below the agents' requests and the activity where those are open, so that none covers another; in a window under 760 px at the top, as wide as the window.
- At most three show at once, or, where that is more, those down to the one that the mouse or the keyboard is on and one below it. The oldest that only confirms something gives way to a newer one. An error, a warning or a notice that a write waits never does: it waits until there is room, a line saying how many wait, and its time counts only while it shows.
- An error or a warning shows for 9 s, one that a write waits for another writer until that write is done or refused (SW-PLAT-6), any other for 5 s. The one that the mouse or the keyboard is on, and those above it, stay where they are, and a moment longer once it is left.
- One write makes one notice. When a text was saved with new references, lists or tables, tyr then writes their words, and the notice tells what is left after both: a link that became suspect, a file it had to leave; never the command that has just been run. If the second write is refused, the notice of the first tells what it found, and an error says that their text was not written and why. **Fix what tyr can** says when there was nothing to fix.
- Each has a Close button, which the keyboard reaches. A notice never takes the keyboard, nor does a click on Close; a screen reader is told of each once.

An item just created, or the first of the items made of a text, shall stand well inside the window of its document, not at its edge, and have the keyboard.

```xml tyr
<tyr-field name="key">SW-WEB-66</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="afbdabbf-57bc-4d50-a06e-cfd9671693ff" type="sw-req" status="implemented">
```

### How far the project is, in the web UI

Without an item chosen the web UI shall show the project, first how far it is: the lines of `tyr info` (SW-CHECK-37), Decided, Linked, Tested, To review and To repair, in the core's words, numbers and tones, above what the project holds. A row shall break only between two of its parts, and under 760 px the line's name stand above its rows.

- Each number that `tyr info` names a list for shall be a link with an address of its own to that list: Search with the query, Check's problems, its coverage (`?view=coverage`) or results, or Review. The list shall hold as many as the number says; Check, which lists a missing link as a gap, shall say how many of its gaps are errors and warnings.
- Tested shall be of the files the asking window named, else of those of the start (SW-WEB-67), be there only in the project the files were named for, and say when they were judged and that it is not the evidence. Numbers of an older judgement shall be shown only after the doubt that Results has (SW-WEB-65), files that are refused with why and no number.
- The page shall wait for no judgement: until the first is done Tested says `judging…`, and the window is told when it is. Windows that ask again when told shall come to rest once the files and the project do.
- It shall be asked for again when the project changes or a run is judged, the older lines staying meanwhile and the keyboard where it is; an answer about another project or other files shall not be shown.

```xml tyr
<tyr-field name="key">SW-WEB-68</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f06a8896-306a-471e-86b4-f2b4ebff6a90" type="sw-req" status="implemented">
```

### The projects that use this one, in the web UI

Below what a project holds, its first page shall list the projects that use it: those its model lists that hold a link to one of its items or take a definition from it, also through a third project. A project it only lists is not among them; one that is not available is, since nobody can tell.

- A row shall have the project's name, a link to its first page, and in short how far it is: its required links, those to review, its errors and warnings. The numbers shall be those that project's own page has.
- One that is not available, or whose files can't be read any more, shall have the reason in place of every number.
- The page shall not wait for the list. The rows shall come ten at a time after the page's own numbers, say how many are counted, and end when the page is left. Ten show, the others on request; once all are counted, those not known come first, then those with errors.
- A project shall be counted again only after a change of it or of a project its model lists, or of any it loads while it has a query.

```xml tyr
<tyr-field name="key">SW-WEB-69</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="80987331-ab46-4602-96ed-989f46d6b67d" type="sw-req" status="implemented">
```

### Images in the web UI

An image of the project (PNG, JPEG, GIF, WebP, SVG) in an item's text or Markdown field or in a document's prose shall stand where it is written, in Browse, Document, Search's reading view and the text in the item pane: found from the file whose text names it, also for an item of another project, in its proportions, never wider than the column, never enlarged and at most two thirds of the window high, on a light ground in both themes. Its description shall be its name for a screen reader and its tip, and a click shall open it in full size in a new tab.

- Its place shall have its size before it is loaded, so that a heading that was gone to stays where it is.
- One that is missing or can't be shown shall say so in its place, `image not found: ADDRESS` or `image not shown: ` and why, with its description; also one that fails while it loads.
- An image of another website shall never be loaded: a label naming it (`image: ALT`) shall lead there in a new tab.
- The label shall stay in headings, tables and Markdown lists, in rows of one line, in the item pane's fields, in Review, in diffs and in the text editor, which none of this changes.

```xml tyr
<tyr-field name="key">SW-WEB-72</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="20ec2334-efbe-45c9-ad6d-08df5c617260" type="sw-req" status="implemented">
```

### Draw formulas

Where a text is read, the web UI shall draw its formulas, inline (`$…$`, ``$`…`$``) and on lines of their own (`$$…$$`, ```` ```math ````), as MathML with tyr's own converter for a stated part of LaTeX, which the user guide names, in a font that tyr brings and that only a page with a formula loads.

- A formula of which anything is not understood, or could be meant otherwise than LaTeX reads it (`10^-3`, `t_max`, two words side by side, a line that goes on without a sign), shall never be drawn in part or by a guess: its source shall stand in its place as code, and say what tyr doesn't draw.
- All text of a formula shall be escaped, and a formula nested too deeply or too long shall show its source.
- A drawn formula shall be copied as its source, and its anchor in a heading be made from it; the search in the page shall find what is drawn.
- A long formula shall break before a relation or a `+` or `−` outside brackets, and what is still too wide shall scroll by itself, never the page.
- The text editor and a diff shall show the source.

```xml tyr
<tyr-field name="key">SW-WEB-73</tyr-field>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="96f0fc87-55c2-4079-ad08-44d40c85ee0e" type="sw-req" status="implemented">
```

### Point links at another item in the browser

The web UI shall point links at another item, as `tyr link --instead-of` does (SW-LINK-4): each link the item in the item pane writes, those of one type to one item of the items chosen in Search (SW-WEB-54), and the link judged in Review (SW-CHECK-33).

- The form shall show the link's type and where it leads now, and find the new item as in Add link (SW-WEB-52): only what the model allows from every item that has the link, never the item it leads to now nor the item itself, and with none chosen from the start.
- For the chosen items it shall list the links they have, each with how many of them have it, none chosen from the start.
- Before the write it shall say, in the core's words from the server (`POST …/ops/links`, a read in no registry), what changes, how many items have no such link, and that a pointed link needs a review; anew after each change of the project. The write shall be the call that was shown, with the hashes of all the items, so that a link changed, gone or added meanwhile refuses it; nothing shall be written while something else is chosen than what is shown.
- The answer shall be said in the core's words, also when the form was closed before it came. In Review the link shall leave the list without being counted as judged, and come back as unreviewed at its new item.

```xml tyr
<tyr-field name="key">SW-WEB-75</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d" type="sw-req" status="implemented">
```

### A new item like another in the browser

**New like this…** of an item, in the item pane beside New after and as "New item like the focused one…" in Go to, shall make an item as `tyr create --like` does (SW-CREATE-16), in the form of every new item (SW-WEB-47), right after the item where nothing else is chosen. **Fill in as ITEM** in the form of New after shall do the same and shall take nothing away that was given already.

- What the server says is taken (`POST …/ops/like`, a read in no registry, with `create`'s own rule) shall be filled in, and nothing else of the item. A line that stays shall name it, and what is not taken with the reason. That what links to the item will not link to the new one shall be said with its number.
- Each value and link that is still the item's shall be marked `as ITEM`, a link of a reviewed type `to review`; the mark shall go when another is given. A link of a type the form does not ask for otherwise shall have a row too, and may be left out.
- The text shall start empty. **Start from the text of ITEM** shall put its text there, without the title; while the words are still the same, that shall be said beside Create, which stays possible.
- Create shall send the item, its hash as it was shown and only what is given otherwise, so that the links taken have no fingerprint and an item changed meanwhile refuses it.
- When the item changes on disk while the form is open, what is still its own shall follow it, what was given shall stay, and the form shall say so. When it is gone its links shall be asked for again.
- After it the core's words shall say the new item, the one it is like, which links are to be reviewed and that nothing links to it yet.

```xml tyr
<tyr-field name="key">SW-WEB-76</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bd321bd2-7981-459e-a726-809653605343" type="sw-req" status="implemented">
```

### Split an item in the browser

**Split…** of an item, in the item pane beside Move…, as "Split the focused item…" in Go to, and in Document in a bar that names the item part of whose text is selected (`Part of ITEM selected`), shall open the form of SW-CREATE-20 on the item's page in Browse. The pieces that a selection in the text touches shall start on New one; the selection itself shall stay. Split read-only, or of an obsolete item, shall be off.

- Each piece, as it reads, and each link, by the title of the item at its other end with that item's text and code unfolded on asking, shall have the three answers **Stays**, **New one** and **Both** as one group, which the arrow keys go through. The item's own links upstream (SW-CREATE-24) shall stand above the links to it, under a heading of their own, each on Both until it is answered where a review asks later. Its own links downstream shall stand with the links to it, under a heading that names both. No other link shall start on an answer, and a row shall keep the keyboard when it is answered.
- Both texts shall be written anew with each answer, and each may be edited in the editor of an item's text. One edited shall stay as it was typed, saying so, with a button that writes it again from the pieces after a second press.
- The new item shall have its title and key asked for, and what its type requires and it doesn't take; the other fields taken shall be named, and be changed on asking; the links taken shall stand on a line of their own, that both have them or, where they are asked about, that it is said below.
- "One new item" and "One per piece" (SW-CREATE-22) shall be chosen between above the pieces. With the latter each new item shall have a numbered row with its title and its text, which can be edited, the number shall stand at its piece, and a link shall have a box for the item and for each of the numbers, and a button that ticks all.
- What **Split** still waits for, and how many links will need a review, shall stand beside it. Ctrl+Enter shall split as the button does.
- What is answered and typed shall be kept as SW-WEB-6 has it, and be named as not finished over Browse and Document. Cancel and Escape shall ask once before it is dropped and go back to where the form was opened from. A refused write shall leave everything in the form, with the reason; the form shall follow the item and its links as they are on disk (SW-CREATE-20), also when nothing was written yet, and stay while the item it is of is deleted.
- After the split a line over Browse and Document shall say what became of the text and the links, until it is closed, also after the page is loaded again, with a button that opens Review on the first of the links that need one, and, while SW-CREATE-21 allows it, one that undoes the split and goes to the item that was split. Where it no longer does, the reason shall stand in the place of that button; while nothing is left of the split the line shall not be shown. The new item shall have the focus.

```xml tyr
<tyr-field name="key">SW-WEB-77</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe7b85cf-854c-403f-8fa7-11850be7b5eb" type="sw-req" status="implemented">
```

### Fold the sections of the item pane

The sections of the web UI's item pane shall fold to their heading by a button in it, and stand open at first, but as SW-WEB-79 says of the text. The choice shall be kept in the browser, for each section and for all items alike. No section shall fold or open by itself otherwise, so that the pane does not jump while the user steps through a list.

- A heading shall say, folded or not, how many errors and how many warnings Problems has, and how many entries the lists have; and, folded, how many links are to be reviewed and how many name an item that is missing, and the item's own outcome in a run's results, with that it may be out of date, or that the results could not be read.
- A section in which a form is open, or a question of the item's actions, shall show open and not fold until that is closed, so that nothing typed is out of sight, wherever the form was opened from. So shall Fields while it says where a changed key still stands.
- **Edit** (the fields) and **Add link** (upstream) shall stand in their section's heading beside the button that folds it, work folded or not, and not fold it.
- The button shall say to a screen reader whether the section is open, and keep the keyboard as it folds; what is folded away shall take no keyboard. Where a form that closes would give the keyboard to a button folded away, the section's button shall have it.

```xml tyr
<tyr-field name="key">SW-WEB-78</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f9f208f2-e981-4e24-8511-edf075482997" type="sw-req" status="implemented">
```

### The item's text in the item pane

The web UI's item pane shall show the focused item's text below its title, as it is read elsewhere, with its links, formulas and images, and without its title a second time; an item with nothing but a title shall say so. It shall be the text as saved, also while an editor is open on it, and shall ask the server for nothing but the images it draws beyond what the pane reads anyway.

- The section shall stand open at first where the text is not on the page otherwise (Check, Impact, Log, Model, an item written in another file than the document shown, an item of another project), and folded at first where it stands beside the pane (Browse, the document shown, the items read in Search, a link in Review). The choice shall be kept for each of the two cases apart.
- A text higher than 8 lines shall be cut there, with **Show all**, so that the sections below stay near; the next item shall start cut again. The keyboard on a link below the cut, or a jump to a footnote there, shall show the text whole.
- What is too wide shall scroll by itself, and the pane shall have one vertical scroll bar.
- The pane shall never show the text of another item, project or version of it under a title: until the item chosen is read it shall show what it showed before whole, or that it is loading.
- For an item of another project, its images shall be found in that project, and a reference in it shall not be called missing, since that project's items are not all read. When the check says that the copy read is not, or may not be, the version the model names, the pane shall say so below the title.

```xml tyr
<tyr-field name="key">SW-WEB-79</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="738e17a1-bcb8-42ce-a40b-a96577cbc1fa" type="sw-req" status="implemented">
```

### Keep the perspective and view when switching projects

Choosing another project in the top bar shall keep the perspective and, where the target supports it, its view (Model Source; Check Coverage; Check Results only when the target model defines event types). It shall clear the previous project's item, document file, search query and sort and Impact base, fall back to Browse when the target is unavailable or lacks that perspective, and push a history entry so Back and reload stay correct.

The server's project list shall say whether each project's model defines event types (`events`), like `vcs` and `review`, and keep it current when the model changes.

The brand link still opens the current project's Browse view. The existing cross-project Results notice remains as in SW-WEB-65; no notice link is added.

```xml tyr
<tyr-field name="key">SW-WEB-80</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f512d460-0fd0-446e-a338-31acd8d7ab81" type="sw-req" status="implemented">
```

### When links were reviewed

In a model with a reviewed link type, the web UI's item pane shall have a box **Reviewed links** where a link of the item, or one to it, can have a review that stands. Opened, it shall list those links as the TUI does (SW-TUI-81): the item at the other end, the day and the commit that recorded the review, or why that is not known, what of the item the link is written in changed since, that the commit does not tell who judged, and at most 200 links with the count of the others. Review with no link waiting shall offer **Show reviewed links** with those of the project.

The history shall be read only once the box is opened, again while it is open when the project or its history changes, and no more when it is closed or left. Neither the page nor the server's answer shall name the author of a commit.

```xml tyr
<tyr-field name="key">SW-WEB-92</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c28edb65-aa9c-4dfa-bd23-976024bab083" type="sw-req" status="implemented">
```

### Items of a folder that went

While the folder of the project shown is gone, the web UI shall say under the banner how many items tyr still has (SW-SRV-10), that they are in memory only, and that the text between them, code and pictures are not among them, and offer **Save the items as a file…**.

Once the project is back without some of them, or with some changed, a notice shall say how many of each and name the first five, and say until when they were as tyr still has them. It shall stay, in every window that shows the project, until these items are back or the user chooses **Let them go**, and offer **Save them as a file…**. When all came back as they were, there shall be no notice.

A file shall be saved by the browser, on a click or by the keyboard, and be named by the project and the day.

```xml tyr
<tyr-field name="key">SW-WEB-96</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d51555a6-6a1f-4b35-a20d-04cd2c6d5622" type="sw-req" status="implemented">
```

### Another project's item by its own definitions

Where the web UI shows an item, a document's fields or a link of another project than the one shown, it shall name and draw its fields, values, document fields and reviewed links by the model of the project it belongs to, also when the model of the project shown has a type, a field or a link type of the same name.

- While that model can't be read, and until it is, names and values shall be shown as written, never by the model of the project shown. It shall be read once for all items of that project, and be read again when it changes, when the project is served from another folder and when changes may have been missed.
- After another project is chosen its own items shall not be shown, nor be offered fields and values, by the model of the project shown before.
- A reference in the text or a field of another project's item shall not be called missing because the project shown lacks its target, nor lead to an item of the project shown.
- It shall offer no button that edits such an item or one of its fields, also when the project shown has an item with the same id.

```xml tyr
<tyr-field name="key">SW-WEB-97</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cdf03bd6-56f3-48f7-9d62-81b7914d8c92" type="sw-req" status="implemented">
```

### Go to puts the item named first

Where an item's key, short id or id is typed whole in the web UI's Go to, upper and lower case alike, that item shall come before everything else offered, also when another item's key starts with what is typed or its title holds it, when the item itself is obsolete, and, among the pinned items (`'`), for a pin. What is typed whole changes the order of nothing else.

```xml tyr
<tyr-field name="key">SW-WEB-98</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de72cdd2-f9bf-44d0-9e1e-d1d9c0711cbb" type="sw-req" status="implemented">
```

### Read the coverage at every width

Check's Coverage in the web UI shall give for each rule first how many items have the link, then the rule as the sentence of `tyr coverage`, then the items without it. The sentence shall wrap, also within a long type name, so that in a window from 700 px on no number is cut off or out of view. Where the panes are stacked, Check shall not start below an open tree (SW-WEB-17).

```xml tyr
<tyr-field name="key">SW-WEB-99</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="62b86bb6-866e-44f2-9f3b-74310b0a4e30" type="sw-req" status="implemented">
```

### Taking a review back in the web UI

In the web UI's Review `U` and a **Take back** button shall take back the last review made in this window in the project shown, as SW-TUI-86 says: again the one before it, a group marked at once in one step, whole or not at all, what the files hold deciding, and after a refusal for good the next `U` being about the review before. The button shall be shown where the list says how many were marked, also once nothing is left to review, and only while there is a review to take back. What was marked in another project of the window shall not be touched, and be taken back there when that project is shown again; the event stream's loss and return shall change nothing of it. Like `R` the key shall wait for a letter that follows, so that a typed word takes nothing back; while the answer to a mark or to a `U` is on its way, it shall write nothing and say so, since it would take back another review than the one meant. Once taken back, the link or its group shall be chosen when the list has it, unless the user chose another meanwhile, and a narrowed list that leaves it out shall stay as it is, the notice saying so. The notice of a mark shall end with `U takes it back`.

```xml tyr
<tyr-field name="key">SW-WEB-100</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="975a186b-f584-4a74-9884-aacaa81e8fa0" type="sw-req" status="implemented">
```

### Save a report from the web UI

The web UI shall open a dialog **Report** by a button **Report…** on the first page, beside the files in Check's Results and beside Impact's **Compare**, and by a command of Go to, and save the report made for it (SW-SRV-12) as a file by a download of the browser.

- It shall offer a baseline or a change, the version the baseline is of or the change is since, the results of the run that this tab shows, and the strict judgement, and have a button for a page (HTML) and one for Markdown. Opened in Impact it shall start with a change since the version the list compares with, not one typed and not compared yet; elsewhere with a baseline, of the version the results are judged at where there are any.
- What can't be had shall be absent: a change and the version without version control, the results without files of a run or in another project than theirs, and with a change. With several projects it shall name the one it reports on, and close when another is shown.
- It shall say while a report is made, and then the file's name and size, the report's verdict line, whether uncommitted changes are in it, and the command that writes the same file, or why there is none, with the form as it was. It shall not claim that the browser saved the file, and offer the same file again by a link.
- What it says shall be of the options above it: a change of one shall end the report on its way and take away what was said of the one before; a closed dialog shall end it too.
- Nothing of the report shall be drawn in the app, and the file shall be given to the browser as a type it doesn't draw.
- Tab shall stay in the dialog, no other command of the web UI run while it is open, and closing it give the keyboard back to where it was.

```xml tyr
<tyr-field name="key">SW-WEB-101</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```
