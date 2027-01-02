# Software requirements: command line

```xml tyr
<tyr-item id="63192457-75ca-4ffd-9ff7-91138bca2a03" type="sw-req" status="implemented" uses="U5">
```

### JSON output

Every read command shall print JSON with `--format json`.

```xml tyr
<tyr-field name="key">SW-CLI-1</tyr-field>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9eb86eac-40df-4597-9106-bfd00a214602" type="sw-req" status="implemented">
```

### Tab completion

`tyr completions SHELL` shall enable completion for bash, zsh, fish, PowerShell and elvish, with item types, link types allowed from the given item, field names and values, and item keys and ids taken from the current project.

```xml tyr
<tyr-field name="key">SW-CLI-2</tyr-field>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ee4189ca-9c06-4259-a743-3780a580ef75" type="sw-req" status="implemented">
```

### Paths and query on the command line

`tyr list`, `tyr info`, `tyr coverage`, `tyr check`, `tyr show` and `tyr tui` shall take PATH arguments relative to the current directory, so that `tyr list .` lists the items below it, or absolute; without PATH they shall cover the whole project. With `-C DIR` a relative PATH shall be taken relative to DIR and, when it is not there, relative to the directory tyr was started in; a PATH in neither shall fail with a message naming both, and a new file (`create TYPE FILE`) shall go under the first of the two where its folder exists inside the project, else under DIR. An `ITEM|PATH` argument that is neither an item nor an existing path, but reads like a path (with a separator, starting with `.` or `~`, or with the extension of a file type the model reads), shall fail with a message saying that no such file or directory exists and no item matches it. `tyr list` and `tyr tui` shall take the CEL query with `-q`/`--query`, never as a positional argument. A positional argument that does not exist but looks like a query shall fail with a message that shows the same query with `-q`, for a command that takes none the command that does (`tyr diff -q` for `log` and `impact`, else `tyr list -q`). With a scope, text output shall say what it covers (`Scope …`, `ok: … in reqs/sw/`, `No items in …`).

```xml tyr
<tyr-field name="key">SW-CLI-3</tyr-field>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b9a83248-5b50-412d-a7bf-33bd136f1219" type="sw-req" status="implemented">
```

### User configuration and editor

tyr shall read the user's settings from `tyr-config.yml` (a missing file means defaults; an invalid one is an error naming the file). Its `editor.command`, a string split into words with quotes or a list of words and never run through a shell, shall be the editor, with `{file}`, `{line}` and `{column}` replaced; without `{file}` the file shall be appended, with the line for editors tyr knows (vi, vim, nvim, nano, emacs, VS Code, Helix, Sublime, Zed, Notepad++ and others). Without the setting, `$VISUAL`, then `$EDITOR`, then vi (notepad on Windows) shall be used. `tyr config` shall show the file's place, whether it exists, the editor with its source and how often the long-running UIs walk the tree (`watch.walk_every`, 15 s unless set); `tyr config --init` shall write a commented file, refusing to overwrite one.

```xml tyr
<tyr-field name="key">SW-CLI-4</tyr-field>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
</tyr-item>
```

```xml tyr
<tyr-item id="25751a1c-737f-4248-8754-db20be3db25a" type="sw-req" status="implemented">
```

### Open an item in the editor

`tyr edit ITEM`, `tyr create --edit` and `e` in the TUI shall open the item's file in the configured editor at the line and column where the item starts, wait for the editor, and then report the file's problems (CLI) or rescan (TUI). `tyr edit` shall exit with 1 when the file has an error then.

```xml tyr
<tyr-field name="key">SW-CLI-5</tyr-field>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5c3aadd9-aad5-4c05-aad1-af070bae8d4b" type="sw-req" status="implemented">
```

### Never hold the write lock while waiting for you

A command that writes shall read standard input (`--text -`, `--from -`, `NAME=@-`) before it takes the project's write lock, and `tyr create --edit` shall release the lock before it opens the editor, so that a writer waiting for a person never holds up another. A command waiting for the lock shall say whom it waits for on standard error, and give up after 60 s.

```xml tyr
<tyr-field name="key">SW-CLI-18</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```


```xml tyr
<tyr-item id="1b9ae097-34d2-4877-a5f7-e55332b79d7d" type="sw-req" status="implemented">
```

### Open a diff or a log in the TUI

`tyr diff ITEM --tui` shall open the terminal UI in its Log perspective on that item, with the versions given selected in the log (a base the log does not list kept as the old version) and the parts, fields and whitespace setting given, side by side unless `--style unified` asks for the inline layout or `--style words` for the inline layout compared by words; without versions, the uncommitted changes, else the last commit that changed it. With paths or no argument it shall open the Log perspective on all items there, with the versions given. `tyr log --tui` shall open the same perspective on the item or paths with the newest row selected, reading older commits as the user moves past the last; it shall refuse `--patch` and `--limit`, and `--only` and `--field` shall set what the diff shows without leaving out commits. What cannot be compared (no version control, an unknown revision or item) shall be reported as an error before the terminal UI starts, and a build without the terminal UI shall refuse the flag.

```xml tyr
<tyr-field name="key">SW-CLI-6</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae6375b9-1cab-4457-adfe-bed416432fce" type="sw-req" status="implemented">
```

### Start the TUI on an item

`tyr tui ITEM` and `tyr show ITEM --tui` shall open the terminal UI with that item focused: shown with its fields, text and upstream and downstream items, and selected in the tree. For `tyr tui`, one argument that is not an existing path and has no glob character shall be taken as the item, as for `tyr log`; other arguments are paths that limit the tree. `--id ITEM` shall name the item together with paths, and shall be refused together with an item argument. The item may belong to an external project. The item the TUI was started on shall stay focused when paths limit the tree, with a note when it lies outside them. A reference that names no item shall be reported as an error before the terminal UI starts, `--tui` shall be refused together with `--format`, and a build without the terminal UI shall refuse both commands.

```xml tyr
<tyr-field name="key">SW-CLI-7</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b7492f43-1ad8-46f5-b5c5-60bacd2ca573" type="sw-req" status="implemented">
```

### Open a command's view in the TUI

`--tui` on `list`, `trace`, `check`, `coverage`, `review` and `impact` shall open the terminal UI in the view that shows what the command shows, with its arguments applied. `tyr list --tui` shall show the tree filtered by one query made of the query, `--type`, `--field` and `--linked-to`, finding the items `tyr list` finds, the paths limiting the tree and `--obsolete` showing obsolete items; a value of a url field, which a query cannot compare, shall be refused. `tyr trace ITEM --tui` shall focus the item with the tree by trace, and `--up` or `--down` shall select that list. `tyr check --tui` shall open the Check perspective with the paths, `--strict`, `--require-externals` and `--unscanned`; `tyr coverage --tui` shall open it showing the coverage of each rule, with the paths, `--rule` and `--type`. `tyr review --tui` and `tyr review --list ITEM|PATH --tui` shall open the Review perspective, an item focused and paths limiting the tree. `tyr impact --tui` shall open the Impact perspective compared with `--base`, the paths limiting the tree. Arguments the view cannot honour shall be refused, naming the argument: `--select`, `--count`, `--group-by`, `--full`, `--limit`, `--offset`, `--search`, `--sort` and `--project` of `list`, `--depth` and `--link` of `trace`, `--fix` (with the hint to fix first and then open) and `--errors` of `check`, `--strict` of `coverage`, `--summary` and `--stamp` of both, `--link`, `--to`, `--query`, `--group`, `--expected`, `--all`, `--limit`, `--no-reviewed-version`, `--stamp`, `--strict` and items without `--list` of `review` (that form marks links reviewed), and `--head` of `impact`. What the view cannot show (no version control, an unknown revision, rule, item type or item, no reviewed link type) shall be an error before the terminal UI starts; `--tui` shall be refused with `--format`, `--readonly` and `--no-mouse` shall work as for `tyr tui` and be refused without `--tui` by a command that writes, and a build without the terminal UI shall refuse the flag.

```xml tyr
<tyr-field name="key">SW-CLI-15</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f07d5a75-15d9-4744-bfb8-86a2c3bcac42" type="sw-req" status="implemented">
```

### Logo above the help

`tyr` without a command, `tyr --help` and `tyr -h` shall show a three-line logo above the help: Tyr's rune drawn as two arms meeting the top of a stem, with the name `tyr`, the version and the words Type Your Requirements beside it. The logo shall be drawn with line-drawing characters when the locale's character set is UTF-8 and in ASCII otherwise, and shall be coloured as other output is: not when the output is not a terminal, nor with `NO_COLOR` or `--color never`, and always with `--color always`. The help of a subcommand, `--version` and error messages shall not show it.

```xml tyr
<tyr-field name="key">SW-CLI-8</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2b561d14-1045-41c3-aadb-3d9b2f11f3ee" type="sw-req" status="implemented">
```

### Top-level help

`tyr --help`, `tyr -h` and `tyr` without a command shall list the commands under headings in the order of a working day: start, find and read, check, change, history (naming the version control it needs), project (info, coverage, projects), and commands for other tools. Each command shall have a one-line summary of at most 60 characters that starts with a verb, its details being left to the command's own help. The help shall end with examples that can be run in the brake example and say where more help is. `tyr` without a command shall print the short help on standard output and succeed. The list of commands in the user guide (`docs/guide/commands.md`) shall follow the same headings and order.

```xml tyr
<tyr-field name="key">SW-CLI-9</tyr-field>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```

```xml tyr
<tyr-item id="851253dd-d6a6-413a-9a1a-32f72f81719b" type="sw-req" status="implemented">
```

### Read an item's text

`tyr show` shall show an item's text rendered as the TUI's Markdown view does (headings, emphasis, lists, quotes, aligned tables, rules), wrapped to the terminal's width, with links and link fields shown by their label or title, underlined and clickable where the terminal supports it, and shall say that the text is rendered and how to see it as written. When the output is not a terminal, or with `--plain`, it shall show the text exactly as written; `--rendered` shall render it also when the output is piped. Colours follow the usual rules, and JSON output is unchanged. A build without the terminal UI shall show the text as written and refuse `--rendered`.

```xml tyr
<tyr-field name="key">SW-CLI-10</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="344b4723-eb7f-4fd5-9c60-fe31cca90fde" type="sw-req" status="implemented">
```

### Show several items

`tyr show` shall take several item references and show every item they name, in the order given and each once, each headed by a rule across the width that names it (key or short id, type, title, and the project of an item of another project), the same kind of rule that heads a commit in `tyr log -p`. Every reference shall be resolved before anything is shown, and one that names no item shall be an error that says which. An argument that is an existing file or directory, or a glob, shall stand for the items written there, in file order and then the order in the file, as if each were given in its place; a path without items shall be an error. One item reference shall be shown as before, without a rule. With `--format json`, several items, or any path, shall give an object holding them under `items`, so that the shape depends on the arguments and not on what a file holds. `--tui` shall take one item.

```xml tyr
<tyr-field name="key">SW-CLI-11</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c02937bc-f108-4993-a7a5-8402d8a3459d" type="sw-req" status="implemented">
```

### Show items by their layout

`tyr show --use-layout` shall show each item as the TUI's document view does, by the layout of the file it is in, also for an item given by id or key: the bar in its margin, the layout's left values in the margin (else the short id, unless the layout places the id elsewhere), its right values at the right edge of the first line, its before and after values as `name value` lines, and its text plain or rendered as `tyr show` shows text. It shall show no link, no field the layout does not name, and no text outside items; a line naming the file and its layout, with where the layout comes from, shall head each file's items. With `--format json` it shall give, for each item, its summary, the layout, the left and right values, the before and after values by name, and the text. `--use-layout` shall not combine with `--tui`.

```xml tyr
<tyr-field name="key">SW-CLI-12</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c90344fb-5997-41fd-ba31-ede180a5dc95" type="sw-req" status="implemented">
```

### List and read documents

`tyr doc [PATH]` shall list the files with items under PATH (a directory or a pattern; without PATH the whole project), recursively, in path order, each with its project-relative path and its number of items, the counts in one column and naming how many are obsolete, followed by the totals (`8 items in 5 documents`). With `--tree` it shall show the same files as a tree of their directories, below a row naming the scope. `tyr doc FILE` shall show the items of that file as `tyr show FILE --use-layout` does, followed in text by a line naming `tyr doc FILE --outline` for its headings and prose; `--tree` shall be refused for a file. `--containing ITEM` (repeatable, instead of PATH) shall list the documents holding those items, each once, in path order, a document of an external project marked with its project. With `--format json` the list shall give the scope, each file with its counts (and the project of an external one), and the total; a file shall give what `tyr show --use-layout` gives. `tyr doc FILE` of a Markdown file without items shall show its path and its prose without line numbers: rendered on a terminal or with `--rendered`, as `tyr show` renders an item's text (keys and autolinks as links, front matter as written and dimmed, an image as `[image: ALT]`), and as written with `--plain` and when piped; a file without items that is not Markdown shall be refused, saying that only a Markdown file's text is shown and, for an extension commonly Markdown's that the model does not read as Markdown, how to add it.

```xml tyr
<tyr-field name="key">SW-CLI-13</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2a01040d-e22d-40b0-8840-cda5175e8f33" type="sw-req" status="implemented" uses="U4">
```

### Review links

`tyr review ITEM|PATH…` shall mark the links of reviewed types (`review: true`) written in the items named, or in the items of the files and directories given, as reviewed by writing their targets' current fingerprints, and print one line per link it changed (`reviewed: …`) or `nothing to review`. When the items are named themselves, without `--to`, and none of their own links waits but links of this project to them do, it shall say so in place of the latter, with how many are suspect and unreviewed and the command that lists them (`to_these` in JSON; the TUI in its actions menu). When the links of an item cannot be marked after those of another item were, or the files written cannot be read after, every file written shall be put back as it was, byte for byte, and the error say that nothing was changed. `--link TYPE` and `--to ITEM` shall narrow the links; a `--link` type that is not reviewed shall be an error naming the reviewed types. `--query CEL` (`query`) shall narrow them to the links written in items the query finds, as `tyr list` finds them, and leave out those other projects write. `--group ID` marks a group of the list (SW-CLI-27); `--all` lists the reviewed links too (SW-CLI-29). `--limit N` (`limit`) shall shorten a list to N links, those in no group first, then those of other projects, with the groups whole and the counts and `--strict` those of all links (`count` in JSON); it shall be refused where links are marked. `--expected HASH` (`expected`), the hash of the `--to` item as `show` gave it, shall confirm only what was read: when that item, also one of another project, no longer has it, the review shall fail with a conflict, writing nothing; it shall be refused without `--to`, for more than one item and with `--list`. What a UI read of the link's own item, its fingerprint (`expected_item`, in no schema), shall be compared likewise, so that a review holds for both texts the person had in view. `--list` shall list the suspect and unreviewed links (without arguments, of the whole project) and change nothing (with `--strict`, on the command line only, exiting with status 1 when any link is listed, to review or under `not reviewed:`, the links other projects write to items here not counted; refused without `--list` when ITEM|PATH is given), and `tyr review` without arguments shall do the same and add a hint with the commands that confirm one link and all of an item's, after reading both items; so shall the `review` operation without `items` (MCP `tyr_review {}`). With version control, a listed suspect link shall name the commit of the version its target was reviewed against (`reviewed against COMMIT`), found as SW-VCS-14 says, and the listing shall end with one hint with the `tyr diff TARGET --base COMMIT` that shows what changed since, for several targets or versions as a pattern with one example; when the version is not found in the history (reviewed before it was committed, say), for a target in another project and without version control, there shall be neither. `--no-reviewed-version` (`reviewed_version: false`) shall list the links without those versions and hints, reading no history (`history` is still given); `tyr review --list ITEM --to TARGET --link TYPE` then gives one link's. A link that would need review but whose target is obsolete, or that the model does not allow, shall be left unchanged and listed under `not reviewed:` after the links to review, with the reason and the `tyr unlink ITEM TYPE TARGET` command, and counted in the last line (`; N not reviewed`) (`skipped` in JSON, with `reason`), also with `--list`. A link whose target's file holds an unresolved merge conflict shall not be marked, since the fingerprint would be of a text with both sides in it: an item named shall be refused with a conflict naming the file and line, writing nothing, and for a file or a directory the link shall be left under `not reviewed:` (`conflict` in JSON) with that reason and no `tyr unlink`, the others being reviewed; `show`, `trace` and the TUI shall not mark it `(suspect)` or `(unreviewed)`. In a model without a reviewed link type nothing can wait for review: `--list` (and `tyr review` without arguments) shall list nothing but the links other projects write to items here, saying that no link type is reviewed and how to turn review on (`note` in JSON), so that `--strict` passes; marking links reviewed, and `--link`, shall be refused, saying how to turn review on. While the copy of another project differs from the version the model names (SW-PROJ-14), a listed link to an item of it shall say to get that version first (`first` in JSON), stand in no group and, under `not reviewed:`, come with no command, and the hint after `tyr review` alone be left out when no other link is listed; Review in both UIs shall ask to get that version in place of whether the link holds. An item of an external project, and a read-only workspace, shall be refused. With `--format json` it shall give the links reviewed, or listed, with their item, type, target, project and state: for a listed link `suspect` or `unreviewed`, for a link marked `reviewed` with the state it had before as `was`, for a listed suspect link that commit as `reviewed_version`, and for a listed link `history`: whether its target's history can be read (its project has version control, or is in the repository of this project's), false for a target of another project that sets no `vcs:` and is in no such repository. The MCP server shall offer the operation only in read-write mode. `tyr show` and `tyr trace` shall mark such a link `(suspect)` in the warning colour or `(unreviewed)` dimmed after the linked item, and give its state as `review` in JSON.

```xml tyr
<tyr-field name="key">SW-CLI-14</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c2398fe2-e79f-4a4f-8b51-97559096e8b9" type="sw-req" status="implemented" uses="U4">
```

### Links with the same small change

With version control, the links `tyr review` lists shall be grouped where the only change of their targets since the review is the same small one, so that a change made to many items at once is read once. For each suspect link whose reviewed version is found (SW-VCS-14), the target as it was, read by the model of then, shall be compared with the target as it is. Small shall be only: a value of an enum field, of a field with several values one of them; the name of a field, its value the same; the name of an item type; the key; the level of the headings, all moved by as many levels, their words the same; the line breaks inside paragraphs and the indentation of their first line. A name of the model shall count as renamed only when, among the names beside it (the types, a type's fields, a field's values), the old one alone went since the version reviewed and the new one alone came, and no commit's model had both, or had the new one beside another that came and went, also where the field or type around them had another name, in a model file since moved away, and in one that does not load but holds both words; in a history that is cut off (a shallow clone) none shall count as renamed: the same new value given to many items, where both values were there to choose from, is a decision about each. A changed key shall not be small when the old key names another item now. Any other change of what the fingerprint counts, alone or beside a small one, shall leave the link to be judged alone: a word or number of the text, a value that is not renamed, a value added or removed, a field with two values changed, a list, table, quote, code or tag laid out otherwise, a line that a break makes into one of these or that reads like a list, a hard break, any layout of a text with HTML in it, a reference to another item. So shall a link never reviewed, one whose reviewed version is not found or whose model of then cannot be read, a definition taken from a project outside the repository, a target in a file with an open merge conflict, and a link whose item or target has no id of its own. Nor shall tyr trust its own comparison: a link shall be grouped only when the target as it is, with the changes taken back, has the fingerprint the link records by the model that gives it, and the target as it was, with the changes made, has the fingerprint it has now. Links shall be in the same group exactly when the changes of their targets are the same (for a key: that it changed), wherever the targets are. Each group shall be listed before the other links, the largest first, with its change in words (`priority: high → essential`; `only line breaks`), the number of links and of items, every target by name (with the old keys it was reviewed under when that changed) whatever `--limit` says, and the command that confirms it; the last line shall say how many links are in groups and how many are to be judged one by one. Each listed suspect link shall say what of its target changed: the type, the text, the fields (`(suspect: grade, text)`). In JSON: `groups` with `group`, `changes`, `words`, `links`, `targets` and `command`, and for a link `changed` and `group`. With `--no-reviewed-version` there shall be neither. `tyr check` shall still warn of each link.

```xml tyr
<tyr-field name="key">SW-CLI-26</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f3121fe9-397d-4af3-8e22-e4cafc56f723" type="sw-req" status="implemented" uses="U4">
```

### Confirm a group of links

`tyr review --group ID` (`group`) shall mark the links of one group of the list reviewed, and only what was listed: the id shall be calculated from all the group holds (each link's item, type, target, recorded fingerprint and the target's fingerprint now, a key's old name, the change), nothing being stored. The groups shall be worked out again under the write lock, and a group shall be marked only when one has exactly this id and the files of its targets and links still hold what it was worked out from; when a target changed in what a fingerprint counts, or a link was added, removed or reviewed since, the command shall fail with a conflict that says so and names the command that lists again, writing nothing. A change that does not count, such as a status, shall not hinder it. The links shall be marked all or none. A list narrowed by ITEM|PATH, `--link`, `--to` or `--query` shall have groups of its own, and the command it prints shall repeat what narrowed it, and the `--project` it was listed with. `--group` with `--list`, `--expected`, `--limit`, `--stamp` or `--no-reviewed-version`, and an id of another form, shall be refused, and so shall a read-only workspace. It shall print one line with the number of links and items and the change (`reviewed 450 links to 150 items: priority: high → essential, nothing else`). Links that other projects write to the items of this one shall be in the groups of those projects, and confirmed there.

```xml tyr
<tyr-field name="key">SW-CLI-27</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f40dffaf-c18f-4021-aaa4-b57feb12c263" type="sw-req" status="implemented">
```

### Reviewed versions kept while a front end runs

A front end that runs on (the TUI, `tyr webui`, `tyr mcp --port`) shall keep what it found of the version a link was reviewed against and of what changed since, and use it again when the links are listed anew, so that marking one link of thousands does not read the history of the others again. It shall find it out again whenever the answer can differ: after a commit, when a shallow clone's history begins elsewhere, for another model, and for a link whose recorded fingerprint, target or target's file is another; whether an old key names another item now shall be looked at each time.

```xml tyr
<tyr-field name="key">SW-CLI-28</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c0092e11-3088-47d4-8f2b-bc1191d8991b" type="sw-req" status="implemented" uses="U4">
```

### The commit that recorded a review

`tyr review --list --all` (`all`) shall list, after the links to review, those whose review is current, each with the commit that recorded it (`recorded in commit 9aef1fec of 2026-12-20, one of 30 links`; `reviewed_in` in JSON, the links in `current`). It shall change no count of the links to review, no exit status and nothing `--strict` says; `--limit` shall shorten the reviewed links as well (`current_count`), `--no-reviewed-version` shall leave the commits out and read no history, and `--all` shall be refused where links are marked.

A review is the fingerprint an item's link records of one target. The commit that recorded it is the one after which the item has it and before which it has not, in whatever file, on every line of history the review came by, the newest where it was removed and recorded again. So a file renamed, an item moved to another file, a line written otherwise, a link type renamed, a fingerprint rewritten in the present form and a merge shall never be named, nor another link's review with the same fingerprint. It shall be called what the history says: the commit that recorded the review and its date, not when it was judged nor by whom. It shall not name the commit's author, neither in the text nor in JSON: who committed is not who judged. It shall say how many reviews the commit recorded together, the day it was committed when that is not the day it was written (rebased or amended since), that the item came with the commit, as a copied or imported one does, and the project whose repository it is in when that is another one.

Where the item the link is written in is not any more as that commit left it, in what counts in a review (type, text, fields that count), it shall say so with the parts (`; SW-7 changed since (text, rationale)`; `changed_since` in JSON), compared with the item as it is when asked, also in a front end that runs on and where no commit was made since. A change of a field marked `suspect: false`, of a derived field, of the item's links or reviews and of its place shall not be told, nor another way to name the same item in a reference, or a type or a field that the model has under another name now, its value the same. Keys in references shall be read as they are now: one that nothing has any more shall not be told, since what it named is not known. Where the commit is not known, nothing shall be said of it.

Where the commit is not known, the reason shall stand in its place and no commit: the review is not in the last commit yet, there is no version control, the clone's history begins with it (a shallow clone), the item came from a file that is not read, one outside the project's folder among them (as when that folder was renamed), the version before has the item in a tag that cannot be read, git holds another text for its file, the item has no id of its own, or the history cannot be read whole (a partial clone away from its server), which shall fail neither the list nor a report. How many reviews a commit recorded shall be left out when it also wrote fingerprints of an earlier tyr anew. The history of a project shall be read once for all its links, however many, and a front end that runs on shall keep what it found (SW-CLI-28).

```xml tyr
<tyr-field name="key">SW-CLI-29</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="50d3fd8a-c16d-4d20-bf2b-b84837ca209b" type="sw-req" status="implemented">
```

### What a review confirmed

With version control, `tyr review ITEM…` shall say of each suspect link it marked what was confirmed: the parts of the target that changed since the review before (`(was suspect: text)`; `changed` in JSON) and the command that shows them, `tyr diff TARGET --base COMMIT` (`diff`), which shall work as written, for a target of another project too, and never name another version than the one the link was reviewed against (SW-CLI-14). It shall ask nothing: the links are marked by the one command.

Where that version is not found (a review of an uncommitted text, a shallow clone, no version control), the answer shall say `(was suspect)` alone, and a history that cannot be read shall stop no review. The history shall be read for the suspect links of items named, by a fixed number of calls of the version control for each target, and not for the items of a path or a query, for a group, whose list showed the change, for the UIs' own marks, which show it before, or with `--no-reviewed-version`. No commit's author shall be named.

```xml tyr
<tyr-field name="key">SW-CLI-31</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e901bcb1-be1e-4b07-93c9-62fe693cefc2" type="sw-req" status="implemented">
```

### List and accept known gaps

`tyr known-gaps` shall list the gaps the project's list accepts (SW-MODEL-33), by reason with their items, narrowed by items, paths, link names (`--rule`) and required fields (`--field`), and exit with 1 with `--strict` while the list names any of them, also one whose item has no open gap here, so that a release can ask for none.

`tyr known-gaps --add` with a `--reason` shall put today's gaps of the rules and fields named on the list, of the items and paths given or of all, each by its full id with its key as a comment, and tell how many; `--check` shall tell it without writing. It shall refuse without a rule or field, listing the gaps there are, without a reason of one line, for an item without an id or with that of another, and on a list with a mistake in it. A gap already listed shall stay as it is and be counted; the same reason for the same gap shall join its entry; every other byte shall stay. It shall hold the project's write lock.

Accepting a gap is a person's decision: no MCP tool shall offer it, the web UI's server shall refuse it, and no operation that writes items, text or the model shall write the list; only `--add` and `tyr check --fix` (SW-CHECK-40) do (ADR 0065).

```xml tyr
<tyr-field name="key">SW-CLI-30</tyr-field>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c8834e29-f366-454a-916d-da304297b361" type="sw-req" status="implemented">
```

### Documents with their fields in tyr doc

`tyr doc` shall show each document's fields after its counts, and `tyr doc FILE` (the layout view and `--outline`) a line with the document's id, layout and fields above its items; the JSON shall give them as `id`, `layout` and `fields`.

```xml tyr
<tyr-field name="key">SW-CLI-16</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ddc4291b-c8b2-4549-9795-4196bfefebf2" type="sw-req" status="implemented">
```

### Write a project index

`tyr init --index PATH` (`tyr_init` with `index` over MCP, PATH relative to the server's directory) shall write a `tyr-index.yaml` in the current directory that names PATH, a directory below it, and when PATH holds no model shall first write the starter model there as `tyr init` would (with `--id`); its answer shall name both files written (in JSON `path` and `index`, with `opens`), or only the index when PATH had a model. It shall refuse a PATH that is absolute or holds `..`, an existing index unless `--force`, a directory that holds a model, and one inside a project (whose directories the index would open another project from). `tyr init` beside an index shall be refused with the `tyr -C PATH init` hint.

```xml tyr
<tyr-field name="key">SW-CLI-17</tyr-field>
<tyr-link type="refines" target="bc10976c-f952-454c-8207-4740ee699972"/>
</tyr-item>
```

```xml tyr
<tyr-item id="43eab1f9-4683-46d5-a854-d8a373f59ed0" type="sw-req" status="implemented">
```

### Autolinks in tyr show

`tyr show` rendered (`--rendered`, or on a terminal) shall show an item's text with its autolinks and render its `markdown` fields as it renders the text, autolinks included, each a clickable link (OSC 8) when colours are on; a `text` field that names rules shall show their matches as clickable links in its plain text. `--plain`, piped output, `--format json` and MCP results shall give the text and fields as written. A link whose address holds a control character shall be shown as its text alone, never sent to the terminal.

```xml tyr
<tyr-field name="key">SW-CLI-19</tyr-field>
<tyr-link type="refines" target="55d703e7-576b-433a-b522-3a2cb8230092"/>
</tyr-item>
```

```xml tyr
<tyr-item id="275e4621-0bc4-4c94-96b6-2d4a2316acee" type="sw-req" status="implemented">
```

### Pin items from the command line

`tyr pins` shall list the items and documents the user pinned in this project and its external projects, numbered in the user's order, with key, type, title and place as `tyr list` shows them, a pin no longer in the project with the `tyr unpin` command that takes it off, and a count saying the list is the user's, not the project's; `tyr pin ITEM…` shall pin items (id, key, `PROJECT:KEY`, a document's path, or `PROJECT:path` for an external project's document) last or at `--at N`, leaving one already pinned unless `--at` moves it, and `tyr unpin ITEM…` or `--all` shall take them off; each shall answer with what changed and the list, in text and JSON. With `--project`, they shall use the list of the project opened, naming pins relative to the project named and saying whose list it is (`opened` in JSON). They shall change no project file, take no project write lock and work on a read-only project; naming no item shall be refused with a hint.

```xml tyr
<tyr-field name="key">SW-CLI-20</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ed2198e7-9c3e-4020-af1f-b86f96bcbc95" type="sw-req" status="implemented">
```

### Plain words in rendered output

`tyr show` and `tyr doc` (`show --use-layout`), rendered (on a terminal, or with `--rendered`), shall show field names and the fixed values of enum and bool fields as the model's `display:` gives them; with `--plain`, when piped and in JSON they shall show them as written, so that scripts and agents read back what they write.

```xml tyr
<tyr-field name="key">SW-CLI-21</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="77f1ed84-59fe-4617-95ba-c5dcceadd85c" type="sw-req" status="implemented">
```

### Files without items yet

`doc` with `all` (`tyr doc --all`) shall list, with the documents, every other Markdown file the walk finds (hidden and ignored ones left out), each with `items: 0` and, as `item_types`, the item types that may be in it ("no items yet" in text where one may, "no items" where none may), counted apart from the documents. `tyr doc FILE` of any Markdown file of the project without items, an item type's paths allowing it or not, shall show its prose as SW-CLI-13 says, ending with the command that makes an item of its text (`tyr create TYPE FILE --prose TEXT`) where an item type may be, and `tyr doc FILE --tui` shall open it in Document; a file without items that is not Markdown shall still be refused ("no items in"), and a path outside the project as before; a file whose real path (links resolved) lies outside the project shall be refused as not allowed, by every front end that reads a file by name.

```xml tyr
<tyr-field name="key">SW-CLI-22</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c1131a4c-4f89-4ee5-9c49-a23dc41875f0" type="sw-req" status="implemented">
```

### Reports name their source

`check`, `coverage`, `info` and `review` listing (`tyr review --list`) shall, with `stamp` (`--stamp`), carry tyr's version and the commit it was built from (for an official build), the model file read and the SHA-256 of its bytes, and with version control the last commit and whether the files under the project's root differ from it, where a file that is ignored or not added yet counts only when the project reads items in it or it is a file of the model (the model, an ignore file, the model of a directory, the list of known gaps), with the number of files a sparse checkout leaves out (SW-VCS-22), or why it cannot be read, for the project and each external project it rests on: those the model lists and those its definitions come through (SW-PROJ-15); text output shall end with one line `stamp:` saying the same. Without `stamp` nothing shall change, and no stamp shall hold a date, so that the same binary, files and commit give the same stamp. `tyr --version` shall name the build commit, when the binary has one.

```xml tyr
<tyr-field name="key">SW-CLI-23</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="58ff7428-8335-4887-8029-5e37216aa9f4" type="sw-req" status="implemented">
```

### A refusal names the command that answers

When an argument shows what was meant, the refusal shall name the command that answers it: an item given where paths are taken (`tyr list`, `tyr check` and the others name `tyr show ITEM`; `tyr impact`, which follows changes already made, `tyr trace ITEM --down`), and words given to `tyr list` as a path or as its query (`tyr list --search WORDS`). A query with a single `=` shall be refused saying that equality is written `==`, and one with `has` of a bare name (`has(status)`) how a field is asked for (`has(fields.status)`). On the command line, an error of an operation shall name its arguments as the flags of the command that was run (`--before`, not `before`), but for the entries of a `--from` list, which are JSON.

```xml tyr
<tyr-field name="key">SW-CLI-24</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e6e3b038-b497-45a8-baea-6dde80a7ddd8" type="sw-req" status="implemented">
```

### No flag without effect beside a change

A flag that says what `tyr doc` shows (`--all`, `--plain`, `--rendered`, `--containing`) shall be refused beside a change of its prose (`--replace`, `--add`, `--move`, `--from`), and `tyr model --expected` without a change or `--check`, which looks whether the file is the one read. The refusal shall say what the flag goes with and to leave it out, and nothing shall be written.

```xml tyr
<tyr-field name="key">SW-CLI-25</tyr-field>
<tyr-link type="refines" target="aed44a15-5f40-4c70-bbe5-7dda0442dee5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bddbb086-978a-4e8f-9e4b-274d2abc0ee1" type="sw-req" status="implemented">
```

### Listed items by their own definitions

An item of another project that a `<tyr-list>` or its query shows in a document shall be placed by the layout that the list or its document names, where that has rules for a type of its name. Its key, the names of its fields, the texts of their values and, without such rules, its default layout shall be read from the model of its own project, also when the model of the document's project has a type or a field of the same name (ADR 0070). `tyr doc FILE`, `tyr show FILE --use-layout`, `placed` in the JSON of `doc` and the Document perspective of the terminal UI shall agree on it; `placed` and the terminal UI shall read the kinds of its long fields, text or Markdown, from that model too. The terminal UI shall name, in the actions of an item of another project, the fields that project gives it.

```xml tyr
<tyr-field name="key">SW-CLI-32</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d0f7da4-f404-44d2-9a74-94f90d7cd78d" type="sw-req" status="implemented">
```

### Read-only covers all that is started

Nothing that a command started with `--readonly` serves or opens shall change a file of a project, its externals included: not the UI, not an assistant over MCP beside it (`tyr webui --mcp`, `tyr tui --mcp`), whatever the other flags, not the `e` of the terminal UI, which opens the file in an editor. A flag that asks for a write beside it (`--write-externals`, `--mcp-files`, `--files`) shall be refused. Each write shall be refused with the reason, and the UI shall say that it is read-only, and of the MCP endpoint too. What only reads or is the user's own shall run as without the flag: reads, pins, windows and requests to look at places (`tyr point`).

```xml tyr
<tyr-field name="key">SW-CLI-33</tyr-field>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="40883d24-fb3c-4280-aba0-78cd400d3a38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="498ed0cd-a415-4db2-85bc-fe159730a57a" type="sw-req" status="implemented">
```

### A report written to a file

`tyr report --out FILE`, in every mode, shall write to the file what it prints without `--out`, byte for byte on every system, and `tyr self-test --out FILE` its whole report: as Markdown for a name that ends in `.md` or `.markdown`, as JSON for one in `.json` and as HTML for one in `.html` or `.htm`, whatever the case of the letters. An ending that `--format` contradicts, and for a report a name with another ending without `--format`, shall be refused (`invalid-input`). For `tyr self-test` any other path shall be a directory, as before, and refused with `--format html`, as no page is written there. A relative path of `report` shall be taken from the directory of `-C`, else from the one tyr was started in, also with `--project`; a missing folder shall be made.

A file that exists shall be replaced only when it is empty or an earlier report of tyr's, Markdown, HTML or JSON: JSON known by its fields, Markdown and HTML by the SHA-256 of the text, which the command line writes in a comment below the heading or at the page's start, so that one which somebody wrote in stays, and never when it is Markdown or HTML that holds a tag of tyr's. Any other shall be refused (`conflict`) and stay as it is, and so shall a folder, a file that is read-only and what is no ordinary file, a symbolic link being judged by the file it leads to; each before the report is made. The file shall be written whole or not at all: a write that fails shall end with exit status 2, without the verdict, and with the older file as it was. After a write `report` shall print `written: FILE` and the verdict, `self-test` the head of its report and that line, or with `--format json` the whole report, and the exit status shall be the same as without `--out`.

A report shall hold no tag of tyr's that it quotes, neither in Markdown, where a quoting code block is written as `<pre>` and a code span as `<code>`, nor in JSON (`\u003c`): one written into a project shall add no item and no event, and no finding to `tyr check`.

```xml tyr
<tyr-field name="key">SW-CLI-35</tyr-field>
<tyr-link type="refines" target="a5ea1c63-172e-4f89-b8d5-8e2c144a5a67"/>
</tyr-item>
```

```xml tyr
<tyr-item id="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f" type="sw-req" status="implemented">
```

### Commands that a shell reads as they are meant

Every name, path and text in a command that tyr shows (a hint of any front end, the command of a form of the web UI or beside a report) shall reach tyr as it is when the command is pasted into a shell of the computer where the project is, and start nothing else.

On Linux and macOS the shell is a POSIX shell: a name or path in a hint shall stand as it is where that takes it so (`HEAD~1`, `a.md:12`), else in quotes. On Windows the one command shall serve Windows PowerShell 5.1, PowerShell 7 and `cmd.exe` alike: a word as it is where all of them take it so, else in double quotes. What one of them reads in those (the `$` of a variable or of `$(…)`, the first `%` of `%NAME%`, a `\` before a closing quote) shall stand between two quoted parts, after the name of a flag or field with `=`, the first letters and digits, or a first `$`, `%` or `/`. The value of a flag that has no form by itself, such as an empty one, shall stand behind `--flag=` where that gives it one, and the strings of a query in single quotes where that changes nothing. Where no such form holds a word (one with a line break, a double or curly quote, a backtick or `$$`, one with a space that ends in `\`, and what can't stand by itself), no command shall be shown, and nothing to copy offered: a sentence shall say so in its place, why, and what to do instead. No command shown shall hold a shortened name or text, or leave out an item: on Linux and macOS the command of a form of the web UI shall hold a text of several lines whole, with its line breaks, name every item, and do what the form does. The server of the web UI shall tell the browser whether it runs on Windows; what the browser runs on shall not count. Over MCP, where no shell reads them, the words shall stand in quotes as on Linux.

Not covered are, on Linux, a text longer than the system hands to a program (128 kB), which the shell refuses, and on Windows the command for items made of several chosen texts, which names a file to write first, a shell other than these, and `!NAME!` in a `cmd.exe` that was told to expand it.

```xml tyr
<tyr-field name="key">SW-CLI-36</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```
