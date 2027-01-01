# Known issues

The malfunctions and limits of tyr known to affect a classified use (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports, U7 outcomes from events; see [validation.md](validation.md)), each with the first version it affects (`found_in`) and, once fixed, the version that fixed it (`fixed_in`). An issue stays listed once a released version had it, also after it is fixed. One that was found and fixed before any release had it is not listed: a missing number is such a one. Before the first release 17 were, and they stand in the git history of this file. No number is used twice, and all up to KI-34 are taken (KI-25 was never an issue). The `dev` pre-release is not a release. A `malfunction` is tyr doing what its requirements say it must not; a `limit` is a behaviour by design that a team must know and work around, and stays open until a change of design lifts it. `tyr self-test` lists those that affect its own version, as known when it was built; this file, on the main branch, is the current list. A problem is reported in the [issue tracker](https://github.com/christensson/tyr/issues); one confirmed to affect a classified use becomes an item here in the commit that confirms it, and the commit that fixes it sets `fixed_in` and names it in the changelog (before the first release it takes the item out).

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
<tyr-item id="03b020b5-bf64-4585-bd18-338360abdd96" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U4">
```

### A review fingerprint does not record who reviewed

A reviewed link holds the fingerprint of its target as it was reviewed, not who reviewed it or when; `tyr link` of one item to one other and `tyr create` write the fingerprint themselves, and `tyr review PATH` confirms every link under a path at once. A group confirmed after one look (`tyr review --group`) looks in the file like links judged one by one. Workaround: `tyr review --list --all`, and every baseline report, name the commit that recorded each review and how many it recorded at once; let the approval of the change review carry who reviewed, and review a diff that writes fingerprints like any other change.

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
<tyr-item id="998de2f8-6529-4126-a9a4-30abaac2a4b1" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3, U7">
```

### An exception's query counts links of other projects by name

A link requirement's exception whose query asks for links, such as `linked_from("reviews")`, reads the links of this project and of every project its model lists by the name of the link type alone, as every query does; coverage counts a link from another project only when its types are this model's. So a project this one lists, with a link type of its own that has the same name, can excuse an item from the link, in `check`, `coverage`, `info` and `report`, and in `tyr events`, where the item reads `no link needed` instead of `no link`. Notice it in `tyr coverage`, which counts the excepted items under their reason, and list them with `tyr list -q QUERY`. Workaround: write the exception over a field of the item (`verified_by == "review"`).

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

A project is known by its `id` alone, so that checkouts in different places are one project. If a project that uses this one took its types from another directory whose model has the same id but other definitions, its links count here by the types' names and that id. The check of that project finds it only when the other directory lacks the linked item (`dangling-link`); when it holds the item too, such as an older checkout, no check reports it. Workaround: give each project an id of its own, and compare the model hashes in the stamps of both projects' reports.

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

A test that passed before its requirement was reworded gives it an `outdated pass`, but only where tyr can know that. It cannot, and the requirement still passes, where the link type is not reviewed (`review: true`), or this link never was, and the run's version is not known either: no `vcs: git`, no source field of `role: commit`, a commit that is not in the repository (a shallow clone), or an item of another project than the commit's. A `note:` line or the `events-other-commit` warning says so, and a pass over a link with no review recorded is counted as one (`pass_unreviewed`). A link made, or given another type, after the run leaves the pass a pass, which is told where the run's version is known (`pass_younger`). Whether a run saw uncommitted changes is not known (a `note:`, which names the items reworded), and a change of the code under test is said only by `events-other-commit`. That a test's own code changed, or was emptied, below an item that stayed as it was makes no link suspect and fails no gate; `tyr report --since`, `tyr report --base` and `tyr impact` name such tests in a line (where a quote in a regular expression, `/"/`, stands before a comment, a test of which only that comment changed too), and count the files with items or events that changed outside of items; a change in a file without any, such as the code under test, they do not mention. Workaround: read the change of the code with `git diff`, name the commit in every source, and gate on `tyr check --strict` and `tyr events --strict` together, on committed files.

```xml tyr
<tyr-field name="key">KI-14</tyr-field>
<tyr-link type="affects" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="affects" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="64fb6d7c-af79-4705-98cb-f7a38ef50737" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3, U4, U5">
```

### Links and values are judged against the copy of another project that is there

A link into another project is checked against the copy of that project that tyr finds on this machine, whatever version it is. With a copy older or newer than the one the links were made for, a link that is right is reported as leading to no item or as suspect, a value of a type taken from that project as not allowed, or the other way round a fault of the version meant stays unseen; coverage and reports count accordingly. Where the model names the `version` of that project, `tyr check` warns `external-version-differs` when the copy is not that version, so does `tyr events` of a project the run is judged by, and `tyr coverage` says it of each rule that counts by it, failing with `--strict`; without it, notice it with `tyr projects`, which shows where each project was found and at which commit, or by the external projects' commits in a report made with `--stamp`. Workaround: name the version and gate with `--require-externals`, hold the other project as a git submodule, or let CI check out a fixed version of it, and compare the commits before a release.

```xml tyr
<tyr-field name="key">KI-20</tyr-field>
<tyr-link type="affects" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="affects" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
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
<tyr-item id="2fe5973c-4827-4379-953d-bafcd6b13c50" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3, U5">
```

### A merge can drop or retire what a branch changed, and the check passes

A merge without a conflict can leave an item obsolete that the other branch had just changed, and one side taken whole (`git merge -s ours`, `git checkout --ours`) drops what the other wrote: a value, a link, a review, an item. One that keeps both changes can leave an item decided (such as `agreed`) with a text that only the other branch had, which nobody decided, or a review of a link whose item the other branch had changed. `tyr check` names such items beside its report while the merge waits for its commit or is the last commit, with the exit status as without them, `--strict` included; `tyr diff --commit MERGE` lists them at any time. Of a squash, a rebase, a cherry-pick or a fast-forward neither says anything, since nothing in the repository tells what was joined, nor of a clone without the commits joined (`diff --commit` says that it is not known), of a value that somebody chose at a conflict or wrote anew in the merge (a status too), of the model and items in files that only the other branch's model reads, of a document's own fields and of text outside items. `check` looks at the last commit alone, not at a merge below it. Workaround: compare the result with both branches (`tyr diff --base`), and in CI read `not_kept` of `tyr diff --commit MERGE --format json` for each merge since the last run, with the whole history fetched.

```xml tyr
<tyr-field name="key">KI-32</tyr-field>
<tyr-link type="affects" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"/>
<tyr-link type="affects" target="99896054-d3ec-449c-b061-a1dc2807879f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0fe45ab2-1e8f-4f46-b72e-826eca42ae70" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U4">
```

### A review stands when its own item is reworded or its link gets another type

A review is of the target's text: only a change of the target makes the link suspect. When the item the link is written in is reworded afterwards, or the type of the link is changed by hand (`verifies_part` to `verifies`), the review goes on counting: `tyr check`, `tyr review --list` and `tyr coverage` say nothing, with `--strict` neither, so a test reworded until it no longer fits its requirement keeps its reviewed link. Notice it where the reviews are asked for: `tyr review --list --all`, the list of reviewed links in both UIs and the reports that name the commit of a review say `SW-7 changed since (text)` of a link whose item is not as that commit left it, and `tyr report --base REV` counts the reviews that stand though their item changed since REV and names a link that had another type. Neither sees a change in the same commit as the review, without version control nothing is said, and the commit that gave a link another type counts as the one that recorded its review. Workaround: read these lines of the change report when a change is approved, and where an item means something else, take the review of its link back (`tyr review ITEM --to TARGET --undo`): it then waits for a review, which fails `tyr check --strict`. Commit that before `tyr review ITEM --to TARGET`, which else writes the line it had; a report from an older base names the link still.

```xml tyr
<tyr-field name="key">KI-33</tyr-field>
<tyr-link type="affects" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3e233ed2-c740-4a9a-9b66-2e9e621ab07c" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U7">
```

### A requirement passes without a test in a run where a rule excuses its tests

An `out_of_scope` rule that matches tests says that a run needs no result of them, and not why: a test that needs a certain rig, and one written for a single variant, look the same. So with `expect_each` a requirement passes when its tests passed in the runs that need them, though no test was expected in another run, and `tyr events --strict` accepts it. Notice it in the line `no test in RUN: …` below the counts of `tyr events`, in both UIs and in `tyr report --events`, and in JSON in `untested`, which a pipeline can refuse. Without `expect_each` nobody has said that each run counts, and nothing is said. Workaround: let a rule about tests name only those whose requirements need no result in that run, and a rule about requirements those that do not hold there; for a product line let each project judge its own runs too, where such a requirement is `out of scope` and no pass.

```xml tyr
<tyr-field name="key">KI-34</tyr-field>
<tyr-link type="affects" target="30416584-546b-4777-94a3-f03c79d294b1"/>
<tyr-link type="affects" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```
