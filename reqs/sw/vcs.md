# Software requirements: version control

```xml tyr
<tyr-item id="b3159d90-1ad6-4bfe-b206-039018dfd8c8" type="sw-req" status="implemented">
```

### Version control in the model

tyr shall use version control only when the model sets `vcs: git`, shall work without it otherwise, and `tyr init` shall set `vcs: git` when the project directory is inside a git repository.

```xml tyr
<tyr-field name="key">SW-VCS-1</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="2e60b1cf-22cd-424a-bd6c-6b04215401d7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3f17f373-2016-43c0-b2c0-37ca165fcff6" type="sw-req" status="implemented">
```

### Impact of a change

`tyr impact` shall list the items added, modified (its lines changed, or it moved to another file; text moved by changes above it does not count) or removed between two versions, by default the last commit and the working tree, uncommitted changes included, limited to paths when given, and every item downstream of them or linking to a removed one, nearest first; one downstream that changed itself in a way that affects others shall be counted, not listed again. Each affected item shall carry whether the link it was reached by is suspect or unreviewed in the newer version, or was reviewed since the base: its fingerprint is not the one the base version has, so that an undone change is not called reviewed (of several links that reach it, one that waits for a review is named, from however far), and a changed item downstream of another one whether its link there waits for a review, so that the answer says which items still need work. Items downstream shall be found in this project and in the projects its model lists, by the direction each link has in the project that writes it; an item of another project shall be listed, with its project, when it is reached through an item of this one, so that a product names the items of the projects that use it and one of those does not name the product's own. The text shall end with each other project reached and how many of its items. An upstream item whose own link goes down to a changed item across the border of two projects shall be listed apart (`upstream`), and nothing beyond it. Nothing shall be said of a project that only another one lists: a customer's project names no other customer's items (run for the product, with `--project`, it answers as the product). While a listed project is not available, a note shall say that affected items may be there, also with paths. Without paths it shall also list the changed items of each listed external project, compared in that project's own version control with the same revisions when they name the same commits there (its repository is this project's), else at the versions this project's model names of it at those revisions (SW-PROJ-14; without a revision given, also from the version that the last commit names to the project as it is, while the model names another one and is not committed; where it names none, at the same revisions when its repository has these commits, else it shall be left out with a note giving the reason and `tyr impact --project ID`); an external that cannot be compared shall be named with the reason. A modified item whose fingerprint did not change (only fields marked `suspect: false`, or the way it is written) shall be listed as such and affect nothing downstream. An item whose links' review fingerprints alone changed (`tyr review` wrote them; its lines are otherwise the same, in the same file) shall be listed as `reviewed`, unless a link lost its review (SW-VCS-26), apart from the modified ones, affect nothing downstream, and be listed as affected too where a change reaches it. The changed items shall be listed in the order to look at them: now obsolete, in force again (SW-REP-11), modified with another text, otherwise modified, added, removed, modified without affecting anything, reviewed; each modified one shall say what changed in it (text, fields, links, file), and one that affects nothing downstream why. With a head version the links, the model, the names and the marks shall be that version's, so that the answer is the one that a clean checkout of it gives with the same base, whatever changed since: a review made later does not count, nor does an item that came later. Another project shall be read at the version that stands for it there; where that is not known, as it is now, with a note that says so. One in this repository shall be looked for where the models of that version say, and read as that version has it, whatever became of its folder (deleted, renamed, moved, another project's or a repository of its own now) and of its entry in the model; one that the version could not read itself (not there, another id, a model that does not load) shall be not available, as a note says, never the one of now. Nothing outside of the repository shall be read through a place or a link of an old version. A head version whose model does not load shall be refused with the reason, and so shall a path that it does not hold. When nothing changed, the answer shall name the command that shows what a change of an item would reach. Of two items with one id, in either version, each shall be listed as itself (SW-VCS-7), and whatever links to the id shall be affected by a change of either, since the link may mean either.

```xml tyr
<tyr-field name="key">SW-VCS-2</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b211c339-e551-4fe6-ae7d-703894c432cf" type="sw-req" status="implemented">
```

### What refers to a changed item

`tyr impact`, the terminal UI and the web UI shall name, apart from the affected items, what refers with `<tyr-ref>` to a modified item that affects others: each item of the project with the modified items it names, and each line of a document's text outside items. An item listed as changed or affected already, an obsolete one, and the entries of lists and tables, which only show an item, shall be left out. Nothing named so shall count as affected or as suspect: a reference is not a link (ADR 0015).

```xml tyr
<tyr-field name="key">SW-VCS-20</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1" type="sw-req" status="implemented">
```

### A document's fields in the history

`tyr diff`, `tyr log`, `tyr impact` and both evidence reports shall list a document whose own fields changed between two versions as an item of type `tyr-doc`, by its path, with the old and the new value of each field; the rows of `log` and `impact` shall name the values too, in the same words in every front end (a long value only as changed, of more than two fields the first two and how many more).

A document shall be the same one in two versions by its path, unless both give an id and these differ; else by the id its tag gives; else when a new file holds more than half of the items of a file that went, or, without items in either, when their text is the same. One that moved shall say from where. Otherwise the old one shall be listed as removed and the new one as added. A document without fields in either version shall not be listed, nor one whose tag is only written otherwise or got another `id` or `tyr-layout`.

When items have derived fields that read a field that changed, directly or through another derived field, the document's row shall name these and how many items have them; the items shall not be listed as changed for it. The change of a document shall affect nothing downstream, make no link suspect and change no verdict. `--field` shall take the documents' fields beside the items', `--only fields` include documents, and `diff` take a document, by its path or its id, where no item matches. The documents of an external project shall be listed as its items are.

```xml tyr
<tyr-field name="key">SW-VCS-21</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="913dddf3-1468-464f-b49e-7a8fe91f86e2" type="sw-req" status="implemented">
```

### History of an item

`tyr log` shall list every commit that changed an item, newest first, and no other: those after which the item, found by its id, has other lines or is in another file than before. It shall follow the item through a chapter moved, a move to another file, a file split or renamed in one commit, and through merges, for items in documents and in source comments alike. What a branch did shall show in the branch's own commits, and a merge only when the item differs in it from every version it joined (as in SW-VCS-5), so that the log of an item names the commits that the project's log lists with it. Beside these it shall list each merge that did not keep a change that a branch had made to the item (SW-VCS-27), though it left the item as another branch had it, and say below it what of the item is gone, by which commit it came and how to see it (`not_kept` in JSON; a mark on the row in the terminal UI); parts or fields asked for shall limit that too. A merge that kept what the branches changed shall cost at most two more questions to git, and one that neither branch changed the item for none. It shall say when the item has uncommitted changes, by the same comparison; `--depth` shall limit the commits looked at as for the project's log, of those that changed the item. An item copied in one commit and deleted in another, or deleted and later put back in another file, begins at the later one.

```xml tyr
<tyr-field name="key">SW-VCS-3</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9" type="sw-req" status="implemented">
```

### Clear errors without version control

`impact`, `log` with an item or without, and `report` with `--since` or `--base` shall fail with a not-allowed error that says how to set `vcs:` when the model has none or the project is not in such a repository, and with a not-found error when the program cannot be run.

```xml tyr
<tyr-field name="key">SW-VCS-4</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="2e60b1cf-22cd-424a-bd6c-6b04215401d7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="06f582b8-bc8f-4e29-963b-3ce5fba1cb67" type="sw-req" status="implemented">
```

### History of a project or folder

`tyr log` without an item, or with paths, shall list the commits, newest first, that added, modified or removed items in the project or under the paths, each with those items as they were in it (an item whose links' review fingerprints alone changed as `reviewed`, as `tyr impact` lists it), after the items with uncommitted changes; `-n` shall limit the number of commits listed (0, which would list none, shall be refused with `--depth 0`, which gives the uncommitted changes alone), and `--depth N` (default 1000, or `all`) the number of commits of the history looked at, whether they changed items or not. The text format shall print each commit as it is found, and no more history shall be read once `-n` commits are found, the depth is reached or the output is closed. One argument that is not an existing path shall be taken as an item. A merge shall be listed with the items, and the changes of the model, that differ in it from every commit it joined (a conflict resolved by hand, an edit made in the merge), shown against the first of them, or for an item that one lacks against one that has it; a merge without any shall not be listed, since what it brought in shows in the commits that made it.

At its end the log shall say, in every front end, how many of this project's commits it looked at and did not list (`unlisted` in JSON, absent for none): `3 of the commits looked at changed no item and are not listed.`, with paths, `--only`, `--field` or `-w` `changed nothing that was asked for`. Merges shall not be counted, nor a commit listed for what it changed in another project; the counts of an answer and of those that go on from it (`--next`) shall add up to that of one long read. Only where commits that another project lists have dates out of their order may such parts count one of them too.

```xml tyr
<tyr-field name="key">SW-VCS-5</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="21aa8bf9-9dff-470c-9cf1-7958608f14f0" type="sw-req" status="implemented">
```

### Two versions of an item

The `diff` operation shall compare items between two versions read through the version control layer: by default the last commit and the working tree, else a base and a head revision, or the version before one commit and that commit. It shall take one item (a document is one: SW-VCS-21), paths, or nothing for the whole project. An item shall be found in each version by its id, also when it moved to another file, and an item that is no longer in the project shall be found by its id, id prefix or key among the items the two versions changed. The result shall say for each item whether it was added, modified, removed or unchanged and whether it moved, shall leave unchanged items out unless one item was asked for, and shall name both versions. With `summary` (`tyr diff --summary`) it shall give per item only what changed, the names of the changed fields, the links and whether the text changed. For one item with no uncommitted change it shall give the last commit that changed it. The item at the other end of a link shall be named (key, title, place) as the newer version had it, that of a removed link as the older one, here and wherever a log or a report shows the change, whatever it is called since: its key may be another item's now. Where the one version had no such item the other shall name it, and where neither had, the link's target shall be given as it is written. Up to the working tree, and for an item of a project whose version is not known, it shall be named as it is now. An external project's item that has no history shall be refused (SW-VCS-12), as shall a model without version control.

```xml tyr
<tyr-field name="key">SW-VCS-6</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47989c3a-cdf9-4316-aca3-aabdcbbd5112" type="sw-req" status="implemented">
```

### What is compared in an item

tyr shall compare the two versions of an item itself, not through the version control system's diff: its fields by name with the old and new value as written, including its type and whether it is obsolete; its links as added and removed, by link type, target and project, and as reviewed when the link is in both versions with a new fingerprint, or as one whose review was removed (SW-VCS-26); a multiple field's values in another order as unchanged, and its change as the values gained and lost, with those the model does not take (any longer) as they are written; any other value as long when either version has a line break or more than 40 characters, by one rule that every front end and the reports follow: a long value is compared as the text is and shown whole or with the lines around each change, a short one as its old and new value on one line; and its text as a line diff in hunks with line numbers, in which the changed words of replaced lines are marked when the lines resemble each other. A word diff of the whole text shall treat a paragraph that was only wrapped differently as unchanged. It shall give the kept and added words with the white space of the new text, and lines removed whole (a paragraph, entries of a list) with their own line breaks and blank lines, wherever they stood; a word removed within a line or at its end, and a single line that another replaced, shall make no new line. Removed words that ended the old text shall be set apart by white space from the word before them and from the words that replaced them. On request, changes in whitespace only shall be ignored, the comparison shall be limited to some parts or to named fields, of any project compared, and the number of unchanged lines around a change shall be set. An item whose lines differ while fields, links and text do not shall be reported as changed in form only. Where a version holds two items with one id, an item of the other version shall be the one with its key, else the one in its file, of several the one with its text; each other one shall be added or removed. An item that has its id alone in both versions is one item, whatever changed in it.

```xml tyr
<tyr-field name="key">SW-VCS-7</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe646c77-3bc7-48a0-8f27-79fede5f5410" type="sw-req" status="implemented">
```

### A review that was removed

Where a link is in both of two versions of an item and has no longer the fingerprint it had, nor another link of the item with that type and target one, `diff`, `log`, `impact` and `report` shall say that its review was removed, in every front end: the link as `~ TYPE → TARGET (review removed)` (`change`: `unreviewed` in JSON; the report `review removed: TYPE → TARGET`), and the item as modified, with `review removed` among what changed in it (`parts`), never as reviewed, though another of its links was reviewed, nor as changed only in the way it is written. The report's summary shall count the reviews removed. A value that is no fingerprint shall count as none. A fingerprint written another way (other quotes, another place in the tag), a link that never had one, and one that went with its link shall not be said to have lost a review; an item of which only the way it is written changed shall not be called reviewed.

```xml tyr
<tyr-field name="key">SW-VCS-26</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f28bf03f-7084-4752-b655-a668bdcb5d8c" type="sw-req" status="implemented">
```

### The diff command

`tyr diff` shall take an item or paths as `tyr log` does (with paths it shall compare each item that stands in them in either version, so also one that was moved out of them), `--base`, `--head` and `-c` for the versions, `--only` for parts and `--field` for fields, `--query` for what a query finds (SW-VCS-25), `-U` for context lines and `-w` to ignore whitespace. `--style` shall choose how the text is laid out: `unified` (the default), `side-by-side` with the old text left and the new right, wrapped to the terminal's width, or `words` as one running text with removed and added words marked, by colour or, without colour, by `[-…-]` and `{+…+}`. Fields and links shall be listed before the text in every style, a long field (SW-VCS-7) with its change below its name, indented, laid out in that style with the context lines asked for. Columns shall be counted as a terminal does: a wide character takes two, and a combining mark stays with its character. `--format json` shall give the whole result, and `--exit-code` shall make the command exit with 1 when something differs. A version given in place of the item (`tyr diff HEAD~1`) shall be refused with the `tyr diff --base` that compares with it. The operation shall also be an MCP read tool. `--markdown` (command line only) shall write the changes as a draft of release notes: what is new, changed (with the changed words marked), now applies and no longer applies, of all items or those of `--query`, by title and key, with the reason where an item did not change itself; what makes it incomplete shall stand where a reader of the notes sees it, and in comments that it is a draft and no evidence, the command, and what is left out, counted.

```xml tyr
<tyr-field name="key">SW-VCS-8</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="f18049b0-19ee-4c5d-a367-7ef132c1f64d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f177fe2e-48e8-4a0b-8699-cf44a8a22a11" type="sw-req" status="implemented">
```

### What a limited diff leaves out

A diff limited to parts, to fields or by ignoring white space (`only`, `fields`, `ignore_whitespace`) shall not say of an item that it did not change where it did in a part that was not asked for. Of one item it shall say what did not change and what did: `No link of SW-1 changed from 1a2b3c4d to working tree (its text did)`. Of several it shall count the items that changed only in such parts, and those listed that changed there too, and name the parts (`not_shown` in JSON, with what was asked; absent where nothing is left out; `white space` where it was ignored and words of the text did not change, or lines beside them differ in it alone), those of other projects it compares included. Limited to paths, a diff without a change shall name them: `No item in reqs/ changed`. The terminal UI shall say the same.

Whether something differs (`--exit-code`, `unchanged` of an item in JSON) shall be told of the parts asked for alone.

```xml tyr
<tyr-field name="key">SW-VCS-33</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1673d887-70f0-49f1-8d0d-15dcad8e7ba2" type="sw-req" status="implemented">
```

### One commit from the version control layer

The version control layer shall give, for a revision, its commit and the files that commit changed with handles to their contents before and after: every file as added for the first commit, and a merge compared with the line it was merged into. An unknown revision shall be reported as not found.

```xml tyr
<tyr-field name="key">SW-VCS-9</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="2e60b1cf-22cd-424a-bd6c-6b04215401d7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5dcfb12d-9802-40e9-833c-8d870dc318b7" type="sw-req" status="implemented">
```

### Log with diffs

`tyr log -p` shall show under each commit what it changed, as `tyr diff` gives it for that commit: for an item's log the item, for the project or paths each item the commit changed there, and the uncommitted changes first. The options of `tyr diff` for parts, fields, layout, context lines and whitespace shall apply and shall imply `-p`. When the comparison is limited to parts or fields, or ignores whitespace, commits that changed nothing compared shall be left out, and `-n` shall count the commits shown. In the text format each commit shall be a rule across the width holding its id, date, summary and author, cut to the terminal's width and whole when the output is not a terminal; the uncommitted changes shall have a rule of their own; and every line of an item's diff shall stand behind a gutter under the item's line. Each commit shall be printed as soon as it is ready, for an item's log too. The `log` operation shall carry the diffs in its result when asked.

```xml tyr
<tyr-field name="key">SW-VCS-10</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8b5fed53-0f6c-4d15-b009-8027e0b7913d" type="sw-req" status="implemented">
```

### Model changes in diff and log

For the whole project with every part compared, `tyr diff` and `tyr log` shall list what a change did to the model file, a line each: a path to the setting with its old and new value (`links[satisfies].review: (none) → true`), entries of a named list (item types, fields, link rules) by name, added or removed; several of one name (the rules of a link type) one by one, each with its own earlier version (the same rule, else one between the same types) and its place among them, for a removed one its place before (`links[verifies#2]`); a list of values too long for a line as those that came and went (`values: + crimson, − red`), some of each however many there are, or as the same in another order; two values too long for a line shall never look alike; comments and layout alone are no change. `log` shall list a commit that changed only the model; the Log of both UIs shall mark such commits (`model`, or `model, 2 items`) and show the lines with the commit. `tyr impact` shall say in every front end, in a line of its own, that the model changed between its two versions, with the `tyr diff` of those versions, and of the project asked about, that lists how (`model_changed` in JSON, the line): exactly when that `diff` lists a change of the model, a definition taken from another project included, also where no item changed and whatever paths are given; a model of a listed project of which nothing is taken is not asked.

```xml tyr
<tyr-field name="key">SW-VCS-11</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9da51da3-2803-4f55-abad-cd6ce59057d0" type="sw-req" status="implemented">
```

### External projects in diff and log

For the whole project, `tyr diff` shall compare each loaded project that the model lists (SW-PROJ-15): its uncommitted changes against its own last commit, or against the version this project's last commit names while the model names another one and is not committed, and for versions given, only when its repository is this project's or this project's model names the `version` of it at those versions (SW-PROJ-14), which are then compared (else a note names it), and `tyr log` shall list these projects' uncommitted changes and commits with the items they changed, by date among the project's own; their items shall be marked with their project, a commit of a repository both share (two directories of one work tree, as the version control tells; another worktree has its own last commit) shall be one entry, an external project's history being read only as far as the log reaches, commits shall be ordered by commit date, a commit of another repository shall carry its project (the TUI compares it there), and an external project whose history cannot be read shall be named with the reason, as `impact` does. An external project without `vcs:` of its own shall be read through the version control of the project that opened it (also in `impact`); when its directory is not in such a repository, `diff` and `log` shall leave it out without a note. `tyr diff ITEM` of an external project's item shall compare it through that project's version control in the same way, the versions named by revisions of that project's history, which are this project's when both share a repository. A revision that only this project's history has shall be refused with the reason. `tyr --project ID diff` (MCP `project`) shall compare the whole project through that project's version control, as `--project ID log` and `impact` read its history; `review --list` shall give a suspect link to such an item its `reviewed_version`, a commit of that history, which `diff ITEM --base` takes, in every front end.

```xml tyr
<tyr-field name="key">SW-VCS-12</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7812c71b-bf8a-4ef0-aa2d-f39ada53e196" type="sw-req" status="implemented">
```

### Go on where a log stopped

A log (`tyr log`, MCP `tyr_log`) that stops before the beginning of the history, at its depth or its limit, shall say how many commits it looked at and how far back (the date of the oldest), and give `next`: passed back with the same other arguments (`--next`), it shall list the commits after those, without the uncommitted changes, so that the answers one after another list what one long answer lists, also when commits were made in between and with external projects' commits interleaved. A depth of 0 shall look at no commit: the uncommitted changes only, with the `next` that lists the history from the newest commit, and that `next` given with a depth of 0 again shall be refused. The text output shall end with the command to go on and with `--depth all` to read all of it. An item's log shall go on in the files the item was in where it stopped, though the item moved since. A `next` that tyr did not give, one given for another item, other paths or other diff options, or one whose commit is not in the repository, shall be refused with how to start again. `next` shall hold where each history stopped in the version control's own terms, which nothing outside the version control layer reads.

```xml tyr
<tyr-field name="key">SW-VCS-13</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af" type="sw-req" status="implemented">
```

### The reviewed version, from the review on

Finding the version a suspect link was reviewed against (SW-CLI-14) shall start at the commit that last wrote the link's fingerprint into the file the link is in, the fingerprints of one file looked for together, and, when the target has that fingerprint there, name the target's last change at or before that commit: the version reviewed. It differs from the newest change after which the target had that fingerprint only when the target came back to the reviewed text after the review, with the same diff; naming that one instead is left open for a future version. Otherwise (the link's fingerprint not committed, the history rewritten, the target not in its file there or not as reviewed) it shall read the target's commits from the last one, following it by its id (SW-VCS-3), and name the first after which the target has the fingerprint, as far back as the target's first commit, no count limiting it. So it names a commit that changed the target, never one that only moved the lines around it. Since a fingerprint also depends on the model (the values a field can have, which fields count, an item type's name), a version shall be compared by the model as it is now and then by the models of the time: that of the commit that changed the target, that of the commit that wrote the fingerprint, that of the last commit and, when none of them gives it, every other model the project's history holds, under either name of the model file, each with the definitions it took from projects in the same repository then. So a renamed value, field or item type does not hide the version reviewed. A model of the time that does not load shall be passed over. When no version is found, the reason given shall name what may have happened (the review came before the commit, the history was rewritten, the model of that time is not found) and not claim one of them. Each list of commits, each version of a file and each model shall be read once for all the links looked up together.

```xml tyr
<tyr-field name="key">SW-VCS-14</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed" type="sw-req" status="implemented">
```

### Items made from a document's text in diff and log

`diff`, `log`, `impact` and `report --base` shall mark an item added to a Markdown document whose text stood there as prose in the version compared with (`prose`), with the words removed and added on the way and a title heading the item added, and shall diff its text against that prose, so that a reviewer sees which words changed, if any, not the whole text as new; and likewise an item removed whose text stays there as prose. A text counts when its blocks, compared without whitespace differences, are the same as the blocks no longer prose, or keep at least two thirds of the words of both (above 200 such blocks in one file, only the same); several items made from one block, split by hand first, count together (at most 8, in a file with at most 50 such blocks and 20 items not matched alone). An item from another file, or in a file added by the change, shall not be marked. Every front end shall say it in the same words, from the core: "made from the text, wording unchanged" (or "N words changed", ", title added") under the item, "(made from the text)" in a row of changes, and "turned back into text" for the reverse.

```xml tyr
<tyr-field name="key">SW-VCS-15</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ec4b6f98-45ac-4ebc-a26c-18cca9b8c6c5" type="sw-req" status="implemented">
```

### The log since a date

`log` with `since` (`tyr log --since DATE|REV`), for an item, paths or the project, shall list only the commits that are not in the history of the commit it names: a commit, branch or tag, or for a date the last commit made by then on the line of the last commit, so that a side branch joined since is listed whole. A date shall be a day (its beginning), a day with a time and a zone, else the local one, `today`, `yesterday`, or `N days ago` in minutes to years. The answer shall name the commit it became (`since` in JSON), before the uncommitted changes, which are listed as without it. A date before the history begins shall be refused naming the first day and commit, in a shallow clone with the command that gets the rest; so shall one still to come, and what is neither a date nor a version, naming the forms there are. `next` shall go on from the same commit, whatever a date such as `1 week ago` means by then. An external project in a repository of its own shall be read from its version at that time, all of it when it begins later, and when it is cut off, which a note shall say. `date` of `since` shall be when the commit was made there, which chose it.

```xml tyr
<tyr-field name="key">SW-VCS-16</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0ee3eb32-e0b0-4c3c-b0d1-1bc843dccabb" type="sw-req" status="implemented">
```

### The history of one long file in linear time

Comparing two versions of a file for the project's `log`, `diff` and `impact` shall take time that grows with the size of the file, not with the square of its items, so that the history of one file of thousands of items is read in seconds: the lines of an item shall be found without going through the lines before it, and the text outside the items (which an added item may have been made of) without a look at every item for each line. They are the whole lines from its opening tag to its closing tag, each with its line end (`\n` or `\r\n`; a lone `\r` ends none), also after a byte order mark and on a last line without a line end.

```xml tyr
<tyr-field name="key">SW-VCS-17</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="741b1eea-a2c6-4901-a8aa-e007f81da190" type="sw-req" status="implemented">
```

### A repository hidden among a project's files

A folder among the files of a project can be laid out as a git repository (`HEAD`, `objects` and `refs`, no `.git` folder), also in a clone, and its settings can name programs that git starts. tyr shall not let git use such a repository (git 2.38 and later): it shall start nothing its settings or hooks name and read no history there. What needs history shall fail with a not-allowed error that names the folder and says what to delete; a report's stamp shall name it as its `problem`, and what covers external projects too shall name such an external project with that reason, also one without `vcs:` of its own. A repository with a `.git` folder or file, so also a worktree, one of a bare repository too, and a submodule, shall be read as before; the guide shall say that its settings are trusted as git trusts them.

```xml tyr
<tyr-field name="key">SW-VCS-18</tyr-field>
<tyr-link type="refines" target="fda65c7d-010c-4f20-aba0-6ebfcdc3a8ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="21a84a45-0952-4a3c-b540-934f9dbf4731" type="sw-req" status="implemented">
```

### Tags and branches from the version control layer

The version control layer shall list the tags and the branches of a repository, those of its remotes too, newest first (a tag by when it was made, a branch by its last commit): each with its name, its kind, the commit it names, also through an annotated tag, and a revision that reads that one alone where a tag and a branch share a name. A name that only repeats another (`origin/HEAD`) and a tag of something other than a commit shall be left out. A repository without commits, and a backend without such names, shall have none.

```xml tyr
<tyr-field name="key">SW-VCS-19</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a6e30435-a442-4df7-bac1-c90eb1ad3f0b" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### What git was told not to look at

For a project with `vcs: git`, a difference between the work tree and a commit in a file the project reads (one it scans, its model, an ignore file or the model of a directory in it) shall be seen by whatever compares the two (`diff`, `impact`, `log`, `report --base` and `--since`, `events`, `review`, `--stamp`, the version of another project, both UIs), also where git was told not to look at the file or a setting hides it: marked `assume-unchanged` or `skip-worktree`, marked as binary by an attribute, ignored only by the user's own rules (`.git/info/exclude`, `core.excludesFile`) or by an ignore file that ignores itself, or of the same size and time where git is set to compare no more (`core.checkStat`, `core.trustctime`) or to ask a file monitor. A file whose line endings alone git converts shall be no change for it. Nothing git keeps for the user shall change. Where an ignore file or a model in a directory differs between the versions compared, the items of files that only one of them reads shall be listed as added or removed, though the files are the same.

A file that git leaves out of the work tree (a sparse checkout) shall not be taken for deleted. Its items shall be in neither version of a comparison with the work tree, and one line shall say how many such files differ from the base, naming at most three; with `--head` they are compared as any other. `events` shall say how many files of the project are left out, since their items are not judged, and a stamp shall count them (`left_out`). A file git was told to take as unchanged that is gone, but not left out, is deleted.

This shall take at most one more run of git for a comparison, and none for each file.

```xml tyr
<tyr-field name="key">SW-VCS-22</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="71f95ec6-688c-47be-ad47-379a4df7236b" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### One state for one command

Within one command, or one operation asked of a server, tyr shall ask version control each question once, so that every part of an answer speaks of the same commit and the same files, those at its start, and the number of times it starts git does not grow with the items. A command that waits for the user or goes on while the history changes (`tyr tui`, `--tui`, `tyr webui`, `tyr mcp`, `tyr edit`, `create --edit`) is none of these as a whole; each operation a server runs is one, and so is each judgement of test results, each Impact and each list of Review of the terminal UI.

Nothing of it shall be kept for the next command or operation: a commit, a switched branch, a moved tag, a file changed, added to the index or marked there shows in it. Once tyr wrote a file, what git says of the work tree shall be asked anew within the same command, and once it got the write lock, or read results from a pipe to its end, everything, since a commit may have landed meanwhile. A commit that lands between two questions shall not hide a change: files that differ from the commit asked first are changed, also where the new commit has them so. What tyr looks at itself, past git's word (SW-VCS-22), shall be looked at each time, by what git said once. At most 32 MB of answers shall be kept; what is more is asked again.

```xml tyr
<tyr-field name="key">SW-VCS-23</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="54fe6f2f-6a55-4bef-a6f7-04de25662adb" type="sw-req" status="implemented">
```

### Follow a history without asking

Both UIs and `tyr mcp --port` shall notice within a few seconds that the history of a project they read changed, one with a `vcs:` of its own, in its work tree or in a further one of its repository: a commit, a switched branch, a file added to the index, a fetch, and a tag or branch set, moved or removed, also one in a folder (`release/v1`). What they show of the history is then read again. A change made while something is computed from the history shall be noticed after it, never lost.

While nothing changes, they shall start no program for it: git is asked where the repository is once, and again only when it may be another (`git init` in a folder nearer to the project, a `.git` that became a file or leads elsewhere, another `vcs:` in the model), or, where git could not say, when the files are next walked or read again.

```xml tyr
<tyr-field name="key">SW-VCS-24</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="378bda14-6981-4735-afd3-3aa9f78cc71c" type="sw-req" status="implemented">
```

### A diff limited by a query

`tyr diff --query QUERY` (MCP `query`) shall list the changed items that the query finds in the old or the new version, as `tyr list --query` finds them in a checkout of that version, `selected`, links, derived fields and other projects at their versions included (SW-PROJ-14; a nested repository at the commit recorded for it), and the items it finds in one of the two only, marked as come in or gone out, also when they did not change themselves, then with what did it: their document's fields, a derived field, a selection item. The items at the ends of their links shall be named as without a query (SW-VCS-6). Without `--base`, another project shall be compared from the version that stands for the last commit. With paths, an item shall be in them in either version; an item given beside a query shall be refused, and `--tui`.

It shall name the query first, and last give how many items the query finds in each version (where something was not compared, none in the versions compared, never none in either), how many it finds changed only in parts not asked for (`--only`, `--field`, `-w`), with their names, what new items have in such parts, how many changed items it does not find, by type (also those in files that the model here does not read), and the number of the models' changes, also when it lists nothing. What brings an item in or out shall be shown also in a field not asked for.

Where a version of a project it could match, or with paths one it follows links into, is not known, a model does not load, the query can be asked of one version only, or an item it finds has no id, the result shall say first and last that it is incomplete and why (`incomplete` in JSON), and no item shall be called come in or gone out by it; changed items of which it is not known whether the query finds them shall be counted apart. A project that is not compared and whose model has nothing the query asks for shall be named with what is not shown. A query that can match in neither version shall be refused. `--exit-code` shall answer for the changes as if no query were given, and exit with 1 where the answer is incomplete.

```xml tyr
<tyr-field name="key">SW-VCS-25</tyr-field>
<tyr-link type="refines" target="f18049b0-19ee-4c5d-a367-7ef132c1f64d"/>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
</tyr-item>
```

```xml tyr
<tyr-item id="99896054-d3ec-449c-b061-a1dc2807879f" type="sw-req" status="implemented">
```

### What a merge did not keep

`tyr diff --commit` of a merge shall say, below what it shows of any commit, what the merge does not keep of what the branches it joined changed since they went apart. Each item shall be compared by its id, wherever it stands, part by part: its type, its text, each field and each value of a multiple field, each link and its review, and whether it is obsolete. Told shall be:

- what one branch changed, added or removed and the merge has as it was before, or not at all, unless another branch changed the same part to what the merge has: somebody decided that. Of a text that the two branches of a merge changed in lines that are not next to each other, where the merge has that of one, the other's change shall be told all the same, if it is known which lines each changed: nobody had to choose;
- what every branch still had and the merge has not;
- an item that one branch made obsolete or removed while another changed what a review of it looks at;
- an item that is decided (a value under `done:` in the model) with another content than on any branch that has it decided so, such as an agreed text that another branch reworded (`joined` in JSON): nobody decided that content. Content is the type, the text and the fields that count in a review, but not how far the item is (a field with `done:`, `status`). Where a branch or the commit they went apart at has the two together, nothing shall be said of it, nor of a value that no branch has: it was given in the merge, to what stands there;
- likewise a review that a branch recorded since they went apart, of a link whose own item another branch changed in its content since then. A review older than that shall not be told, nor one that only has the older form of its fingerprint on a side: an item may be reworded without its own links being asked about (SW-CHECK-9).

White space, a move of the item and what tyr writes itself (the text of a reference, the rows of a query) shall be no change. An item, paths or parts given with the command shall limit it, a query shall not. Where a merge joins more branches than two, each pair shall be compared; where two branches went apart at two commits, since each had joined the other, what these have together shall be the start, else only what holds against each of these shall be told.

It shall name the commit of the branch, the item and the parts, with the `tyr diff` that shows them (`not_kept` in JSON), and never say alone that no item changed. Where the clone lacks commits that are needed, or more than eight branches were joined, it shall say that this is not known, and why. It shall compare the project's own items, only read the repository, and answer nothing of a commit that is no merge: what a squash, a rebase or a fast-forward lost can't be seen. The exit status shall not depend on it.

```xml tyr
<tyr-field name="key">SW-VCS-27</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="da8e7620-2c92-4dd3-9417-d5da1cf4cded" type="sw-req" status="implemented">
```

### History of an item that is gone

When no item here or in a project that this one uses is called what `tyr log` was asked for, and the project has `vcs: git`, the history shall be searched for the item that had this key or id last, found by its id then: under `S-3 is not here any more`, the log shall say whether a commit removed it, which one, a merge did not keep it, or it is removed and not committed yet, show the item as it was last written, and list its commits as those of any item (`gone` in JSON). An item that has another key since shall be named by it. A key that another item has now is that item's. When the item went and another one with its id, which was there beside it, stayed, the log shall say so, name that one, and list the commits of the item asked for alone.

The search shall take 2 s at most: where time ends it, the answer shall say that the item is not here and how far back the history was searched; no git shall run on, then or when the reader stops. A clone that git fetches old files for as they are read shall not be searched, and the answer say so. A name that no item can have shall not be searched for, and where nothing is found, the error shall be as without a history. No other command searches.

```xml tyr
<tyr-field name="key">SW-VCS-28</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9e13d790-2e51-4f75-8e2c-0f75b366b139" type="sw-req" status="implemented">
```

### Commits offered as a version to compare with

Where the terminal UI offers this project's commits as a version to compare with (SW-TUI-17), it shall offer those that changed an item of this project, in the paths it was given, or its model with the definitions it takes from other projects, wherever the project lies in its repository: a commit that changed another project too, a merge that differs from every side and one that only renamed a file among them, each with the number of this project's items it changed.

- A commit that changed only another project shall not be offered, whether it is in this repository or in another one, where it is no version of this project.
- Where no such commit was found, the list shall say so, and how many commits were looked at when that was not all of the history.
- Other projects in repositories of their own shall cost the list no command of the version control, however many the model lists.

```xml tyr
<tyr-field name="key">SW-VCS-29</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8c828fcf-2e3f-45c9-a006-1f2bf8e7cc82" type="sw-req" status="implemented">
```

### Whose commit it is in the log

In the log of the project, both UIs shall name before its subject whose a commit is that changed only items of other projects, or stands in the repository of one: by the ids of those projects, two at most and then how many more. A commit that changed an item or the model of this project too shall have no name, since it is this project's, nor shall any commit where the model lists no other project. In a narrow list the name shall be cut so that some of the subject is read too; the terminal UI shall show it in place of the number of items where there is no room for both, and whole beside the selected commit.

```xml tyr
<tyr-field name="key">SW-VCS-30</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b" type="sw-req" status="implemented">
```

### Where a new item's text stood

`diff`, with its release notes, and `log` with diffs shall say of an added item, in every front end and in the same words, in which items its text stood in the old version and stands no longer, as after a split: `its text stood in R-2`, or `part of its text stood in R-2 and R-5` where it holds more than that, or a block of code, which is not compared (`stood_in` in JSON).

- It shall go by whole sentences of a paragraph or a list entry, of 30 characters or more, the same word for word but for line breaks. Headings, tables and code shall not count.
- A guess shall not be said: a sentence shall have stood in one item only, of the same project, changed or gone since, and stand in no item but the new one, as the newer of the two versions has the items, also where that is an older one (`--head`, `-c`, `log`). It shall count as standing wherever its words do: within a longer sentence, a heading, a table, code or a comment, and whatever the emphasis. So nothing is said of a copy, of words that several items share, of text moved within an item or taken over by an item that was there before.
- An item made from the text of its document says so instead (SW-VCS-15). A diff by a query shall name only items that the query finds in one of the versions, since who reads it may not know the others.
- Only the text of new and changed items shall be read for it, however many items the project has; the other items, once each, where such a sentence was found, and for an older version the files that changed after it.

```xml tyr
<tyr-field name="key">SW-VCS-31</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="f18049b0-19ee-4c5d-a367-7ef132c1f64d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="32c00fbc-42f3-4428-bfe2-64d07663626a" type="sw-req" status="implemented">
```

### What changed outside of items

`tyr impact` and `tyr diff` (also with `-c`), of the whole project or of paths, shall say in every front end and in the same words how many files with items or events inside the project's folder changed in what no item holds, and name the first three: `Outside of items, 2 files with items or events changed: reqs/a.md, run.log`; also where no item changed (`outside` in JSON: `count`, `files`, `in_other_projects`; absent where nothing did).

- A file shall count only when it holds an item or an event (`<tyr-event>`, `<tyr-event-source>`, also escaped) in at least one of the two versions, whether version control tracks it (but for one it ignores, which shall count only when the scan reads items in it) and whether the scan reads it or not. An item is what the scan reads as one, not a tag shown in backticks, a fence or a string; in a file of no type of the model, any `<tyr-item` tag; an event is what `tyr events` reads as one. A file without any, such as code, shall be neither counted nor named nor hinted at.
- Of these a file shall count whose lines beside its items differ, in text or in order: a table between two items, the code of a test, an event; also one that version control does not know yet, one removed, one that lost its last item, and one whose mode alone changed (one that can be run). Nothing shall say which of them matter.
- What cannot be read in a version where it should be (a repository nested as a folder, say), and one whose tags the scan reports as not read (a tag never closed, a text that is not UTF-8), shall count.
- A file shall not count for what the answer says already: an item's own lines, an item that moved, was removed or was made of the text, the fields of a document, a file that moved with its items; nor shall the model file. In a file the project reads, blank lines and line ends alone are no change.
- Those changed or removed shall be named before the new ones. A file in a folder with a model of its own is another project's: it shall be counted by the same rule, as that, and not named. Files outside the project's folder shall not be looked at, nor counted.
- A diff of one item, by a query or of some parts only shall say nothing of it.
- A changed file that the scan does not read shall be scanned only where it holds a tag, one of the working tree without a tag shall not be held in memory whole, and version control shall be asked no more often however many files changed.
- `impact` shall also name the items at a test function whose code below changed though they did not (`test_code_changed`).
- It shall change no exit status, and mark no link.

```xml tyr
<tyr-field name="key">SW-VCS-32</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```
