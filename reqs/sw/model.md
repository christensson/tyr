# Software requirements: model

```xml tyr
<tyr-item id="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72" type="sw-req" status="implemented">
```

### Model discovery

tyr shall find the model by walking up from the current directory (or from `-C DIR`) to the first directory holding a `tyr-model.yaml` or `.tyr-model.yaml`, or a `tyr-index.yaml` naming the project to open, treat the model's directory as the project root, and report an error when none or both are found.

```xml tyr
<tyr-field name="key">SW-MODEL-1</tyr-field>
<tyr-link type="refines" target="8d410291-9ddc-4162-81ee-253e15455d05"/>
<tyr-link type="refines" target="bc10976c-f952-454c-8207-4740ee699972"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0a68948b-f4c7-4631-8b42-6d8af300eff8" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### Model elements

The model shall define file types (with a built-in file type for every built-in format, which the model may override or extend, and new ones with a built-in or declared format, an extension the model gives a file type being taken from a built-in file type it does not list), item types (allowed file types, path globs, template, fields) and link types (allowed source and target item types, direction, required incoming or outgoing links). `tyr model` shall show every rule `check` applies: an item type's wording rules (`required_words`, `forbidden_words`, `required_paragraphs`, `one_requirement`) and that its items stand at a test function (`test_function`, SW-CHECK-38) in its text and JSON, left out when not set, and every link type's direction in JSON.

```xml tyr
<tyr-field name="key">SW-MODEL-2</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d879d63-2d19-4476-a3d6-903c049c509f" type="sw-req" status="implemented" uses="U2">
```

### Typed fields

Fields shall have one of the types string, int, float, bool, url, text, markdown, enum or pattern; int and float may have a range, enum lists its values and pattern is a regex the whole value must match. Enum values shall be compared exactly, letter case included, and a value that differs from one only in letter case shall be named in the message. A field may be required and may be unique across the project. A required field shall be missing when it is absent or its value is empty or only spaces; such a value shall count as no value everywhere: it is not checked against the field's type, compared for uniqueness, counted in a fingerprint, seen by queries or used as the item's key.

```xml tyr
<tyr-field name="key">SW-MODEL-3</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d362e0fd-1fa4-4674-9b79-cce4851e5865" type="sw-req" status="implemented" uses="U2">
```

### Invalid models rejected

tyr shall refuse a model with unknown keys, unknown references, invalid types, ranges or regexes, duplicate names or missing templates, an enum value that no field can hold (empty, or with a space at its start or end, which a field's value is read without) or that is listed twice, or with a field type of its own named as a built-in one (`string`, `int`, `float`, `bool`, `url`, `text`, `markdown`, `enum`, `pattern`), and say what is wrong.

```xml tyr
<tyr-field name="key">SW-MODEL-4</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b9200e18-02dc-49a5-954d-1a727beb29ca" type="sw-req" status="implemented">
```

### Configurable title source

A file type or an item type in the model shall be able to set where titles come from with `title:`: a regex whose group `title` (or first group) is matched against the item's text in multi-line mode, or (for item types) a field whose value is the title. The item type's setting shall win over the file type's, and when the configured source finds nothing the format's default shall apply. A regex that does not compile or has no group, an unknown field, or a field source on a file type shall be model errors.

```xml tyr
<tyr-field name="key">SW-MODEL-5</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```


```xml tyr
<tyr-item id="d9b4400a-fca1-413a-ac37-9f2eb8d19554" type="sw-req" status="implemented">
```

### Link fields

The model shall offer a field type `url` for a link to a web page, written as `title <address>`, as a Markdown link `[title](address)` covering the whole value, as `<address>` or as the address alone, which is then its own title. Only absolute http and https addresses with a host and without blanks shall be accepted; anything else shall be an invalid value that says how to write a link. The typed value shall hold the title and the address, the text form shall be `title <address>`, and queries shall reach both parts. `url` shall be a built-in type name. A link written by tyr into a field tag shall be written as plain text and read back the same.

```xml tyr
<tyr-field name="key">SW-MODEL-6</tyr-field>
<tyr-link type="refines" target="7becbba7-43b7-4dc4-84ec-7e9ce5177b02"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a3e391c-1d42-4539-882e-a48699479e60" type="sw-req" status="implemented">
```

### Layouts of the document view

The model shall accept `layouts:`, each with a unique name, optional `paths` globs, and by item type (or `"*"` for any other type) the fields to show in the left margin, at the right edge, before and after an item in the document view; besides the type's fields, a layout may name the built-in properties `id`, `type`, `file` and `line`. The model shall refuse an unknown item type, a name that is neither such a property nor a field the type (or, for `"*"`, any type) has, and an invalid glob. A document uses the layout its `<tyr-doc>` names, else the first whose paths match it, else a built-in one: the key on the left and the status on the right. `tyr model` shall list the layouts.

```xml tyr
<tyr-field name="key">SW-MODEL-7</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3de47a3b-7f23-4153-80e3-4705e60047dc" type="sw-req" status="implemented" uses="U4">
```

### Reviewed link types

The model shall accept `review: true` on a link type, which makes its links reviewed, and `suspect: false` on a field, which leaves the field out of the fingerprints reviewed links record of their targets. Without `review: true` on any link type, no part of the review of links shall show or change anything, but for `review --list` saying that no link type is reviewed (SW-CLI-14). `tyr model` shall show both settings. Since a link records a fingerprint by its link name, rules that share a name shall agree on `review`; a model where they do not shall be refused, naming the link.

```xml tyr
<tyr-field name="key">SW-MODEL-8</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c8780942-eb32-4a32-92d7-b1e92b21a086" type="sw-req" status="implemented">
```

### Reference of the model file

`tyr model --schema` and the `model` operation with `schema` shall give the JSON Schema of `tyr-model.yaml`, without needing a project, with a description of every key, including how a link rule names an item type of an external project and how keys are numbered, so that a model can be written without trying keys out. The schema shall be generated from the types the model file is read into, so that it cannot fall behind them.

```xml tyr
<tyr-field name="key">SW-MODEL-9</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a8fc3bda-3070-4e27-aadd-4c12ba1e0073" type="sw-req" status="implemented" uses="U3">
```

### Coverage that warns

`require_incoming` and `require_outgoing` shall take `warn` besides `true` and `false`: a missing link of a `warn` rule shall be reported as a warning with the same code as for `true`, so that `check` passes and `check --strict` fails, and `coverage` and `info` shall count the rule as for `true` and mark it as a warning, so that a level still being written is measured without failing the check. Any other value shall be a model error naming the allowed ones.

```xml tyr
<tyr-field name="key">SW-MODEL-10</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eea5b798-13dc-4ce0-9996-c1792659452c" type="sw-req" status="implemented">
```

### Change the model through tyr

The `edit_model` operation and `tyr model --replace OLD --with NEW` (or `--content TEXT|-` for the whole file) shall change `tyr-model.yaml` as text, keeping its comments, and write it only when the result is a valid model. `edits` (`tyr model --from FILE|-`) shall apply several replacements in order, all or nothing, naming the entry that fails. The result shall name each external project the valid model links into that has no location or no model yet, with the command that starts it, and each item type of an existing external that a link rule names but that project lacks; `check` (`--check`) shall validate without writing. The result shall give the number of lines added and removed, a changed line counting as both; where the whole file (`content`) replaced lines and no hash of the file was given (`expected`), it shall say how to have such a change refused when somebody else changed the file. A change that turns `review: true` on for link types that have links shall say, in its hint, how many of those links are not reviewed yet and that `tyr review .` records their targets as they are now. One that takes `review: true` away, or the link type, shall say in its hint how many links of which types were waiting for a review that nothing asks for any more. Model validation shall report every problem it finds in one run, leaving out errors that only repeat an earlier one (an unknown type that failed itself).

```xml tyr
<tyr-field name="key">SW-MODEL-11</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc" type="sw-req" status="implemented" uses="U3">
```

### Coverage by link name, with alternatives

A `require_incoming` or `require_outgoing` rule shall count a link of its name under any rule of that name, and shall take `{any_of: [names], severity: error|warn}`, so that a link of any listed name meets it; the rule's own name always counts. A name in `any_of` that is not a link name shall be a model error. The object may also hold `except` (SW-MODEL-25). `model` shall print the requirement as written, and `check` and `coverage` shall name every counted link (ADR 0012).

```xml tyr
<tyr-field name="key">SW-MODEL-12</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cc795d23-362b-4ae5-963b-8ad5aa21415e" type="sw-req" status="implemented" uses="U2">
```

### Multi-valued fields

A field with `multiple: true` shall hold several values of its type, written in one attribute or `<tyr-field>` node separated by commas (`market="eu, uk"`, any spacing read, `, ` written). The model shall refuse `multiple` on a field that is not of type enum, pattern or string, together with `unique`, and on an enum with a value that holds a comma. The typed value shall be a list (also for one value) without duplicates, in the enum's order for an enum and sorted otherwise, so that reordering values changes neither the item's typed fields nor the fingerprint of links to it. `tyr model` shall show the property, and its JSON shall leave it out when false.

```xml tyr
<tyr-field name="key">SW-MODEL-13</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="20770f89-fb25-44a2-94f9-9e8cddede19d" type="sw-req" status="implemented">
```

### Document fields in the model

Every document (a file with items, references, lists or a `<tyr-doc>` tag) shall be an item of the built-in type `tyr-doc` with the built-in fields `name` (its file name), `key` (its path in the project) and `dir` (the path of its directory). The model shall declare further fields of documents under `documents: fields:`, as an item type declares its own, and may limit with `documents: paths:` the documents whose required fields are checked. The model shall refuse an item type, link type or field whose name starts with `tyr-` (tyr's own), an item type named `any` (coverage's word for a rule over every type), a document field named `name`, `key`, `dir` or a reserved field name, and the reserved names shall include `doc`, `parent` and `children`. `tyr model` shall show the documents' fields, and its JSON shall hold them under `documents` when there are any.

```xml tyr
<tyr-field name="key">SW-MODEL-14</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c852b31-a71e-4147-b69e-87542e0c14ba" type="sw-req" status="implemented" uses="U2">
```

### Derived fields

A field of an item type or of documents shall be derived when the model gives it `derive:`, a template whose `{…}` holes each hold a CEL expression (`{{` and `}}` write braces). A hole shall read the owner's fields by name, an item's `id`, `type`, `file`, `line` and `title`, its document's fields and built-in values as `doc.NAME` (a document's own derived field reads them by name), other derived fields of the owner, and `pad(VALUE, WIDTH)`, which adds zeros on the left. A template that is one hole shall keep the hole's type; any other shall give text. A hole that reads a decimal field or writes a decimal number shall compute in decimals; others in whole numbers. A `type:` on the field, optional, shall check the value. The model shall refuse a hole that does not compile or reads a name its owner lacks, derived fields that read each other in a cycle, and `required`, `show` or `multiple` on a derived field. Derived values shall be computed once per scan, when the model has any, on several cores for a large project, and `tyr info` shall show the time they took; they shall not count in review fingerprints. `tyr model` shall show each field's template.

```xml tyr
<tyr-field name="key">SW-MODEL-15</tyr-field>
<tyr-link type="refines" target="324e8fac-eb01-4a84-8867-5f94dacf38a1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="facde0d9-ebe5-428a-b4e6-bf24f666afb5" type="sw-req" status="implemented">
```

### Fields of several lines

The model shall offer the field types `text` (plain text of several lines) and `markdown` (Markdown of several lines). Their values shall keep their line breaks, without space at the ends of lines, blank lines at either end or the indentation all lines share. The model shall refuse such a field that is `unique` or a document's field, and a layout that places one in `left` or `right`.

```xml tyr
<tyr-field name="key">SW-MODEL-16</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a" type="sw-req" status="implemented">
```

### Project index

A `tyr-index.yaml` shall name, under `projects:`, one directory below its own that holds a model; tyr shall open that project when started in the index's directory or in one under it with no nearer model file, exactly as with `-C` that directory: relative path arguments are looked up under the project root, then where tyr was started (a new file under the first of these where its folder exists inside the project), and output paths, the write lock and the UIs' registration follow the project root. An entry that is absolute, holds `..` or leads out through a symbolic link, a missing model there, an index naming no project or more than one, an unknown key, and an index beside a model file shall be errors that say what to change. Where no model is found, the error shall name up to three projects found at most three directories below (skipping what `.gitignore` excludes, hidden directories, `target` and `node_modules`) with the `tyr -C PATH` and `tyr init --index PATH` commands.

```xml tyr
<tyr-field name="key">SW-MODEL-17</tyr-field>
<tyr-link type="refines" target="bc10976c-f952-454c-8207-4740ee699972"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9" type="sw-req" status="implemented">
```

### Autolinks in the model

The model's `autolinks:` shall hold rules, each with a unique `name`, a regular expression `match` and a `url`, optionally a `text`, in which `$1`, `${1}`, `$name`, `${name}` and `$0` stand for the match's groups and `$$` for a dollar. The url shall start, written out, with `http://` or `https://` and a host, before any group; its written parts shall hold no blank, control character, quote, bracket, angle bracket, backtick or backslash, and the text no line break. A rule whose expression does not compile, matches empty text, or whose url or text names a group the expression lacks (`$1a` names the group `1a`: `${1}a` is the group then `a`) shall be a model error that says what to change, as shall a name given twice. A field of type `markdown` or `text` and an item type shall take an `autolinks:` list of rule names: absent, every rule applies to the item's text and to `markdown` fields and none to `text` fields; a list applies exactly those rules, its order deciding between rules that match at the same place; `[]` none. A name that is no rule, a name listed twice, and a list on a field of any other type (one line: shown in rows and tables) shall be model errors. `tyr model` shall list the rules and each field's and type's list, its JSON giving `autolinks` only when set, and the starter model shall show a rule as a comment.

```xml tyr
<tyr-field name="key">SW-MODEL-18</tyr-field>
<tyr-link type="refines" target="55d703e7-576b-433a-b522-3a2cb8230092"/>
</tyr-item>
```

```xml tyr
<tyr-item id="72be5814-008c-410d-bce5-68c6f35706cb" type="sw-req" status="implemented">
```

### Names and fixed values in plain words

Reading views shall show a field's name, and the value of an enum or bool field, decoded from `snake_case`, `kebab-case`, `camelCase`, `PascalCase` and `SCREAMING_CASE` into words in the style the model's `display:` gives: `sentence` ("Latency ms"), `title` ("Latency Ms"), `lower` ("latency ms") or `off` (as written); names by `display.names` (default `sentence`), values by `display.values` (default `off`) unless the value's field type gives its own `display:`. Text holding a space or another character, one all-caps word, digits alone, only separators and names starting with `tyr-` shall be left as written. Digits shall stay with their word; in input holding lower-case letters an all-caps word of two letters or more shall keep its case; a single letter after the first word shall be upper case except in `lower`; a word in `display.words` (or the built-in `ID` and `URL`), matched in any case, shall take that spelling. A field's `label:` shall give its name's text, a field type's `labels:` the text of some of its values. Files, JSON, MCP results, queries and what `tyr set` takes shall keep names and values as written. The model shall refuse an unknown style, a word that is not one word of letters and digits, `display` or `labels` on a type without fixed values, a label for no value, one word given twice in different case, and two values of a type or two fields of an item type that read the same, naming the fix; a model that sets neither `display.names` nor `display.words` nor a label among them shall instead show such fields' names as written. `tyr model` shall say the settings in text and JSON.

```xml tyr
<tyr-field name="key">SW-MODEL-19</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aa2b1098-5df3-4228-b41f-551d53f8c603" type="sw-req"
  status="implemented"
  uses="U2, U7">
```

### Definitions taken from another project

A model shall take field types, event sources and event types from a project it lists under `externals`: those its `uses:` names (`field_types`, `event_sources`, `events`) as they are, and an entry of its kind with `from: PROJECT` (item types: SW-MODEL-27; link types: SW-MODEL-28), which for an event type may add `out_of_scope` rules, put before the source's so that its own reason is shown where both hold, and for an event source its own `expect_each` in place of the source's (SW-EVT-16), and otherwise gives only its name. Each time the model is read, tyr shall read the source's model file (once per load, also when the source is loaded as an external then), follow a definition the source takes in turn to the project that defines it, bring the field types a taken definition uses with it, and write the item types and links a taken event type names as this project's own where it takes them too (SW-MODEL-29), else as the defining project's (`PROJECT:TYPE`), and those the definition writes as this project's without a prefix. Where a value does not fit a field type taken so, `check` and `events` shall name the project that defines the type, whose copy here may be older than the value. The model shall refuse, in one message: a project not among its externals, a definition the source lacks (naming those it has), a taken event type whose item types and links are of a project it does not list or whose event sources it does not have, and a taken event source whose default event it does not have, a name defined here and taken, a name taken twice with different definitions, one named both in `uses:` and with `from:`, and keys a `from:` entry may not give.

```xml tyr
<tyr-field name="key">SW-MODEL-20</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b" type="sw-req" status="implemented" uses="U2">
```

### Projects that take from each other

Projects shall be able to list each other as externals and take definitions from each other: to take a definition, tyr shall read only the models along that definition's way, not the other projects' items or externals. A definition whose way leads back to itself shall be refused, naming each project on the way, and so shall one project found at two directories along the ways, naming both and the command that makes them one: `tyr -C DIR projects add --local ID FIRST`, DIR the directory of the project that names the second one (with `--force` for an entry of a `tyr-projects.yml` there).

```xml tyr
<tyr-field name="key">SW-MODEL-21</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9" type="sw-req" status="implemented" uses="U2">
```

### A project to take from that cannot be found

When a project the model takes definitions from cannot be found or read, the model shall not be read: the error (kind `unavailable`, not an invalid model) shall say first that the project needs that one and that tyr cannot find it, or what is wrong with the place given for it; then what to do: `tyr projects add ID PATH`, which shall work in that state, and `--project-path ID=PATH` for one run; then which model takes what from it, and where tyr looked (the run's locations, the `tyr-projects.yml` files, the model's path, the user's registry). Where a location is there but wrong, the command shall name what comes before it, for a `path:` of the model `tyr -C DIR projects add --local ID PATH`, DIR the directory of the project whose model gives it (with `--force` for an entry of a `tyr-projects.yml` there), and for a location of the run `--project-path ID=PATH`; where the file that gives the locations or the model there does not parse, the error shall say to repair that instead. Of several such projects, the error shall name the first five, each with what is wrong, count the rest, say once what is to be repaired, and give the command of the first whose place is wanted. What only follows from the missing project (a field, an event type or an event source of a type taken from it, and what names one of these) shall not be reported as a fault too; every other fault of the model shall be reported after it, and the error is then of kind `model`. An external the model takes nothing from shall stay unavailable as before, never an error.

```xml tyr
<tyr-field name="key">SW-MODEL-22</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2b24334e-5292-435f-bc1c-038830948c1d" type="sw-req" status="implemented">
```

### Taken definitions of an old version

Where tyr reads the model of an old version (`diff`, `log`, `report --base`, `--head` of `report` and `events`), it shall read each project the model takes definitions from at that commit when the project is in the same repository, at the `version` the old model names of it when it is in another one (SW-PROJ-14), and as it is now otherwise, saying so. `diff` (also of one commit, `-c`) and `report --base` shall list the changes of the taken definitions between the two versions, also when the model file did not change, each naming the project that defines it, without what this model adds to it; where a version's model does not load, they shall say so instead of comparing them.

```xml tyr
<tyr-field name="key">SW-MODEL-23</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="830654e5-01c7-44c0-a363-bee8c1f79da4" type="sw-req" status="implemented">
```

### Where each definition comes from

`tyr model` shall show, for each external, what the model takes from it, and for each taken item type, link rule, event source and event type every external it comes through, in text and JSON (`externals[].takes`, `taken_from`): a definition two externals take from one project is shown with both. Of a taken item type it shall mark the fields added here and the key whose type is given here (`added_here`, `type_here`), and below the links and in `externals[].left_out` name the rules and start types of taken link types that were left out. The Model perspective of the terminal UI and of the web UI shall show the same.

```xml tyr
<tyr-field name="key">SW-MODEL-24</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="da004f26-8e79-4f08-9f36-f7b06b2ecd08" type="sw-req" status="implemented">
```

### Taken definitions in the log

For the whole project with every part compared, `tyr log` shall list each commit that changed a definition the model takes from another project, with the changes as `diff` lists them: a commit of this project's repository compared as that commit and the one before it had both models; a commit of the other project's own repository, marked with that project, by what this model takes now. A change in the other project's model that changes no taken definition shall not be listed. That a source is read as it is now shall be said once per answer, with a commit or uncommitted change of this model it is about; that a commit's model does not load, so that what it takes is not compared there, once per answer for each repository, and the log shall go on. A project that takes nothing shall read no other project's model for its log.

```xml tyr
<tyr-field name="key">SW-MODEL-26</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6b46c0ce-eacf-441a-bfe6-7d6df74043f7" type="sw-req" status="implemented" uses="U2">
```

### Item types taken from another project

A model shall take an item type from a project it lists under `externals`, by `uses:` (`items`) or by an entry with `from: PROJECT`: its fields with their field types, title source, wording rules, `selection` and `test_function`, and never its `files`, `paths`, `template` and `autolinks`, nor those of its fields, which say where a project's items are and what its own model names. An entry with `from:` shall give those as its own, may add fields with new names, may give the type of the item type's key field (the field `key`, else the first unique field somebody types), whose replaced field type then does not come along and whose new one shall be one a key can have, and shall be refused where it says anything else, with what to give instead. An error of the model about a taken definition shall name the project it is taken from.

```xml tyr
<tyr-field name="key">SW-MODEL-27</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38" type="sw-req" status="implemented" uses="U3">
```

### Link types taken from another project

A model shall take every rule of a link type named under an external's `uses:` (`links`), with its direction, `review` and required links. In a taken rule an item type the model takes too, by the project that defines it and not by its name alone, shall read as this project's own; another one shall be left out where links start at it and be the other project's (`PROJECT:TYPE`) as a target, and a target the rule writes with its project shall stay that project's. That this project's items have the link (`require_outgoing`) shall be asked for, once, also where the target is another project's; that another project's items have it (`require_incoming`) shall not, and `tyr events` shall read those items as excepted. Rules written here under the same name shall add to the taken ones. The model shall refuse, naming what to add or change: a taken link type none of whose rules starts at an item type of this project, a link type that meets a required link (`any_of`) or that an exception's query asks for (`linked_from`, `links_to`) and that the model does not take, also where it has one of its own of that name, a rule written here with another direction or `review`, and a rule whose `from` names a project. What of a taken link type is left out shall be shown with the model.

```xml tyr
<tyr-field name="key">SW-MODEL-28</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f5d0cf16-2250-4819-aedc-9acc4185d4ba" type="sw-req" status="implemented" uses="U7">
```

### Taken event types on this project's items

Where a model takes an event type and an item type it targets, by the project that defines the item type, the event type's events shall annotate and judge this project's items of that type, through this project's links; for a target type the model does not take, the other project's items, through that project's links (`PROJECT:LINK`). An event type with targets of both kinds shall be judged through both. The model shall refuse an event type that judges this project's items through a link type it does not take, naming what to take. Taking a target type changes whose items a run is judged on: the targets shall be shown with the model, and the change by `diff` and `report --base`.

```xml tyr
<tyr-field name="key">SW-MODEL-29</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7f5d6db4-29f2-4c76-9086-19e8b0bea757" type="sw-req" status="implemented">
```

### A type that another project has

When the `to` of a link names an item type that this model does not define but the model of a project under `externals` does, the refusal shall name that project and how the type is written (`PROJECT:TYPE`).

```xml tyr
<tyr-field name="key">SW-MODEL-30</tyr-field>
<tyr-link type="refines" target="3ec3b435-c1b2-49ae-9ed8-da56c434db2e"/>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```

```xml tyr
<tyr-item id="217008b4-5411-4dc7-8bd6-ad4f50e3b618" type="sw-req" status="implemented" uses="U2">
```

### Which values mean done

An `enum` field type, under `field_types` or written on a field, may name with `done` the values that mean an item is decided. tyr shall refuse `done` on another type, an empty list, and a value that is not one of the type's or stands twice. A type taken from another project brings its `done`, and an entry that takes it shall give none of its own. `tyr model` shall show the values, and for a field with such a type that is not counted why: it holds several values, or is not a field of items (JSON: `done`, `not_counted`); the Model views of both UIs shall show the same.

```xml tyr
<tyr-field name="key">SW-MODEL-31</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c76a0155-1b82-404f-afb6-ec2ebfb01eea" type="sw-req" status="implemented">
```

### The lines of the model's entries

tyr shall know the line on which each entry of the model file begins, an entry being a file type, field type, item type, link rule, layout, event source, event type, autolink or external project, and that of each field of one, for a front end that leads to a place in the file. An entry shall be told apart by the list it stands in, its name and, among several of one name, its number in the order written. For an error of the model the lines shall be the one the error says, else those of the entry or the field it begins with: of two of one name both, and none for what is about no entry of this file, never a guess. A line shall be counted as `tyr check` and an editor count it, also with CR LF line ends and a byte order mark. The errors shall read as they do without it.

```xml tyr
<tyr-field name="key">SW-MODEL-32</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```

```xml tyr
<tyr-item id="749054ae-e0ca-4f56-9e98-e79fb30aa94f" type="sw-req"
  status="implemented"
  uses="U2, U3">
```

### List known gaps in a file

A project may list the gaps it knows in `tyr-known-gaps.yaml` in its model's directory (`gaps:`), each entry with what is missing (`missing`), why that is accepted (`reason`, one line) and the items that lack it (`items`), each by its full id, or by `PROJECT:ID` for another project's item that a rule here is about. `missing` shall say it in the words of the rule: `incoming` or `outgoing`, the link's name with the rule's other names (`any_of`) joined by `or`, and `from` or `to` with the item types at the other end; or `field` and the name of a required field. An entry shall accept only the gaps of a rule with the same direction, names and types, in any order, and of the items it names; a comment, such as the item's key, shall never be read. So another item, another rule of the same link, a rule whose names or types changed since, and an id that two items share accept nothing.

A file that is not YAML or not UTF-8, cannot be read, holds a key it does not take or a merge conflict, or has an entry without a reason or items, with a short or malformed id, with this project's own id before an item, or with an item listed twice for one gap shall give an error for each mistake, at its line (`invalid-known-gaps`), and none of its gaps shall be accepted. A merge conflict in it shall be told at its first line with its last and what to do, and that shall be tried on the text first: to keep the lines of both sides only when the list then reads and accepts exactly what the two sides accept, each for its reason; to copy the lines from the last `- missing:` above the conflict, which belong to both, below the `=======` when that does; else to keep one side and add what only the other accepts again with `tyr known-gaps --add`, or one side alone when both accept the same gaps for other reasons. Without the file tyr shall do and say what it does without this requirement.

The list shall be about the check of the project it stands in: that of a project definitions are taken from, or of one that is linked to, shall accept nothing here. It shall be read with the model wherever that is: at a revision as the revision has it, again when it appears, changes or goes while a server or the terminal UI runs, and as a file the project reads where a stamp says whether the files differ from the last commit.

```xml tyr
<tyr-field name="key">SW-MODEL-33</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="13140b9d-c4c2-4f8b-ab10-c4906235a050" type="sw-req" status="implemented">
```

### Ask for broken links

A model may ask `tyr check` for links that lead nowhere (SW-CHECK-42) with `broken_links: warn`; any other value shall be refused with the one there is. `tyr model` shall say that it is on and that only Markdown files that hold items are looked at, and say nothing without the key. The model `tyr init` writes shall have it, with a comment that says which files. `tyr report --base` shall name the key taken out as a rule that is weaker.

```xml tyr
<tyr-field name="key">SW-MODEL-34</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="99424988-9c5a-4c92-9ffb-b88473168c9b" type="sw-req" status="implemented" uses="U2">
```

### A merge conflict in the model

A model that cannot be read and holds an unresolved merge conflict (the three marker lines, each at the start of a line) shall be told as that, before anything else that is wrong with it: the file, the lines of the first conflict and how many more there are, to keep one side or what both changed, to delete the marker lines, with the old text where there is one, and to run `tyr check` again. The same shall hold for the `tyr-index.yaml` that names the project, and for the model of a project that definitions are taken from, named by its path. A marker line left of a conflict shall be told by its line. The Model perspective shall lead to the line. It shall be looked for only in a text that was refused, so that a right model costs nothing more to read, and a line that only looks like a marker, such as an indented one in a block of text or a comment, shall change no message.

What the two sides of a model mean together is for the reader: tyr shall not say which to keep.

```xml tyr
<tyr-field name="key">SW-MODEL-35</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3add3c17-a60a-458a-97cf-1b7c86f2fbef" type="sw-req" status="implemented" uses="U2">
```

### Links that leave the selection on purpose

A link rule may say `outside_selection: true`: a link that it allows, into an item of another project that no selection item selects, is meant so, as from an order to a requirement it replaces. It shall hold for that rule alone, by its `from` and `to`, also beside a rule of the same name without it or a taken one. A rule whose `to` names no item type of another project shall be refused with it, but for a taken rule. `tyr model` shall show it in text and JSON, and the Model perspective of both UIs at the link rule. `tyr report --base` shall name it as a rule that is weaker when it is turned on, also by a new rule beside one that allowed such a link without it.

```xml tyr
<tyr-field name="key">SW-MODEL-37</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0c8b0838-a380-405e-8246-924c98c1b538" type="sw-req"
  status="implemented"
  uses="U3, U7">
```

### Exceptions from a required link

`require_incoming` and `require_outgoing` as an object shall take `except`, beside or without `any_of`: a list of the items that do not need the link, each with `items` (a query, as `tyr list --query` takes it, over the items the requirement is about) and a `reason` of one line; its `severity` shall then be `error` (when left out), `warn` or `off`, which YAML may read as false. The model shall refuse an empty `except`, an exception without `items` or a `reason`, a query that does not compile, calls `selected` or treats a field of several values as one, a name in it that is neither a variable of queries nor a field of a type the requirement is about (for `doc`, of documents), and a value compared (`==`, `!=`, `in`) with an enum field that no such type's field has, or with `type` when it is no item type of the model, naming the known ones and the likely one; `severity: off` without `except`; and an object with neither `any_of` nor `except`. Where such a type is another project's, whose fields are not known when the model is read, `tyr check` shall report the mistake as an error once that project is loaded (`invalid-query`, at the model file). It shall report so, and not refuse the model for it, also a link type that no loaded project the model lists defines or uses (a warning while one that it lists is not available) a value of a kind that the field never holds, and a function that answers yes or no used as a list, a number or an item (SW-LIST-16). An exception with one of these mistakes shall except nothing. A key it compares with that no item of the projects it is about has shall be a warning (`unknown-key`). `tyr model` shall list the exceptions with their reasons under their coverage rule, and those of a requirement that is `off` apart, saying that the link is not required; its JSON shall keep the written form (ADR 0049).

```xml tyr
<tyr-field name="key">SW-MODEL-25</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7c851fbb-b225-46c8-8b36-788000df25c9" type="sw-req" status="implemented" uses="U7">
```

### Fields that stand beside a result

A field of an event source or of an event type may say `with_results: true`: its value stands beside the results (SW-EVT-30). At a field of an item type or of documents it shall be refused, with where it belongs. `tyr model` shall show it in text as `beside results` and in JSON as `with_results`, and so shall the Model perspective of both UIs. Definitions taken from another project keep it. tyr shall not warn of it at a field that says who tested, nor guess which one that is: what its results show, each project decides in its model.

```xml tyr
<tyr-field name="key">SW-MODEL-36</tyr-field>
<tyr-link type="refines" target="8dd9ae27-20f5-49b0-8e63-d6ac2d761d7e"/>
</tyr-item>
```
