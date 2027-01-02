# Software requirements: editing

```xml tyr
<tyr-item id="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c" type="sw-req" status="implemented">
```

### Create from template

`tyr create` shall render the item type's template (or a built-in one), wrap it with a new id, fields and links in the file's comment style, and append it to a file, insert it after or before another item, or at a line of a source file (SW-CREATE-7), or print it. In a source file, after an item shall be in that item's comment below its close tag, and before one in that item's comment directly above its open tag with its line prefix (`///`, ` * `, `#`), a blank comment line between them, so that both are about the same code; when the item's open tag shares the comment's opening line (`/**` and the tag), the new item shall be a comment of its own directly before that one, and when code precedes the tag on its line, before it shall be refused, naming `after` and `line` instead. In a Markdown file, a `--text` whose first line is a heading (`#### Title`) shall give the title, as `set` takes it, and its level: the title shall keep it, a template that does not use `level` having its title heading set to it, one that does placing it (the built-in template, at `###` without one); with `--title` as well it shall be refused. A text holding a tyr tag outside code, which would end or start an item, shall be refused; one shown as code (between backticks) shall be written.

```xml tyr
<tyr-field name="key">SW-CREATE-1</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="af3051e2-63e0-491a-9aac-09e01caaa7e9" type="sw-req" status="implemented">
```

### Create validation

`tyr create` shall refuse unknown types and fields, invalid or duplicate unique values, missing required fields that it cannot fill in, disallowed file types or paths, disallowed links, and files outside the project root, a new file in a folder that is a link to one outside it too.

```xml tyr
<tyr-field name="key">SW-CREATE-2</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8935eb81-07ed-49d8-a1f2-0ac7a149e479" type="sw-req" status="implemented">
```

### Item text at creation

`tyr create` shall accept the item's text below the title, from an argument or from standard input, and place it in the template's `text` slot, or below the title line when the template has none.

```xml tyr
<tyr-field name="key">SW-CREATE-3</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
</tyr-item>
```

```xml tyr
<tyr-item id="36e71163-08fb-4ce4-84e1-e18b0f10597a" type="sw-req" status="implemented">
```

### Next free key

`tyr create` shall give a field value ending in `#` the next free number after that prefix over all items, and shall fill a missing required unique field whose pattern is a fixed prefix and a number the same way; it shall report the values it chose. `tyr set` shall take `#` the same way in a unique field, and completion shall offer `PREFIX#` values for both.

The core shall decide for every front end which field is a type's key: the field named `key`, else its first unique field, leaving out derived fields and those with a list of values (a type with no other has none). It shall decide the key to offer too: the next free number after the prefix of the nearest numbered key of the type, which is that of the item the new one goes next to, else in its file that of the last item downstream of the same item, of the item above its place or of the first below, else that of the last item downstream of the same item elsewhere, else the prefix most items of the type have, else the one the field's pattern gives. No key shall be offered, counted up from a taken one or from the item a new one is made like, for a type marked `test_function` whose key field has no pattern: it may hold a function's name. Both UIs shall ask for the key whenever they make an item, with that key filled in; emptied, an optional one shall not be written and a required one shall be refused at its question. A key taken since it was offered shall be refused with the next free one offered, every other answer kept; in the web UI's form for chosen text (SW-WEB-47) one that was typed shall stay in its field, with the reason.

An item `tyr create` writes without a key, its type leaving it optional, shall stay without; the result shall say so with the command that gives it one (`tyr set 1a2b3c4d key=SW-BRK-#`, the prefix found as above). The model `tyr init` writes shall require its types' keys.

```xml tyr
<tyr-field name="key">SW-CREATE-4</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1" type="sw-req" status="implemented">
```

### Create many in one call

`create` shall accept a list of items in one call, each with its own title, text, fields and links, inheriting the call's type and file, and write them in order, each seeing the ones before it so that next free keys count up and links may name them; on an error none shall be created, and the error shall name the item. A `line` of an item shall mean the file as it is before the call, whatever the items written before it add, so that several places read once can be given in one call; a line that no item can go to shall be refused before anything is written. Items whose own entries name the same item to go next to (`after`, `before`, or `like` without a place) shall stand there in the order of the list, each answer naming the item it went next to and its lines as they are after the call. The type may be left out around the list where each item names its own; one that names none shall be refused with its number. An empty list shall be refused, and nothing created. On the command line, `--from FILE` (or `-`) shall read the list as JSON, and a single word before the flags that names a file and no type shall be the file. Fields shall also be accepted as an object of names and values, and every result shall carry the new item's key. What the write changed in the check that is about none of the items, such as lists out of date, shall be given apart from theirs, and only what it changed.

```xml tyr
<tyr-field name="key">SW-CREATE-5</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f717bac5-4d24-45e4-8d9b-312f19cc71ad" type="sw-req" status="implemented">
```

### Created tags fit the line width

`tyr create` shall wrap the new item's opening tag as `check --fix` does when it is longer than its file type's `line_width`.

```xml tyr
<tyr-field name="key">SW-CREATE-6</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="96f67ea5-0300-4a08-94fb-11d39b8cf848" type="sw-req" status="implemented">
```

### Create an item at a line of a source file

`tyr create TYPE FILE --line N` and `tyr_create {file, line}` shall put the new item directly above line N of a source file, and above the attributes and decorators directly over it (`#[test]`, `@decorator`, `[Fact]`), each with its arguments, over however many lines these go on; a line among them is that of the code below; in C and C++ above the first line of the whole declaration or statement that the line belongs to (its type, a template's head, attributes, the lines of its arguments, a preprocessor line between), and never between a line that ends in a backslash and the next or in a text of a YAML file (SW-EDIT-34), in a comment of its own in the file's style, indented as the code; when an item's comment ends directly above, the new item shall join that comment at its end, and when a documentation comment holding no item ends directly above (`///`, `/** */`; not the module's `//!`; in a format without documentation comments, such as Python's `#`, any comment but a shebang or encoding line), it shall join that comment in its style after a blank comment line, so that the code's description keeps its summary and the item is a paragraph of its own. A blank line, a line in a comment or a string, a line past the end of the file and a Markdown file shall be refused, saying what to give instead, and so shall a line of C or C++ whose declaration starts inside an `#if` that ends before the line, or in a body whose start tyr cannot tell. Where a macro stands right above the code that may be a part of it, which only the macro's definition tells, the item shall go between them and the answer shall name the macro and its line (`note`). With `expected`, the code of that line as it was read (compared without its indentation; `--expected`), a line that holds something else by now shall be refused as a conflict that names both and where that code is now, writing nothing (SW-EDIT-15). Where several lines of the file read the same, that code shall be the line below the lines around it by indentation, the outermost first, and where these are equal too the file's hash; the line alone shall be refused then, saying what to give. With several items that code is the one on the call's own line; given where nothing is compared with it, it shall be refused. With `items`, the first goes at the line and each later one after the one before it; items with lines of their own (SW-CREATE-5) that name the same code share its comment, in their order. The result shall name the code below the item's comment (`code_below`: its first line of code, cut before its arguments or body), which the text shows as "above `fn name`"; `show` of an item in a source file shall name it too.

```xml tyr
<tyr-field name="key">SW-CREATE-7</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="20c9ed42-c82a-457d-b345-d3a8c8bf99b3" type="sw-req" status="implemented">
```

### Create an item from a document's text

`create` with `prose` (`tyr create TYPE FILE --prose TEXT`) shall make the item of that text of the Markdown document FILE in its place. The text shall be whole blocks (paragraphs, headings, lists, tables, code, quotes, and the entries of a list that is not nested; `markdown::blocks` decides, for every front end) outside every item, standing there once or, with `line`, the first on or after that line, and unchanged since `expected` when given. The item's text shall be that text byte for byte, without the type's template; a heading it starts with is the title, and `title` adds a heading one level below the section's (`###` without one). Fields, next free keys, required fields and links shall be as for any new item; the text and the item shall be written in one write. The answer shall give the number the text starts with where the key is another (`number`, SW-CREATE-26); `check` looks without writing (SW-CREATE-27). A text starting or ending inside a block, a heading alone, holding a heading after its first line, front matter, an item's or document's tags, a list or table of items, or in a file that is not Markdown shall be refused, saying what to give instead; without `like` (SW-CREATE-17), `text`, `after`, `before`, `under`, `first`, `heading`, `doc_title` and `intro` with it too.

```xml tyr
<tyr-field name="key">SW-CREATE-8</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f7e0d976-16ef-4dda-9327-eac251e976d3" type="sw-req" status="implemented">
```

### Several items from a document's text at once

`create` with `items` that each have `prose` (`tyr create TYPE FILE --from FILE`) shall write them in one write of their file, all or nothing, next free keys counting up in document order whatever the order given; texts that overlap, or items of other files, shall be refused, and a refusal shall name `item N of M` and leave the file as it was. The answer shall say what between them is in no item (SW-CREATE-27).

```xml tyr
<tyr-field name="key">SW-CREATE-9</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6dd7e113-e82b-4dbe-9dad-c081b3000f0c" type="sw-req" status="implemented">
```

### Proposed items of chosen text

For whole blocks of a document's text and an item type, tyr shall propose the items to make: one item, one per section of the deepest heading level (the heading its title, higher headings staying the document's), one per paragraph, or one per list entry (as per paragraph, but each top-level entry of a list on its own, with the lists nested in it), a block or entry without any of the type's `required_words` joining the item before it and a leading one staying text; a block that starts with a number of its own (SW-CREATE-26) is an item as one with those words is, and a rule or a comment never is one. A way that gives the same items as one before it shall not be offered, and the first offered shall be per section for headings of one level without numbers in the text below, else per list entry when two or more entries hold required words or have a number, else per paragraph when two or more blocks do, else one item. A proposal whose text holds the type's required words more than once shall be marked ("2 × shall: one requirement per item?"), never split by itself. Both UIs shall offer the same proposals with the same words.

```xml tyr
<tyr-field name="key">SW-CREATE-10</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="c3e1e257-7392-40df-9d7b-b79eeb3b70c8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bfb2989f-6cab-4f38-8435-c524defa9c99" type="sw-req" status="implemented">
```

### What becomes of each chosen block

Before items are made of chosen text (SW-CREATE-10), the core shall say of every chosen block, in the document's order, what becomes of it: the item it starts, the item above that it joins, or that it stays text, with the reason in words (`joined (no shall or must)`, `left out (no shall or must)`; `joined` alone where the way chosen says it, such as one item per section), a heading as one that stays the document's. No block shall be missing. Both UIs shall show these rows before the write, with the number of blocks left out and joined, and shall write the items shown there, with the keys shown there: when the text or the free keys changed meanwhile, nothing shall be written before the rows are shown again.

One way more shall make each block an item whatever its words ("Every paragraph"; where only lists are chosen "Every list entry"), a rule or a comment alone staying text; it shall be offered where it differs from the others.

```xml tyr
<tyr-field name="key">SW-CREATE-25</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
</tyr-item>
```

```xml tyr
<tyr-item id="85129867-158a-4aea-bc1b-c33b0e23f19a" type="sw-req" status="implemented">
```

### The numbers of a text as keys

A key that a block starts with, past a heading's `#`s, a list entry's marker and emphasis, shall be its number when the pattern of the type's key field takes it as written, with something before its digits, and it numbers what follows: a sentence that goes on in lower case (`R-5 applies here`), a list or range of keys, a link and a longer number (`R-5.1`) make it a word of the text. Another form of the number (`R 5`) is none, and no number shall be written another way than it stands.

- A block with a number shall be an item of its own whatever its words, and two such blocks shall make one item per paragraph, or per list entry, the way offered first.
- When every item starts with one number, all differ and no item of the project has it, an obsolete one included, they shall be offered as the keys first, counting up second; `R-05` and `R-5` count as the same number. Else only counting up shall be offered, with the reason and its line or item (`not from the text: R-7 is taken by 1a2b3c4d`).
- An item whose key is not the number its text starts with shall be shown so (`≠ R-6 in the text`), and `create` with `prose` shall say it (`number`). The number stays in the text.
- An item whose text holds further numbers shall be marked, as one with several required words is.

```xml tyr
<tyr-field name="key">SW-CREATE-26</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a690e053-74bf-4709-b994-1f1336eeb492" type="sw-req" status="implemented">
```

### Look at items of a text before writing

`create` with `prose` shall take `check` (`tyr create … --prose TEXT --check`, `--from FILE --check`): the call is checked as it would be to write, refused for the same reasons, and answered with the keys, the lines the text stands on and what `check` would report, saying that nothing was written; no file, note or lock shall be made, on a read-only project too. Without `prose`, with `like`, or in one entry of `items`, `check` shall be refused.

With `items`, the answer shall name, with and without `check`, the text between the first and the last of them that is in no item, headings and rules left out, by line and first words (`left_out`), the first 40 of many and how many more, and how many such texts the file has above and below them.

```xml tyr
<tyr-field name="key">SW-CREATE-27</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8a170d38-5061-48db-a3b5-792349804fc3" type="sw-req" status="implemented">
```

### Create an item under a heading

`create` with `under` (`tyr create TYPE FILE --under HEADING`, MCP `tyr_create {file, under}`) shall put the new item in the Markdown document FILE last in that heading's own text: before the next heading of any level outside items, code and HTML comments (an item's own title ends no chapter), else at the end of the file. With `first` it shall go right below the heading, above its text and items (and below the document's `<tyr-doc>` tag there); under a heading with neither, that is the same place. A blank line shall stand before and after the item, and every other byte stay as it was. HEADING is the heading's text or its whole line, outside items; `line` shall take the first such heading on or after it. Several headings of that text without `line` shall be refused, naming each one's line and the heading around it, and `--line` (over MCP `line`, in the web UI the words `by its line`); one that is not there, naming up to three close ones with their lines; so shall a name that is an item's, a file that is not Markdown or does not exist, `under` with `after`, `before`, `heading`, `doc_title` or `intro`, without `like` (SW-CREATE-16) also `under` without FILE or with `prose`, and `first` without `under`, each without writing anything. With `items`, `under` around them shall put the first there and each next one after the one before it, none with a `heading` or a `first` of its own. An `after` or `before` that names no item but a heading of FILE shall be refused saying so, with `under`.

```xml tyr
<tyr-field name="key">SW-CREATE-11</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="334e16fa-cb8e-4d2e-8739-e1c620ed7c99" type="sw-req" status="implemented">
```

### A new title's level fits its place

In a Markdown document, a new item's title shall be one level below the heading it goes under (at most 6), and next to an item (`after`, `before`) at the level of that item's title (with a new `heading` before it, one below that), unless its text gives the level (SW-CREATE-1). At the end of a file, and next to an item whose title is no heading, it shall have the template's level.

```xml tyr
<tyr-field name="key">SW-CREATE-12</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2559a5cc-ff90-4a22-9409-3c2ce1280b14" type="sw-req" status="implemented">
```

### Say where an item went

`create` and `move` shall answer where in its Markdown document each item stands (`move` in a source file too, naming the code: `above fn a`): as data (`place`: the heading `under` which it is with that heading's `line`, `first`, and the item directly `after` or `before` which it stands) and in words, written by one function for every front end: `under Limits, after SW-PED-1`; `under Limits, after its text`; `under Empty chapter`; `first under Limits, above its text` (or `before SW-PED-1`); `after SW-PED-1`; `before SW-PED-1`; `at the end of lamps.md, under Rear lamp`. A heading whose text the document has more than once shall be told apart by the heading around it, `under Tests (in Limits)`, else by its line. When the item's title is not at the level of the item beside it, the answer shall say so (`its title is level 2; SW-BRK-1 beside it is level 3`). The core shall list a document's headings with what stands under each, or a source file's code with the items above it and its test functions without one (a decorator's arguments over several lines belong to it, and no line of a function's body or of a string is a function; in C and C++ a function is told and named by all lines of its declaration, and is there once), and every place an item can go to, once each, for the front ends to offer, by chapter or in the order they have down the page.

```xml tyr
<tyr-field name="key">SW-CREATE-13</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ba5dc96f-d327-42e0-9e71-14def65a4f72" type="sw-req" status="implemented">
```

### Likely choices of a new item downstream first

The core shall decide in which order a new item downstream of another is offered its type with its link, and its file, so that both UIs show the same: only an order, whose first the user may leave, and no link or value of a neighbour is taken over by it.

First a type whose link the item lacks, one that is required before one the model only wants, an item excused from the link lacking none; then the type that most items directly downstream of items of the same type have; then the model's order. Each type and link type stands once, though the model has several rules of one name.

The file first is that of the item's last item of the type downstream of it, else of the one downstream of the item nearest to it; then come the files that hold the type, the one with most items of it first, and then the others the type may be in: the Markdown documents, also those without items, the source files with items, and last the source files without any, each by path and with how many items it holds (`no items`). They are found by one walk of the project when the list opens, never while the user types, and no file is read for it. Obsolete items do not count, nor does a file the model does not allow the type in. Where no file holds the type, none is the likely one: the terminal UI then starts on the item's own file (SW-TUI-3), the web UI leaves the file as it is. The order shall stay as it is while a list is open or a form is asked in, whatever is written meanwhile.

```xml tyr
<tyr-field name="key">SW-CREATE-14</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="446b97cf-e71b-4b19-9d94-9b3194a766bb" type="sw-req" status="implemented">
```

### The place a new test starts at

The core shall decide at which place of a source file a new item starts, so that both UIs show the same: only which place is chosen first, among all the file has, which the user may leave.

An item asked for after another one that stands at a test (above it, or first in its body) shall start above the next test function without an item below that one, else above the first in the file, else right after the item; after an item that stands at no test, right after it. One downstream of an item shall start so from the last item of its type in the file that is downstream of the same item. With no such item it shall start above the first test function without an item, or at the file's end where every one has its item, or where the file holds items of its type and none of them stands at a test. A test function with an item first in its body has one. What a test function is, is what the places say (SW-CREATE-13).

What was read shall be compared before anything is written: a new item never goes above other code than the place shown, however the file changed meanwhile.

```xml tyr
<tyr-field name="key">SW-CREATE-15</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cd9361b6-be87-4132-b775-186cc5e12726" type="sw-req" status="implemented">
```

### An item like another one

`tyr create [TYPE] [FILE] --like ITEM` (MCP `like`, also for an item of `items`) shall make an item of ITEM's type with ITEM's field values and links upstream; TYPE may be left out, and another one shall be refused. Not taken shall be: unique fields and derived ones; text over several lines; fields and links that an exception of a loaded model (`except`, ADR 0049) reads that excuses ITEM from a required link, those a derived field is computed from included; fields whose type names values that mean decided (`done`, ADR 0063); fields left out of reviews (`suspect: false`); values and links the model does not know or allow; links downstream, to ITEM itself, and to an item that is obsolete, gone or in a project that is not available; ITEM's title, text and obsolete state. No link shall be written to the new item, and no link taken shall carry a fingerprint. What the call gives shall win: a field given is not taken, `+=` and `-=` change the value taken (of a field not taken, the answer still names it as left out), `NAME=` leaves it out, a link given stands in place of ITEM's links of its type, and `LINKTYPE=` takes none of that type. A required field that is neither taken nor given shall be refused, saying why it was not taken; the key shall be the next free one after ITEM's prefix where it is required and ends in a number (SW-CREATE-4). Without a place the item shall go right after ITEM in a Markdown document, and `under` and `line` shall mean ITEM's file; for an ITEM in a source file a place shall be asked for. The answer (`like`) shall name each field and link taken, each left out with the reason, the items that link to ITEM, those downstream first, with the commands that point the link of one at the new item or have it link to both, the listed projects that are not available and may hold more, a note where the item came between ITEM and items below ITEM's title, and each exception that excuses the new item from a link. The rule of what is taken shall be one, for every front end.

```xml tyr
<tyr-field name="key">SW-CREATE-16</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0ab54cb5-bb3d-419e-897c-f14c35471888" type="sw-req" status="implemented">
```

### Split a piece off an item

`tyr create --like ITEM --prose PIECE` (MCP `prose` with `like`) shall make an item like ITEM (SW-CREATE-16) whose text is PIECE, and take PIECE out of ITEM's text where it stands: both or, on any refusal, neither. A heading that PIECE starts with shall be the title; otherwise the title shall be asked for. With `--text` the new item shall get those words instead of PIECE, and the answer shall name what is in neither text then. Each file shall be written once, as SW-CREATE-19 says. PIECE shall be found in the text as it is read, whatever its line ends, spaces at the end of a line and number of blank lines. Refused, with the reason, shall be a PIECE that is not in the text, naming a field that holds it; that occurs several times, naming how many; that starts or ends inside a word, number or sign; that holds ITEM's title where that is a heading, or all of its text; that holds a part of a list entry, table, code, formula, link, reference, comment, quote or emphasised text; that would leave a list entry without its first text; between whose parts a tag of ITEM stands; after which a line would start as a list, quote or heading that was none; and, in another file, one apart from its footnote, from the address of a link's label, or with a relative link that would lead elsewhere. PIECE without the marker of the list entry it is all of shall take the marker too. The lines of PIECE shall go with one of the blank lines around them, a part of a line with one space, or none before the sign that ends a sentence; every other byte of ITEM, its tags and the code around a comment shall stay. The new item's text shall hold every word of PIECE and ITEM's text every other word, checked before the write is kept. `expected` with ITEM's hash shall refuse the split where ITEM changed since it was read. The answer (`split`) shall give ITEM's text now, its title where that changed, the words that led a list which PIECE held all of, how many links to ITEM need a review and how many of its own (SW-CREATE-23), and the items to read again whose links are not reviewed; the findings of both items shall be told, ITEM's with its name.

```xml tyr
<tyr-field name="key">SW-CREATE-17</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2073e7e4-ca68-4b7a-994b-c38a53f51cfa" type="sw-req" status="implemented">
```

### Deal a text out to two items

The core shall cut an item's text into pieces and deal them out to the item and a new one, so that both UIs show the same (`api::split::pieces`).

- A piece shall be a sentence of a paragraph, an entry of a list with what is nested in it, or the whole of any other block, such as a table, code, a formula or a quote. A sentence ends at `.`, `!` or `?` before white space and a capital letter or a reference. Nothing that has a start and an end (code, a formula, a link, a reference, a tag, emphasised text) shall be in two pieces. The heading that is the title is no piece.
- Each piece shall get one of three answers: it stays, it goes to the new item, or both have it. Without an answer it stays; words that lead a list (they end in a colon, right before it) then follow its entries: to the new item with all of them, to both with some.
- Every word shall be in each item that it was dealt to, as often as it was there, and in no other, in the order of the text. A text whose parts would read as something else beside each other, two lists as one too, shall be refused. A heading below the title is a part like another, also as the first of the new text.
- Words that are in neither text, once one was edited, shall be named as they were written, a number or a `not` that a text has elsewhere too; words only moved shall not.
- Words left leading a list that went shall be named.

```xml tyr
<tyr-field name="key">SW-CREATE-18</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8206cde1-e4f8-4693-94f0-a35a073f2e70" type="sw-req" status="implemented">
```

### Split an item with the links to it

The core shall split an item in one write for the UIs (`api::split`): the texts of the item and of a new one like it (SW-CREATE-16), as they were dealt (SW-CREATE-18) or edited, and each link of the project to the item as it was answered: it stays, points at the new item in its place, or leads to both. SW-CREATE-24 has the item's own links.

- Every file shall be written, or on any refusal or error, also at the last link, none. Each shall be written once, a new one, with its folders, before the one the text leaves, so that a write cut off (SW-PLAT-10) names them all; a new file that tyr would not read, since it is ignored, shall be refused.
- Nothing shall count as reviewed by it: a link pointed or added, and each link the new item takes, shall have no fingerprint; a link to the item that stays shall not be touched, whether it was answered or not; the item's own links that were reviewed shall lose that (SW-CREATE-23). No link to the new item shall be written that was not answered for.
- What is not edited of the item's text shall keep every other byte.
- What it is given shall be what was shown: refused shall be an item, or one with an answered link to it, that changed since, by its hash; a link that is gone; and one that is new and was not shown. The files shall be read again first.
- A link may be left without an answer where the review asks about it later. Where links of its type are not reviewed, the split shall be refused, naming the items to answer for.
- Neither text may be empty, and the new item shall have a title.
- The answer shall count the links that stay, went, lead to both and were not answered, and those that need a review, and name the words in neither text and the attributes of links that went which tyr does not know and which are not on the new link. What is shown before it shall name the items of other projects that link to the item, which nothing is written in.

```xml tyr
<tyr-field name="key">SW-CREATE-19</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d0b3ff00-c7c1-432a-b813-518bc46a605e" type="sw-req" status="implemented">
```

### The own links of an item that was split

When a split (SW-CREATE-17, SW-CREATE-19) changes the fingerprint of the item split, tyr shall remove the review of each of the item's own links that is not known to be suspect: a link up, down, into another project, and one whose target cannot be compared now. It was judged with a text that is no longer there.

- Every other byte of the item's tags and links shall stay, as shall every link that is suspect, unreviewed or of a type that is not reviewed. Where the item reads as it did, no review shall go. No link of another item shall lose its review, and nothing shall be written in another project.
- The answer shall count the item's own links that need a review: `create` as `split.own_to_review`, naming their list, how to remove the first (`split.own_hint`), and the types of links downstream that the item has and the new one has none of (`split.lacks`); the split of the UIs, and its form before it, with the others that need one. Undoing the split shall bring the reviews back (SW-CREATE-21).

```xml tyr
<tyr-field name="key">SW-CREATE-23</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16b03083-da1f-4141-8bc0-95968953b0a8" type="sw-req" status="implemented">
```

### Which part keeps the item's own links

Where the item split (SW-CREATE-19) has two or more links upstream that a new item like it takes (SW-CREATE-17), or links downstream, such as to its tests, the split of the user interfaces shall ask of each which part keeps it: the item, the new one, or both.

- With one link upstream nothing shall be asked: both have it. A link that a new item cannot have, to an obsolete item or to one not found, shall stay and be named as not taken.
- A link upstream that nobody answered shall be at both, and be shown so; one downstream shall stay. Where links of its type are not reviewed, nothing being there to ask later, the split shall wait for the answer, and be refused without it.
- Each part shall get exactly the links it was said to keep, whatever the answer without a review: one that stays loses it (SW-CREATE-23), one of the new item never has one.
- An answer shall hold for one link, by its type and the project and id of the item it leads to, and for that item as it was shown. The split shall be refused when that item changed since, or when the links asked about are others by now. The form shall follow as SW-CREATE-20 has it, keep the answers of the links that are the same, and name each that was answered and is not asked about any more, with where it is.
- When a part would have none of the item's links of a type, the form shall say so, and not wait for that.
- With one item for each piece (SW-CREATE-22) all of them shall have the links upstream, each to be reviewed, with no question; one of a type that is not reviewed, and one downstream, shall be asked about for each part.
- A form kept by a tyr that did not ask shall load, with all that was typed and answered.
- The answer shall say how many of these links stay, went and are at both.

```xml tyr
<tyr-field name="key">SW-CREATE-24</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="85d868e4-93d2-481c-ad4f-93067fc782da" type="sw-req" status="implemented">
```

### The form that splits an item

The terminal and the web UI shall split an item in one form of the core, with the same words, order and results in both. It shall show the pieces of the text, the item's own links that are asked about (SW-CREATE-24) and the links to the item, each with the text and code of the item at its other end, and nothing answered; from each answer the two texts, the words in neither, how many links are still to say, how many will need a review, and what is still missing. The split shall wait for something in each text, a title and the required fields, a text whose parts would read otherwise beside each other, and an answer for each link of a type that is not reviewed. An obsolete item shall be refused. A change of the item or of an item that links to it shall be followed: what nobody answered as it is now, an answer with its piece and its link, one whose piece or link is another by now asked for again and named, and the split shall wait until that was read.

```xml tyr
<tyr-field name="key">SW-CREATE-20</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c23a9898-2d24-4eab-aff8-12c08f303faf" type="sw-req" status="implemented">
```

### A split is taken back

The core shall undo a split: every file it wrote gets back the bytes it had, the reviews of its links included, in one write that is made whole or not at all. The answer of the split names what undoes it. It is kept by the process that split, for its last 10 splits, and never written to disk.

It shall be refused, with nothing written and the reason named, when one of those files is not exactly as the split left it, removed ones included, and when a link, a reference or an entry of a list or table elsewhere, also in a project that uses this one or in an obsolete item, leads to a new item; the user interfaces ask beforehand whether it is possible, by the same rule, and offer it only then. Where it is not, they shall be told the reason, the file by its path in the project with `/` between its parts, or that this process knows nothing of the split, as after a restart; and no reason where every item it made is gone, as after the files were put back by `git checkout`. A split during which another program saved one of its files cannot be undone. As the split itself, the undo is a write of the user interfaces alone, in no tool, command or schema.

```xml tyr
<tyr-field name="key">SW-CREATE-21</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9643fae3-dcd9-4253-a2fe-6dc9b86a5547" type="sw-req" status="implemented">
```

### One item for each piece

A split shall, when that is asked for, make one item of each piece that goes to a new one, in place of one item of all of them. The new items stand after the item and each other in the order of the text, each with a title of its own, which is asked for. The first gets the key given, the others the next free ones.

- What is dealt to both, and the line that leads a list, where an entry of that list goes, shall stand in each of the new items; every piece shall stand in one of the texts at least. Each text may be edited.
- For each link it shall be said of each part, the item and every new one, whether the link is about it; none is chosen beforehand, and a link of which nothing is said is not answered (SW-CREATE-20). A link leads to exactly the parts that were said, unreviewed to each new one.
- Where a new item is none any more, since its piece was dealt otherwise or is no longer in the text, a link that was said to be about it shall be asked for again.
- All of it shall be written at once or not at all, and be undone at once (SW-CREATE-21).

```xml tyr
<tyr-field name="key">SW-CREATE-22</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c7ab9d72-972f-488a-b2bc-35b118410c74" type="sw-req" status="implemented">
```

### Add links

`tyr link FROM [LINKTYPE] TO` shall write a link into FROM when the model allows it, inferring LINKTYPE when only one, or only one specific, link type fits, and do nothing if the link exists. A link the model does not allow shall be refused naming the link types allowed between the two types, or when there are none, what the source type may link to (`satisfies → stk`), and `check` shall say the same of such a link in a file. When the model allows the link only the other way round, the refusal shall give the command that writes that one; so shall the answer (`hint` in JSON), with the one that takes the link back, when no LINKTYPE was given and the link written is of a type open to all types while a type that names these two goes the other way. A link from an item to itself shall be refused, and one to an item that has no id or one that is no UUID, saying how it gets one; so shall such a link of `tyr create` and a reference of `tyr ref`.

```xml tyr
<tyr-field name="key">SW-LINK-1</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="579361a5-57f4-4b55-a326-fc811e5b84f5" type="sw-req" status="implemented">
```

### Remove links

`tyr unlink` shall remove the matching links, together with the lines they occupied; a link to an item that does not exist shall be named by its target as written (not cut to an id's length). It shall remove a link whose target is gone, obsolete, in a project that is not available or written as its key, and every copy of a link written twice, and no other link, also where items of two projects have one key or id; a target that is not found shall be taken as the link is written, alone or as `PROJECT:TARGET`. An item without such a link to a TO shall be refused with an error naming both, each by its key or, without one, as the user named it.

```xml tyr
<tyr-field name="key">SW-LINK-2</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7672280c-7dd3-4aa8-a2e2-07c7232f103c" type="sw-req" status="implemented">
```

### Links between many items

With several TO (MCP: several `from`, several `to`), `tyr link` shall link every source to every target, and with `-q QUERY` in place of FROM every item the query finds, as `tyr set` takes one (SW-EDIT-25); `tyr unlink` shall take several TO, and `-q QUERY` in place of FROM: the items it finds without such a link are then counted, and a TO that none of them links to is refused. The word before TO shall be the link type when the model has one of that name. It shall be all or nothing: when one link may not be written, nothing is, and the items in the way are named with why. A link that exists shall be counted, not refused. One to remove that is not there shall be refused, and nothing written: the error shall name each such pair, at most ten and then their number, and, where a TO without a link has one itself to other TO, or else to a FROM, the `tyr unlink` commands that remove those links, if that was meant, one with `--query` for the items that lose the same; likewise where the link type stands after several items. The answer shall give the number of links, items and files, the links by type and target, how many record their target as reviewed or need a review, and what the change added to the check's report by code. A call for one source and one target shall answer as before.

```xml tyr
<tyr-field name="key">SW-LINK-3</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="79550e33-eb07-4dea-905d-6292ec243e36" type="sw-req" status="implemented">
```

### Point links at another item

With `--instead-of OLD` (MCP `instead_of`), `tyr link` shall point the links of its sources from OLD at TO: each in place, keeping its type, of LINKTYPE only when one is given, with one write of each file, all or nothing. There shall be one TO, the last word; the word before it shall be the link type as in SW-LINK-3, and every other word a source; `-q` shall give the sources as it does without `--instead-of`. A link so written shall carry no fingerprint, whatever the old one had, and the answer shall say that it needs a review, or, for a type that is not reviewed, that both items are to be read. A source named without such a link to OLD shall be refused by name, with whether it links to TO already; those that a query finds without one shall be counted, and a query that finds none with one refused. Where a source links to TO already with that type, the link to OLD shall go and the other stay as it was, with its review, which the answer counts; a link to OLD that is written twice shall point at TO once. OLD may be an item that is gone, by the id its links are written with, and OLD and TO may each be in another project; no other link shall change, also where items of two projects have one id or a project is not available; an id that is gone and that links write with several projects shall be refused with each `PROJECT:ID`. A word that is both a link type and an item shall be refused where it could be either. OLD and TO being one item, TO being a source, and a link the model does not allow shall be refused. What the old link had of attributes tyr does not know, or of text between its tags that tyr does not write, shall not be taken over, and be named.

```xml tyr
<tyr-field name="key">SW-LINK-4</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bbba286c-3ee9-4ff2-85fb-03f160c1dc62" type="sw-req" status="implemented">
```

### Careful edits

Every edit shall keep the file's line endings, indentation and comment markers, verify that the result parses back to the intended change, and replace the file atomically. It shall refuse, changing nothing and naming the file, to replace or remove a file that another program changed since it was read, and one reached through a link below the project's root (a symbolic link, on Windows a junction too), naming the real file, and one that its permissions mark read-only; `check --fix` shall leave a read-only file and one changed meanwhile, repair the others and name it in a note. A write that fails shall leave no temporary file, and name the file that was to be written.

```xml tyr
<tyr-field name="key">SW-EDIT-1</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67" type="sw-req" status="implemented">
```

### Undo only what tyr wrote

When a change of several writes fails, every file it changed shall be put back as it was, byte for byte and with its permissions, and a file it made shall go again with the folders made for it; the error shall say that nothing was changed where that may be in doubt. A file that another program saved, deleted or replaced meanwhile, also between two of the writes, shall keep what that program wrote; the error shall name it and say that every other file is as it was. The same shall hold when reading the files after the writes fails.

```xml tyr
<tyr-field name="key">SW-EDIT-31</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="01465e13-d9c3-4287-9d8b-849f99aff2d4" type="sw-req" status="implemented">
```

### Edits keep unknown attributes

Every edit tyr makes (creating items, adding and removing links, assigning ids, rewriting the tag style, moving an item) shall keep attributes it does not know on the tags it does not remove, byte for byte, but for a link pointed at another item (SW-LINK-4), so that later versions and other tools can store data on tags (such as a review fingerprint on a link). An item written again in another file's style, by a move into or out of a source file, shall keep the names and values of these attributes on the tag each was on: the item's, a field's, a link's. A move that cannot keep one, or would lose a field without a name, a link without a type or a target, or the text of a field that has a value too, shall be refused, naming it, with every file as it was.

```xml tyr
<tyr-field name="key">SW-EDIT-2</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="837bb35a-9667-4396-a091-09dabd4e7527" type="sw-req" status="implemented">
```

### Fenced tags when writing

With `tags: fenced`, tyr shall write a new Markdown item with one `xml tyr` block holding its open tag above the text, and one holding its fields, links and close tag below it. It shall add links to and remove them from the block that holds the close tag, remove a block left empty, insert a new item after the closing block of another, and, when rewriting tags, put each run of adjacent tags in one block.

```xml tyr
<tyr-field name="key">SW-EDIT-3</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="81c935ff-cacb-4019-a063-b4d5159bfa36" type="sw-req" status="implemented">
```

### Wrapped opening tags

When a file type sets `line_width` (a model-wide `line_width` sets it for every file type that sets none), tyr shall write an opening tag that would be longer than that many characters (the whole line, comment marker included) with id and type on its first line and every other attribute on a line of its own, indented two spaces, in every format and comment style: a line comment repeats its marker, a starred block comment its ` * `, a Markdown list item its content indentation. Marking an item obsolete and undoing it shall keep the tag in that layout.

```xml tyr
<tyr-field name="key">SW-EDIT-4</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```


```xml tyr
<tyr-item id="24deb66e-6331-467f-a6a2-a973afb88a1d" type="sw-req" status="implemented">
```

### Change fields

The `set` operation, `tyr set ITEM… NAME=VALUE…` (also `-f NAME=VALUE`, as `create` takes it) and the MCP tool `tyr_set` shall change fields of an item, or of many (SW-EDIT-25); an empty value shall remove the field. Every value shall be checked against the model before anything is written: the field must belong to the item's type, its value must suit the field's type, a unique field's value must not be used by another item (the refusal names the next free one when it ends in a number; a value ending in `#` takes it), and a required field cannot be removed. `id`, `type` and `obsolete` shall be refused with what to do instead. A field written as an attribute shall stay an attribute and one written as a `<tyr-field>` node shall stay a node; a new field shall be written as a node when the model's `show` says so (after the other field nodes, else before the links, else above the close tag), otherwise as an attribute. A value holding `<` or `&` shall be written so that it reads back. The rest of the file shall stay byte for byte, line endings included, and removing a field that was added shall give back the file as it was. When a field cannot be written after the title, the text or another field of the same call was, the file shall be put back as it was, byte for byte, and the error say that nothing was changed. The result shall list each field that changed with its old and new value.

```xml tyr
<tyr-field name="key">SW-EDIT-5</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7c2584fc-10f7-47f2-9ec7-5fe171caa675" type="sw-req" status="implemented">
```

### Change multi-valued fields

`set` and `create` (`tyr set ITEM NAME=VALUE…`, `--field`, the `fields` argument over MCP) shall take `name=a,b`, or a list in the object form, for all the values of a multiple field, and `set` also `name+=c` to add values and `name-=a` to remove them. Each value given shall be checked against the field's type before anything is written (`=` and `-=` shall work on a field that holds a value the model refuses, so that it can be repaired), and the field written with its values in their fixed order. Adding a value the field has, removing one it lacks, or giving the same values in another order shall change nothing. `+=` and `-=` on a field that holds one value, `-=` on a new item, the same field twice in one call, and removing the last value of a required field shall be refused, each with what to give instead. The result shall list the values a multiple field gained and lost.

```xml tyr
<tyr-field name="key">SW-EDIT-11</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1406392e-e4fd-466f-9b07-77f64980315a" type="sw-req" status="implemented">
```

### Change title and text

The `set` operation shall also change an item's title and text, so that a wording fix needs neither an editor nor the whole item sent again: `title` (`--title`) shall replace the current title where it is written: all of it, also a first sentence wrapped over the lines of a comment or a title holding inline Markdown (emphasis, a link), every other byte kept, and the rest of the title's last line moved to a line of its own; and refuse when the title comes from a field, or when the new title would run on into the text after it (a first sentence without a full stop). `title` shall be Markdown; one given as it is written, or as it is shown where that would read as another, changes nothing, and `#`s that would close its heading (`Fix #`) are escaped, here as in `create`. `show` shall give the title as written (`title_source`) where it differs from the title shown, and the forms of the terminal UI and the web UI shall offer that one to change, so that `\*all\*` stays as it is when another word changes. Further, `replace` with `with` (`--replace OLD --with NEW`) shall replace a piece of text that occurs exactly once between the item's tags, and refuse, writing nothing, when it is not found, occurs more than once, holds a tyr tag that tyr reads as one (not code within a line), or would change the item's tags, fields or links or another item. In a source comment a line break in `replace` may be given without the comment marker, and a line break in `with` shall continue the comment of its line. The lines of `with` shall stand as they are given, each after the indentation or the comment marker of that line alone: text the line starts with, such as a code span, a list's marker or a quote's, is never repeated, nor taken along by a tag written or removed beside it. Text shall be found also as `show` gives it: without the trailing spaces of its lines and with one blank line for several; the lines the new text keeps shall then keep their bytes, trailing spaces and blank lines included, so that a text with such lines can be changed like any other. A text with tags between its parts shall be refused with how to give the parts. A text that would hide a heading or an item below it shall be refused as in SW-EDIT-8. All parts of one call shall be checked before any is written. `edits` (`--from FILE|-`) shall apply several replacements in order, each seeing the ones before, and write nothing when one fails, naming it; `text` (`--text TEXT|-`) shall replace the whole text, except that in Markdown a title written as a heading shall be kept when `text` does not start with a heading (a text without one is the text below the title, and its first line never silently becomes the title); with `title` it shall be the text below the title: the title first, written as `title` alone writes it, then the text below the title's line (and its setext underline), all or nothing; in Markdown a `text` starting with a heading as well shall be refused (the title given twice). A `replace` whose words are not in the text but in one of the item's fields shall name that field and the `tyr set` that changes it. The result shall give the lines that changed, and list `text` among the changed fields when the text changed.

```xml tyr
<tyr-field name="key">SW-EDIT-7</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1685da31-4904-4d08-b5df-5a878300808d" type="sw-req" status="implemented">
```

### Writes report the check

Every write operation (`create`, `link`, `unlink`, `set`, `ref`, `move`, `obsolete`, `delete`, `review` and `edit_doc`) shall return as `findings` what the write changed in `check --strict`'s report about the items it touched, one line each as `check` prints it without the place (`error[code]: message`, indented in the warning colour in text): with the severity the check without `--strict` gives it, and what only `--strict` reports as a warning that says so: the diagnostics inside the item written (and inside the target of `link` and `unlink`, when local), a new item's `missing-incoming-link` left out; for `set`, one line naming the links of other items to the item that are suspect, with the `tyr review` command for a single one; and a line each counting the references, lists and tables out of date anywhere, by the code `check` reports them with (`stale-ref`, `stale-query`, `stale-table`), but for `edit_doc` when all of a code are in the document and so listed. A line that was already reported before the write, and every line of a write that changed nothing, shall be left out. `set`, `link` and `unlink` of several items or of a query shall give instead what the change added to the whole project's report, counted by code (SW-EDIT-25, SW-LINK-3). `obsolete` and `delete` shall report about the items around the item as well: those it links to and that link to it, and the items and documents whose references name it; `review` about the items whose links it marked; `edit_doc` about the document it changed. `create` with `items` shall report each item's findings once all are written. A write into an external project (`--project`, MCP's `project`, a web UI's write into an external it serves) shall also report, for `set`, `ref`, `obsolete` and `delete`, what the links of the opened project to the items it touched now give: a suspect link, a link to an item that is gone (with the `tyr unlink` that removes it) or to an obsolete one, each naming that project; it shall read that project's own items, as its files hold them then, and no item of the others that project lists, however many. The TUI's status line shall add the first line after what the write did, with how many more there are (`+N more: 4 Check`); the web UI's notice likewise.

```xml tyr
<tyr-field name="key">SW-EDIT-12</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="79019159-f7fe-4c62-94ef-88b444e7d6cd" type="sw-req" status="implemented">
```

### Refuse a write based on a changed item

`show` and `list` with `full` shall give each item's hash (of its type, fields, links, text, whether it is obsolete, and the attributes tyr does not know on its fields and links, which leave the hash of an item without them as it was), `model` with `raw` the model file's, and `doc` with `file` each prose part's (`tyr doc FILE --outline --format json` also each heading's, of its chapter). `set`, `link`, `unlink`, `ref`, `obsolete`, `delete`, `move`, `review` (the hash of the target it confirms, SW-CLI-14), `edit_model` and `edit_doc` (with `replace`: the hash of the prose it replaces; with `move`: that of the chapter, SW-EDIT-30) shall take an optional `expected` hash (one per item, in order, for `set`, `link`, `unlink`, `delete` and `move`, and none with a query; `create` one of the text or the line of code the item is made of or put above, SW-CREATE-7, SW-CREATE-8, or of the item it is like, SW-CREATE-17), `move` with a `line` also that line of code as it was read (`expected_line`), and fail with a conflict, writing nothing, when the item or file no longer has it; the CLI takes `--expected HASH`. Where nothing can be compared with it, as for a document in `set` and `ref` (but for `ref --remove` of one list or table by its `list_hash`), it shall be refused, saying so. Rollbacks after a failed write shall write atomically too.

```xml tyr
<tyr-field name="key">SW-EDIT-15</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7b0d2614-9079-42d6-a6ed-769a087c36a3" type="sw-req" status="implemented">
```

### Move items

`tyr move ITEM… --before ITEM | --after ITEM | --to FILE` (MCP `tyr_move`) shall take items out of their place and put them next to another item, in the same file or another, or at the end of a file, created if missing. Several items keep the order given; `-q QUERY` in place of them shall take what the query finds in the project's order, as `tyr set` takes it (SW-EDIT-25), the answer naming the first 20. The project shall be scanned once, after the last item. An item keeps its id, fields, links and text, so links to it and its review fingerprints stay current: between Markdown files its bytes move unchanged, and in a document what stood right below the item it went after stands there again once it leaves, blank lines at the end and at the top of the file and above the next heading staying theirs; into or out of a source file it is written again in that file's comment style, its fields before its links, each in their order. An item that shares a tag block with other tags, or goes next to one that does, shall get tag blocks of its own; where tags share a line the move is refused, saying so. The move is refused where the item type's files or paths forbid the destination, before an item in a source file, out of lines of a source file that hold more than the item (SW-EDIT-28), and when an item would read differently where it lands, naming the part of it that would, such as a value of several lines in line comments (SW-EDIT-2); then every file is put back. The file an item goes to is written before the one it leaves, so that a move cut off between the two leaves the item in both, which `check` reports (`duplicate-id`), never in neither. A Markdown file left empty is removed; a source file stays, empty, and the answer says so. References to the items now out of date are reported (`tyr check --fix` rewrites them).

```xml tyr
<tyr-field name="key">SW-EDIT-13</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bebb5b27-ed56-46b5-a6c4-9fcdd7d6cf06" type="sw-req" status="implemented">
```

### Move items under a heading

`move` with `under` (`tyr move ITEM… --under HEADING [--first] [--line N] [--to FILE]`, MCP `tyr_move {items, under, first, line, to}`) shall put the items at the place `create` gives an item there (SW-CREATE-11), in the document FILE, else in the one the items are in, refused when they are in several. The items' text shall not change, their titles' level neither, and several shall keep the order given. A move that would leave the items where they are shall write nothing and say so (`unchanged`), and be no error.

```xml tyr
<tyr-field name="key">SW-EDIT-20</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7274b8c-bb5f-4751-8e58-9398475599e0" type="sw-req" status="implemented">
```

### Move items above code

`move` with `line` and no heading (`tyr move ITEM… --line N [--to FILE]`, MCP `tyr_move {items, line, to}`) shall put the items above the code on that line of the source file FILE, else of the one they are in, as `create` places an item there (SW-CREATE-7): above its attributes and decorators with their arguments, in C and C++ above the first line of the declaration that the line belongs to, in its indentation, last in the comment that stands there. The line is the one of the file as it is before the move. A blank line, a comment, a string, a line past the end and a Markdown document shall be refused, saying what to give instead. What moves out of a source file shall take with it the empty comment line that kept it apart from the rest of its comment, a comment that says nothing else, and of the blank lines around that as many below as stand above, at the file's end those above it and at its top those below it, so that an item moved and moved back leaves every byte of a file laid out as tyr does as it was; the blank line that keeps another item from the code below shall stay, and an item put next to one above code shall not take that code from it. The answer shall name the code the item is above now, for a place next to an item too, and a move that would leave the items where they are shall write nothing and say so; an item among the lines of a declaration is not above it, and moves.

What is taken out of a source file, wherever the items go and also when they are deleted (SW-EDIT-9), shall be comment lines and blank lines only: when code stands between or beside the item's tags, when other text or another item shares their lines or the mark that opens or closes their comment, when the line above ends in a backslash, in a text of a YAML file, or when the file's code (the text without comments and blank lines) would not be the same byte for byte without the item, the move or the delete shall be refused, naming the line and the lines to edit, and write nothing. Nor shall the code of the file an item goes to change, or its values (SW-EDIT-34).

```xml tyr
<tyr-field name="key">SW-EDIT-28</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0b7cc107-2d39-4abb-999d-6d82cc370fbc" type="sw-req" status="implemented">
```

### Move a document's chapter

`tyr doc FILE --move HEADING --before|--after ITEM|HEADING | --under HEADING [--to FILE]` (MCP `tyr_edit_doc {move, before|after|under, to}`, also in a `--from` batch) shall move a chapter of a Markdown document, its heading up to the next heading of the same or a higher level with the items in it, next to an item or heading or under a heading, in the same document or another, or to the end of FILE. Moved back to where it was, the files shall have their bytes again, where a blank line stood around the chapter and a line break ended the file. A file that is a link out of the project, or in a folder that is one, shall be refused, as `doc` refuses to read it. Of several headings that read the same, `line` (`--line N`) shall take the first on or after that line, for the chapter to move, else for the heading it goes next to; without it the refusal shall give their lines. A heading named with its own line (`Tests:38`) shall be the one on that line, wherever a heading is named, unless a heading's own text reads so; a line that is not that heading shall be refused with the lines it is on. An item that shares a tag block across the chapter's end shall get a block of its own, and a chapter that holds the document's own tag shall be refused where the other document has one. The items keep their ids, fields, links and text, and both files are written or neither; otherwise, or where the item types' files or paths forbid the destination, or next to what the chapter holds, nothing is written. Lines in code are no headings, in an item's code too, and of an item only its title ends a chapter: a heading its text starts with, not one below other text. Setext headings count as headings, a file left empty is removed, and references now out of date are reported. The answer shall say where the chapter stands now, as `create` does, and where it stood, with what went along, what stayed behind and the levels that changed.

```xml tyr
<tyr-field name="key">SW-EDIT-14</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0687785f-457d-44b1-93ad-8169130325dd" type="sw-req" status="implemented">
```

### A moved chapter takes the level of its place

A chapter moved with `edit_doc {move}` shall take the level of its place: beside a heading that heading's level, `under` a heading one level below it, as its last subchapter, in a new or empty document level 1, so that its heading is the document's title, and at the end of a document that has a title never that level again; anywhere else it keeps its level. Its other headings shall change by as many levels, written as they were (`#`s with the closing ones, an underline while the level has one, else `#`s), and no item, no code and no comment shall change. A place where an item would stand under another heading than before, or where a heading would be deeper than level 6, shall be refused, naming the item, the level and a place that works; beside an item, where the user names the neighbour, items and headings below that then stand under the chapter are named in the answer instead. The core shall list for every front end the places of a document a chapter can go to, down the page with the level at each, those left out counted with the reason, the places of a new chapter in the same way, for one without headings the title at its end, and the chapter's contents: its items, its subchapters and the items below it that stay behind since their title is at its level or a higher one.

```xml tyr
<tyr-field name="key">SW-EDIT-29</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="63efdca5-6d3c-4560-a1c0-bd276907bd7f" type="sw-req" status="implemented">
```

### Say what a change of a chapter does

A write of `edit_doc` that moves a chapter, or renames, adds or removes a heading, shall name each ordinary Markdown link of the project's Markdown files that led to a heading, an anchor the text writes itself (`<a id="x">`, `## Title {#x}`) or a file before and leads nowhere, or to another heading, after it: its file and line, its address, and the other heading if there is one. This covers links in the same document, in others, those in a chapter that goes to another folder, and numbered anchors of equal headings (`#tests-1`). A link in code, one that led nowhere before, and tyr's own references, which `check --fix` puts right, are left out; no link is rewritten. A link that leads nowhere shall be named once, not among the findings of the check (SW-CHECK-42) too; one of a document with items shall come with how to have the check name it until it is mended, where the model does not ask for that. Several edits in one call shall name what is lost at their end, and what each move in them did. A write of `edit_doc`, or of `create` with `heading`, that puts an item or a heading under another heading than before by adding, removing or relevelling one shall be made, and its answer shall name them by the heading they stand under now (`now_under`; the first ones of many, with how many more): the nearest one above of a higher level than their own or their title's, as for a move. A heading that only has a new name puts nothing under another one, and of several edits in one call what stands where it stood before them is left out. The answer to a move shall also say which derived fields change with the document, from which value to which and for how many items. The core shall say the same before the write, for the web UI and the terminal UI, with nothing written: for a move the place, what goes along, what stays behind, the levels, a file made or removed, the fields and the links; for a heading's new name the links, and for any other edit what would then stand under another heading. It shall give a hash of the chapter that `edit_doc` takes as `expected`, refusing the move when the chapter changed meanwhile, and refuse what the write would refuse.

```xml tyr
<tyr-field name="key">SW-EDIT-30</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d" type="sw-req" status="implemented">
```

### Edit the prose of a document

The `edit_doc` operation and `tyr doc FILE --replace OLD --with NEW` / `--add TEXT [--before|--after ITEM|HEADING | --under HEADING]` shall change the prose of a Markdown document without touching its items: replace text outside every item that occurs once in the file (or, given a line, the first place it stands on or after that line), add a heading or paragraph just before or after an item, before a heading or after its whole chapter, under a heading (text after its own text and items, a heading as its last subchapter), or add it at the end of the file (prose removed between blocks leaves one blank line, not the blank lines on both sides of it, and at the end of the file none), creating the file when it is missing so that a document can start with its title and introduction. The answer to `--add` shall say where the text went, as `create` does: under which heading, after which item or chapter, FILE:LINE. A text added under a heading that holds a heading of the same or a higher level ends that chapter: it shall be written, and `findings` shall name the first such heading, its level and the chapter; the UIs, which refuse such a text (SW-TUI-55, SW-WEB-57), shall judge it by the same rule of the core. An edit that would change an item, or prose holding a tyr tag other than a reference, list, query or table, shall be refused without writing anything. No write of a Markdown file, be it of its prose, of an item's title, text or field, or of a new item, shall leave a comment, a code fence or front matter open over what stands below it, where a heading would then be none or an item would stand in a comment: it shall be refused, naming the first such heading or item. Of several edits in one call the document after the last counts, so that one edit may open a comment and another close it. What is written below a comment that was open already is not refused. A comment that is closed, one in code, and one with nothing below it shall be written as given. The core shall write a heading's new name as the heading was written (its `#`s, closing ones too, or its underline) and refuse one that is empty, has several lines or would not read as that heading.

```xml tyr
<tyr-field name="key">SW-EDIT-8</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="efb3af5d-7dd1-47d4-bb5d-b876a0350ade" type="sw-req" status="implemented">
```

### Delete items

The `delete` operation and `tyr delete ITEM…` shall remove one or several items, for items that were never released and for that of a test which goes. From a Markdown file the tags and text of each shall go with one blank line, an entry of a list without blank lines between its entries leaving none there, and the file when nothing else is left in it. Of an item in a source file only its own comment lines shall go, by the rules and refusals of SW-EDIT-28, never code; the file stays, and the answer names one that is empty then. The answer shall name each test function that is left without an item, with its line now, and for each link of an item how many other items, obsolete ones aside, link so to the same target. `FILE:LINE` shall name the item that a line of a file of the project belongs to (its text, its tags and the fences around them), the file given from the current directory or, as the check writes it, from the project's root, and refused where these are two files, so that one of several items with the same id can be deleted: never another of them, while links and references to the id, which then lead to the one that stays, do not refuse it, and with the answer saying where that one is. Several items shall be deleted all or nothing, in any order. It shall be refused, naming the linking items, while any item of a loaded project that is not deleted in the same call links to one of them, so that no link is left leading nowhere, with the file of one in a source file, and deleting them together offered only where all of them can go; and, naming the places (`file:line`) with the `tyr ref FROM --remove ITEM` that removes each, while a reference, list or table of the project outside the items deleted names one, unless `force` (`--force`), which deletes them and answers the `dangling-ref` findings. An item that shares a tag block with other tags shall get tag blocks of its own first, so that every other item keeps its tags, its text and the rest of its bytes; where other tags or text share a line with its tags, or another item opens inside it, it is refused, saying what to do first. A delete that would change another item in any other way, such as leaving it without its closing tag, shall write nothing. An item that its comment does not let go shall be refused before these checks, since no `force` mends that. What a delete would do (what goes, what stays without an item, a target left without such a link, what then dangles) and why it would be refused shall be read from one place by the front ends that ask first. Retiring with `obsolete` stays the way for released items (SW-EDIT-33), and `keep_text` (SW-EDIT-19) the way to keep an item's text as prose.

```xml tyr
<tyr-field name="key">SW-EDIT-9</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e" type="sw-req" status="implemented">
```

### Keep items that a release holds

With `vcs: git`, `delete` shall refuse an item of a Markdown file that a tag holds, unless `force` (`--force`) is given: whether its text goes or stays (`keep_text`), whatever its key was in that version, and wherever its file was, in any folder of the repository; any tag of a commit shall count, also one on another branch, a branch and an untagged commit shall not, nor a tag whose files only link or refer to the item. The refusal shall name the items by the newest tag that holds each and `tyr obsolete`, which keeps the key taken, and, where a reference names one too, that as well, since one `force` overrides both; of several items nothing shall be written when one is refused. Not refused shall be an item in a source file, which goes with its test, one of two items with the same id, and any item where there is no tag or the model has no `vcs`. The id shall be read as elsewhere, upper case or without hyphens too. An item that was released only in a file that is code to the model, or whose name says that it is no text (`.pdf`), is found in the newest tag alone. Where it cannot be known, in a shallow clone whose tags do not hold the item or where git cannot be asked, the item shall be deleted and the answer say so (`note`). Both UIs shall say either in the question they ask first, name the tag, and delete a released item when the user confirms; one tagged after the question was shown shall stay. Git shall only be read, and be asked as often for 100 items as for one, and whatever the number of tags and of projects linked.

```xml tyr
<tyr-field name="key">SW-EDIT-33</tyr-field>
<tyr-link type="refines" target="71c12c16-0c9c-4ca2-a4a9-cf2666f8a773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2b98ab2a-d824-4723-a091-42c35b78bd0b" type="sw-req" status="implemented">
```

### A document in one or two calls

`create` shall write, with the item and in the same call, a section `heading` before it and, for a new Markdown file, the document's `doc_title` and `intro` (`--heading`, `--doc-title`, `--intro`), refusing them for a file that exists or is not Markdown before anything is written; when the item cannot be written, neither the new file with its title alone nor a folder made for it shall stay, and when its heading or one of its fields cannot be written after it, a file that was there shall be as it was, byte for byte. With `heading` the answer shall name what stands under it now besides the item (SW-EDIT-30). `edit_doc` shall take `edits`, several edits applied in order (`tyr doc FILE --from FILE|-`), all or nothing: when one fails, the files are put back, byte for byte, and the error names the edit; a file an edit made goes again with the folders made for it, and no other file is removed. A file they name, as `file` or `to`, that is there but cannot be read as text (not UTF-8, a folder, no right to read it, a link that leads nowhere) shall be refused before anything is written, naming the file and the reason.

```xml tyr
<tyr-field name="key">SW-EDIT-10</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="793fbe5e-46d2-452f-97af-031b20f455b0" type="sw-req" status="implemented">
```

### Write link fingerprints

For a link type with `review: true`, `tyr link`, `tyr create` and `tyr review` shall write the target's current fingerprint as the link's `reviewed` attribute: whoever links one item to one other has reviewed that one as it is, and `create` writes the links of each item given with it, but without it, saying so (`to_review`), while the item's title or text is still its template's (what `check` reports as `placeholder`): nobody has read that pair; nor shall the terminal UI write one on a link to such an item it just created. Several links that one call of `link` writes, from one item to several, from several to one, or from what a query finds, be it one item, shall be written without it, since nobody read each pair, and the answer shall say how many need a review, with the command that lists them; so shall the links that a form of a UI asked for once for several new items. In a form of a UI time passes between the choice of a target and the write, so a link from one records a review only of the text it showed: the call names the target's hash as it was when it was chosen (`to_read` of `link`, one in `links_read` for each `link` of `create`, in no schema), and when the target is another by then, or a form names none, the link shall be written without the attribute, refusing nothing and losing no answer, and the answer shall say so and why (`to_review`). A call is a form's by where it comes from, the terminal UI or a browser's session, never by what it sends; a command, an assistant's call and one with the API's token read and link in one go. Links from several chosen items shall be written without it by both UIs, also when one item is left of them. `tyr review` shall replace an existing `reviewed` attribute or add one after the link's last attribute, and shall keep every other byte of the file, other attributes on the tag included. With `unreviewed` (`tyr link --unreviewed`), `link` shall write a new link of such a type without the attribute, so that it is reported unreviewed until `tyr review` confirms it, and shall say so, its findings naming that command; `unreviewed` shall have no effect on a link that exists already or on a link type without review. A link to an obsolete item shall be written without the attribute, by `link` and `create` alike, as `tyr review` does not review one, and `link` shall not say it is reviewed. One to an item whose file holds an unresolved merge conflict shall be written without the attribute by both, and `link` shall say that it is unreviewed: the fingerprint would be of a text with both sides in it. Links of other types shall be written without the attribute. `tyr check --fix` shall write one only on a link that was reviewed and current before it: where its own change of the target's text would make the link suspect (SW-TREF-22), or where the fingerprint has the older form (SW-PARSE-8). A link that was suspect or unreviewed before it shall stay so.

```xml tyr
<tyr-field name="key">SW-EDIT-6</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a4ea218a-3234-45ff-bd8f-a68d6407150e" type="sw-req" status="implemented">
```

### One pass over a file for many changes

A write that changes several items (`tyr review`, `tyr set`, `tyr link` and `tyr unlink` of many items) shall write each file once, as `tyr check --fix` does where it writes fingerprints, with the bytes that changing the items one by one would write, in every format and tag style, CRLF line endings, a byte order mark and tags in documentation comments included. The time shall grow with the size of the files, not with the items times the size of their file. When a file cannot be written, or would not read back as asked, every file written before it shall be put back (`tyr check --fix` keeps them: SW-CHECK-55) as it was, byte for byte, and the error say that nothing was changed.

```xml tyr
<tyr-field name="key">SW-EDIT-24</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d8527060-e25a-4d8c-b460-9d4bbff04cd7" type="sw-req" status="implemented">
```

### Change many items at once

`tyr set` shall take several items, or `-q QUERY` (MCP `items`, `query`) for all that `tyr list -q` finds in this project, and give them the same fields in one call; `tyr link`, `tyr unlink` and `tyr move` likewise (SW-LINK-3, SW-EDIT-13). A query's obsolete items shall be left out and counted unless the query uses `obsolete`, a query that finds nothing shall be refused, and so shall a query together with items. Everything shall be checked for every item before a file is written: when one item cannot take the change nothing shall be written, and the refusal shall name the items in the way, at most ten and then their number, those with the same reason together. A value ending in `#` shall count up in the order of the items; a plain value for a unique field, a field of several lines, a title and a text shall be refused for several items. The answer shall give the number of items, files, items that had the values already and obsolete ones left out, the changes grouped by field, old and new value (at most 50, each with its number and the first 20 items), the number of reviewed links that turn suspect, the number of new links to review (SW-EDIT-6), and what the change added to `check`'s report, counted by code, with an example of each. An answer about one item named shall be as before.

```xml tyr
<tyr-field name="key">SW-EDIT-25</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="146c16b3-6d2c-460f-bfcd-e78b6d3a04b7" type="sw-req" status="implemented">
```

### Look at a change first

`tyr set` with `--check` (MCP `check`) shall write nothing, take no write lock, run on a read-only project, and answer what the same call without it would do: the items, files and changes, and how many reviewed links would turn suspect, those of other loaded projects included. The call shall refuse what the write would refuse. For one item it shall also say the number that a value ending in `#` takes, and take a new title or text: then it shall answer the changed lines and what `tyr check` would report after the write.

```xml tyr
<tyr-field name="key">SW-EDIT-26</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3d8d5060-6c23-475e-a107-c51976bd432f" type="sw-req" status="implemented">
```

### Change a key where it shows

When `tyr set` changes the key of an item, or of many, by the key's own field or one it is computed of, it shall write the new key in the same write where tyr writes keys: the references, lists, tables and link texts that the change puts out of date, as `tyr check --fix` writes them, and the item's id where a link or reference names it by the old key, in each of several copies of an item too. An item whose id is no UUID, which is written nowhere, shall keep its key while a link or reference names it by that key: the change shall be refused, naming one. Text that was out of date before, or that another part of the same call puts out of date, shall stay as it is. The key and all of these shall be written, each file once, or nothing: also when a file cannot be written, and when one of the files has an unresolved merge conflict, which refuses the change by name of the file. The answer, with `--check` too, where nothing is written, shall say how many places are rewritten and in which files; the places that keep the old key, each with file and line, at most 20, those that then lead nowhere first, then the queries whose list loses the item, and the number of the others: plain words in an item's text or a document's prose (as SW-TREF-22 reads them), a `<tyr-query>`, told apart when its list held the item before the write and does not after it, the model, a reference out of date before, and a link by key that the model does not allow; and each project the model lists that shows it, with the number and the command that writes the new key there. tyr shall change none of these itself. Links stay, since they name the id.

```xml tyr
<tyr-field name="key">SW-EDIT-27</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bbbdefa5-8f88-4a56-b7b0-9cd1e274008d" type="sw-req" status="implemented">
```

### Set a document's fields

`tyr set PATH NAME=VALUE` (MCP `tyr_set`) shall set or remove a field of the document at PATH (from the current directory, or the project root) when no item matches PATH, also of a file of a type the model reads that is no document yet, and of a document named by the id its tag gives or a unique prefix of it; it shall check the value against the model as for items, uniqueness among documents included, and answer with what the write changed in the check (`findings`). It shall write the field into the document's `<tyr-doc>` tag, keeping every other byte, and write a tag where there is none: in Markdown in the file type's tag style below the heading that the document's first line is, written with `#` or underlined (else at the top), both after front matter and the blank lines below it, in a source file in a line comment at its top (after a `#!` line). It shall refuse `name`, `key`, `dir`, `id`, `type` and `tyr-layout`, a title or text, and removing a required field; of `name`, `key`, `dir`, `id` and `type` it shall say where they come from, and name no command that does not set them. When a field cannot be written after another field of the same call was, the file shall be put back as it was, byte for byte, and the error say that nothing was changed.

```xml tyr
<tyr-field name="key">SW-EDIT-16</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9286a9e8-96a3-4909-a4e0-a84845168d3f" type="sw-req" status="implemented">
```

### Derived fields are never written

`set` and `create` shall refuse a value for a derived field, naming its template and every field to set instead (an item's own `key` and `name` fields too; only a document's derived field reads those as the document's path). `check` shall report a value written under a derived field's name as `written-derived-field` (an error), which `check --fix` removes, as its help says, a derived value that cannot be computed as `derive-failed` (a warning), and two items sharing a derived unique value as `duplicate-unique-value`.

```xml tyr
<tyr-field name="key">SW-EDIT-17</tyr-field>
<tyr-link type="refines" target="324e8fac-eb01-4a84-8867-5f94dacf38a1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9f34370f-20fb-4bce-9466-6effe82bd3b6" type="sw-req" status="implemented">
```

### Write fields of several lines

`set` and `create` shall write a `text` or `markdown` field as a `<tyr-field>` node with the item's closing tags, every other byte kept: in a Markdown tag block a `markdown` value shall go between two blocks, as Markdown that renders, and a `text` value inside the block; in a source comment each line shall get the comment's marker. A value holding `<tyr-` shall be refused, and in a Markdown file a `text` line starting with a fence. Removing the field shall leave the file as it was before it was set. On the command line `NAME=@FILE` and `NAME=@-` shall read the value of such a field from a file or standard input. `check` shall warn `heading-in-field` for a heading in a `markdown` value. `show` shall print such a value as a block under its name, the document view under the item's text, and a table cell its first 80 characters.

```xml tyr
<tyr-field name="key">SW-EDIT-18</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="73a18650-9ee5-48ca-b049-c1dbdf2340ab" type="sw-req" status="implemented">
```

### Turn an item back into text

`delete` with `keep_text` (`tyr delete ITEM… --keep-text`) shall remove each Markdown item's tags, fields and links and keep its text in its place as the document's prose, byte for byte, refused for an item in a source file, where text cannot stay as prose, and as `delete` is (linked, named by a reference); an item made with `create --prose` without `title` and turned back shall give the file as it was, and a heading the text starts with (a title's too) shall stay and be named in the answer. A tag block shared with other tags is split first as `delete` does. A line holding both text and a tag, or a tag between lines of the text, shall be refused, saying what to move. Both UIs shall turn an item back only as it was read (its hash), and at once where nothing goes but its id, type and key, or while it is as it was when this UI made it of the text; else they shall first name the fields and links that go, in the same words (`Owner and Status go, and 1 link.` `Turn back into text?`), with the keyboard on the answer that keeps the item.

```xml tyr
<tyr-field name="key">SW-EDIT-19</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3c943c1a-272c-4d93-8361-747647f53bd3" type="sw-req" status="implemented">
```

### An id that two items have names neither

An id that more than one item of the project has (a copied item, or a merge that kept an item in two places) shall name none of them: an item given by that id or a prefix of it shall be refused, by reads too, as `'5fe15014' is the id of 2 items: app.md:2, copy.md:2`, and a write shall also refuse an item given by a key of its own when its id is shared, since the edit finds an item by its id; so shall `log`, which follows an id, and a write that names such an item as a link's target, a reference or a pin. Nothing shall be written then, also not the other items of the call, and `check --fix` shall leave such items. Links to the id shall still reach the first item.

```xml tyr
<tyr-field name="key">SW-EDIT-21</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16e8921d-179d-4592-87f2-c1e15386e54a" type="sw-req" status="implemented">
```

### Items in a blockquote are not written

An item with a tag in a Markdown blockquote (`item-in-quote`, SW-PARSE-6) shall be refused by every write: `set`, `link`, `unlink`, `ref`, `review`, `obsolete`, `delete` and `move`, and as the item that something new or moved goes next to, with what to do (take its lines out of the quote) and before anything of the call is written. The places offered for an item shall leave out those directly before and after it. New items at the end of the file and moving a whole section with the quote in it stay possible, and `check --fix` shall still write ids, link targets and generated text there, but not wrap its tags.

```xml tyr
<tyr-field name="key">SW-EDIT-22</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="48f7b1d0-a075-4faf-b5dd-9597f56a869d" type="sw-req" status="implemented">
```

### No write around an unresolved merge conflict

A write to a file with an unresolved merge conflict (`conflict-marker`) shall be refused as a conflict that names the first one, `a.md:5 holds an unresolved merge conflict; resolve it first`, at the line it has in the file as it is, before anything of the call is written, unless the file has fewer of them after the write: `set --text` over the marked text, deleting the item that holds it, `check --fix` of a generated table. A conflict that a write would bring into a file without one, such as an item moved with it, shall be refused alike, naming the file. Each edit of a call that makes several (`set` with a title and a text) is judged by itself. `check --fix` shall leave such a file as it is otherwise, repair the other files, and still report the conflict.

```xml tyr
<tyr-field name="key">SW-EDIT-23</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="28846a8a-9079-4b73-976c-826d5c0618af" type="sw-req" status="implemented">
```

### Never change the code of a source file

An edit of a source file shall change its comments only. Whatever writes it (`create`, `set` with a key's references in other files, `link`, `unlink`, `ref`, `obsolete`, `review`, `move`, `check --fix`), its code (the text without comments and blank lines, a comment of several lines ending no line of code, but in a language where the end of a line can end a statement, such as JavaScript) shall be the same byte for byte before and after. An edit that would change it, such as unlinking where code stands between `<tyr-link>` and `</tyr-link>`, shall be refused before the file is written, as not allowed, naming the file and the line of the code and saying to put the closing tag above it, with the command that opens the item; a text or value that opens or ends a comment and so changes what is code shall be refused too, and one that would end the block comment it is written into (`*/`; in a language whose comments nest also a `/*` without its end) by the name of that mark, whether or not code would change. In a change of several items or files nothing shall be written then, and of items changed together each one that is why shall be named. `check --fix` shall leave out the fix of a file that would change its code, make the others, and name the file in a note. An edit beside code between an item's tags that leaves that code as it is shall be made.

```xml tyr
<tyr-field name="key">SW-EDIT-32</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="11831052-6c0e-42fe-a203-a6630f3103bc" type="sw-req" status="implemented">
```

### Put no item where a comment changes the file

No operation shall put an item where the file would not read as before with a comment there: `create` and `move`, next to an item, above the code on a `line` or at a file's end, in every language.

- Between a line that a backslash carries on and the next, as in a C macro: refused, naming the line that ends in the backslash and the first line of that code, for `line`. Above that first line, below the last one (or the empty line that ends it) and within a comment of several lines among them the item shall go.
- In a text of a YAML file, a block text (`run: |`), open quotes or a plain value that goes on below: refused, saying which. Between entries, those of a list or map in brackets over several lines too, and above a key it shall go. Below a block text that keeps its blank lines (`|+`) at the file's end no blank line shall be added.

An item that somebody wrote in such a text is still read, and shall be changed and linked there; quotes that nothing closes are taken for no text.

```xml tyr
<tyr-field name="key">SW-EDIT-34</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8f21c465-cbdd-487b-8232-110aeaf456ef" type="sw-req" status="implemented">
```

### Say that a changed item is still decided

A write that leaves an item decided by the same value as before (`done:`, SW-MODEL-31) and changes what it was decided for shall say so in one line of its answer: ``R-4 stays agreed, now with another text (`tyr set R-4 status=in_review` sets it back)``, `… now with another rationale` for a field, `… now without its link refines R-3` for a link it has no more. It shall be information only: nothing shall be set back, and no finding, count, exit status or kind of notice shall differ by it.

What an item was decided for is its type, its text, its fields that count in a review (SW-MODEL-8) but for the status and those with `done:`, and its links. Nothing shall be said of a document, whose fields `done:` does not count, of an obsolete item, of a field whose value the same call gives, also when it is the same one, and where only a field marked `suspect: false`, white space, the place or the level of the heading changed, or a link was added.

It shall be said by `set` of one item and of several, `unlink`, `link --instead-of`, `ref`, a split (`create --like --prose`, and the split of both UIs, which names the items whose links it pointed elsewhere too), with `--check` as `would stay`, in the terminal UI last in its status line, also after the user's own editor, by `tyr edit` before the check's result, and in the web UI in its notice; in both without the command. An item whose id another one has is left out after the editor. Of several items the answer shall give how many and the first three, and the command for those three or, of more, for the first (`still` in JSON, over MCP too).

The command shall set the value that the model lists just before the first decided one. It shall be left out where there is none, where the items differ in it, and where that value is by its name a refusal or a standstill (`rejected`, `on_hold`).

```xml tyr
<tyr-field name="key">SW-EDIT-35</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```
