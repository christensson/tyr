# Known issues

The malfunctions and limits of tyr known to affect a classified use (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports, U7 outcomes from events; see [validation.md](validation.md)), each with the first version it affects (`found_in`) and, once fixed, the version that fixed it (`fixed_in`). One found and fixed before a version was released has both the same, and affects no release. A `malfunction` is tyr doing what its requirements say it must not; a `limit` is a behaviour by design that a team must know and work around, and stays open until a change of design lifts it. `tyr self-test` lists those that affect its own version, as known when it was built; this file, on the main branch, is the current list. A problem is reported in the [issue tracker](https://github.com/christensson/tyr/issues); one confirmed to affect a classified use becomes an item here in the commit that confirms it, and the commit that fixes it sets `fixed_in` and names it in the changelog.

```xml tyr
<tyr-item id="48965f9a-5a26-4967-a3b2-9bdfe43fe49c" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Symbolic links are not followed

An item in a file reached through a symbolic link, or in a directory behind one, is not read: `check` neither validates it nor counts it, and `coverage` neither counts it as a subject nor sees its links. Notice it with `tyr check --unscanned`, which reports a symbolic link to a file or directory outside the project that holds `<tyr-item` as an `unscanned-tag` error. A command that would write through such a link is refused, naming the real file. Workaround: keep requirement files in the project as plain files, and pass `--unscanned` in CI.

```xml tyr
<tyr-field name="key">KI-1</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="affects" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31c59493-793f-497d-9f97-d7fb81fa6424" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Nested projects are not read

A directory that holds its own model file is a project of its own: the scan of the project above it does not enter it, so its items are neither checked nor counted there. No check notices a nested project whose model loads; `tyr check --unscanned` names one only when its model does not load. Workaround: run `tyr check` and `tyr coverage` in each project, or make the nested project an external project of the one above ([Several projects](guide/several-projects.md)).

```xml tyr
<tyr-field name="key">KI-2</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
</tyr-item>
```

```xml tyr
<tyr-item id="85f77d82-2847-441d-ac97-9d016a9892a3" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Hidden and ignored paths are never searched

Files under hidden paths (a name starting with `.`) and paths ignored by `.gitignore` or `.tyrignore` are not read, and `tyr check --unscanned` does not search them either, so an item written there is missed without a word, and so is one in a binary file or after a file's first MiB, when no file type of the model reads the file. `--unscanned` itself is opt-in. Workaround: pass `--unscanned` in CI, keep items out of hidden and ignored paths, and review changes to `.gitignore` and `.tyrignore` as model changes; a separate script may count tags there.

```xml tyr
<tyr-field name="key">KI-3</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="affects" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="633cde8d-cd77-46df-a241-8f44cfac408b" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3, U4"
  fixed_in="0.2.0">
```

### `tyr coverage` and `tyr review --list` exit 0 whatever they find

`tyr coverage` exits 0 with items missing their links, and `tyr review --list` exits 0 with suspect or unreviewed links waiting: they report, they do not gate. Workaround: gate on `tyr check --strict`, which fails on missing links and on suspect and unreviewed links, or on the JSON of `coverage` (`covered` equal to `total` for every rule). Fixed: `--strict` on both makes them gates (exit status 1); without it they still exit 0.

```xml tyr
<tyr-field name="key">KI-4</tyr-field>
<tyr-link type="affects" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="03b020b5-bf64-4585-bd18-338360abdd96" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U4">
```

### A review fingerprint does not record who reviewed

A reviewed link holds the fingerprint of its target as it was reviewed, not who reviewed it or when; `tyr link` and `tyr create` write the fingerprint themselves, and `tyr review PATH` confirms every link under a path at once. A group confirmed after one look (`tyr review --group`) looks in the file like links judged one by one. Workaround: `tyr review --list --all`, and a report with a run's results, name the commit that recorded each review and how many it recorded at once (SW-CLI-29); let the approval of the change review and the commit author carry who reviewed, and review a diff that writes fingerprints like any other change.

```xml tyr
<tyr-field name="key">KI-5</tyr-field>
<tyr-link type="affects" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce18079c-0ffb-4fcb-9ce0-63df52da1399" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Rules cannot read a linked item's fields

A model rule applies to an item and its links, never to the fields of the item at the other end: "an approved item links only to approved parents", the inheritance of an integrity level or its decomposition are not model rules, and no check reports a breach. Workaround: a small reviewed script over `tyr list --full --format json` in CI.

```xml tyr
<tyr-field name="key">KI-6</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="33c160fc-539e-423f-98b8-d8d136d937c9" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### Coverage limited to paths shows a rule on external items as none in scope

`tyr coverage PATH` and `tyr info PATH` count only the items in the paths given; a `require_incoming` rule whose subjects are items of an external project then shows `none in scope`, though this project links to them, and its gaps are not listed. Without paths the rule is counted as usual. Workaround: run `coverage` without paths for the rules on external items, as CI does.

```xml tyr
<tyr-field name="key">KI-7</tyr-field>
<tyr-link type="affects" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="affects" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
</tyr-item>
```

```xml tyr
<tyr-item id="99fbd00f-b3f2-4fa4-a388-2d3104f73691" type="known-issue"
  found_in="0.2.0"
  kind="malfunction"
  uses="U2, U3"
  fixed_in="0.2.0">
```

### The copy of a duplicate id is also reported as missing its links

When two items share an id (an item copied with its tag), the later is reported as `duplicate-id`, and the links that point to the id count only for the first, so the copy is also reported as missing its incoming links, by `check` (`missing-incoming-link`) and by `coverage`. The check fails on the `duplicate-id` error in any case, so no error is passed over; the extra findings go once the copy has an id of its own. Workaround: fix the `duplicate-id` first (give the copy a new id: delete its `id` attribute and run `tyr check --fix`). Fixed: the copy is reported as `duplicate-id` only.

```xml tyr
<tyr-field name="key">KI-8</tyr-field>
<tyr-link type="affects" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="998de2f8-6529-4126-a9a4-30abaac2a4b1" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3, U7">
```

### An exception's query counts links of other projects by name

A link requirement's exception whose query asks for links, such as `linked_from("reviews")`, reads the links of every loaded project by the name of the link type alone, as every query does; coverage counts a link from another project only when its types are this model's (SW-PROJ-11). So a project this one lists, with a link type of its own that has the same name, can excuse an item from the link, in `check`, `coverage`, `info` and `report`, and in `tyr events`, where the item reads `no link needed` instead of `no link`. Notice it in `tyr coverage`, which counts the excepted items under their reason, and list them with `tyr list -q QUERY`. Workaround: write the exception over a field of the item (`verified_by == "review"`).

```xml tyr
<tyr-field name="key">KI-9</tyr-field>
<tyr-link type="affects" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1b17b151-6569-42cb-bbaa-f66a4c577de6" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### Two projects with one id are taken for the same

A project is known by its `id` alone, so that checkouts in different places are one project. If a project that uses this one took its types from another directory whose model has the same id but other definitions, its links count here by the types' names and that id (SW-PROJ-11). The check of that project finds it only when the other directory lacks the linked item (`dangling-link`); when it holds the item too, such as an older checkout, no check reports it. Workaround: give each project an id of its own, and compare the model hashes in the stamps of both projects' reports.

```xml tyr
<tyr-field name="key">KI-10</tyr-field>
<tyr-link type="affects" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c10e07d3-b68d-4622-b956-0cf89496d2ab" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U5">
```

### An item in a blockquote is read with the quote's marks

In a Markdown blockquote (`>`) tyr does not read tag blocks as such: an item there is found by its tags, with its fields and links, but its title is the quoted fence line and its text holds the `>` marks, so lists, reports and the item's hash show something else than what the document says. Notice it by the `item-in-quote` warning of `tyr check` (a failure with `--strict`). Workaround: take the item's lines out of the quote; edits of an item in one are refused.

```xml tyr
<tyr-field name="key">KI-11</tyr-field>
<tyr-link type="affects" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b2944e24-787a-4391-b6a0-4c8bd665260d" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="limit"
  uses="U2">
```

### An unresolved merge conflict passed the check

The lines that a merge program leaves around the two sides of a conflict were read as text: `tyr check --strict` passed over them in prose and in an item's text, and lists and reports showed both sides as one text. Workaround: search for `<<<<<<<` before the check. Fixed: `check` reports them as a `conflict-marker` error.

```xml tyr
<tyr-field name="key">KI-12</tyr-field>
<tyr-link type="affects" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
</tyr-item>
```

```xml tyr
<tyr-item id="92d99463-e92f-4482-a22f-744092255981" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U7">
```

### A run that stopped or never came is not missed without `expect_each`

A test passes when one of its events passes and none fails, so `tyr events` over several files does not notice a run that stopped halfway, wrote an empty file or never came when another run has a result of the same tests. A test skipped on one machine and passed on another passes too. That holds for a model that does not say what makes its runs different. Workaround: name it, `expect_each: [machine]` at the event source: a test then needs a result from each, and `tyr events` names the runs without one. Without it, write the source as a wrapping tag, in a log too (`<tyr-event-source …>` first, `</tyr-event-source>` last), so that a run cut short is an `event-source-unclosed` error; check in CI that each expected file is there, and judge each alone with `--strict`.

```xml tyr
<tyr-field name="key">KI-13</tyr-field>
<tyr-link type="affects" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="affects" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="90ba387f-99c9-4286-b772-2313e9b13f55" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U4, U7">
```

### A pass is not always known to be of the present wording

A test that passed before its requirement was reworded gives it an `outdated pass`, but only where tyr can know that. It cannot, and the requirement still passes, where the link type is not reviewed (`review: true`), or this link never was, and the run's version is not known either: no `vcs: git`, no source field of `role: commit`, a commit that is not in the repository (a shallow clone), or an item of another project than the commit's. A `note:` line or the `events-other-commit` warning says so. Whether a run saw uncommitted changes is not known (a `note:`), and a change of the code under test is said only by `events-other-commit`. Workaround: name the commit in every source, and gate on `tyr check --strict` and `tyr events --strict` together, on committed files.

```xml tyr
<tyr-field name="key">KI-14</tyr-field>
<tyr-link type="affects" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="affects" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9b23651c-839d-44bf-b225-85e3656b47b3" type="known-issue"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5, U7"
  fixed_in="0.2.0">
```

### The report said ok over a run that failed or was empty

The last line of `tyr report --events` was the verdict of the check alone, so it read `ok: 0 errors, 0 warnings` below a test that failed, also with `--strict`, and the first lines said `Events: ok` for files without any event. The exit status is 0 whatever a report says. Workaround: read the first lines and the counts of the report, and gate on `tyr events --strict`. Fixed: the last line starts with the worst of the check's verdict and the run's and names both, and files without an event read `none found`.

```xml tyr
<tyr-field name="key">KI-15</tyr-field>
<tyr-link type="affects" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"/>
<tyr-link type="affects" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4573dcb9-8c80-479e-956f-efde823c8b0f" type="known-issue"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5, U7"
  fixed_in="0.2.0">
```

### `tyr report --events a b` read only `a`

`--events` takes one value, so of the files that a shell makes of an unquoted pattern (`--events logs/*.log`) only the first was read as events; the others were taken as the paths the report is limited to, and it exited 0 with no item in it. Notice it by the `scope` row of the manifest and by `Items (0)`. Workaround: quote the pattern (`--events 'logs/*.log'`), or repeat `--events` for each file. Fixed: beside `--events`, a file that holds no item is refused (exit status 2), with the commands that read it too.

```xml tyr
<tyr-field name="key">KI-16</tyr-field>
<tyr-link type="affects" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"/>
<tyr-link type="affects" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="427818da-ac93-49fa-846b-2546095206ac" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U7"
  fixed_in="0.2.0">
```

### A result out of scope of its run counts without a word

A rule of `out_of_scope` says which items a run is not meant to judge, and takes away an expectation, never a result: an event of such an item counts, and its pass is a pass. It may mean that the fields of the run's source are wrong, such as the name of another rig, and nothing said so. Since the fix a result that a rule with `sources` puts out of scope of its run is a warning (`event-out-of-scope`), which `--strict` fails on. A rule without `sources` leaves items out for the whole project, whatever the run: a result of such an item counts, by design and without a warning. Workaround in earlier versions: compare how many items each rule put out of scope (`tyr events` shows it per rule) with what the run leaves out, and let the runner write the fields of its source, not a person.

```xml tyr
<tyr-field name="key">KI-17</tyr-field>
<tyr-link type="affects" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ebe8dc1d-86b4-48ae-8da9-0744fb6f222d" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U4">
```

### A review confirmed a target changed while it was read

`tyr review` wrote the fingerprint of the target as it was when the link was marked, not as it was read. When the target changed in between (an assistant, another window, a `git pull`), Mark reviewed in the web UI and `R` in the terminal UI confirmed a text nobody had seen: the link counted as reviewed and `tyr check` was green. It needs a change in the moment between reading and marking. Notice it in the history: a commit that writes a fingerprint (`reviewed="…"`) together with a new text of its target, or right after one. Workaround: review on a state nobody else changes, and look at `git diff` before the commit that holds the fingerprints. Fixed: both UIs mark a link only for the text they showed, and `tyr review ITEM --to TARGET --expected HASH` (MCP `expected`) does the same for scripts and assistants; without `--expected` the command still confirms the target as it is.

```xml tyr
<tyr-field name="key">KI-18</tyr-field>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="41848cbd-e46d-470d-a04a-536b8c26e9a2" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U4">
```

### `tyr review --list` could name a commit that did not change the target

The commit a suspect link was reviewed against was found by following line numbers through the history. After a chapter of the target's document moved, it could be the commit that moved the chapter; after the target moved to another file, none could be named. The verdict on the link was right, and so was the diff of `tyr diff TARGET --base COMMIT`, since the target reads the same at both commits. Workaround: `tyr log` of the project lists the commits that changed the target. Fixed: the target is followed by its id.

```xml tyr
<tyr-field name="key">KI-19</tyr-field>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="64fb6d7c-af79-4705-98cb-f7a38ef50737" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3, U4, U5">
```

### Links and values are judged against the copy of another project that is there

A link into another project is checked against the copy of that project that tyr finds on this machine, whatever version it is. With a copy older or newer than the one the links were made for, a link that is right is reported as leading to no item or as suspect, a value of a type taken from that project as not allowed, or the other way round a fault of the version meant stays unseen; coverage and reports count accordingly. Where the model names the `version` of that project, `tyr check` warns `external-version-differs` when the copy is not that version; without it, notice it with `tyr projects`, which shows where each project was found and at which commit, or by the external projects' commits in a report made with `--stamp`. Workaround: name the version and gate with `--require-externals`, hold the other project as a git submodule, or let CI check out a fixed version of it, and compare the commits before a release.

```xml tyr
<tyr-field name="key">KI-20</tyr-field>
<tyr-link type="affects" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="affects" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c59b618b-6017-408c-9329-7afee58217d3" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U2, U5">
```

### A list lost an item whose key changed

A `<tyr-query>` such as `key in ["N-7", "N-8"]` names items by key. When the key of one changed (`tyr set`, an editor, a merge) or the item was deleted, the list lost it: `tyr check --fix` took its row out, and `tyr check --strict` passed. What listed such items, a chapter of a document or a selection, was short without a word. Notice it by comparing the keys in a query with the rows below it. Workaround: list the items by reference (`<tyr-ref>`), which follows the id, or search the documents for the old key after a change. Fixed: `check` warns `unknown-key`, and `tyr set` names the lists that lose the item because their query names the old key. A list by a prefix (`key.startsWith("N-")`) still follows the keys, as it says.

```xml tyr
<tyr-field name="key">KI-21</tyr-field>
<tyr-link type="affects" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a1de93f3-0480-48f2-9f20-fda7362bb097" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5">
```

### The change report counted no item as affected once its link was reviewed

`tyr report --base` and `--since`, and `tyr impact`, left out every item downstream of a change that had changed too, also one of which only the review of its link, or a field marked `suspect: false`, had changed. On a branch that had done its reviews the report said `0 items affected`, as for a change that reaches nothing. The links made suspect and those reviewed were listed right. Workaround: the report's section Reviews names the links reviewed since the base. Fixed: such an item is listed as affected, marked as reviewed since or as still suspect; one that changed itself is counted.

```xml tyr
<tyr-field name="key">KI-22</tyr-field>
<tyr-link type="affects" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
<tyr-link type="affects" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="affects" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f3452a72-6632-40b0-9be3-ae55ac62e8d0" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U2, U3">
```

### A misspelt tag was read as text without a word

A tag whose name tyr does not know, such as `<tyr-itme>` or `<tyr-lnik>`, or one that a newer tyr wrote, was read as text. The item, link or field was not there for any check: `tyr check --strict` passed, and coverage counted without the item. Notice it by searching the files for `<tyr-` followed by another name than tyr's, or by comparing the number of items of `tyr info` with the one expected. Fixed: `check` gives an `unknown-tag` error for each, naming the tag that was probably meant. A name that does not start with `tyr-` in small letters, such as `<TYR-item>`, is still text.

```xml tyr
<tyr-field name="key">KI-23</tyr-field>
<tyr-link type="affects" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9ade3fd3-4bff-4b62-a856-b3bc811b1c1a" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U4">
```

### `tyr review --list` did not find the reviewed version after a value was renamed in the model

When a value of a field with several values was renamed in the model and in the items, or a field of another type than text, or an item type that has a field with `suspect: false`, `tyr review --list` named no commit for the links that became suspect. It said, and Review in both UIs said, that the reviewed version was not among the target's commits, which was not true, and showed no change. The verdict on the links was right: they are suspect. Notice it by a suspect link without `reviewed against` though it was reviewed after a commit. Workaround: `tyr log ITEM` of the target lists its versions. Fixed: each version is compared by the model of its time too, and when none is found the reasons are given as possible ones.

```xml tyr
<tyr-field name="key">KI-24</tyr-field>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6708296b-3df3-4472-a6e6-3648dd703b20" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5">
```

### A title lost some of the characters it was written with

`[`, `]`, `*` and `_` were left out of an item's title also where they are no markup, and the backslash of an escaped character was shown: `Range [°C]` read `Range °C`, `Array a[0]` read `Array a0`, `Multiplies 2 * 3` read `Multiplies 2 3`, `t_max_` read `t_max` and `\+4 °C` kept its backslash, in every list, report and reference. The item's text was right, and so was every check, count and fingerprint. Workaround: put such a part in backticks, `` `[°C]` ``. Fixed: a title is the line as rendered Markdown shows it. The first `tyr check` with the new version reports each list, table and reference that shows such a title as out of date; `tyr check --fix` rewrites them.

```xml tyr
<tyr-field name="key">KI-26</tyr-field>
<tyr-link type="affects" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="91d09673-1ec2-44ef-a2d9-97d50fe1112f" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U3">
```

### `tyr move` out of a source file could delete the code between an item's tags

An item whose closing tag stands below code, such as `</tyr-item>` under the test function instead of above it, took that code out of the file when it was moved: `tyr move`, `tyr_move` and Move in both UIs left it in neither file, said only that the item was moved, and exited 0. The item then counted as a test of its requirement still, so `tyr coverage` and `tyr check --strict` passed though the test was gone. Notice it in the version control's diff of a move, or by a test that no longer runs. Workaround: before a move, look at the lines between the item's tags; what `git diff` shows as removed is there to put back. Fixed: what leaves a source file is comment lines and blank lines only, the rest of the file is compared, and otherwise the move is refused, names the line and writes nothing.

```xml tyr
<tyr-field name="key">KI-27</tyr-field>
<tyr-link type="affects" target="e7274b8c-bb5f-4751-8e58-9398475599e0"/>
<tyr-link type="affects" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8b8364fc-2df3-4cdb-8cc5-473fd15575db" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5, U7">
```

### A change in a file that git was told not to look at was not seen

tyr took git's word for which files differ from a commit. Git says nothing of a file marked `assume-unchanged` or `skip-worktree`, shows no lines of a text that an attribute marks as binary (`*.md -diff`), and with `core.checkStat = minimal`, `core.trustctime = false` or a file monitor can take a changed file for the same. An item reworded there was unchanged for `tyr diff`, `impact`, `log` and `report --base`; its pass from before the change stayed a `pass` where it is an `outdated pass`; the note that a run on the last commit may not have seen uncommitted changes was missing; and a stamp said `clean`. So did a stamp with items in a file that only the user's own ignore rules leave out. An item that left the project by a model or an ignore file added in its directory was in no such list either. The other way round, a file that a sparse checkout leaves out was listed as removed when it had changed since the base. `tyr events --head REV` and `tyr report --head REV` were right, and so are all of them in a fresh clone. Notice it by `git ls-files -v`: a line that starts with `S` or a small letter is such a file. Workaround: judge results and make reports in a clean, full checkout, as CI does. Fixed: tyr compares such a file itself, and says what a sparse checkout leaves out.

```xml tyr
<tyr-field name="key">KI-28</tyr-field>
<tyr-link type="affects" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"/>
<tyr-link type="affects" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="affects" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="15f9cdcb-96b3-41a9-be09-2616415d54f7" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U5">
```

### Items in a submodule's own files are not compared

When a git submodule has no model of its own, the project around it reads its files as its own, but its history is in another repository. `tyr diff`, `impact` and `log` say nothing of a change to such an item, and `tyr report --base` lists every item there as added. `tyr events` says of its passes on an earlier commit that whether the item changed since is not known; and a submodule that is not checked out is not mentioned, though its items are in no count. Workaround: give the submodule a model of its own and list it under `externals` ([Several projects](guide/several-projects.md)), which compares it in its own history; or make the report with `--head REV`, without `--base`, which reads submodules at the commits recorded.

```xml tyr
<tyr-field name="key">KI-29</tyr-field>
<tyr-link type="affects" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3fb5eda2-3bd8-486b-b743-63d54adb35ba" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U5, U7">
```

### Two versions read at the same moment could be mixed

With `--head`, `tyr events` and `tyr report` write that version of the project into a temporary directory and read it there. So does every other read of an earlier version whose ignore files (`.gitignore`, `.tyrignore`) differ from those here: `tyr report --base`, a pass made on another commit that is compared with the items of now, and the copy of a project compared with the `version` the model names. The directory's name was made of the process id and the time, and one that was already there was taken. One tyr that answered two such requests at once (`tyr mcp`, `tyr webui`, `tyr tui --mcp`) could so write two versions, also of two projects, into one directory. Mostly this ended in an error, such as `git checkout-index failed`, but the answer could also be made of the other version's items, or lack items, without a word. It takes two requests within one tick of the clock: a microsecond on macOS, where it was seen in tyr's own tests, and much less on Linux and Windows. A command on the command line is not affected, unless several containers share one temporary directory. Workaround: make the reports that are kept as evidence with the command line. Fixed: each version is written into a new directory that nothing else uses.

```xml tyr
<tyr-field name="key">KI-30</tyr-field>
<tyr-link type="affects" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"/>
<tyr-link type="affects" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bddd7bdb-5025-4505-8b9e-08f8ae9d57fc" type="known-issue"
  fixed_in="0.2.0"
  found_in="0.2.0"
  kind="malfunction"
  uses="U3">
```

### An edit of a source file could delete the code between two tags

Where code stood between the opening and the closing tag of a link, a field, a reference, a query of a list or a table in a source file, such as `</tyr-link>` under the test function instead of above it, an edit that wrote these tags anew deleted that code: `tyr unlink`, `tyr set` of a field of several lines, `tyr set` of a key that such a reference names (also in a file the command did not name), `tyr check --fix`, their MCP tools and both UIs. Each said only what it changed and exited 0. In a block comment, `tyr set --text` with a text holding `*/` wrote the rest of it as code. An item whose test function was deleted so still counted as a test of its requirement, and `tyr coverage` and `tyr check --strict` passed. Notice it in the version control's diff, or by a test that no longer runs. Workaround: put each closing tag above the code; what `git diff` shows as removed is there to put back. Fixed: the code of a source file is compared before each write, and an edit that would change it is refused, names the line and writes nothing; `check --fix` leaves that fix out and says so.

```xml tyr
<tyr-field name="key">KI-31</tyr-field>
<tyr-link type="affects" target="28846a8a-9079-4b73-976c-826d5c0618af"/>
</tyr-item>
```
