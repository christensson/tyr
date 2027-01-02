# Software requirements: reports

The evidence of a baseline and of a change in one report, `tyr report` (STK-48).

```xml tyr
<tyr-item id="14f064d0-edc7-499f-8e5d-2731fce958be" type="sw-req" status="implemented" uses="U5">
```

### Baseline report

`tyr report` shall give the manifest (the stamp of `--stamp`, in the text too with whether the files of the project and of each external project are those of the commit named; with a run's events, also of each project whose items it is judged by), a verdict per gate (the check, as `check` or with `--strict` as `check --strict` judges it; the coverage rules met and the items missing a required link; with a reviewed link type, the suspect and unreviewed links), every item in its paths with its id, key, type, title, `status` or the fields `--field` names, obsolete flag, file, line and hash (what `impact` and `expected` compare), and every open check finding and suspect or unreviewed link with its reason, saying `none open` when there is none. Of a model with an event type that has an `outcome` and without a run's events given, the first line shall say so (`Events: none given`, `events_not_given` in JSON), since covered is else read as tested; not of files given that hold nothing (SW-EVT-7). Its last line shall be the verdict of the check (`ok:` or `failed:`, with its errors and warnings); with a run's events, the worst of the check and the run in one word, then each (SW-EVT-7). With `--head` and without `--base` it shall report on that version as in a clean checkout of it, byte for byte but for what is not known there (SW-EVT-19), which the manifest and the notes shall say, and it shall refuse a version that cannot be read whole and a path that the version does not hold. It shall exit 0 whatever it reports.

```xml tyr
<tyr-field name="key">SW-REP-1</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c45c2b5b-ca82-4af9-b793-141727e33326" type="sw-req" status="implemented" uses="U5">
```

### Trace matrices

For each coverage rule, in the model's order, the report shall give the items the rule applies to with the items whose links cover them, and the items at the other end with the items they cover, both sorted by name, and list the rule's uncovered items and those whose link goes into a project that is not available before them, and then, under each exception of the rule with its query and reason, every item that needs no link (SW-CHECK-28) and those of them that have it all the same.

```xml tyr
<tyr-field name="key">SW-REP-2</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="81da46cc-e983-49fd-8f26-e4d2d36b19f1" type="sw-req" status="implemented" uses="U5">
```

### Changes since a baseline

With `--since REV`, the report shall list the items added, changed (with the parts that changed, a short value of a field with the old and the new one, also the key and the type, and any longer one by its field's name, never cut), now obsolete, in force again (SW-REP-11, each with how many) and removed since that version, each document whose own fields changed among them (SW-VCS-21), with how many of these have a review as their only change (`only_reviewed`), the items affected downstream as `impact` finds them, each marked as `impact` marks it (suspect, unreviewed, reviewed since) and with how many more changed themselves, those of the other projects it lists included, with the upstream ones linked to a change apart, and the model's changes with the rules made weaker; with `--head` all of it as that version has it (SW-VCS-2), so that nothing that changed later changes a line but what a note names (another project whose version is not known or that is not available, a template); without `vcs: git` it shall fail as `impact` does.

```xml tyr
<tyr-field name="key">SW-REP-3</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2d5adbd2-4568-4b17-805c-c9b30f69d99a" type="sw-req" status="implemented" uses="U5">
```

### Change report

With `--base REV` (the version compared with, as in `impact`) and the working tree or `--head REV`, the report shall give the base and head versions with their commits and model hashes, each changed item with its field and link changes (the item at the other end with its project, `PROJECT:KEY`, where that is another one) and its text as a word diff, a long field (SW-VCS-7) below its name as a word diff too, marked `<del>`/`<ins>` or, with `--diff-marks markdown`, `~~old~~ **new**`, one all gone or all new and lines removed from one that stays with their own line breaks (SW-VCS-7), the marks closed on each line, and for an item whose text changed in more words than `--diff-limit` (300 by default) the counts and the `tyr diff` command instead; a fenced code block in such a text or field, in which marks would show as text, compared by whole lines and, where it changed, shown as a `diff` block that holds each line of both versions; among them each document whose own fields changed, with its field changes (SW-VCS-21); the items affected downstream as `impact` finds them, each marked as `impact` marks it (suspect, unreviewed, reviewed since) and with how many more changed themselves, so that a change whose reviews are done does not read as one that affects nothing, those of the other projects it lists included, with the upstream ones linked to a change apart; every item, also one at the end of a link or that a change reaches, named as the version had it that is told of (SW-VCS-6), and with `--head` the changed and affected items and their marks by the links, the model and the other projects of that version (SW-VCS-2), so that nothing that changed after it (an item deleted or reviewed, a key renamed or given to another item, a type renamed, review turned off, another project's folder in this repository moved or deleted) changes a line, except of another project whose version is not known there, and the judgement by a template that is another now, each of which a note names; the manifest then naming the model, commit, known gaps and projects of that version, without uncommitted changes, and the paths given being of that version; and a `tyr diff` command with the item's id where `--head` is given; the links suspect at the head and not at the base; and the links whose review the change wrote, with their state at the base. An item whose only change is a review is under the reviews, not the changed items; beside the count of these the report shall say how many such items there are (`only_reviewed`), so that it adds up with `--since`.

```xml tyr
<tyr-field name="key">SW-REP-4</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c109c155-f76f-40c4-abea-c8192dbf0b78" type="sw-req" status="implemented" uses="U5">
```

### Findings and gaps a change opens and closes

With `--base REV`, the report shall run `check` and `coverage` on the base version too, read as the base wrote its files and model (the files that differ read from version control over the head's, or with a changed ignore file or another model in a directory the version written out whole and scanned), and list the findings and uncovered items introduced and closed, with each rule's numbers before and after, the items that needed the link at the base and are excepted at the head listed as such and not as closed, as is what nobody asks for any longer (SW-REP-12); a finding shall be the same in both when its code, its item (else its file), what it stands at (a link by its type and target, a field, a reference, a query, a list, else what is written there) and its message without the lines of places (`FILE:LINE`, `line N`) are, so that a fault made where another of the same words was repaired is introduced, and in doubt two findings are two, that of a missing link without what it says of links that do not count, of other projects (SW-PROJ-12) and of what to do. Its item, and those that its message names, shall be taken by their ids: a finding whose items only got other keys is unchanged, and one of another item that has such a key now is not. An item without an id shall be known by its file and all that is written of it, one that shares its id by its name and file too, and a cycle of links by its items, wherever it starts. What a message quotes as a file writes it, a key that is at fault among it, shall be compared as written. Findings that are the same shall be counted: of three where the base had one, two are introduced. The base shall be read with the external projects its own model lists, also those the head's does not; where one is not available and may hold a link an item lacks at the base, a note shall name it and say that a missing link given as unchanged may be new. When the base's model does not load, the report shall say that findings and gaps were not compared.

```xml tyr
<tyr-field name="key">SW-REP-5</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="41d164e3-aa3d-4a5c-bd36-920a6cae2de0" type="sw-req" status="implemented" uses="U5">
```

### Model and input changes

With `--base REV`, the report shall flag a changed model for the tool owner with its changes, naming the weakenings tyr detects (not every one possible: a required link no longer required or set to warn, a rule met by more link names or over fewer types, an exception added, also where the link is not required, a review turned off, a required field no longer required or removed, a unique field no longer unique, a field whose change no longer makes links suspect, an item type whose items need no longer stand at a test function (SW-CHECK-38), an item or link type removed with its rules, a file type or extension no longer read, an event type with an outcome removed or its outcome gone, a value added to `outcome.pass`, one taken from `outcome.fail`, a link taken from `outcome.through`, a new rule of `out_of_scope`, the `version` of an external project no longer named, `broken_links` turned off (SW-MODEL-34), `outside_selection` turned on (SW-MODEL-37), a known gap accepted (SW-REP-10), a wording rule that asks for less (a required word more or none left, `one_requirement` turned off or counting fewer words, a forbidden word or a required paragraph taken out, unless another entry asks for as much), an item type's `files` or `paths` that allow more, an enum or pattern field that takes any text, an event source with no field of `role: commit` any more, an event source, a field, a value or an event type's source dropped by which a result was expected in a run, SW-EVT-16, a value more that means an item is decided, in a type of this model or a taken one, a type whose `done` is gone, an item type no longer counted by a field, SW-MODEL-31). Where some exceptions of a requirement were added and some dropped (a changed query is both), it shall say apart how many more and how many fewer items they excuse, over the items at the head (`exceptions_changed` in JSON), or that these cannot be counted and why; `out_of_scope` rules changed both ways it shall name there too, uncounted. Of several link rules of one name it shall give the number, as the changed lines do. It shall give, for each external project whose version differs (its commit at the base as the base records it, for a nested repository, or as the `version` the base's model names, SW-PROJ-14), its items added, changed, now obsolete, in force again and removed, with what here must answer each: a required link it now needs, links to it made suspect. The versions named shall stand beside the commits. An external project in another repository, whose version the base does not name, shall be left out of the comparison, taken as it is now at both versions, and one note shall say so for both with the command that compares it in its own repository. The verdict and the list of the external projects shall name each such project, one in no repository and one not available, unless only the head's model lists it, as not known (`inputs_unknown` in JSON), never as unmoved; with a base whose model does not load, the list shall say that nothing was compared.

```xml tyr
<tyr-field name="key">SW-REP-6</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cdc32f90-0cbd-441f-b1aa-9d216a04b619" type="sw-req" status="implemented" uses="U5">
```

### Report output

The report shall be Markdown made to be posted (or one HTML page, SW-REP-21), its first line `<!-- tyr-report -->`, its verdict open below it with how many items are decided (SW-CHECK-35: three of the fields counted and how many more) and what a run leaves open (SW-EVT-7), a report limited to paths naming them first in it, and each section folded (`<details>`) with its counts in its summary, or JSON with the same content; the same files and versions shall give the same bytes (no date, no timing, sorted lists). A name it shows, of a revision, a run, a file or a project, shall be text in every place: a `<` or `&` in it starts no HTML, a `|` ends no cell, and a `*` or `_` does not format, with a backslash before it in the Markdown only where it would, so that any other name stays as it is written. `--summary` shall keep the manifest, the verdict and the counts, `--limit N` at most N rows per list with how many more there are, `--section` only the sections named; tyr shall call no host and read no token for it. The command and the MCP tool `tyr_report` shall take the same arguments.

```xml tyr
<tyr-field name="key">SW-REP-7</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="396137ba-c69b-4aed-b86a-7c9e4dab008b" type="sw-req" status="implemented">
```

### The findings of two large versions matched in linear time

Matching the findings of two versions for `report --base` shall take time that grows with the number of findings, not with its product with the number of items: the item a finding names by its key or a short id shall be found without a look at every item, so that a change in a project of 20,000 items with a finding on each is reported in seconds.

```xml tyr
<tyr-field name="key">SW-REP-8</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="125b2f8c-b8b2-4639-ae5e-8fe8f8978cea" type="sw-req" status="implemented">
```

### A report's text made in linear time

Making the text of a report (SW-REP-7) from its result shall take time that grows with its rows, the groups of `--group-by` and the length of the texts compared, not with their square.

```xml tyr
<tyr-field name="key">SW-REP-25</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2debd554-a239-40d1-ab60-4db02a674e15" type="sw-req" status="implemented">
```

### The same file from every front end

Wherever tyr hands out a report as a file, its text shall be, byte for byte, what `tyr report --out FILE` writes with the same options on the same files and versions. The command that tyr shows beside such a file shall have each of its options, with words a shell would read otherwise in quotes (SW-CLI-36), so that running it writes that file. The name given to the file shall say the project, which report it is, the version a change is compared with, the commit and whether files are uncommitted, in at most 80 characters that are good on every system (`A-Z a-z 0-9 . _ -`), and shall be no name that Windows keeps for a device.

```xml tyr
<tyr-field name="key">SW-REP-26</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a4e7a76f-cf88-490a-b9cc-1134e69218f5" type="sw-req" status="implemented" uses="U5">
```

### When each test's link was reviewed

With `--events`, the report's table of the items whose result comes from their tests shall say of each target whose link to the item is of a reviewed type which commit recorded its review as it stands (SW-CLI-29), why that is not known, or that the link is `suspect` or `unreviewed`; of several targets, each by its name. A line at the table shall say that the commit recorded the review and does not say who judged. It shall not name the commit's author. In a model without a reviewed link type among them the table shall have no such column. In JSON each target has `review` and `reviewed_in`; `tyr events` has neither. With `--summary` no history shall be read for it, and with `--head REV` it shall be what a clean checkout of REV gives.

```xml tyr
<tyr-field name="key">SW-REP-9</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c192f7f2-3a0d-4e84-9462-4c1214cd55c7" type="sw-req" status="implemented" uses="U5">
```

### Accepted is not closed

`tyr report` shall count the known gaps (SW-MODEL-33) in the verdict of the check and of the coverage, whose `ok` is as `check` and `coverage --strict` judge them, list them by reason under their rule, among its missing links, and all of them, those of required fields too, by what is missing and why in what is open, and name the list with its SHA-256 in the manifest, as every stamp does.

With `--base`, a finding or a missing link that is gone or left only because the change put it on the list shall be told as accepted and still missing, with its reason, never as closed, also when the rule is worded anew in the same change; one put on the list in the change that introduced it shall be both introduced and accepted; and a finding of one taken off the list and still open shall be introduced, while its link, which was missing before too, is no gap introduced. The number of known gaps of a rule before and after shall be given where one of them is not 0.

With `--base` and `--since`, the gaps accepted shall be named with their reasons among the weakened rules, and a changed reason and entries taken off among the changes of the model, also where the model file did not change: then the text shall say `known gaps changed`, not that the model did. A report of a version (`--head`) shall read the list of that version.

```xml tyr
<tyr-field name="key">SW-REP-10</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bc8707c7-512d-4ea0-82f8-b40a69f61bde" type="sw-req" status="implemented" uses="U5">
```

### What became of an item

An item that both versions have and that only the newer one marks obsolete shall be told as `now obsolete`, and one that only the older one marks so as `in force again`, by `tyr report --since` and `--base`, `tyr impact`, `tyr log`, `tyr diff`, the release notes and both UIs. One place shall decide it, so that all of them say the same of the same change. An item added, removed, moved or given another key or type shall never be told so for that, nor one obsolete in both versions, nor a document. In JSON `became` shall say it (`now_obsolete`, `in_force`); a report's `change` shall be `retired` for the first and `modified` for the second.

Both reports shall list the items now obsolete first, then those removed, in force again, added and modified; `tyr impact` the first and the third before all others, and both UIs in a group of each, shown when it holds one.

```xml tyr
<tyr-field name="key">SW-REP-11</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aac77f9e-ab36-4691-a7f9-71126b94211d" type="sw-req" status="implemented" uses="U5">
```

### Closed means repaired

With `--base`, a missing link of the base shall be given as closed only when the item has the link at the head, and a finding on an item's or document's own fields or text, on the place it stands in or on a link the model does not allow only when the item no longer has it by the base's model, and a link that waited for a review (`suspect-link`, `unreviewed-link`) only when it is reviewed or gone, or the head's model still asks for the review. What is gone for another reason shall be listed and counted apart as no longer asked for (`no_longer_asked`, `gaps_no_longer_asked` and `findings_no_longer_asked` in JSON), each with why: the item is now obsolete, removed, of another type or outside the paths given, its file is no longer in the project, or its project no longer used; the rule is gone, asks for the link no longer, counts a link that the item had already, or excepts the item; another rule asks for the link now; the model no longer asks for it, or allows the link; or review was turned off for the link's type, or the type is gone. A missing link that an exception of its rule excuses now shall be counted apart among the gaps (`gaps_now_excepted`, its item in `now_excepted`), and its finding be one no longer asked for. A finding still there in other words, such as when the model's list that it quotes changed, shall be given as introduced and closed. An item that got its link in the change that took the rule away is closed.

The same shall hold for the items of another project that need a link from here. Where that project is not available at the head, their gaps shall be neither, and a note shall say that it is not known.

The rules of one version shall be judged on the items of the other only when a gap is gone, once for all of them, and no version shall be read again for it.

```xml tyr
<tyr-field name="key">SW-REP-12</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f13b4e0e-d871-40a6-8a66-76b412b7835f" type="sw-req" status="implemented" uses="U5">
```

### How a report was made

The manifest of a report (SW-REP-1) shall name, in a line `options` and as `options` in JSON, every option it was made with that changes what it says, as on the command line and always in the same order: `--no-externals`, `--since`, `--base`, in a change report `--head`, `--strict`, `--summary`, `--limit`, `--section`, `--field`, `--diff-marks`, `--diff-limit`, `--events`, `--group-by`; `none` without one (no field in JSON), and an option given its default like one not given. An option that changes nothing in the report asked for shall be refused, saying what it is for: `--field` in a change report, `--diff-marks markdown` and `--diff-limit` in one of a baseline (as `--events`, a section or `--group-by` without what it needs). The paths shall be the manifest's `scope`, and the version of a baseline its commit, so that `--head REV` still gives what a checkout of REV gives. A file or pattern of a run shall be named relative to the project's root when inside it, else as given if relative; of an absolute path, or one that climbs to the top of the disk, no directory shall stand in that line (the line of each file with its SHA-256 names it as `tyr events` does, SW-EVT-6).

With a run's events, the first line of the report shall say with each event type's outcomes how many targets have no result, and how many of them have no link of the `outcome`'s `through`, naming these links (`1 pass, 6 without a result (1 with no verifies link)`), `without_result` in JSON, as `tyr events` counts them; without such a target nothing.

```xml tyr
<tyr-field name="key">SW-REP-13</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="43b22810-b5ab-4899-83c3-269cab12358e" type="sw-req" status="implemented" uses="U5">
```

### What a review followed

With `--base REV`, the reviews done shall say of each link what its review followed (`why`, and `after` in JSON): that the target changed, with the parts that count in a review, and the item the link is written in did not (`target_changed`); that both changed, each with its parts (`both_changed`); that the target had changed before the base (`changed_before`); that the model counts other fields in a review (`model_changed`); that the link or its item is new (`new_link`); that the link had another type at the base and the review it has now, which type that was and that the review was of it, with what else counts that changed in the item (`type_changed`), not where the item has the link of that type too, or the base did not review that type; that the link had no review recorded at the base (`first_review`), with what changed; that the target is not as the review recorded it, so that the link is suspect (`suspect_again`); that it is the review the base had, written in another form (`same_review`); or that it is not known, with why (`not_known`), as where the project of the target is not available or its version at the base is not known. The first lines shall count the reviews by it.

It shall be told from the two versions and the fingerprints the link has in them, wherever the item stands and whatever its key and the name of the link's type in the model are now; what lies between the versions, such as a merge, shall change nothing. A review the item itself changed after shall not be told as made after that change: the report shall say that the item may have changed later. The reviews themselves shall be no change of an item, and no author shall be named.

```xml tyr
<tyr-field name="key">SW-REP-14</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ece980a0-5ada-4d14-ab0b-f40f3dd2d080" type="sw-req" status="implemented" uses="U5">
```

### Tests whose code changed

With `--base` and `--since`, the report shall name in one line the items at a test function (`test_function: true` of their type, SW-CHECK-38) whose code below changed and that did not change themselves but for their reviews: `The code below 4 tests changed, their items did not: T-1, …` (`test_code_changed` in JSON), nothing without one. The code compared shall be the test function with its attributes, those above the item's comment too, whether the item stands above it or first in its body; in a language whose tests tyr does not know, the code that Review shows below the comment. Comments, blank lines, line ends, indentation, spaces that part no words and the place of the test, also in another file, shall be no change; in Python, where indentation says what belongs to a condition, that shall be one. Code wrapped over other lines shall be a change, a Python docstring none. An item at no test in one of the versions shall not be named: `check` says so (SW-CHECK-38).

The line shall be no finding: no link shall be suspect by it, and no exit status or verdict differ. Only the files that changed shall be read for it, each once, and the work shall grow with their length.

```xml tyr
<tyr-field name="key">SW-REP-15</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0cef1961-6854-454e-8f48-d0cd2c152c83" type="sw-req" status="implemented" uses="U5">
```

### Files changed outside of items

With `--base`, the report shall say below the line of the change how many files with items or events changed in what no item holds, as `tyr diff` counts them (SW-VCS-32), and name the first three (`**Outside of items:** 2 files with items or events changed: …`); where none did, that no file with items or events changed in the project's folder (or under the paths given), since silence would read as if nobody had looked, and a bare "none" as if no code had changed. With `--summary` too. The section `changed` shall list them, at most 50 or `--limit`, and how many more. With `--since` the section `since` shall have the line, nothing where none changed. In JSON it is `outside` in the verdict's `change`, in the report and in `since`, absent where nothing changed.

The model file and the list of known gaps shall not count, nor a file where only what the report says of its items changed. Files outside the project's folder shall be neither counted nor named.

It shall be no finding: no other count, verdict or exit status shall differ.

```xml tyr
<tyr-field name="key">SW-REP-20</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6ff295cc-f98c-4a5d-b021-414d23871023" type="sw-req" status="implemented" uses="U5">
```

### Every reviewed link with its commit

In a model with a reviewed link type, the baseline report shall list, folded and by item, every link of the items in its scope whose review stands, of whatever reviewed type and also without `--events`, each with the commit that recorded the review and its date, and what of the link's own item changed since, or why that is not known (SW-CLI-29) (`reviewed` in JSON, the section `reviews`). A link that waits for review shall not be among them, nor one from or to an obsolete item. The list shall say that the commit does not tell who judged, or when before it, and shall not name its author.

The history of a project shall be read once for the whole list, for the rows shown only: with `--limit N` for the first N, with `--summary` not at all, the count staying that of all. With `--head REV` the list shall be what a clean checkout of REV gives.

```xml tyr
<tyr-field name="key">SW-REP-16</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5bd670ae-401e-4c56-a4f0-e562c56bd61c" type="sw-req" status="implemented" uses="U5">
```

### Chosen fields beside each gap

Where `--field` names fields, the baseline report shall give them as columns beside each item of three more lists than that of all items: the items missing a link that a rule requires, the known gaps, and the items that a run's results are said of (`fields` of the row in JSON). The value shall be that of the item itself, also of another project's, as it is written, several joined by `, `; no `|`, line break or HTML of a value shall change the table. Where the item has no value, or its type no such field, the cell shall be empty, and the column be there all the same.

Without `--field` these lists shall be as they were, byte for byte. A name that is no field of the model shall be refused, with the fields it has and the nearest one. With the results of a run (`--events`), a field of another project whose items the run gives a status shall be right too; where such a project is not available and no other has the field, the report shall be given with a note that the field is not known.

```xml tyr
<tyr-field name="key">SW-REP-17</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7b8dcfbd-f80f-4d1a-81cc-71e6502dfc44" type="sw-req" status="implemented" uses="U5">
```

### Reviews that stand though their item changed

With `--base REV`, the report shall name the links whose review the base had and that stands at the head, where the item the link is written in is not as it was at the base in what counts in a review (its type, its text, the fields that count, SW-MODEL-8): how many, with the first three, in a line of the verdict (`2 reviews stand though the item they are written in changed since v1.0: SW-7 → SYS-12 (text), …`), and each with what changed in a folded table beside the reviews done (`reviews_kept` in JSON, of the verdict and of the section `reviews`). Without one, neither shall be there.

Not among them shall be a link of an item of which only a field marked `suspect: false`, a derived field, a review, a link or a name in the model (of its type, of a field with the same value) changed, one that waits for a review in either version, one from or to an obsolete item, and one whose review the change recorded, which is under the reviews done. It shall be told from the two versions alone, without the history between them.

It shall be information only: no link shall be suspect or wait for a review by it, and no other count, verdict or exit status shall differ.

```xml tyr
<tyr-field name="key">SW-REP-18</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2a8fb65d-30d0-4481-a5cb-84d32872994f" type="sw-req" status="implemented" uses="U5">
```

### What became of the items that were decided

With `--base REV`, the report shall say of the items that were decided at the base (`done:`, SW-MODEL-31) and not obsolete there, by type and field, how many are the same now, changed and still decided by the same value, decided by another one, no longer decided, obsolete, gone and not compared, which together are all of them, and how many are decided since: a line of the verdict (`**Decided at m2:** req 20 agreed; of these 12 the same, 7 changed and still agreed, 1 obsolete · 4 newly agreed`), left out where all are the same. In the section `changed` a table shall name each that is not the same, with its value then and now and what changed, those still decided first (`decided` of the verdict and `decided_changed` in JSON).

What changed is told as at a write (SW-EDIT-35), and a name that only the model changed is no change. Another name of a field is known where each model has one field with `done:` there that the other lacks, and of a value where each has one value that the other lacks; else the items are told as not compared or decided by another value. Another type given to an item is a change of the item. Each version shall be read by its own model and items be matched by id, wherever they stand. Not compared shall be an item whose id two items have in one of the versions, where their keys do not tell which is which, and one of a field that the model at the head no longer gives `done:`. Where the model alone, and no change of the item, makes it decided or not, a note shall say so, and the item shall not count as decided since.

It shall be information only: no other count, verdict or exit status shall differ.

```xml tyr
<tyr-field name="key">SW-REP-19</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="db5fa453-0ba2-42d9-b555-293c1b36104e" type="sw-req" status="implemented">
```

### A report as one HTML page

`tyr report --format html`, and `--out` with a file that ends in `.html` or `.htm`, shall write the report as one HTML page: the words of the Markdown report in the same order, under the heading `PROJECT: baseline report` or `PROJECT: change report`, its verdict first as a list of labels and words, then the contents with a link to each section, and every section open. A text of an item in a change report shall stand as it is written, its mark-up too, with the changed words marked. The status of an item, a link or a run shall be its word, never a colour or a sign alone.

The page shall need nothing else: no script, no request, no other file; its style sheet shall be at most 3,000 bytes. It shall follow the reader's light or dark setting, print light and without the contents, and a table that is too wide shall scroll in a frame of its own. The same files and versions shall give the same bytes, and writing it shall take time in proportion to the report. `--format html` with any command but `tyr report` and `tyr self-test`, and with `--diff-marks markdown`, shall be refused (`invalid-input`) before anything is read or written.

```xml tyr
<tyr-field name="key">SW-REP-21</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ab94c9f6-adff-429c-bd06-31b46c26a437" type="sw-req" status="implemented">
```

### Text stays text in the page

Text of items, fields, files, events, revisions and projects shall be text in the HTML page: it starts no element and no attribute, a control character but a tab or a line end, and a sign that turns the direction of writing, is shown as U+FFFD. No address in such a text shall become a link; a link shall lead only to a place in the page, or in the self-test's report to the list of tyr's known issues, whose address is tyr's own. The page shall carry a Content-Security-Policy that lets nothing be loaded, run or sent. It shall hold no tag of tyr's, so that one written into a project adds no item, no event and no finding.

```xml tyr
<tyr-field name="key">SW-REP-22</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```

```xml tyr
<tyr-item id="378de215-8699-4e19-87b6-5cbc4fe100ea" type="sw-req" status="implemented">
```

### Names as links in the page

In the HTML page an item shall have one place, its row in the list of items or its heading among the changed items, with its name as the anchor, and its first row in the trace another; its name elsewhere shall be a link to its place, in the list of items to its row in the trace. A name that two items have, in the version reported on or the one compared with, one that the report tells nothing more of, and one that can be no anchor (with white space, a control character or `%`, or that starts with `s.` or `t.`) shall be no link.

```xml tyr
<tyr-field name="key">SW-REP-23</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```

```xml tyr
<tyr-item id="68c2ce33-0819-44d2-a9bc-a4ff0ed4cd3a" type="sw-req" status="implemented">
```

### A report names its project

Every report shall name its project, by the `name:` of its model, else its `id:`: `project` in JSON, the first row of the manifest in Markdown and HTML, and the title of the HTML page. The report of a model without either shall have no such field or row.

```xml tyr
<tyr-field name="key">SW-REP-24</tyr-field>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```
