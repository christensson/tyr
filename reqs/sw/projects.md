# Software requirements: several projects

```xml tyr
<tyr-item id="dc40fe3d-50aa-4978-bd26-0b6c7328ad53" type="sw-req" status="implemented" uses="U2">
```

### Project id and externals

The model shall accept an `id` (parts of lower-case letters, digits, '.', '_' and '-' joined by '/') and a list `externals` of other projects' ids, each with an optional `path` relative to the model and an optional `url` that says in one line where to get the project, and an optional `version` (SW-PROJ-14; one word that can be a tag or a commit, kept as written), and shall reject an invalid or repeated id, the project's own id among its externals, and externals in a model without an id. `tyr init` shall propose the directory's name as the id, and `tyr model` shall show all of them. The `url` is text for people: tyr shall show it where the project is missing (`tyr projects`, the error of SW-MODEL-22), and never open it.

```xml tyr
<tyr-field name="key">SW-PROJ-1</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b" type="sw-req" status="implemented" uses="U2">
```

### Where a project is

An external project's directory shall be taken from the first source that names its id: an override for the run (`--project-path`, `TYR_PROJECTS`), a `tyr-projects.yml` in the declaring project's directory or above it (nearest first), the model's `path`, then the user's `tyr-projects.yml`. The directory must hold a model with that id; otherwise, or when no source names it, the project shall be unavailable with the reason, and the opened project shall still load. Externals of externals shall be loaded too, each project once.

```xml tyr
<tyr-field name="key">SW-PROJ-2</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c054fa44-96de-40b2-85ae-15a4e35d3969" type="sw-req" status="implemented">
```

### The projects command

`tyr projects` shall list the opened project and each external with its directory, the source of that, its item count or why it is unavailable, and with version control the version of the copy found (`at v1.0 (0427f7fd)`: the last commit by its tag, or by the nearest tag before it and the distance, else by its short id, and `uncommitted changes`; `vcs` and `describe` in JSON, left out when it cannot be read), and with `--all` the projects the location files know that are not used. Where the opened project cannot be read only because projects it takes definitions from are not found or not read (SW-MODEL-22), it shall answer all the same, on the command line and over MCP: each project of its model by id and place, items left out, a missing one with what is taken from it (`takes` in JSON) and what to do, and where a file of places cannot be read, that fault at each project it hides. `tyr projects add` shall record the project here or in a given directory in the user's file, or with `--local` in the project's own `tyr-projects.yml` with a relative path, also a project that cannot be read since one it needs is missing, and shall keep an entry that points elsewhere unless `--force` is given; `tyr projects remove` shall delete an entry. Where the project here uses another directory than the one just recorded, since a source that comes before the file names it, `tyr projects add` shall say which directory that is, how it is known and the command that has the recorded one used here (`used` in JSON; no command where the other was given for the run), and `tyr projects` shall say of a project found by the `path:` of a model that the user's file records another directory that holds a project, with that command (`not_used` in JSON); neither shall change which directory is used.

```xml tyr
<tyr-field name="key">SW-PROJ-3</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="41cd19df-ec94-4065-8f4c-f046727e0e6e" type="sw-req" status="implemented" uses="U2">
```

### Links into external projects

A link shall name the project of its target with a `project` attribute holding that project's id when the target is in another project, and `link`, `unlink` and `create --link` shall write and remove such links, taking the target by id or key, or as `PROJECT:REF` when several projects match. Link rules shall name an external item type as `<project id>:<type>`, or `<project id>:*` for any, only as a target and only for a listed external. Event types may target and judge an external's items, through its own links (SW-EVT-10). `check` shall report a link naming an unlisted project (`unknown-project`), and for an available project a missing target, an obsolete target and a link the rules do not allow; for an unavailable one it shall give one `external-unavailable` warning with the number of unchecked links, an error with `--require-externals`; the text of `check` shall say it in one line of more than four that are absent and that nothing here points into, naming three and counting the rest.

```xml tyr
<tyr-field name="key">SW-PROJ-4</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c1494835-152e-4d9b-ae3e-2cab40d3b887" type="sw-req" status="implemented">
```

### Reading across projects

`show`, `trace` and `list --linked-to` shall follow links across projects in both directions, judging each link's direction by the model of the project it is written in, and shall mark an item of another project with its project id. `list --project` shall list an external project's items, and the query function `linked_from` shall count the links that the project and those its model lists (SW-PROJ-15) write into them, so that "which of these has nothing linked to it" has a true answer. The query functions `reaches`, `reached_by` and `related` shall accept an item of another loaded project, by key, id or `PROJECT:REF`, and follow the links between the two projects.

```xml tyr
<tyr-field name="key">SW-PROJ-5</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c0ed239b-99f7-4702-8572-be5ae4e86555" type="sw-req" status="implemented" uses="U3">
```

### Coverage across projects

A `require_incoming` rule that names an external item type shall count each such item of an available external project and report those that no item of this project links to, in `check` and `coverage`; a `require_outgoing` rule shall accept a link into an external project, and one into an unavailable project shall count as given by `check` (SW-PROJ-10 says how coverage counts it).

```xml tyr
<tyr-field name="key">SW-PROJ-6</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ff826de4-29e9-4d40-833f-e30b578626fb" type="sw-req" status="implemented" uses="U3">
```

### Coverage without an external project

Coverage (`coverage`, `info`, the terminal UI's and the web UI's Check and Model views) shall not count as covered what it could not check because an external project is not available: a `require_incoming` rule on that project's item types shall not count its items, and an item whose only link a `require_outgoing` rule counts goes into such a project shall be left out of the rule's covered and total items (`unchecked` in JSON). Such a rule shall name the projects (`unavailable`) and say `not checked: links into PROJECT (not available)`, with the number of items left out when any; a rule nothing of which could be checked shall read `not checked` instead of a count and have no `percent`, and the last line of `coverage` shall not count it among the rules met but end with what was not checked. `coverage --strict` shall fail as long as such a rule could not check all its links, also where every item it counts has its link.

```xml tyr
<tyr-field name="key">SW-PROJ-10</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16d03173-d21a-4723-abe2-a1e78acc641a" type="sw-req" status="implemented">
```

### External projects are read-only

Commands that change an item or read its history (`obsolete`, `link` and `unlink` as source, `create --after`, `log`) shall refuse an item of an external project with a not-allowed error naming its project and what runs a command there (`tyr --project ID`; over MCP `project: ID`); `review` shall add the `tyr --project ID review ITEM` command that reviews its links there, with `--to` when given. A write's findings that name a suspect link written in an external project shall name its source as `ID:KEY` and give its `tyr --project ID review ITEM --to THIS:TARGET` command (several: `tyr --project ID review --list`, beside `tyr review --list` for this project's), since a review here refuses it; the refusal names its `--to` as that project names it, and comes before a refusal for this model reviewing no link type. Such a change is made in that project, with `project` (`tyr --project ID`), against its own model (SW-MCP-7); for an external this model marks `readonly: true` the commands are `tyr -C DIR …` in its own directory (SW-PROJ-8).

```xml tyr
<tyr-field name="key">SW-PROJ-7</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e" type="sw-req" status="implemented">
```

### Read-only externals

An entry under `externals` may say `readonly: true`. In the project whose model says it, tyr shall change nothing in that external, in any front end: a write there (`tyr --project ID`, the terminal UI opened with `--project`, `project` over MCP even with `--write-externals`, the web UI, `model --replace`, `init`, `edit`) shall be refused with a read-only error naming the model's entry and the exact command that makes the change in the external's own directory (`tyr -C DIR COMMAND`, the directory as `tyr projects` shows it, on Windows without a verbatim `\\?\` prefix where it means the same without), and the hints that would run a command there (reviewing a link written there) shall give that command instead of `tyr --project ID`; a server started there with `--project` (`mcp`, `webui`, `tui --mcp`) shall serve it read-only, saying why. A change of the key shall count as soon as the model is saved, in a running server and terminal UI too, wherever it was changed: a write that starts after `readonly: true` is saved shall be refused, also before any window shows it, and one after it is taken away shall go through without a new start. So shall a write in an external that the model no longer lists be refused, and in one opened with `--project` that it lists in another folder. A server started with `--project` in a project so marked stays read-only until it is started again, and says so. While the opened project's model can't be read, writes into its externals shall be refused, saying why. No entry shall allow more than the program was started with (`--readonly`, no `--write-externals`). Only the opened project's model counts: run in the external's own directory, or reached as an external of an external, the project is written as before. `tyr projects`, `tyr info` and `tyr model` shall say which externals are read-only.

```xml tyr
<tyr-field name="key">SW-PROJ-8</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6920683f-4a67-45a0-84ab-0a04200c5a83" type="sw-req" status="implemented" uses="U4">
```

### Links from other projects to review

Listing the links to review (`review --list`, `tyr review` without arguments, MCP `tyr_review {}`) shall also count, for each project the model lists, the links of reviewed types it writes to this project's items that are suspect or unreviewed as `show` marks them, limited to the items, paths and `--to` given and left out with `--link`; they are reviewed in their own project and are neither listed as this project's links nor counted in its total. A model without a reviewed link type of its own shall list them too, with the note SW-CLI-14 gives (marking still refuses). The text shall add one line per project after the count, `N links from ID wait for review there` with the command that lists them there (`tyr --project ID review --list`, or `tyr -C DIR review --list` for an external this model marks `readonly: true`, SW-PROJ-8); JSON gives them as `elsewhere`, with the project, its name, that command and the links (item with its project, type, target, state). The terminal UI's Review shall say the same line with `tyr --project ID review --list --tui` (SW-TUI-31), the web UI's Review the line with a link to the project's Review (SW-WEB-18).

```xml tyr
<tyr-field name="key">SW-PROJ-9</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f5a19bae-7fb4-4622-81e0-5bdbfb06f992" type="sw-req" status="implemented" uses="U3">
```

### Links written in the projects that use this one

Where a `require_incoming` rule asks an item of this project for a link, one written in another project shall count as one written here when all of this holds: the opened model lists that project under its `externals` and it is loaded; the link's type and the type of the item it is written on are the opened model's own, by the project that defines them and never by their name alone, the item type with every field the opened model adds to one it takes; a rule of the opened model allows the link; and the item is not obsolete, has a valid id that no earlier item there has, and may have the link by its own project's model. One rule in the core shall decide this for `check`, `coverage`, `info`, `report`, both UIs and `events`. Coverage shall name each such project with the number of items its links cover (`covered_from` in JSON), and a report's trace each linking item with its project. The message of a missing link shall name a link of another project the model lists that looks as if it met the rule and does not count, with the reason; it shall change no other result.

```xml tyr
<tyr-field name="key">SW-PROJ-11</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9c76c9c8-6477-4789-acdc-577ff77c0ba0" type="sw-req" status="implemented" uses="U3">
```

### A project that uses this one and is not available

While a project the opened model lists is not available, an item that lacks an incoming link here may have it there. It shall be missing the link all the same: `check` shall report `missing-incoming-link` with the severity the rule has when every project is available, and `coverage`, `info`, `report` and both UIs shall count it as without the link, so that no check passes only because a project is not at hand. Each shall name the projects that may hold the link (of more than four, the text names three and counts the rest): the finding's message at its end, with `tyr projects` for why they are not available; `coverage`, a report and an event run beside the rule or link (`may_be_in` in JSON; `missing links may be in PROJECT (not available)`). Where no item lacks the link, nothing shall be said. This holds for every project the model lists, also one its own rules link into or only references go to. A change report shall take a missing incoming link for the same finding and the same gap in both versions whatever its message says of other projects, and shall name the projects not available beside a rule's new gaps.

```xml tyr
<tyr-field name="key">SW-PROJ-12</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="803d1769-bff0-490f-82c4-0a05fcdd82a3" type="sw-req" status="implemented">
```

### Retiring and deleting what other projects use

In a project whose model lists the projects that use it, `obsolete` shall list the active items of those projects that link to the item beside this project's own, each with its project, and add a finding per project naming them, and `delete` shall refuse an item they link to, naming them as `PROJECT:KEY`. While a listed project is not available, both shall do their work and add a finding that links to the item may be there, naming the project; `obsolete --undo` shall add neither. The project that opened this one with `--project` reports its own links as before (SW-PROJ-6), not a second time. Of a project that only another one lists nothing shall be named; a link it has still refuses a delete.

```xml tyr
<tyr-field name="key">SW-PROJ-13</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4ecf029e-dda6-4ada-b243-509f25394b64" type="sw-req"
  uses="U2, U3, U5, U7"
  status="implemented">
```

### The version of another project

An entry of `externals` may name the `version` of that project this one needs: a tag or a commit of its repository. Without it nothing about versions shall be reported. For an available project whose version is named, `check` shall compare the copy found with it and warn at the model (`external-version-differs`; an error with `--require-externals`) when the model or a file with tyr tags differs from that version, line ends aside, a changed, untracked or missing file included; when the history of the copy has no such version, saying so of a shallow clone; and when the two cannot be compared (no repository, no `vcs`, a name that can move, such as a branch, a submodule that is not checked out), with the reason. It shall say nothing when no such file differs, whatever commit is checked out. `tyr events` shall give the same warning for each such project whose items the run is judged by, that a rule excusing items may look into, or whose definitions the model takes, with the command that judges by the version named from the same copy where one does; with `--head REV` for one that stood at another version there than the one named. While the copy differs or lacks the version, a message about a link, reference or value judged against it shall say to get that version first, in the place of the command that would change this project, and `check --fix` shall not write text taken from that copy.

`tyr coverage` shall say, below each rule and in its last line, of each such project that its copy is not the version named, or not compared with it, when the rule counts its items, an item here is covered only by links into it or in it, or an exception of the rule may look into it; in the last line also when the model takes definitions from it. `--strict` shall then exit 1, however full the rules are. `info`, `report` and the first pages of both UIs shall say it with the rule; in JSON it is `other_version`, with the project, the version and what the copy is.

`tyr review` shall write no review of a text from a copy that differs from the version or lacks it: for a file, a directory or a query such links shall be listed as not reviewed, saying to get the version first, and an item named alone shall be refused. With `--to` the link shall be marked, and the answer say of which copy the text was.

What is found shall be of the opened project alone: in a server, each project that names a version of a shared copy shall be told about its own, and a tag or commit fetched or moved shall be seen without a change of a file. `tyr projects`, the manifest of a report and the terminal and web UIs' model views shall show the version named, the first two with what the copy is against it: a copy whose commit is not the version's, or with a change not committed anywhere in its repository (those in the opened project's folder aside, where it is the same one), shall not be called that version there, but be said to have its items and model, with the version's commit.

```xml tyr
<tyr-field name="key">SW-PROJ-14</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d48497a5-428e-4091-8d19-c9c9f3660b80" type="sw-req"
  status="implemented"
  uses="U3, U5, U7">
```

### Projects that only another one lists

A project that the opened model does not list itself, though a project it lists does (another customer of a product), shall change no result of the opened one and be named in none, whether it is available or not. A link written there shall count in no query, and so in no rule, exception, list or selection (`linked_from`, `reached_by`, `related`), and an item there shall not take a key from one of a project the model lists. The column `linked_from` of a table or a list, what a review shows beside a link and the look before a delete shall count no link of it, and its keys shall keep no text from being an autolink. `check`, `coverage`, `events`, `report`, `diff`, `log`, `impact`, `review`, `info`, a stamp and their messages, and what a UI says of a change elsewhere, shall name none of them, except one that a definition of the model comes through, or whose items a run is judged by. An item of a project that a listed one links into, such as a supplier of the product, shall still be found by a query that follows that link, and be looked at where a run may be judged by it. What answers what is there shall stay: `projects`, and `show` and `trace` of an item. Run for the project that lists it (`--project`), the answer shall be as that project's own; a project that the model lists and that is not available shall still be told (SW-PROJ-4, SW-PROJ-10, SW-PROJ-12).

```xml tyr
<tyr-field name="key">SW-PROJ-15</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```
