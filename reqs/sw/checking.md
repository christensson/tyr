# Software requirements: checking

```xml tyr
<tyr-item id="4501c9cd-14c4-4059-952f-e9c84516d537" type="sw-req" status="implemented" uses="U2">
```

### Validation

`tyr check` shall validate ids, item types, placement, fields and links against the model, report each problem as `file:line:col: severity[code]: message` and exit with status 1 when there are errors. Its last line shall count the items and links it checked, and say how many of the items are obsolete when any is (`102 items (1 obsolete)`; `obsolete` in JSON). A required link that is missing because its only targets are obsolete shall be reported naming those links, which do not count. An item without a type shall be reported as such and not checked against any type's rules (placement, fields, wording); its links shall still be checked, but for the types the model allows them between; of two items with one id, the later shall be reported, naming the first, and only so: it shall be no coverage rule's subject (SW-CHECK-3). A diagnostic shall be one line, whatever the program said that it passes on.

With paths, `tyr check` shall read the whole project all the same and report: the problems in the files of these paths; every problem of the model, which decides what those files must hold; and of the list of known gaps (SW-CHECK-40) its mistakes, an entry that the model does not ask for or whose project it does not list, and an outdated entry of an item in these files. An outdated entry of an item in another file, of one that is gone or of one of another project shall be left to the check of the whole project, which reports it, or to one whose paths include the list. So no check of a file shall fail for what is wrong in another one, nor pass with a mistake in that file or in the model.

```xml tyr
<tyr-field name="key">SW-CHECK-1</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe" type="sw-req" status="implemented">
```

### Assign missing ids

`tyr check --fix` shall give every item without an id, or with a blank one (`id=""`, reported as `missing-id`, never as shared), a new UUIDv4 before checking, written over the blank one where it stands. Any other id that is no UUID shall stay: `invalid-id` shall say to take it out of the tag first.

```xml tyr
<tyr-field name="key">SW-CHECK-2</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="164b5713-a9c1-40d3-a3e1-5405c81ffa03" type="sw-req" status="implemented" uses="U3">
```

### Coverage

`tyr coverage` (alias `tyr cov`, MCP `coverage`) shall report, for every required-link rule, how many of its items satisfy it out of how many, as a share that is never rounded up to 100 % while an item lacks its link (1999 of 2000: 99 %, in JSON at most 99.9), in every front end and in `tyr info` too, and then the items that do not, ending with a line that says how many rules there are and how many items lack their link. `--summary` shall leave the items out; `--rule LINKTYPE` (repeatable) shall keep the rules of those link names and those whose `any_of` lists one, refusing a name the model does not define; `--type` shall keep the items of those types and the rules they are subject to; PATHs the items in those files. Its exit status shall be 0 whatever the coverage; with `--strict` (on the command line only) it shall be 1 unless every rule shown is met in full: no rule, a rule with no items or none that needs the link, an item without its link (of a `warn` rule too) that is no known gap (SW-CHECK-39), a rule with links into, or items of, a project not available, a place that could not be read (SW-CHECK-44), and an item not counted since its id is that of an earlier one each fail it, the report printed all the same, whose last line shall say why when no item lacks its link. An item shall be counted for a rule when it is of one of the rule's subject types (any type when it names none), not obsolete, not the later of two items with one id (reported as `duplicate-id`; links to the id reach the first) within the paths and types asked for, and not excepted by the rule (SW-CHECK-28); it shall be covered when it has a link of the rule's name or of one in its `any_of` with an item that is not obsolete, between types some rule of that name allows. A link written in a project that uses this one shall count by SW-PROJ-11, and an item without one is missing it also while such a project is not available (SW-PROJ-12). Of two items with one id the later, here or in a project that a rule names, shall be told as not counted: in number, named below each rule it would be counted for, and once in the last line, by `coverage`, `info`, `report` and the UIs; never as missing its link. An external item shall be counted for a `require_incoming` rule naming its type and be covered by a link from this project; an item whose only counted link goes into a project not available is `not checked`, neither covered nor counted. The items listed, and those `tyr check` reports as missing their link together with the known gaps, shall be exactly those counted and not covered, but for an item whose link is written by key, which `check` reports as `link-by-key` alone (SW-CHECK-16).

```xml tyr
<tyr-field name="key">SW-CHECK-3</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8d5a5016-424c-4389-884a-a12fa95eed7e" type="sw-req" status="implemented" uses="U3">
```

### Coverage rules in words

The coverage of each rule (`coverage`, `info`) shall also give the rule as a sentence that names the types whose items need the link, the link and the other link names that meet it, and the types at the link's other end, or any item (`Every sw_req and every sys_req needs a verifies link from test`), with those other types (`other_types`, empty for any). The core shall say the model's coverage rules the same way, in the order `check` applies them and without rules switched off, each required (an error) or wanted (a warning), with the number of its exceptions (SW-CHECK-28), and with the query (as `tyr list --query` takes it) for this project's items without a link of its names (from or to any item, obsolete ones too), so that every front end uses the same words; and the model's trace schema: which item types may link to which, rules of one link name merged, and the types in trace order, the most upstream first, a cycle broken where few links turn (a greedy feedback arc set). The text of `coverage` and `info` shall show each rule by its sentence, with its count, `(wanted)` after a wanted rule, and `none written yet` for a rule over no items (`none in scope` when paths limit the count) in place of a share; `tyr model` shall list the coverage rules as sentences, each required or wanted, and its JSON the same rules (`coverage_rules`) with `coverage`'s keys.

```xml tyr
<tyr-field name="key">SW-CHECK-23</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eea2e843-2d28-4208-836c-5250d4fcc6df" type="sw-req" status="implemented" uses="U5">
```

### Project information

`tyr info` (MCP `info`) shall begin with how far the project is (SW-CHECK-37) and show what it holds: its id, root, model file and version control, and the `tyr-index.yaml` that opened it, if one did (text: `via tyr-index.yaml (DIR)`; JSON: `project.index`); the check's result as counts of errors and warnings, as `tyr check` reports them for the same paths; the documents, per file type, with items and with only references, lists or tables, and the files scanned; items and links per type, obsolete items apart; suspect and unreviewed links when the model reviews a link type; references, lists, tables and queries (SW-TREF-7); each external project with its items, or that it is unavailable, and the links and references written here into it; each coverage rule in numbers, pointing to `tyr coverage` for the items; and the load time (SW-CHECK-6). PATHs shall limit it as `tyr list`. The command was called `tyr stats`; that name shall be gone.

```xml tyr
<tyr-field name="key">SW-CHECK-13</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="bc10976c-f952-454c-8207-4740ee699972"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce13f460-8685-474f-a122-23b32e2f33be" type="sw-req" status="implemented" uses="U2">
```

### Unknown attributes

`tyr check` shall warn (`unknown-attribute`) about an attribute that a `<tyr-link>`, `<tyr-field>`, `<tyr-ref>`, `<tyr-list>` or `<tyr-table>` does not take, naming the attributes it takes; the attribute is kept but means nothing to tyr (another tool may have written it, SW-EDIT-2). That message, `unknown-field` and a `<tyr-query>`'s unknown attribute shall end in `did you mean 'NAME'?` when a known name is at most two edits away.

```xml tyr
<tyr-field name="key">SW-CHECK-15</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="76ab6d7b-da3e-4fbc-8ea0-2ca070d519f5" type="sw-req" status="implemented">
```

### Template placeholders

`tyr check` shall warn (`placeholder`) about an item, not obsolete, whose title is still the placeholder `create` writes (`TODO: title`) or whose text still holds the built-in template's `TODO: describe the …` line or is, below its title, what the type's own template writes when no text is given (with the item's fields), naming the template, naming the `tyr set` that replaces it; with `--strict` it shall be an error.

```xml tyr
<tyr-field name="key">SW-CHECK-14</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eaecbcee-e22d-431b-8830-4f63abd2814f" type="sw-req" status="implemented">
```

### Tag style check and rewrite

`tyr check` shall warn about Markdown items whose tags are not in the style the model asks for, including items written as code spans or in a mix of styles, and about a document's `tyr-doc` tag written in the other style, and `tyr check --fix` shall rewrite them in that style without changing any item's id, fields, links or text, nor the document tag's attributes. Tags that stand where no tag block is read, behind four or more spaces or a tab, and an opening tag with a value that moving its lines into a block would change, shall keep their style, without a warning where the model asks for blocks; a new item written that far in, after such a one, shall take plain tags. A document tag that stood next to an item's tags goes into the same tag block.

```xml tyr
<tyr-field name="key">SW-CHECK-4</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5fdfffaf-15fb-4009-a19d-654e1d2aed0f" type="sw-req" status="implemented" uses="U2">
```

### Documented diagnostic codes

Every diagnostic shall carry a stable code (such as `dangling-link`) that scripts may match on, and `docs/diagnostics.md` shall list every code with a one-sentence explanation; each code shall have a case in `validation/cases` whose expected report gives it with its severity and place, beside a near miss that is not reported.

```xml tyr
<tyr-field name="key">SW-CHECK-5</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6585ef0e-aa78-43b8-b446-bbe3e3dd481a" type="sw-req" status="implemented">
```

### Load time in statistics

`tyr info` shall report how long loading the project took, in total and per phase (finding and validating the model, scanning files and parsing items, building the link graph), with the number of files and bytes scanned, as text and as `timing` in JSON.

```xml tyr
<tyr-field name="key">SW-CHECK-6</tyr-field>
<tyr-link type="refines" target="acc761f7-21e4-4b98-8df6-4fffcbc03e47"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ef293417-dbed-49b5-9b27-48318f77792a" type="sw-req" status="implemented" uses="U2">
```

### Strict wording check

`tyr check --strict` (and the `check` operation with `strict`) shall also report, as errors, every item without a title (`missing-title`) and every item whose type lists `required_words` in the model but whose text contains none of them as a whole word, ignoring case (`missing-required-word`, naming the words). Words inside an alert (a quote starting with `[!NOTE]` or another alert type), in code (a block or within a line) or in an HTML comment shall not count, since the obligation belongs in the requirement's own text, and the message shall say so when a required word occurs only there. What Markdown does not read as code or a comment, such as a backtick or `<!--` that nothing ends, shall leave the words after it counted. Without `--strict` these rules shall not run. The model shall refuse an empty `required_words` list and entries that are not single words.

```xml tyr
<tyr-field name="key">SW-CHECK-7</tyr-field>
<tyr-link type="refines" target="c3e1e257-7392-40df-9d7b-b79eeb3b70c8"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="42212ede-3b50-45c3-9f68-a364464a6708" type="sw-req" status="implemented" uses="U2">
```

### Strict check fails on warnings

`tyr check --strict` (and the `check` operation with `strict`) shall fail on warnings as it does on errors: `ok` false and exit status 1 when any warning is reported, such as a suspect or unreviewed link, a missing link of a `warn` rule or an unavailable external project, so that CI can gate on them; without `--strict` warnings shall not fail the check.

```xml tyr
<tyr-field name="key">SW-CHECK-24</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3837a6f4-ddca-4f4a-b541-f1c8c771fb90" type="sw-req" status="implemented">
```

### What only the strict check finds, in the UIs

Check in the terminal UI and in the web UI shall list what `tyr check --strict` reports beyond `tyr check` (an item without a title, and the wording rules of SW-CHECK-19) as a last group named **Only with --strict**, with its count, the findings in the core's words and order, and that `--strict` fails on them and on warnings; the focused item's findings shall be listed the same way after its problems. They shall be muted and named as what they are, never as problems: they shall mark no item, count in no number of errors, gaps, warnings or problems (the tab's, the header's, the ready-made filter's, a notice that a change made the check worse) and leave what is green as it is; the header shall say beside its counts how many there are. In a project without a problem Check shall say so, and how many findings fail only the strict check. Without such a finding nothing shall be said of them, and a project with neither untitled items nor wording rules shall look as before. Paths given to the terminal UI shall limit them as they do the problems. A placeholder (SW-CHECK-14), of which `tyr check` warns, shall stay a warning. The terminal UI started by `tyr check --strict --tui` shall list them as errors, as that command does. Text of an item type without wording rules shall not be read for them, the others' once for each state of the files, and of thousands the web UI shall draw the first, with their number and a button for the rest, so that Check opens as fast with them.

```xml tyr
<tyr-field name="key">SW-CHECK-34</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6" type="sw-req" status="implemented" uses="U5">
```

### How many items are decided

For every item type and each of its fields that holds one value of a type with `done` (SW-MODEL-31), `tyr info` and `tyr report` shall give this project's items that are not obsolete: in all, done, per value, without a value and with a value the type does not have, which add up to all. Where no field is counted they shall say nothing of it.

```xml tyr
<tyr-field name="key">SW-CHECK-35</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="027891f4-2171-4752-b2bc-eaa976262ea7" type="sw-req"
  status="implemented"
  uses="U5, U7">
```

### What a run says of the project

`tyr info --events PATH…` (MCP `events`) shall count the items and targets of a run per status and outcome exactly as `tyr events` judges them, from one judgement and with the counts of `tyr report --events`; shall count no status but pass as pass, and name apart the results that do not pass and stand in the status of no item; and shall name the errors and warnings in the events, the files, those of several without an event, and the runs' commits and whether they are another than the project's. Limited to paths it shall still count the whole run, and say so. It shall refuse the files that `tyr events` refuses, and end as without a run whatever the run says.

```xml tyr
<tyr-field name="key">SW-CHECK-36</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b7db494a-6c49-43a6-a53b-d7472e08b1c4" type="sw-req" status="implemented">
```

### How far the project is

The core shall put how far a project is into lines, one source for every front end, in this order: Not read, the places that could not be read (SW-CHECK-44), only where there are any; Decided, how many items have which value (SW-CHECK-35); Linked, how many of each coverage rule's items have the link it asks for; Tested, what a run says (SW-CHECK-36), only for files somebody named, in a UI with when it was judged, whether it may be out of date and that the view is not the evidence; To review, the links changed since their review and those with no review recorded, where the model reviews a link type; To repair, the errors and warnings, there also with none. Each number shall come with the place where a UI opens what it counts: Search with a query that finds as many items, or Check's coverage, results or problems, or Review. Values, names and what a rule asks for shall read as the model names them. A line shall not call an item covered, and shall mark only what is wrong, never a full count as good. Of more than four coverage rules, those that every item meets may share a row.

```xml tyr
<tyr-field name="key">SW-CHECK-37</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cf4f121b-5a57-48ab-ba0a-a46ad6781227" type="sw-req" status="implemented">
```

### A number of a run opens the rows it counts

In both UIs a number of Tested (SW-CHECK-37) that counts a status, an outcome, or the errors or warnings of the run shall open Results at the first of the rows it counts, with their heading in sight: those of the same event type and link, as many as the number says. A number whose rows Results does not list one by one shall open Results alone, never a group with another count.

- In the browser the address of the number shall name the rows; they shall be chosen once, when a judged run is there, and be gone from the address then. Another view, perspective or project shall drop them.
- Where the run shown has another number of these rows, since it was judged again or is another one, the UI shall say both numbers, and open at the rows there are; where several groups there have the name, it shall say that instead.

```xml tyr
<tyr-field name="key">SW-CHECK-54</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eaede578-f54c-499c-a81b-9114fd9d7c3f" type="sw-req" status="implemented" uses="U2">
```

### `check --fix` never guesses

`tyr check --fix` shall write only where what is meant is known, and leave the rest as written:

- An id shall be written for an item only when it stands for that item and no other: a UUID that no other item of its project has. A link or reference whose target has another id (none yet, `foo`, or one that two items have) shall keep its target and its text, written by key or by id.
- The links of an item whose id another item has, and a value written in it for a derived field, shall stay as written (SW-EDIT-21); links shall be found by the place of their item in its file, never by its id alone.
- `tyr check` shall then not promise the fix: a link by key (`link-by-key`), and in an item of its own project a stale link text, shall say which two items share the id and where, or that the id is no UUID, and to settle that first. A stale reference to such an item of this project, and the stale text of a link to one, shall not be reported beside `duplicate-id` or `invalid-id`, which is their cause; one of another project, whose findings are not shown here, shall say it.
- One file shall never stop the others: where a file cannot be fixed, such as when its text would not read back as meant, that step shall leave it, the other steps and files go on, and a note name the file once with the first reason; a file that another program saved meanwhile shall be left as it was saved. A link, a reference, and the rows of a list or table shall be written only where the one that was read still stands, and the fingerprint of a reviewed link only where its target says what it said, but for keys that became references. Only a disk error shall end the command, naming the files fixed before it. A link whose target's text was written but not its fingerprint shall ask for a review.

```xml tyr
<tyr-field name="key">SW-CHECK-55</tyr-field>
<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>
<tyr-link type="refines" target="fb8eb46f-e9e9-42bd-8c9a-34cfbd185dbf"/>
</tyr-item>
```

```xml tyr
<tyr-item id="693c78c2-335f-498c-b2c8-ce229464651c" type="sw-req" status="implemented" uses="U2">
```

### Wording rules per item type

`tyr check --strict` shall also apply, per item type, the wording rules the model sets, as errors, reading only the text's prose (not alerts, code in blocks or within a line, HTML comments or a blockquote's `>`; code within a line shall also part a phrase and start no paragraph): `forbidden_words`, words or phrases the text, its headings, tables and footnotes included, must not contain as whole words in any case (`forbidden-word`, naming each as the model writes it); `required_paragraphs`, starts of which each must begin a paragraph or list item, in any case and whatever the emphasis (`missing-paragraph`, naming the missing ones and saying to add one); and `one_requirement: true`, at most one sentence of the paragraphs and list items holding one of `required_words` (`several-requirements`, naming the sentences' first words and saying to split the item). For `one_requirement`, the paragraphs `required_paragraphs` asks for, and the list right after one that ends with a colon, shall not count, and a sentence shall not end after an abbreviation such as `e.g.`. It shall end after a number, a version or a file's name (`0.5.`, `v1.2.`, `a.yaml.`) and where its mark stands before closing emphasis, a closing bracket or quote, or a footnote's mark (`**….**`, `(….)`, `"…."`, `….[^1]`), each only when the next word starts with a capital and goes on in small letters, not as in `shows "Stop." and`, `"Ready?" ASCII` or `(F-12)`. The model shall refuse an empty list, an entry without a word, and `one_requirement` without `required_words`. The starter model shall list a few `forbidden_words`. `tyr check --strict` shall add a note (`notes` in JSON) naming the item types with items in its scope but no wording rule, whose text it does not check.

```xml tyr
<tyr-field name="key">SW-CHECK-19</tyr-field>
<tyr-link type="refines" target="c3e1e257-7392-40df-9d7b-b79eeb3b70c8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="88b5b780-e7e1-4b82-87aa-5d69ef1bee14" type="sw-req" status="implemented">
```

### Long opening tags

`tyr check` shall warn (`long-tag`) about an opening tag with a line longer than its file type's `line_width`, and `tyr check --fix` shall wrap it in the layout of new items, copying every attribute as written and changing no item's id, fields, links or text.

```xml tyr
<tyr-field name="key">SW-CHECK-8</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e" type="sw-req" status="implemented" uses="U4">
```

### Suspect and unreviewed links

`tyr check` shall report a link of a reviewed type whose fingerprint no longer matches its target as `suspect-link`, and one without a fingerprint as `unreviewed-link`, both warnings. The first shall say that the target changed, give the command that leads to what changed (`tyr review --list --to TARGET`) and then the one that confirms that link alone (`tyr review ITEM --to TARGET`), and for a target of another project ask before them whether the copy found here is up to date (`tyr projects`); the second shall say to read both items before the command that confirms the link. It shall report a `reviewed` value that is not a fingerprint as a malformed tag. It shall report nothing for links of other types, links from obsolete items, dangling links, links to obsolete items or links the model does not allow (each reported on its own, and to be retargeted or removed, not reviewed). `tyr check --fix` shall never make a suspect or unreviewed link count as reviewed: it shall write a fingerprint only for a link that is current, in the current form for one in an older form (SW-PARSE-8), and again where it wrote a plain key in the target's text as a reference (`plain_keys: fix`, SW-TREF-22). With suspect links, `check` shall end with a hint (`hint` in JSON, the status line of the terminal UI's Check view) naming the `tyr trace KEY --down` command that lists the items further down from each item holding one, naming up to three of them and how many more there are.

```xml tyr
<tyr-field name="key">SW-CHECK-9</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8c7cc733-6577-44b2-829e-c58c93ba566a" type="sw-req" status="implemented">
```

### What a review shows of the target

Beside a link to review, both UIs shall show its target in the same parts and order, given by the core: first what changed since the reviewed version, where that can be compared, with the text and the long fields before the short ones; then, under a heading that says it is unchanged since the review, the target as it is now, whole, less what the first part shows already: the text if it did not change, then the fields, those a review counts first and of them the long ones, a field that is no part of a review saying so (`not part of the review`); then, under a heading that claims nothing of what changed, its derived fields, which a comparison does not look at; then the other links to the target with their number, each with its type, the item it is written in and its state (`reviewed`, `suspect`, `unreviewed`, nothing for a type that is not reviewed), for a reviewed one with version control the day and the commit that recorded it (SW-CLI-29) or that this is not known, where a terminal's width leaves the titles room, those of the type under review first, at most ten and then how many more. Where the change cannot be compared, one part under that heading shall hold the whole target. For an item in the comment of a source file they shall show the code that stands below the comment, from its attributes to the end of the function, at most 20 lines and then how many more there are; a comment above a blank line stands on no code.

```xml tyr
<tyr-field name="key">SW-CHECK-32</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="323bbe47-a380-4b78-b5ba-6d8528ec1bb5" type="sw-req" status="implemented">
```

### The second answer to a review

Beside marking a link reviewed, both UIs' Review shall offer the answer no: a short menu of what to do now, with its words, letters and order from the core: change the title of the item the link is written in, change its text, change the target, point the link at another item, remove the link (saying that this ends the trace), or leave the link as it is and go on. Each shall open the action that exists for the same thing, where one exists under its letter in the actions menu; removing shall ask first which link, the one judged being chosen; pointing it shall be about the one judged, ask only where to, and not count it as judged: it waits for its review at the new item, and the next link is selected. Leaving it shall write nothing and select the next link: that the link stays suspect, or unreviewed, is the record, which `tyr check` and `tyr review --list --strict` go on reporting, and nothing says that somebody answered no. What cannot be done, in a read-only session or for a target of another project, shall say why. An answer shall act only on the link it was asked of. Of a group of links with the same small change (SW-CLI-26) the answers shall be, also from the core, to judge its links one by one, and to leave them all suspect and go on.

```xml tyr
<tyr-field name="key">SW-CHECK-33</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="29f840b4-26f2-46de-b68d-206c2f400e29" type="sw-req" status="implemented" uses="U4">
```

### Taking a review back

`tyr review` with `undo` (`tyr review ITEM [--to TARGET] [--link TYPE] --undo`) shall take back the reviews of the links written in the items named, all or nothing, and say of each link how it stands then (`suspect` or `unreviewed`). Afterwards each of these links shall wait for review: no link shall count as reviewed once its review was taken back, and where one would, nothing shall be written. A link shall get the mark it had before, so that Review shows what changed since that one: of a mark that is not in the last commit the one that the last commit has, else the one before the commit that recorded it. It shall get none without version control, where the history does not tell, and where that mark is of the target's text of now or no fingerprint. A link that waits already shall be left as it is and said to wait, without a failure; so shall one that takes no part in review, its own item or its target being obsolete, say, with the reason. It shall be refused for a path, with a query, a group or a list, and while the target's file holds an unresolved merge conflict. An assistant may use it, since it only makes more links wait. Who takes a review back shall not be recorded.

A UI that takes back a mark it made shall give the mark: it shall be taken back only where the files still hold it, a group's all together or none, and the refusal shall name the link that has another mark and the command that takes that one back.

```xml tyr
<tyr-field name="key">SW-CHECK-57</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce20e746-d2fa-4c42-b096-04a33011d54e" type="sw-req" status="implemented">
```

### Check and coverage in brief

`check` with `summary` (`tyr check --summary`) shall give the diagnostics as counts per code, severity and, for a missing link, the link rule it reports, in the same words for every item it fits, what the message says of one item left to the examples (`7 items, each needs …` in text), errors first and then by count, each with its first three diagnostics and, when there are more, the keys of its first 20 items, then how many more there are (`and N more items (`tyr check`)`), in place of the full list, which is then left out, with the same totals and exit status. `coverage` with `summary` (`tyr coverage --summary`) shall give each rule's coverage as numbers without listing the uncovered items.

```xml tyr
<tyr-field name="key">SW-CHECK-10</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="63055caa-f339-48c7-9f5a-6b7646c7cf0b" type="sw-req" status="implemented" uses="U2">
```

### Check multi-valued fields

`tyr check` shall check each value of a multiple field against the field's type, report a value given twice as a `repeated-value` warning, and report a required multiple field without a value as missing. A field that holds one value but is given several valid values separated by commas shall be reported with the hint to make it `multiple: true` in the model.

```xml tyr
<tyr-field name="key">SW-CHECK-11</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="574e53ed-e40e-4856-9f02-9eca58442892" type="sw-req" status="implemented" uses="U2">
```

### Tags in documentation comments

In a documentation comment (`///`, `//!`, `/**`, `/*!`) the tags tyr writes without content (links, fields, references, queries, lists, tables) shall be written paired (`<tyr-link …></tyr-link>`), since rustdoc warns about a self-closing tag it does not know (`invalid_html_tags`); only the tags in the part an edit changes shall be paired, so tags the user wrote keep their bytes. The comment is the one that holds the tag as the language reads it: a `/*` in its text or in a string opens none. `tyr check` shall warn about a self-closing tag in a documentation comment (`self-closing-tag`), and `tyr check --fix` shall write it paired, changing no item's id, fields, links or text. Other comments and Markdown shall keep self-closing tags. Doxygen shows tyr's tags as text; that is accepted.

```xml tyr
<tyr-field name="key">SW-CHECK-12</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="33373212-51e4-4b27-9ea2-d152223aafe3" type="sw-req" status="implemented" uses="U2">
```

### Links written by key

`tyr check` shall report a link whose `target` is not an id but names exactly one item by key, unique field value or short id, or is the id of exactly one other project's item without `project="…"` (in the project its `project` attribute names, else in this project, else in exactly one external project) as an error (`link-by-key`) naming the id (and project), or saying that the item has none yet, not as `dangling-link`, and not also as a missing link of the coverage rule the link, allowed by the model, would meet; a key that names items of several other projects shall be reported as such, asking for `project="…"`; `tyr check --fix` shall write the id as the target, and `project="…"` for an item of another project (ADR 0016), when the id stands for that item: a UUID that no other item of its project has (SW-CHECK-55). A link written by key that the model does not allow between the two items shall be reported as `link-not-allowed` instead of `link-by-key`, and `--fix` shall leave it as written.

```xml tyr
<tyr-field name="key">SW-CHECK-16</tyr-field>
<tyr-link type="refines" target="fb8eb46f-e9e9-42bd-8c9a-34cfbd185dbf"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ff2d1630-6d2f-447a-a646-442353f3ffac" type="sw-req" status="implemented">
```

### Link text

With `link_text: true` in the model, `tyr link`, `tyr create --link` and `tyr check --fix` shall write a link's target key (else its short id) between its tags, `tyr check` shall warn (`stale-link-text`) about a link whose text is missing or differs from that key, and `tyr check --fix` shall rewrite only that text, and neither where the target's id does not stand for it (SW-CHECK-55); the text shall not change which item the link points to nor any fingerprint. Without `link_text`, text between a link's tags shall be kept and not checked (ADR 0016).

```xml tyr
<tyr-field name="key">SW-CHECK-17</tyr-field>
<tyr-link type="refines" target="fb8eb46f-e9e9-42bd-8c9a-34cfbd185dbf"/>
</tyr-item>
```

```xml tyr
<tyr-item id="66eb2c29-42bc-4c9d-aa12-cce7533fd90a" type="sw-req" status="implemented" uses="U2">
```

### One diagnostic per cause, named by item

Each diagnostic of `tyr check` shall name the item it is in: by key, else by short id, else (an item without an id) by its title, quoted and cut at 40 characters. An item whose key another item shares shall be named by its short id instead, in the diagnostic and in the commands it gives, so that the name finds one item. An item missing its closing tag shall give one `nested-item` error naming the item read as part of it (by short id), and not also `duplicate-field`, `duplicate-link` or `text-in-tag-block` for what follows in that item. A copy of an item, its id and its unique values, shall give one `duplicate-id` error, and not also `duplicate-unique-value` for a value it shares with the item it copies; one shared with a third item shall still be reported. A tag of an unknown name shall give one `unknown-tag` error for its opening and closing tag together; where only one of the two is misspelt, the other shall not also be reported as having none (`stray-close`, `unterminated-item`, `unterminated-node`), nor shall either be `text-in-tag-block`. An item then read into another shall still be named (`nested-item`), and so shall a link or field left outside an item (`outside-item`).

```xml tyr
<tyr-field name="key">SW-CHECK-18</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fc356e8c-6451-4f9b-abf1-71e43cf13722" type="sw-req" status="implemented" uses="U2">
```

### Link cycles

`tyr check` shall warn (`link-cycle`) about cycles among the links of one type whose rules name the types they link (`A refines B`, `B refines A`, or a link from an item to itself), once for each link that closes one, on that link, naming one path it closes by key (`A → B → A`), an item whose key another one shares by its short id (SW-CHECK-18); cycles that share links may give one warning together, but while there is a cycle there shall be one; the write that brings such a warning (`link`, `create`) shall answer it in its findings. A link type whose rules name no types (any to any, such as `relates`) shall not be checked for cycles.

```xml tyr
<tyr-field name="key">SW-CHECK-20</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="758dc8c9-0259-4352-8f5f-27d3e95f270f" type="sw-req"
  status="implemented"
  uses="U2, U4">
```

### A problem names its remedy

A diagnostic about something a command can change shall give that command in backticks, written for the item it is about, and following it shall not lose a link that is right: where a link can be right, the likely cause stands first, then linking what replaced the target (pointing the link at it, for one that is obsolete), and removing the link last, named as the end of its trace. So `dangling-link` shall say to bring the item back if it was lost, for a link into another project to look whether the copy found here is up to date (`tyr projects`), then to link what took its place, then give the `tyr unlink` that removes the link (with the missing target's id); `link-to-obsolete` likewise for a target in another project whether that copy is up to date, then to point the link at the item that replaced the target, with the `tyr link … --instead-of` that does (with `NEW` to fill in), then the `tyr unlink` of the link; `missing-outgoing-link` the `tyr link` that the rule asks for (with `TARGET` to fill in), or, when a link of the rule leads to no item, that link in place of the command; `dangling-ref` the text the reference reads, the cause as for `dangling-link` and the `tyr ref FROM --remove` of its target. While a file that may hold the target holds an unresolved merge conflict (any file of the target's project for one that is not found, else its own file), or the file that holds the link does, `dangling-link`, `dangling-ref`, `link-to-obsolete`, `suspect-link`, `unreviewed-link` and a fingerprint tyr cannot read shall name that file, to be resolved first, and no command. `duplicate-id` in what the two items differ (type, whether obsolete, fields by name, heading level, title, text, the review of a link, and the links that only one of them has), to carry over what is needed first and then run `tyr check` again, since that moves the lines the commands name, and both ways out, the `tyr delete FILE:LINE` of each or giving the later one an id of its own (the attribute to remove and `tyr check --fix`), which stands first where both are in source files, since a copied test is most often a new one; with a third item of that id the command for the later one alone, with more than one later item of any id also to run `tyr check` again after each deletion, and no command while the file of either holds an unresolved merge conflict; and `duplicate-unique-value` the other item by short id and `tyr set` on this item by short id, since the shared value names neither, with the next free value when the value ends in a number, and in place of both the file to resolve first while that of either holds an unresolved merge conflict.

```xml tyr
<tyr-field name="key">SW-CHECK-21</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="23bc0544-1b4c-4930-97d1-f3c7f1417abd" type="sw-req" status="implemented">
```

### One check per state of the files

The check of one state of the project's files shall be computed once and shared by everything that asks for it in one process (a write's findings before and after, the server's counts, the TUI's Check), and shall give what a check of that state alone gives; a rescan or a write that reads the files back as they were shall keep that state and its check.

```xml tyr
<tyr-field name="key">SW-CHECK-22</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e378f115-c475-48ea-b222-bc802a148028" type="sw-req" status="implemented" uses="U2">
```

### Tags in files not read

`tyr check --unscanned` shall search the files below the root that the scan walks but does not read (an extension no scanned file type has), those behind a symbolic link to a target outside the root (a file, or the files of a directory not holding the root), and those in a directory skipped as a nested project whose model does not load, leaving out binary files (a NUL byte in the first 8 KiB) and reading at most 1 MiB of each, and report an error (`unscanned-tag`) at the first `<tyr-item` in each, in capitals or mixed letters too, naming the extension or file type, the link or the nested project, and how to have it read or left out, and an `unreadable` error for a file it cannot read. Hidden and ignored paths and the model file shall not be searched, and without the flag nothing more shall be read. The terminal UI's Check opened with it shall search again when the project is read whole (`r`).

```xml tyr
<tyr-field name="key">SW-CHECK-25</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="28009434-ea4b-4c9c-891f-dc8ee79e9fb0" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### No pass over nothing

`tyr check` shall warn `no-items` when the project, or the paths given, hold no item, so that `--strict` fails; `tyr coverage` shall give a rule over no items no share (`percent` absent, `none written yet`), and its last line shall count such rules apart (`no items yet`) and never call them met.

```xml tyr
<tyr-field name="key">SW-CHECK-26</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9c6bc14c-508e-48d9-9840-5c5ab0839ffe" type="sw-req" status="implemented" uses="U2">
```

### A link outside the project's selections

`tyr check` shall warn (`link-outside-selection`) about a link from an item of the opened project into an item of an external project in which a query or reference of some selection item of the opened project looks, whatever it finds, when no selection item selects the target and the selections are about items of its type: a selection selects an item of the type there, a query of one over that project asks for the type (`type == "…"`, `type in […]`, not one it leaves out), or an `out_of_scope` rule that reads the selection and judges that project names it so. The message shall name the link type, the target, the selection items that look in that project and their types. Links into an external project no selection looks in or of which it is not known what is selected (SW-LIST-19), to an item of any other type, such as a test, links of obsolete items, links that a rule with `outside_selection: true` allows (SW-MODEL-37) and links into an unavailable project shall not be warned about. Such a rule shall silence nothing else: a link to an item that is not there or obsolete is reported as any other.

```xml tyr
<tyr-field name="key">SW-CHECK-27</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8af1db25-4ff9-4b65-a2f0-17c955b9b82c" type="sw-req" status="implemented" uses="U2">
```

### A link meant to leave the selection, to an item still selected

`tyr check` shall warn (`link-inside-selection`) about a link that a rule with `outside_selection: true` allows (SW-MODEL-37) when a selection item of the opened project selects its target, and name the link type, the target and the selection items that select it: what the project replaces and what it takes would both apply. Of a link written in a selection item that looks in that project, only what that item selects shall count, since another order may take what this one replaces. Nothing shall be warned of while it is not known what is selected of that project (SW-LIST-19), nor of a link of an obsolete item or to one.

```xml tyr
<tyr-field name="key">SW-CHECK-56</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2ac2b45d-aa32-49db-bff9-50c90feca33b" type="sw-req" status="implemented" uses="U3">
```

### Items that need no link

An item a link requirement is about shall be excepted from it by the first exception (SW-MODEL-25) whose query is true for it. Each item shall be judged by itself, whatever others are asked about. A query that is false, fails on the item or reads a field the item has no value for, or its project does not have, shall except nothing, and `tyr check` shall report one that fails (`invalid-query`); a field of several values that is not set or holds none shall have no value there, not an empty list, so that an item nobody decided on still needs the link. An excepted item shall be no missing link in `tyr check`, and neither counted nor listed as covered, uncovered or not checked in `tyr coverage`, `tyr info` and `tyr report`; they shall count it apart (`not_needed` in JSON) under each exception with its query and reason, and `coverage` and `report` shall name the excepted items that have the link all the same, without a diagnostic. The rule's sentence shall say how many exceptions it has, and the last line of `coverage` how many items need none. A rule whose every item is excepted shall have no share, read `no item needs it`, never count as met, and fail `--strict`. The query for a rule's items without the link (`uncovered_query`) shall leave the excepted ones out, save those a query of its own cannot tell (an exception that reads the item's document, is true without a value it reads, or fails on some item), and shall never leave out an item that still needs the link. With `severity: off` no link shall be missing and the rule be no coverage rule. An exception is of an item that needs no link; one that needs it and has none yet is a known gap (SW-CHECK-39).

```xml tyr
<tyr-field name="key">SW-CHECK-28</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a578c002-e855-4714-b9ee-8b69b13a6375" type="sw-req" status="implemented" uses="U2">
```

### Unresolved merge conflicts

A merge conflict left in a file that holds tyr tags shall be reported as a `conflict-marker` error at its first line, with the line it goes to and what to do: a line `<<<<<<<`, a line `=======` and a line `>>>>>>>`, in this order, each at the start of a line and the first and last followed by nothing or a space and a name (what stands between them, such as the merge base after `|||||||`, does not matter). It needs no version control but for one in code, below. What to do shall fit what the two sides hold, each read as if it stood alone in the file and the old text after `|||||||` left out. For different items on the two sides it shall name each by short id and line and say to keep all of them: when both sides go on below the conflict to one closing tag, with the lines that both share, up to that tag, and the line above which a copy of them belongs, in the conflicts among those lines too; when a code fence opens above the conflict for both, with a copy of that line. When one side ends an item and begins another and the other side holds only lines of the first, it shall say that these belong into the first, above its closing tag, by line, and above the code fence around that tag. When both sides end an item and begin none, it shall say to keep the closing tag once, with what each side has above and below it. For an item in both sides it shall say to keep it once, with what each side changed; for one that also stands elsewhere in the file, where one branch moved it, at which line, and to leave it out of the conflict, with its lines below when it goes on there, after carrying over what differs. When the conflict begins inside a tag that has not ended above it, it shall name the tag and say to keep the attributes of both sides, each once, with one `>` after the last where that stands in the conflict, and what each side changed below the tag; when the two sides are the tags of different items, to write each whole, and when a side also holds a further item, the line of the closing tag above which what each side changed belongs, and to keep that item whole after it. When both sides go on below the conflict to one closing tag of a field or link, not the same one, it shall name the lines to it, to be kept at the end of the first side too. A value that both sides give shall be named, to keep one, or the values of both for a field that takes several. Otherwise, as when no side or only one holds an item, or where the sides cannot be told apart, it shall say to keep one side or both joined, and name the fields and links that both sides hold, to keep them only once. In an item it shall name the item both sides are read as and say that lines written for another one, which a branch moved or replaced, go to that one. A conflict below another one whose sides each open a code fence is no example in code for that. What only looks like one shall not be reported: the underline of a setext heading, seven `<` alone, an indented or quoted example, and an example whose three marker lines are all in ordinary code blocks (a tag block is none) or in string literals of a source file; but with `vcs: git` such a block shall be reported too, as an error, while git has the file unmerged or a merge waits for its commit, where no branch's version of the file has it word for word, whatever the line ends, but for as many as every branch has with the same first and last line and other lines between, which is an example that both changed. A file that a branch does not have by this name shall be judged only if git had it in conflict, and one of a version (`report --base`, `--head`) not at all. Git shall be asked only where a file holds such a block, and where it cannot answer the block is an example.

```xml tyr
<tyr-field name="key">SW-CHECK-29</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5d9c607c-a278-4bb2-99f4-08429cc1f6ac" type="sw-req" status="implemented">
```

### What a merge did not keep, beside the report

While a git merge waits for its commit, and as long as a merge is the last commit, `tyr check` on the command line shall say beside its text report, on standard error, what that merge does not keep of what a branch changed (SW-VCS-27): a line that names the first six such items and counts the rest, a line of what every branch had, a line of the items that one branch retired and another changed, a line of those decided with a content that no branch had decided so, and a line that names the first six links whose review a branch recorded while another changed their item, each with the command that shows it, brings it back or sets it back. What the project's files have back since the commit shall not be named, nor an item deleted since, nor a decided or reviewed one whose value, review or content is another since, nor a review that is suspect in the files: the check names that. Once the merge is committed it shall also name, by file and line, the conflicts in code (SW-CHECK-29) that the commit has, no branch had and the files still hold. Where the merge keeps all, as far as it can be known, it shall say nothing once the merge is committed; before that, one line that `tyr diff --base HEAD` shows what the merge changes in this branch and `tyr diff --base MERGE_HEAD` what it changes in the other one, to look for what is gone.

It shall do so also in a further worktree of the repository and for a project in a subdirectory. Without `vcs: git`, in a rebase or a cherry-pick (where the two names mean something else), while a file of the project or its list of known gaps holds an unresolved conflict and in JSON it shall say nothing, nor in a clone without the commits joined. The report and the exit status shall not depend on it, also with `--strict`: a merge cannot be repaired in itself, and a loss may be meant.

It shall ask git one question where the last commit is no merge, and at a merge a number of questions that depends on the branches joined, not on the length of the history or the number of items.

```xml tyr
<tyr-field name="key">SW-CHECK-31</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6e498ef3-8136-4006-b290-28d1878a9c36" type="sw-req" status="implemented">
```

### What a merge did not keep, beside every check

Check in the web UI and the terminal UI shall say above its list, and `tyr_check` below its report (`note` in the result), what `tyr check` says on the command line of the last commit or of a merge that waits for its commit (SW-CHECK-31), in the same words. The answer shall follow the files and the history without being asked: a change brought back is no longer named, and one commit later nothing is said.

The UIs shall ask version control whether the last commit is a merge only when the history is another than at the last look, once for all projects of a repository, however many the server holds, and compare a project whose items a merge keeps only once.

```xml tyr
<tyr-field name="key">SW-CHECK-46</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9bf6d0f6-cf22-4aa1-9898-f76ef6b8678d" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### An item that stands where none is read

In a Markdown file, an item that opens in a code block that is no tag block (its info string is not `xml tyr`) and whose closing tag stands outside that block shall be told at its opening tag, as an `item-not-read` warning that says what the block says, what to write at both of its blocks, and that an example is closed in the same block: tyr takes it for an example, and nothing else would say that it is read by none. An example shall not be told: an item whole in one code block, one whose closing tag does not follow, one without an id that is a UUID, a self-closing one, one in a tag block that a longer fence shows, one in the text of an item that is read, and one whose id the file has in an item that is read. A code block in a comment of a source file stays an example.

It is a warning, since a document may show half an item: `tyr check --strict` fails on it, and what counts items (SW-CHECK-44) does not. A known gap of an item that is not found shall not be taken out of the list while there is one.

```xml tyr
<tyr-field name="key">SW-CHECK-50</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5add034e-8efa-410a-8149-4c09e477bf25" type="sw-req" status="implemented" uses="U2">
```

### Two projects with the same ids

`tyr check` shall warn (`shared-ids`) when items of two projects have the same id, as in a project made by copying the folder of another: reviews, known gaps and results are kept by id, and one item's are taken for the other's. It shall compare the opened project and those its own model lists under `externals`, and name no other: a project that only one of those lists, such as another customer of a product, is no business of this one. The warning shall stand once for each two projects, at the entry of the second in the model, with how many of its items share an id; an id that several hold is counted against the first that holds it. Finding them shall take one look at each item of the projects listed, whatever their number.

```xml tyr
<tyr-field name="key">SW-CHECK-51</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2afdc391-9ff5-41ed-8124-4e27388ff5e5" type="sw-req" status="implemented">
```

### Errors alone

`check` with `errors` (`tyr check --errors`) shall list the errors only, such as for a commit hook in a project with known gaps, and still count the warnings and say that they are not listed (`warnings_hidden` in JSON); the exit status shall be the same as without it, with `--strict` too.

```xml tyr
<tyr-field name="key">SW-CHECK-30</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b990cfdc-ef20-4470-84eb-b647c0d39300" type="sw-req" status="implemented" uses="U2">
```

### A test item without its test

An item type may be marked `test_function: true` in the model: its items in source code shall stand at a test function, directly above it (comments, attributes, decorators, conditions such as `#ifdef` and other items between them) or first in its body. `tyr check` shall warn (`no-test-function`) of one that does not, naming the item, the code it stands above, or the test that a blank line parts from its comment, with its line, and the commands that move and delete the item, so that a requirement does not stay covered by a test that was deleted. A test shall be told by its attribute, its macro or call, or the word test in its name, and code that may be a test shall count as one. One that the compiler always leaves out shall count as none, below `#if 0` (C and C++) or `#if false` (C++, C# and Swift) up to its `#else` or `#endif`, the message naming the condition and its line; nothing shall be said of `#ifdef`, of `#if 1` or of a condition whose value the file does not tell. Nothing shall be said of an obsolete item, a type without the key, a Markdown document, or a file in a language whose tests tyr does not know (all but Rust, C, C++, Python, Java, Kotlin, C#, Swift, Go, JavaScript and TypeScript). The guide shall say what stays unseen: another function named as a test that moved up to the comment, and a test that was renamed. The scan shall find it from the text it reads, reading no file twice.

```xml tyr
<tyr-field name="key">SW-CHECK-38</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="af833a13-8d86-4f46-9dfc-3b8752711e00" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### Known gaps are gaps

An item that lacks a link a rule asks for, or a required field, and that the project's list (SW-MODEL-33) names for exactly that rule or field, shall give no error and no warning in `tyr check`, with or without `--strict`; it shall be counted, with its reason, in `check`, `coverage` and `info` (`known_gaps` in JSON), stay in the rule's total and among the items without the link, and never count as covered nor the rule as met. Another gap of the same item, of another rule of the same link name or of another item shall be reported as without the list, and so shall a wrong value, a broken link and any other finding.

`coverage --strict` shall pass when no other link is missing, its last line then starting with `known gaps:`, never with `covered:`. `tyr events` shall not read the list: a requirement without a test stays without one. What the front ends show of how far the project is shall name the known gaps beside the number of linked items.

```xml tyr
<tyr-field name="key">SW-CHECK-39</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### The list of known gaps only shrinks by itself

A gap on the list whose item has the link or the field now, is obsolete (for a link: a required field is asked of an obsolete item too), is excepted, or is gone shall give a warning at its line in the list (`stale-known-gap`), so that `tyr check --strict` fails until it is off the list, and a gap opened again later is not forgiven unseen. `tyr check --fix` shall take the line out and keep every other byte of the file, an entry left without items as a whole, and shall name each with its reason; where the file is written in a form in which that is more than taking out lines, it shall leave the file and say so. It shall never add one, nor shall any tool or UI but by a person's `known-gaps --add`. With paths it shall do so only when they include the list; what the check then reports of the list is said in SW-CHECK-1. A write that closes a known gap shall say so in its findings, with that command. When a gap is open that the list accepted at the last commit and does not now, `check`, and `delete` and `unlink` where they opened it, shall say with which reason it was accepted and the command by which a person accepts it again; this shall read one file of the history, and none where no gap is found.

An entry that no rule or field of the model asks for shall give the same warning with the nearest rule, and one whose item the rule is not about likewise; neither shall be taken out, as a changed name in the model would else empty the list.

Not told as closed shall be a gap whose links come only from items at which there is no test function (SW-CHECK-45), nor one that may be open elsewhere: an item covered only by a link in a project that uses this one, or by one into a copy of a project that is not the version named; an item of a project that is not available; any gap while a file of the project, or of one it knows, holds a merge conflict; and an item that is not found while a file could not be read or has an error in its tags, or a sparse checkout or a submodule not checked out leaves files out. An item of another project that the copy at hand does not have shall give the warning and never be taken out, since that copy may be an older one.

```xml tyr
<tyr-field name="key">SW-CHECK-40</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="66be8fdf-f955-4477-848f-720fe6c37d1d" type="sw-req" status="implemented">
```

### Known gaps in the UIs

The terminal UI and the web UI shall list the known gaps (SW-CHECK-39), exactly those `tyr check` counts, in a group of Check named **Known gaps** with their number, after the problems and before what only the strict check finds (SW-CHECK-34): by entry of the list, with what is missing, the reason and the items, each of which leads to its item. Each rule's coverage shall name its number of known gaps beside the linked ones and its items under their reason, apart from those without the link that nobody accepted, and so shall the Model perspective its number and reasons; the focused item shall say its own, with what is missing and why.

They shall be muted, and neither problems nor anything done: they shall mark no item and count in no number of errors, gaps, warnings or problems, but wherever a UI says that there is no problem it shall say how many known gaps there are, without the green and the ✓ it has otherwise; a rule's bar shall not look full, and the results of a run shall not know them (SW-CHECK-39). The words shall be the core's, the same in both. No UI shall add a known gap or take one away: the group shall name the commands that do. A gap whose entry accepts nothing (any more), as with a mistake in the list, shall be the problem it is. A change of the list on disk shall show as any other change. Without the list nothing shall be said of it, and a project shall look as before.

```xml tyr
<tyr-field name="key">SW-CHECK-41</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c" type="sw-req" status="implemented" uses="U2">
```

### Links that lead nowhere

With `broken_links: warn` in the model (SW-MODEL-34), `tyr check` shall warn (`broken-link`) of each ordinary Markdown link or picture, in brackets or in HTML, in the prose or an item's text of a Markdown document that holds items, whose file is not in the project or whose anchor names nothing in the project's Markdown file it leads to, with items or without. It shall say at the link's line and column what is missing, the nearest anchor or the one document of that name that has it where there is one, and the command that changes this link and nothing else; where no command does, the line to change. A link in a Markdown file without items shall not be looked at, and `tyr model`, the guide and the reference of diagnostics shall say so.

In doubt a link shall not be called broken. An anchor shall count as there when GitHub, GitLab or tyr gives it to a heading, one in HTML, a list or a quote too, or when the document writes it itself: an `id` or `name` in HTML, an explicit id (`{#x}`). Not judged shall be: a web address or any other scheme; a path from the root or out of the project; a place in a file (`#L10`, `#:~:text=`); a target that an ignore file leaves out, that stands in a hidden folder, in a repository nested in the project, or, where the model names git, that a sparse checkout leaves out; the anchors in a project nested in this one; an address without a file's ending or with a template's mark; a page of HTML beside the text it is made from; the anchors of a document that a template completes; a definition no link uses; and what stands in code, a formula, a comment or a tag of tyr.

The report shall be the same on every system: the letter case of a path shall count everywhere, and a file that differs only by it shall be named as it is written. `--fix` shall change no such link. Without the key tyr shall read and say what it does without this requirement.

```xml tyr
<tyr-field name="key">SW-CHECK-42</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8" type="sw-req"
  status="implemented"
  uses="U2, U7">
```

### What changed in a selection

When the text of a list or table of a selection item (SW-LIST-15) is out of date and the item selects something else than is written, `tyr check` shall name in place of the difference what came and what went (`+L-5, −L-3`, `(no longer there)` for an item that no project has any more, the number of rows of a table without a `key` or `id` column), once for the item, and shall ask to review it before `tyr check --fix`; `tyr check --fix` shall name the same of the rows it wrote (JSON: `selections` of the file in `fixed`), and `stale-selection` (SW-EVT-11) shall too. At most ten items shall be named, some of those that went among them, then how many more there are. A title that changed alone shall read as in any other table. While it is not known what the item selects (SW-LIST-19), nothing shall be said to have come or gone, and none of its rows shall be written.

`tyr check` shall note, without failing `--strict`, each query of a selection item whose type an `out_of_scope` rule reads that leaves items out for want of a value though it reads as if it found them (`status != "rejected"` over an item without a status): their number, the value they lack, and what to write to take them in. Exactly those items shall count on which the query fails since they lack a value, which it finds with that value `null`, and which no selection item of the type selects otherwise. `tyr ref` shall give the same note with a query it writes into such an item. A query that needs the value (`status == "approved"`) and one that asks for its absence (`!has(fields.status) || …`) shall give none, nor shall any be given while it is not known what the items of the type select of that project.

```xml tyr
<tyr-field name="key">SW-CHECK-43</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="689d930b-f8b9-447d-a8f9-222d4b887329" type="sw-req"
  status="implemented"
  uses="U2, U3, U7">
```

### Items that could not be read

A place where an item may stand that is in no count shall be told by whatever counts items: a file or directory that cannot be read, a file that holds a tyr tag and is not UTF-8 or has only CR line ends, a tag that is malformed, unknown, inside another item or without its end, a code fence or string never closed before a tag, and an item without a type or of one the model lacks; each file and line once, and of the whole project, also when paths limit the counts. `tyr check` reports each as an error already.

With at least one in the project, `tyr coverage` shall say in its last line how many there are, and with `--strict` exit 1; `tyr events` shall give one `items-not-read` warning, so that `--strict` fails, at the first of them; `tyr report` shall say it beside the coverage in its verdict, and `tyr info` and the first pages of both UIs in a line before every number. In JSON it shall be `doubts.not_read`, with `places`. Where the check finds no such place, nothing shall be said and no exit status differ.

Of another project, one line, whatever the number of places, and by their number alone: a warning (`items-not-read`) in `tyr check` at the model, with the command that names them there, and with `project` in each result above. It shall be said only of a project that the model lists and that this one rests on: a link of an item here that is not obsolete leads into it, a link rule or event type of the model names its types, or an exception of a rule follows links and so may be decided by its items; and in `tyr events` only of those of them that the run's judgement rests on. A product that lists the projects using it shall not be told of their mistakes. Finding it shall read no file again, and look at no item of a project it says nothing of.

```xml tyr
<tyr-field name="key">SW-CHECK-44</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf" type="sw-req" status="implemented" uses="U3">
```

### Coverage by a test that is gone

An item that a coverage rule counts as covered only through items at which `tyr check` finds no test function (`no-test-function`, SW-CHECK-38) shall stay counted as covered, since its link is there, and be told apart: `tyr coverage` shall name it below the rule, say in its last line how many there are, and with `--strict` exit 1; `info`, `report` and the first pages of both UIs shall say it with the rule, never counting the rule among those that every item meets. In JSON it shall be `test_gone` and `test_gone_items` of the rule, and `doubts.test_gone`.

An item that one other item covers whose test is there, or an item of another project, whose own check judges its tests, shall not be named. Beside a link from a copy that is not the version named, a test that is gone shall count for nothing, so that the version is told. Without such an item nothing shall be said and no exit status differ.

```xml tyr
<tyr-field name="key">SW-CHECK-45</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4116197f-04d5-4822-be54-026f28577949" type="sw-req"
  status="implemented"
  uses="U2, U5">
```

### What only the strict check finds, counted

`tyr check` without `--strict` shall say in its last line, after its errors, warnings and known gaps, how many findings `tyr check --strict` reports beyond it over the same paths (`2 only with --strict`), so that an `ok` never hides that the gate fails; `tyr report` shall say the same number with the check's verdict in its first and last line, and `tyr info` and the first pages of both UIs in the line **To repair**, there leading to Check. In JSON it shall be `only_strict`, beside the errors and warnings. The number shall be that of the group **Only with --strict** (SW-CHECK-34), made by one check of the project.

A finding shall be counted once: a placeholder (SW-CHECK-14) as the warning it is, and with `--strict` every one as the error it is, `only_strict` then left out. It shall be no problem: `ok`, the exit status and the other counts shall stay as they are. Without such a finding nothing shall be said and no field written. In the row of a project that uses this one (SW-CHECK-37) it shall not be said.

```xml tyr
<tyr-field name="key">SW-CHECK-52</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fb116587-e9f0-4c8b-823b-8aad24ed4cad" type="sw-req" status="implemented" uses="U3">
```

### Links to review among those a coverage counts

Below its rules, `tyr coverage` shall say in one line how many of the links they count are suspect or have no review recorded, with the command that lists them (`2 of the links counted here are suspect or have no review recorded`), `to_review` in JSON; so shall Coverage in both UIs (in the terminal UI, whose list is narrow, `to review: 2 of the links counted`). It shall count the links written in items of this project, each once also where two rules count it, over the same paths, types and rules as the coverage, and none of a type that is not reviewed, of an obsolete item, or that no rule shown counts, such as one of an item that an exception excuses. Such a link covers all the same: no number of a rule, no verdict and no exit status shall change by it, with `--strict` neither. Without such a link nothing shall be said.

```xml tyr
<tyr-field name="key">SW-CHECK-53</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```
