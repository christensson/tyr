# Software requirements: events

Records of a run that annotate items, such as test results, read from the run's own files and judged by the model (STK-49, ADR 0044).

```xml tyr
<tyr-item id="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d" type="sw-req" status="implemented" uses="U7">
```

### Event tags

tyr shall read `<tyr-event>` and `<tyr-event-source>` tags anywhere in the files `tyr events` is given, whatever their format, also XML-escaped (`&lt;tyr-event …/&gt;`); a self-closing source shall apply to the events after it until the next source, and a wrapping source (`<tyr-event-source …>` … `</tyr-event-source>`) to the events inside it; in a file read as XML, tags in comments shall be skipped and tags in CDATA sections read. A file shall be read as XML when it is named `.xml`, or when its first character other than white space is `<`, unless it starts with a self-closing `<tyr-event-source …/>` or a `<tyr-event …/>`, or that `<` is followed by what cannot start a tag (no letter, `_`, `:`, `?` or `!`), as in `<6> boot`: that is a log, in which a printed `<!--` hides nothing. A closing source tag shall close only a source written in the same form, raw or escaped. In a file read as XML that names an event, a comment that is never closed, or closed only by the end of another started in it with an event between, shall be an error at its `<!--`. A tag that is not read and was meant to be an event or a source shall be an error: its name is one of the two with other letter case or `_`, with a letter off (two in `tyr-event-source`) or two neighbours swapped, something else than a space, `/`, `>` or an entity follows it, or its `<` is written as a number (`&#60;`, `\u003c`), and it has the attribute that an event (`target`) or a source (`type`) cannot do without; once for each name and form in a file, with the number of the others. The scan and `tyr check` shall never read events; a UI shall read them only from the files the user named to it (SW-EVT-20).

```xml tyr
<tyr-field name="key">SW-EVT-1</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ec0e1584-383f-403a-b729-7cde8cefa507" type="sw-req" status="implemented" uses="U7">
```

### Event types in the model

The model shall declare event source types under `event_sources` (their fields, a `default_event`, at most one field with `role: commit`, and `expect_each`, SW-EVT-16) and event types under `events` (a `label`, the `sources` they come from, the item types they `target` as a link rule's `to` names them, their fields, an optional `outcome` of a `field`, the values that `pass` and `fail`, and the link names it goes `through`, `PROJECT:LINK` for a link type of an external project, SW-EVT-10, and with it optional `out_of_scope` rules, SW-EVT-9), and tyr shall refuse a model whose event sections name a type, field, value or link it does not define, or give a field that cannot be an attribute.

```xml tyr
<tyr-field name="key">SW-EVT-2</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="250ec4d5-bfdc-42d1-98c5-79ba93164237" type="sw-req" status="implemented" uses="U7">
```

### The outcome of a target

For an event type with an `outcome`, an event shall pass when its field's value is one of `pass`, fail when it is one of `fail`, and otherwise be not concluded; an event that cannot be relied on (no source before it, a source of an unknown type, nested or never closed, a field of the source or the event not as the model says, a source type the event type does not list, a target of a type it does not list, a tag of tyr's in its file that is malformed or misspelt, or a comment there that is never closed, SW-EVT-1, a target whose id another item of its project has, unless both are obsolete) shall not pass. A target shall fail when any of its events fails, pass when at least one passes and none fails, and otherwise be not concluded; where the model names the runs a result is expected in, SW-EVT-16 says when.

```xml tyr
<tyr-field name="key">SW-EVT-3</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a96df003-4b06-4a93-8c92-0d5d607a7f2d" type="sw-req" status="implemented" uses="U7">
```

### The status of an item through links

For each link name of an `outcome`'s `through`, each item that a target which is not obsolete links to with it, and each item of a type such a link may reach from a target, shall have a status from the outcomes of the targets linking to it: fail when one failed, pass only when every one passed the present wording (else outdated pass, SW-EVT-15), not concluded when one is, partly when some passed and the others have no event or one is itself partly (SW-EVT-16), none when none has an event, no link when no target links to it (none when only a target type's item in a project that uses this one does, by a link that counts there as coverage, SW-PROJ-11: that item is named, without a result, and leaves the other statuses as they are; the projects not available in which such an item may be are named, SW-PROJ-12), out of scope where a model rule says the run is not meant to judge it (SW-EVT-9), and no link needed where no target links to it and the rules that ask for the link except it (SW-EVT-12); listed worst first.

```xml tyr
<tyr-field name="key">SW-EVT-4</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4" type="sw-req" status="implemented" uses="U7">
```

### Problems in the events

tyr shall report an event of a type the model does not define, with no source, with no type and no default, from a source type its type does not list, whose target is no item's full id, is of a type its type does not list or is obsolete (a warning), a file that is not UTF-8 or holds a NUL byte, as UTF-16 does, of which no event is read (an error, so that the run does not pass), and a source of a type the model does not define, nested in a wrapping one or never closed, each with a code of its own; a field not as the model says with the field codes of `check`, of a source without a guess at the value meant, since a run records what it was; and with `vcs: git` a source whose `role: commit` field names another commit than the project's last one, than the version judged (SW-EVT-19), or, for another project whose `version` the model names and whose copy has the items and model of that version (SW-PROJ-14), than that version's, which the warning names then, but for results committed between the two (SW-EVT-17), as a warning, once for each such commit at the first source that names it, with the number of the others, what differs between the two commits, results read here aside (whether the model does, how many files with items and how many others, by name those of the opened project and beside it, by number alone those of another project, and nothing said of items where that is not known), and what to do: where the commit is the project's, how to judge them at it, unless its model there is missing or has no event types; where a version is named, to run the tests on it or name the one they were made on; or, where it cannot be read, why, and that it is not known whether the items changed since (SW-EVT-15); and as a warning each source with a passed or failed result that a rule with `sources` puts out of scope of it (SW-EVT-9), and, once for each project, the places that could not be read (SW-CHECK-44). Of each event type with an `outcome` that is shown it shall further report, as a warning once for each project, one that is not available and that a target type, a `PROJECT:LINK` or a link of `through` from a target goes into, with the number of links of the targets into it, whether there are any or not, but not one that `external-version-unnamed` names; and each item whose id an earlier item of its project has (`duplicate-id`), where one of the two is a target or of a type that a link of `through` may reach and not both are obsolete: an error at the item, and for another project one warning. It shall name no other listed project that is missing. Where every target of a type not listed is of one other project whose own model has an event type for it, the text shall name that project after the problems, with the command that judges the files there.

```xml tyr
<tyr-field name="key">SW-EVT-5</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="27cbc78d-7c38-43b9-a4b2-535445d01cd7" type="sw-req" status="implemented" uses="U7">
```

### tyr events

`tyr events PATH…` and the MCP tool `tyr_events` shall take the run's files and globs (a pattern in what the user wrote alone: a `[`, `{` or `\` in the name of the folder the project is in is none, also in an absolute glob), `--type`, `--strict`, `--query` (SW-EVT-13) and `--group-by` (SW-EVT-14), and give per event type, under its label, the sources with their fields, each target with its outcome and its events with their places, the statuses through each link, the counts, those of each run a result is expected in (SW-EVT-16), how many events of the type each source holds and on how many targets, with an `outcome` the targets without an event that are neither obsolete nor out of scope, those of them without a link of `outcome.through` named, and the links (`1 of them with no verifies link: T-4`, `without_result`), whether everything passes (`all_pass`, in JSON and in the report's verdict), and each file read with its SHA-256, named from the project's root when it is inside the project, else as it was given, or by its whole path where another file has that name, on Windows without the `\\?\` of a resolved path where it means the same without; they shall exit with status 1 on an error in the events, with `--strict` also on a warning or an outcome or status that is not pass (nor out of scope, SW-EVT-9, nor no link needed, SW-EVT-12) or when no event type has events, and with 0 otherwise. With status 0 though an outcome or status is not pass (nor out of scope, nor no link needed), the last line of the text shall start with `not all pass:`, and for files without any event with `no events:`, not `ok:`, and name `--strict`.

```xml tyr
<tyr-field name="key">SW-EVT-6</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5" type="sw-req" status="implemented">
```

### The counts and what does not pass

`tyr events --summary` and `summary` of `tyr_events` shall give the same judgement, counts, problems, last line and exit status as without it, and in JSON the same sources, but of the targets only those whose outcome is not pass (none of an event type without an outcome) and of the items through each link only those whose status is neither pass, out of scope nor no link needed (SW-EVT-12), saying in JSON how many were left out (`left_out`). The text shall say first what the run leaves open (SW-EVT-18), name only the `out_of_scope` rules that put something out of scope or that a warning names, with how many more there are, and count the sources, so that a gate over a large run shows its failures and counts in a few lines.

```xml tyr
<tyr-field name="key">SW-EVT-8</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f138a668-6288-43aa-b7f0-ec3b6d3060d1" type="sw-req" status="implemented" uses="U7">
```

### Out of scope of a run

An event type with an `outcome` may list `out_of_scope` rules, each with `items` (a query, as `tyr list --query` takes, run over the items of every loaded project the event type judges), optionally `sources` (a CEL expression over a source's fields, `null` for a field it lacks, and `type`) and a `reason`; tyr shall refuse a rule without a reason, one on an event type without an `outcome`, and one whose `items` or `sources` does not compile; its further mistakes are those of SW-EVT-25. An item without a value for a field that decides the query, also a field of several values that is not set or lists none, shall not match, so that it stays in scope. An item shall be out of scope in a run when at least one source of a type the event type accepts was read and, for every such source, some rule's `items` matches the item and its `sources` holds for that source; where runs are named in which a result is expected, for each of them (SW-EVT-16). A target out of scope that has an event shall be judged as any other, and a passed or failed one of a target that a rule with `sources` holding for the event's source matches, or of whose items through the links of `outcome.through` each is matched by a rule holding for it and one of them by a rule with `sources`, shall count and be reported at its source (`event-out-of-scope`), once for each source and rule, with the targets' names and the reason, by the rule with `sources` where one without matches too, while a rule without `sources`, which holds for the whole project, shall give no such report; one without an event shall be left out of the status of the items it links to. An item through a link whose status would be partly, none, no link or outdated pass (SW-EVT-15) shall be out of scope when it is out of scope itself or every target linking to it is out of scope without an event, so that a requirement is also out of scope when every target linking to it is; fail, not concluded and a pass of the present wording shall never be replaced, and an item that needs no link by the link's own rules shall say so instead (SW-EVT-12). `tyr events`, `tyr model` and `tyr report --events` shall show each rule with its reason, the sources it holds for and the number of items it puts out of scope, and the items out of scope with their rule, and `tyr model` and the guide shall say beside the rules that a rule matching tests also excuses the requirements only those tests verify; `--strict` shall accept out of scope.

```xml tyr
<tyr-field name="key">SW-EVT-9</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eafed500-f084-47b6-a198-5bc6b2a00b2b" type="sw-req" status="implemented" uses="U7">
```

### Mistakes in a rule of a run

tyr shall refuse an `out_of_scope` rule (SW-EVT-9) when the model is read whose `sources` reads a name that is no field of a source type the event type accepts, or whose `items` treats a field of several values as one, names a field no item type has (for `doc`, documents) or compares (`==`, `!=`, `in`) an enum field with a value none of them gives it, or `type` with an item type there is not, naming the known ones and the likely one. Where the event type judges items of another project, whose fields are not known when the model is read, `tyr check` and `tyr events` shall report such a mistake as an error once that project is loaded (`invalid-query`, at the model file), as a warning naming the project while one is not available, and the rule shall put nothing out of scope. They shall likewise report, also where every item judged is this project's own, and the model shall still open, so that a version that has the slip can be judged: in `items` a link type (`links_to`, `linked_from`, `reaches`, `reached_by`) that no loaded project the model lists defines or uses (a warning while one that it lists is not available), a value of a kind that the field or variable never holds, and a function that answers yes or no used as a list, a number or an item (SW-LIST-16); in `sources` a value that no source type the event type accepts gives the field, by its enum or its kind, a field of several values treated as one, and a value of `type` that is none of these source types. A key that the `items` compare with (`==`, `!=`, `in`) and no item of the projects judged has, obsolete ones included, shall be a warning (`unknown-key`), and the rule shall hold as it is written.

```xml tyr
<tyr-field name="key">SW-EVT-25</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="535a76ff-a8bd-4a13-b79b-d7f964efd213" type="sw-req" status="implemented" uses="U7">
```

### Events on another project's items

An event type's `outcome.through` may name a link type of a listed external project as `PROJECT:LINK` when one of its target types is of that project; tyr shall refuse it for a project not listed or without such a target type, and `tyr check` shall report a link type that project's model lacks (`unknown-link-type`). tyr shall follow the links of that type written in that project, and find the items none reaches by that project's link rules, so that the opened model needs no link rule of its own for them. A source's `role: commit` field shall be compared with the last commit of the project the targets of the event types accepting it are in when that is one external project (none, when it is not loaded), and the `events-other-commit` warning shall name that project.

```xml tyr
<tyr-field name="key">SW-EVT-10</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e97dbbdd-2ed5-4d08-b739-b12a33c290a2" type="sw-req" status="implemented" uses="U7">
```

### A selection out of date

`tyr events` and `tyr report --events` shall warn (`stale-selection`) for each selection item of a type that an `out_of_scope` rule of an event type shown reads with `selected("TYPE")`, when its lists or tables are not written as its queries find them now, naming the items added and removed since they were written, a written key or id that neither this project nor one the model lists has any more as no longer there (of a table without such a column the numbers of rows found that are not written and written that are not found), and calling no row gone while a query or reference of the item cannot be read; and, for what such a selection names in the projects judged that is not there, as `tyr check` does: `unknown-key` for a key or file, `dangling-ref` for a reference. The run shall be judged by the selection as its queries find it now, and `--strict` shall fail on the warning, so that a change of the product never moves a requirement into or out of a project's gate unseen.

```xml tyr
<tyr-field name="key">SW-EVT-11</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d757a4fc-09fe-4c73-941a-ce82f29269e6" type="sw-req" status="implemented" uses="U7">
```

### No selection, and an empty one

`tyr events`, `tyr report --events` and `tyr check` shall warn (`no-selection`), at the model, when an `out_of_scope` rule of an event type (in `events` of one shown) reads `selected("TYPE")` and no item of that selection type is in force, since each is obsolete or there is none: once for each type, naming the first rule that reads it, how many more do, and the obsolete item. `--strict` shall fail on it, as a rule may leave everything out then. They shall not warn while an item that may be of the type is not read (SW-LIST-19).

A selection item in force of a type that such a rule reads, whose queries are all answered and which selects nothing, shall be a note in both, with its queries' number and the projects they ask, which fails no gate: a project may use nothing of a product. Not noted shall be an item without a query, one of whose queries some find something, and one of which something else is told: a name that is not there, a project not available or of another version. A project whose rules read no selection shall be told neither.

```xml tyr
<tyr-field name="key">SW-EVT-23</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5d967953-a031-400b-a490-1960e7a52997" type="sw-req" status="implemented" uses="U7">
```

### Items that need no link, in a run

An item through a link that no target links to shall have the status `no_link_needed` (`no link needed`) instead of `no_link` when the requirements that ask for the link except it (SW-CHECK-28): every `require_incoming`, also one of `severity: off` with exceptions, whose link name or `any_of` is that link and that is about the item, in the model the link is of (for `PROJECT:LINK`, that project's, so also for an event type taken from it), and at least one. An item a target links to shall be judged as always: an exception replaces no fail, not concluded, partly, none or pass. Where an `out_of_scope` rule matches the item too, `no link needed` shall be shown. `--strict` shall accept the status and `--summary` leave it out; `tyr events` and `tyr report --events` shall show each exception under its link with its query, its reason and the number of items it gave the status, and each such item with its exception.

```xml tyr
<tyr-field name="key">SW-EVT-12</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d1232a2-a929-46ca-b3a5-106e36ca156e" type="sw-req" status="implemented" uses="U7">
```

### Looking at part of a run

With a query (`tyr events --query QUERY`, `query` of `tyr_events`), of the items with a status through a link only those the query matches shall be listed, those of them out of scope counted and not listed; of the targets only those it matches and those linking to an item it matches. The query shall run over the items judged, in whichever loaded project they are, an item of a project that lacks a field matching no query that needs it; a query that no project judged can match shall be refused (SW-LIST-16) before a file is read, and one that fails on items of a project shall be an error when nothing matches, else be named with that project beside the result (`query_problems`), since those items were not asked. Linking is by the links of the event type's `outcome`: of a type without one, only the targets the query matches are listed. Every status, outcome, rule, count of the whole run (`counts`), problem in the events and the exit status, with `--strict` too, shall be as without the query. The text shall say in its first line that it is filtered and by what, per event type how many match and how many are not shown, each per outcome and status, so that a failure that is not shown is counted, and in its last line that the run was judged as a whole, with `--strict` also when only something that does not match keeps it from passing. JSON shall carry the query, the counts of what matches (`matching`) and how many rows are not listed (`left_out`). `summary` shall list, of what matches, only what does not pass. A report shall take no such query (ADR 0050).

```xml tyr
<tyr-field name="key">SW-EVT-13</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="68952604-f2df-4842-bc6f-02a8360f36e3" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### The counts of a run per value of a field

`tyr events --group-by FIELD` and `group_by` of `tyr_events` (several fields too, and `type`) shall give, in place of the lists of targets and items, a table per link of the outcome: the items the run gives a status per value of the field, in whichever loaded project they are, how many have each status that occurs, and how many there are; for an event type without such a link, its targets per outcome. An item with several values shall count in the row of each, and the output shall then say so (`groups_overlap`); one without a value shall have a row of its own (`no value`, `null` in JSON), the last; the last line of the table shall count every item once. The rows shall be in the order the model gives an enum's values, other values as `list` sorts them, each written as a query takes it. With a query the table shall count what the query matches, items out of scope too, and say so (SW-EVT-13). A field that no item type of the projects judged has shall be refused, with the likely one, before a file is read, and so shall `summary` beside it. The counts of the run, the problems and the exit status shall be as without it. `tyr report --events` shall take the same argument and give the table before the whole lists of each event type, with `summary` in place of them.

```xml tyr
<tyr-field name="key">SW-EVT-14</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d70f20f2-70b5-4d71-be94-32ede97ae148" type="sw-req"
  status="implemented"
  uses="U4, U7">
```

### A pass older than its item

An item through a link that every target linking to it passed shall have the status `outdated_pass` (`outdated pass`) instead of pass when one of those passes is not of the present wording: when the target's link to the item is suspect as `tyr check` finds it (the item changed since the link was reviewed), also over a `PROJECT:LINK`; or when the item or the target reads otherwise now than in every run in which the target passed. What an item read as in a run shall be known only for a source whose `role: commit` field names by its hash (7 characters or more) another commit than the last one of the project that version control holds: the item as that commit holds it, compared by its review fingerprint, whether or not the link type is reviewed, so that line endings, a move and a link are no change (a link of the pass itself that is younger than the run is told, SW-EVT-26). A link with no review recorded (told apart, SW-EVT-24), a run on the last commit (or one whose results alone were committed since, SW-EVT-17) and one of which that is not known (no version control, no commit named, a commit not in the repository or not readable, an item of another project than the commit's, a commit without the target or with the item possibly in a file that version control does not hold or cannot give as text) shall be no such mark, and fail, not concluded, partly and none shall stay as they are; an item out of scope of the run (SW-EVT-9) shall be out of scope. `--strict` shall not accept the status and `--summary` shall list it. The target's own outcome shall stay pass. Each such target shall be marked at the item (`link suspect`, `suspect` in JSON), and the text shall give the command that reviews the link; or named with the commits and with which of the two changed (`changed_since` and `changed` in JSON, `changed_since` also at the target), and the text shall say to run the target again on a later commit, also after the review of a suspect link. Where a passing source has no version control or commit, or an item of another project than the commit's or one the commit does not hold could not be compared, and where the project of a passing run has uncommitted changes other than the run's files (naming at most five of the items of such passes, targets and those they link to, that read otherwise than in its last commit or are not in it, and targets whose link to such an item is not in it (compared as SW-EVT-26 does), and the number of the others), one line each (`notes`) shall say that it is not known, which `--strict` accepts. The number of processes started shall not grow with the results.

```xml tyr
<tyr-field name="key">SW-EVT-15</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="95ddfce5-9791-4c49-be43-52c034ebf68e" type="sw-req" status="implemented" uses="U7">
```

### The runs a result is expected in

Where a source type names fields under `expect_each`, a result shall be expected in each run: each combination of the values of those fields, of every source type with the key that the event type accepts, also one of which no source was read. tyr shall refuse an `expect_each` that names no field of the source, one of several values or one whose values the model does not fix (`enum` and `bool` do), or one twice, and one of more than 100 combinations. A model that takes the source type from another project may give its own `expect_each` beside `from`, in place of the other's (none, when empty).

A run needs no result of a target when for each source of that run (for a run without one, for its named fields alone: a rule whose `sources` reads another field does not hold there) an `out_of_scope` rule (SW-EVT-9), with or without `sources`, matches the target, or one matches each item it links to through the outcome's links. An obsolete target needs no result in any run. Within a run a target shall be judged by SW-EVT-3. It shall fail when any of its events fails, in whatever run or source; else pass when it passes in every run that needs a result of it (of none: as SW-EVT-3 says); else be not concluded when it is in one of them; else be partly (`partly`) when an event of it passes. For an item it links to, only the runs that both need shall count, an item with a target that is partly shall be partly, and a pass shall be outdated (SW-EVT-15) when it is in one of the runs. An event type with expected runs shall be judged also when no file has an event of it, unless `--type` leaves it out, and a target that no run has a result of, though one needs it, shall keep a run from passing as a whole, also one that links to nothing.

`tyr events` and `tyr report --events` shall show for each expected run how many targets failed, passed, are not concluded, have no event or are out of its scope, and whether a source of it was read (`runs` in JSON), also with `--summary`, and at each target and at each item it links to the runs without a result by name (`missing_in`); an item shall be out of scope when it is in each expected run, whatever other sources were read; a source without a value for such a field shall be named in a note, its passes counting for no run; `tyr model` shall say which results are expected; and `--group-by` with a field of a source shall be refused with where the results per run are. An event type none of whose sources has the key shall be judged and shown as without it.

```xml tyr
<tyr-field name="key">SW-EVT-16</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aa47f496-a2c4-4085-a968-7987a1ade370" type="sw-req"
  status="implemented"
  uses="U4, U7">
```

### A commit that only adds the results

With `vcs: git`, a run on another commit than the last one of the project shall be taken as a run on the last one, with no `events-other-commit` warning, when all that was committed since are results read by the same command: when the commits after the run's commit up to the last one stand in one line on it, and each of them wrote at least one file and wrote only files that the command was given, that hold an event or its source, and that no project loaded reads itself (as its model, its index, a file whose name starts with a dot, or a file with the extension of a file type of its model, whether or not items use that type). A file that such a commit added shall count as one that the command was given when its text is that of one, line ends aside, so that results kept with a release can be judged from a copy. The same shall hold where the run's commit is the later one and adds such files to the last one, and with the version judged (SW-EVT-19) or the version named of another project (SW-EVT-5) in the place of the last one. Any other change in one of them, in the whole repository, shall make it another version: one more file, a file that is only named like a result, a file removed or renamed, a link or a submodule, a merge, a commit that wrote nothing. A note shall name both commits.

```xml tyr
<tyr-field name="key">SW-EVT-17</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f" type="sw-req" status="implemented">
```

### What a run leaves open, first

With `--summary` (`summary` of `tyr_events`), the text shall start, after the line that says it is filtered, with what the run leaves open, in groups with their counts, those that hold nothing left out: the files with an error, one never closed said to be cut short; the items of each status that `--strict` does not accept, the worst first, each with the targets that keep it from passing; and the other targets that do not pass, with, where a result is expected in each run (SW-EVT-16), those without any that have no link of `outcome.through`, which is said. Below a target with a result that failed or is not concluded, whatever its own outcome, shall stand each of its results that failed or is not concluded, with its run, its fields and its place, once, at the first item of that target; its results that pass, and those with a passing value in a file with an error, shall be counted, and so shall the targets of an item that pass or are out of scope; where one of its results that failed and one that passed name the same expected run and the same commit, that another one passed there shall be said with the run, the target failing all the same. A target without such a result shall stand on its item's line with why, those of one outcome and reason together, the first five of them named and the others counted. A run shall be named by the values of its `expect_each` fields, else by the values that tell the sources of its type apart, at most three. No item, failed target, warning or error shall be left out.

After it, the text shall give the `out_of_scope` rules and the exceptions of a link that excuse something, or that a warning names, with their reason and how many items each excuses; and per event type how many sources there are, how many events they hold with the sources that hold the fewest, how many are of another commit, the counts of SW-EVT-6 and what to do about outdated passes; then the problems, the files without any event where others have some, the notes and last the verdict. The order, the groups and the words shall come from one function of the core for every front end; JSON shall be as without this requirement.

```xml tyr
<tyr-field name="key">SW-EVT-18</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ad2b3f7a-ad86-4006-8217-d183e52a3335" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### A run judged at a version

With `--head REV` (`head` of `tyr_events` and `tyr_report`), tyr shall judge the events in the files given, read as they are now, by the items, links and model the project has at that version, whatever the working tree holds, and an external project by its items at the version that stood for it then (a commit of the same repository, that of a submodule, the one named by `version` in the model there, or the same commit in another copy); a run is then of another version (SW-EVT-5, SW-EVT-17) when its commit is not that of the version judged. JSON shall give the version, its commit and model, and each external project's commit; the text shall name them in its first line and the version in its last, which shall also say `on which no run was made` where every source is known to be of another commit of this project, and else of how many of the sources that is known (`3 of 7 sources made on another commit`, `known to be made` where others name a commit that is not known); of a source without a commit, with one that is not found here or is another project's, and of results without a source it is not known.

The version shall be read from version control alone, so that nothing in the working tree hides what differs, and the external projects shall be those its model lists, at the places it gives: one in this repository as that version has it, whatever became of its folder since, and not available where the version does not hold it or could not read it itself. Where what stood for one at that version is not known, or cannot be read, it shall be read as it is now, or left out when it is not available, with a warning (`external-version-unnamed`) that says why, for each such project whose items the run is judged by, that a rule excusing items may look into (one the model lists, or that a link written here or in one of these leads into), or whose definitions the model takes. The JSON and the first line shall name no other project than these and those the model lists (SW-PROJ-15). tyr shall refuse a version that cannot be read whole: without version control, a revision the history does not hold, a model that does not load or defines no event types there, a file that version control keeps elsewhere, or a submodule that lacks the commit recorded there; a note shall name one that is not checked out. Versions read at the same time, by one tyr that answers several requests or by several, shall not mix.

```xml tyr
<tyr-field name="key">SW-EVT-19</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1316a5ad-b88a-44eb-b351-83e4d5edbe13" type="sw-req" status="implemented">
```

### Results for the UIs

The core shall give a UI what the result files named to it say as the rows and lines to draw, so that the terminal and web UIs show the same: the verdict of `tyr events --strict` with its counts, but for a run that passes "nothing open" in place of `ok`; first the rows of SW-EVT-18, then the problems, notes and files read, then the items and targets that are not open, so that every item and target judged is in a row; what a reader must know whatever row is in sight (runs made on another commit, problems and notes); by which version of the project it was judged; and the command whose output is the evidence, quoted for a shell. It shall also give the counts of that run for the line that says how far the project is (SW-CHECK-36), from the same judgement. Files that `tyr events` refuses shall give that refusal and no row.

It shall say when an answer is out of date: when a file it was made of changed, is gone or is back, or another one matches a name given, or when the version it was judged at is another commit now. Files written less than 2 s before they were looked at shall count as written still, and be judged once they stay as they are, after at most 15 s.

```xml tyr
<tyr-field name="key">SW-EVT-20</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="efd732e5-ed21-4543-94f5-3d03e3e86611" type="sw-req" status="implemented">
```

### What a run says of one item

The core shall give a UI what the run judged last says of one item, looked up in the whole run and never judged by itself: through each link the item's status as `tyr events` gives it, or why the model excuses it; the targets that give it, each with its outcome for this item and why that is not enough; and every result of theirs, those that pass too, with its run and its line of the log, the worst first. For a target it shall give its own outcome and results, and the items it counts for with their status, so that its pass is not taken for theirs. An item that the run does not name shall be said to be so. With them shall stand when the run was judged, that it is not the evidence, what makes the run less sure (runs on another commit, problems and notes), and the version it was judged at when that is not the project as it is now; then, where the item's text or a field that a review is about was another at that version, that the verdict is for another text of it than the one shown, for an item of the project with the command that shows the change, and nothing of it where only its status, a link or a field marked `suspect: false` changed; and for files that `tyr events` refuses, that refusal alone.

The files of a run named in a UI shall be read from one line of text as a shell reads it, quotes and escapes, on Windows with `\` as the separator it is there; patterns shall be left to tyr. A quote that is not closed shall be refused. A line that tyr writes shall be read back as the names it was made of.

```xml tyr
<tyr-field name="key">SW-EVT-21</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="549e47d4-5a71-4939-b3b0-430240b7986d" type="sw-req" status="implemented" uses="U7">
```

### A target deleted since the run

Of an event whose target no item has the id of (SW-EVT-5), tyr shall say what the item was, by its title and file, when the source names its commit (SW-EVT-15) and that commit of that project has an item with the id: as deleted since, when the version judged was made on that commit and every listed project and file of it was read, else that this is not known; with the command that shows the item. It shall be named from no other commit and no other project. Without version control, for a run without a commit, on the last one or on one that cannot be read, or a commit that lacks the id too, the text shall say that the item was deleted or its id mistyped. Severity, outcome and verdict shall be the same in all of these.

```xml tyr
<tyr-field name="key">SW-EVT-22</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="572c1f3b-5857-4a7f-b0ec-1fc6649993f4" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### Events in the baseline report

`tyr report --events PATH…` shall add to a baseline report the events' verdict (as `tyr events` exits, with `--strict` as `tyr events --strict`) with each event type's counts, in the words of `tyr events`: `ok`, `not all pass` where they exit with 0 though an outcome or status is not pass, `none found in N files` for files without any event (`failed` with `--strict`), or `failed`, and beside it that none of the runs was made on the commit the report is of, or of how many sources that is known, by the rules of SW-EVT-19 (`other_commit` in JSON); a message about the commit of a run shall name the commit the report is of as such, and not as the last one, so that it is true of an earlier version too; its last line shall start with the worst of this and the check's verdict (`failed`, `no events`, `not all pass`, `ok`, in that order) and then name both; below its verdict, also with `--summary`, it shall give the rows of SW-EVT-18 in short, a line for each file, item and rule with the targets that keep the item from passing, at most 50 files and items with how many more, but every target without a result that has no link of `outcome.through`, and every group with its count, and the files without any event where others have some; and it shall give a section per event type as `tyr events` gives it, headed by its label, each file read with its SHA-256 in the manifest, two or more results of a target that passed and say nothing else counted with the numbers of their sources, and with `--group-by` the counts per value of a field (SW-EVT-14); with `--base` it shall be refused, naming `--since`. Beside `--events`, a path to report on that names a file holding no item (a further result file of an unquoted pattern) shall be refused, exit status 2, with the commands that read it as events too; a directory or a pattern shall stay a scope, and so shall a file of a type items are read from that holds no event, beside a path with items; and a pattern given to `--events` shall be expanded by tyr, since not every shell does.

```xml tyr
<tyr-field name="key">SW-EVT-7</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="46d19a0e-b4e6-4cfb-8013-08f5f32c7894" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### A pass over a link with no review recorded

Where the model reviews the link from the tests (`review: true`, of the project that link type is of) and an item passes though the link of one of its passing targets has no review recorded, its status shall stay `pass`, and the verdict and the exit status of `tyr events`, with `--strict` too, as they are. It shall be told where the passes are counted, and at the target:

- `tyr events`, its line of what a query matches and does not show, the results in both UIs, and each count in `tyr report` but the cells of `--group-by`, beside which the total says it: `6 pass (2 of them over a link with no review recorded)`; `tyr info` and the first pages of both UIs after the number that passes, there leading to Review where a link of this project is among them;
- at the target, `T-7 pass (no review recorded)`; in a report the column of the reviews says it;
- in JSON `unreviewed` at the target and `pass_unreviewed` beside the counts, of the whole run and of what a query matches.

The number shall be the same in each, and beside it stands no other doubt of a pass: that links are younger than the run (SW-EVT-26) is counted there only where nothing of this is. Of a link type that is not reviewed, an obsolete item, a target that did not pass, is out of scope or whose pass is outdated (SW-EVT-15), and an item of another status, nothing of it shall be counted, and without any nothing be said.

A report shall say above the items of a run that a pass means that every linked test passed, and that tyr does not know whether they test all the item says.

```xml tyr
<tyr-field name="key">SW-EVT-24</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="972214ec-cd5f-4442-a90b-cddc594ecbd6" type="sw-req" status="implemented" uses="U7">
```

### A pass over a link younger than its run

An item through a link that a target passed over, where the pass is not outdated (SW-EVT-15) but the run did not have that link, shall keep the status, counts, verdict and exit status it has without this requirement, with `--strict` too, and the link shall be told as younger than the run: the target and the item read as they did, so the run stays evidence of what the target does, and new is only the claim that it is about this item.

A link is younger than the run when each run that carries the pass (where a result is expected in named runs, SW-EVT-16, each of one of them) is of another commit than the one judged, and the items as that commit holds them have the target without a link of that type to the item. Compared are the item's id and the link's type, so that a move of either item, a new key, another way to write the tag, a review and a link taken out and written again are none; a type that the model no longer has and one that the commit's model did not have are one that was renamed, also where several were renamed at once. A link that stood on a branch in a version as old as the run's commit or older, and was joined since, is as old as the run, and so is one that stood where the run's commit and the one judged went apart. One that came by a squashed merge or a rebase is as old as the commit that brought it. Nothing shall be said where it is not known: a run that names no commit, one that is not in the repository or not readable, the one judged or that of another project than the target's, a commit without the target, and a link there that names its target by key or short id.

It shall be told:

- at the target, in each list and report that names it: `T-1 pass (linked since the run, 1f731a1)`, or `T-3 pass (its link was verifies_part at the run, 1f731a1)` where the commit has a link of another type to the item that is no longer there;
- where the passes are counted, in the places of SW-EVT-24: `2 pass (1 of them linked since the run)`, but not beside a count that says a pass over a link with no review recorded: one doubt stands there;
- by `tyr events` and the results in both UIs in one line below the counts, which names the first three links that items pass over and how many more there are, and what to do: `linked since the run: R-2 ← T-1: read whether that run tested it, or run T-1 again on a later commit`;
- in JSON as `linked_since` (the commits) and `linked_as` at the target, as `pass_younger` beside the counts, of the items not in `pass_unreviewed`, and as `linked_since` of the event type, also with `--summary`.

How often version control is asked shall not grow with the links or the results.

```xml tyr
<tyr-field name="key">SW-EVT-26</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="30416584-546b-4777-94a3-f03c79d294b1" type="sw-req" status="implemented" uses="U7">
```

### An item no test is expected for in a run

Where runs are named in which a result is expected (SW-EVT-16) and an item through a link passes, also when that pass is outdated, tyr shall name each of these runs in which an `out_of_scope` rule excuses every target that links to the item by a link of `outcome.through`, no such target passed or failed and no rule excuses the item itself. A run that no file came from is one of them. Targets of another event type shall not count: the line is of the results of its own. The status, the counts, the verdict and the exit status shall stay as they are, with `--strict` too: a test that needs a certain rig and a test meant for one variant look the same in the model.

It shall be said once below the counts of the event type, for the runs that leave out the same items together: the runs, and of a single item its tests and the rules that excuse them, of several how many there are and the first three. So `tyr events`, with `--summary` too and with a query of the items it matches, the results in both UIs and `tyr report --events` shall say it, and both UIs at the item. In JSON the event type shall have it as `untested`, and the item as `untested_in`. Without named runs nothing of it shall be said.

```xml tyr
<tyr-field name="key">SW-EVT-27</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063" type="sw-req" status="implemented" uses="U7">
```

### What stands beside a pass

Beside the targets that give an item its status through a link, the rows of `tyr events` and of `tyr report --events`, and the results in both UIs, shall say what is no part of it, leaving every status, count of a status and exit status as it is:

- an item that an `out_of_scope` rule matches in all that was read and whose status is that of its result (SW-EVT-9): by which rule no result was expected, `out of scope (a), judged by its result`; and at the rule, in `tyr events` and the report, how many such items there are, `0 items out of scope, 1 more has a result and is judged`. In JSON `matched_by` of the item and `judged` of the rule;
- each target that failed and links to the item only with links that are not in `outcome.through`, with the type of its link: `T-9 fail (verifies_part)`, at most five by name for a link type and how many more. In JSON `beside` of the item. A target with another outcome, an obsolete one, and one that links to the item with a link of `outcome.through` too shall not be named so.

```xml tyr
<tyr-field name="key">SW-EVT-28</tyr-field>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6da6b174-017f-439c-ba38-9b5de7eec5a1" type="sw-req" status="implemented" uses="U7">
```

### How many passes are outdated

Beside each count of the targets that pass, tyr shall say how many of them are outdated: the target reads otherwise now than in every run it passed in, or its pass is outdated for an item it links to by a link of `outcome.through` (SW-EVT-15). Each target shall count once, however many of its links are outdated: `3 targets: 3 pass, 2 of them outdated`, `2 pass, all outdated`, `1 pass, outdated`. Of no outdated one nothing shall be said, never "0 outdated", and what tyr says where it cannot know stays as it is.

It shall stand in the counts of `tyr events`, with `--summary` and in both lines of a query too, in the results in both UIs, in the verdict and the section of `tyr report --events`, and in `tyr info` and the first pages of both UIs for an event type that goes through no link; where it goes through links these count items, and the outdated targets that make none of them an `outdated pass` shall be told too: `1 outdated pass outside these items` of those that link to none, and `1 outdated pass below these items` of those whose items have another status, such as a requirement that another test fails. Beside a count of targets stands no other doubt. The cells of `--group-by` and of the table of runs hold outcomes alone.

The row of such a target shall name the items: `pass (outdated for R-1)`, at most five and how many more, or say that the target itself changed since the run. The outcome shall stay `pass`, and so shall every count, status, verdict and exit status. In JSON: `pass_outdated` of the event type, of what a query matches and in the verdict of a report, and `outdated_for` at the target.

```xml tyr
<tyr-field name="key">SW-EVT-29</tyr-field>
<tyr-link type="refines" target="8dd9ae27-20f5-49b0-8e63-d6ac2d761d7e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5cc9024c-fa22-4a1a-a242-9629c6a7538c" type="sw-req" status="implemented" uses="U7">
```

### Only the fields the model names stand beside a result

Of the fields of a run's files, only those whose definition says `with_results: true` (SW-MODEL-36) shall stand beside a result in text: in `tyr events`, in the text `tyr_events` answers over MCP, in `tyr report --events` and in the rows of both UIs. Those of the source come first, then those of the event, in the model's order: a value that starts with a day (`2026-12-20`) by itself, any other after its field's label or name: `2026-12-20, sheet 27`. The value that gave the outcome stands with it as before.

- In the lists of sources of `tyr events` and the report these shall stand, with the fields of `expect_each`, the commit and those that name the run, and then how many others the tag has: `3 more fields in the file`. This number shall not be cut off.
- A run shall be named by the expected run it is of (SW-EVT-16) and by what tells it from the others of its type: fields with `with_results` or in `expect_each`, then integers and `bool`, at most three; a value longer than 40 characters is cut there and stands whole beside the result. Where these are not enough, by its file, then its line: two runs in one list shall never have the same name.
- JSON, also over MCP, shall keep every field as the file has it, since it is the file's data.

Messages about a fault in a file, and a rule of the model that names a value, may quote it.

```xml tyr
<tyr-field name="key">SW-EVT-30</tyr-field>
<tyr-link type="refines" target="8dd9ae27-20f5-49b0-8e63-d6ac2d761d7e"/>
</tyr-item>
```
