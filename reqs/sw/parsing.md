# Software requirements: parsing and scanning

```xml tyr
<tyr-item id="8454cb39-8c77-495a-a5b4-a4a71848f773" type="sw-req" status="implemented" uses="U2">
```

### Item syntax

tyr shall read items as `<tyr-item id type ...>` nodes whose other attributes and `<tyr-field>` children are fields and whose `<tyr-link type target>` children are links; the remaining text is the item's data, which gives its title (SW-PARSE-5).

```xml tyr
<tyr-field name="key">SW-PARSE-1</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce1360d8-608b-4da4-aa45-f3ea7863d740" type="sw-req" status="implemented" uses="U2">
```

### Tolerant of other markup

tyr shall recognise its own tags, report any other whose name starts with `tyr-` as `unknown-tag`, read as text, and treat every other `<` (HTML, generics, comparisons) as text. So shall it report one of its own names written with `_` for `-` (`tyr_item`), unless it stands in code (`Vec<tyr_item>`), and one in capitals or mixed letters (`<TYR-ITEM …>`, `</Tyr-Link>`), the names of the tags read in a scanned file alone, followed by a space, `/` or `>`; in such letters and with `_` too, only before an attribute (`<TYR_ITEM type="req">`), since a program may have such a name. None of them shall be read as a tag. The error shall name the tag that was probably meant, or say that a newer tyr may have written it. It shall report only what stands where a tag of tyr's would be read: no example (in a code span within a line, a code fence, a string literal or written `&lt;`), an address or a path (`<tyr-users@example.org>`), and no tag of events files. What tyr itself writes of a text that quotes such a tag (a row of a table, a title, a report) shall not hold one. An edit of an item's or a document's text that would add an unknown tag to the file shall be refused, in the same words; one that is there shall not hinder an edit, and an edit can mend it.

```xml tyr
<tyr-field name="key">SW-PARSE-2</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7f58930a-86e1-466c-9f5f-d1e028bc3c37" type="sw-req" status="implemented" uses="U2">
```

### Structural errors

tyr shall report malformed tags, nested or unterminated items, stray closing tags and links or fields outside an item, with file, line and column, and keep scanning.

```xml tyr
<tyr-field name="key">SW-PARSE-3</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ad0bc157-46fd-45e4-8864-f08fc43fec0e" type="sw-req" status="implemented" uses="U2">
```

### Code in Markdown ignored

Tags inside fenced code blocks and inline code spans shall be ignored, in Markdown files and in source comments, except in Markdown `xml tyr` blocks and code spans that hold a whole-line tag. Of a tag and a code span, the one that starts first shall count: a tag inside a code span is an example, and backticks in the value of a tag are part of the value (SW-PARSE-10). A tag in an HTML comment or in an indented code block, or behind a backslash, shall be read like any other.

```xml tyr
<tyr-field name="key">SW-SYN-1</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7335ed05-2433-4fea-b261-212490165526" type="sw-req" status="implemented" uses="U2">
```

### Items only in comments

In files of comment-based formats, tyr shall read items only from comments, skipping string literals (including raw and template strings, and what these hold; SW-FMT-2) so that comment markers inside them do not start comments and a quote within one does not hide the comments after it. A literal of several lines that nothing closes shall be read by the plain rule of its quote.

```xml tyr
<tyr-field name="key">SW-SYN-2</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9ef9e776-4cc3-4b73-87d0-95c702affe5d" type="sw-req" status="implemented" uses="U2">
```

### Comment markers stripped

Item data read from comments shall have comment markers, continuation stars and common indentation removed.

```xml tyr
<tyr-field name="key">SW-SYN-3</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="46c6c6e5-a7a6-4bed-9492-d14bd6caa245" type="sw-req" status="implemented" uses="U2">
```

### Project scan

tyr shall scan all files below the root whose extension, in any letter case, a scanned file type has, one that an item type lists in its `files` (each of the model where an item type lists none), skipping hidden files, paths listed in `.gitignore` and `.tyrignore`, and directories containing their own model. Symbolic links shall not be followed.

```xml tyr
<tyr-field name="key">SW-SCAN-1</tyr-field>
<tyr-link type="refines" target="8d410291-9ddc-4162-81ee-253e15455d05"/>
</tyr-item>
```

```xml tyr
<tyr-item id="91b1bd8c-d1d7-4a7b-9868-e323e1a83479" type="sw-req" status="implemented">
```

### Known files: a quick look and a walk

For a front end that keeps running, tyr shall keep a state of what a scan reads: the model files, the directories the scan walks with their `.gitignore` and `.tyrignore` files, the files the last scan found a tag in or could not read (the known files) and the other files of a scanned type, each with its modification time and length, for the opened project and each external project loaded with it. A look shall look again only at the model and ignore files, the directories, the known files and the files a watcher named, so that it costs one look per known file and directory, not per file; a walk shall go through the tree as the scan does, on several threads. Before a write, a file, model or ignore file whose time lay within 2 s of the moment it was last looked at, or after it, shall count as changed whatever its time and length then, since a rewrite within a coarse clock's tick keeps both; a rescan shall trust them. A look that finds a directory or an ignore file changed shall call for a walk, and a changed model for a full scan; a file in which a scan found its first tag shall be known from then on, and one that lost its last tag not. A rescan after a look or a walk shall read only the files whose time or length changed since a scan last read them, and those changed less than 2 s before that read, and reuse what an earlier scan kept of the other files with tags, keeping those findings only in a front end that keeps running, read an external project's files only when one of them changed, and give what a full scan gives, keeping the snapshot as it is when no file of a scanned type changed, and its state and check when the files it read hold what they held; a changed model shall scan everything again, and an external project that could not be loaded shall be looked for again and, once it can be, be read without reading the others. After a write, in every front end, tyr shall read again only the files known to hold tags and those the write wrote or removed, and scan everything again when it wrote a file new to the known files, a file outside the projects, a model or an ignore file, or cannot tell which files it wrote; it shall take the times of the files before reading them, so that a change made meanwhile by another program is read at the next look.

```xml tyr
<tyr-field name="key">SW-SCAN-2</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ac5a56d5-e712-4075-9e4d-5cb8f75802cb" type="sw-req" status="implemented">
```

### A large file read in linear time

Reading and checking a file shall take time that grows with its size, not with the square of its items, so that one file of tens of thousands of items is read, checked and written in seconds: no step of reading or checking it shall compare every tag, heading or item in it with every other, nor search the text before each tag, and `tyr check --fix` shall give each item without an id its id in one pass over the file. Counting the scan that opens a write, the write shall parse the file it writes at most twice, to open the project and to check the text it writes (a move three times, checking the file without the item too; a set once more for each further part it writes, and twice more when it tries a title and a text edit first): the edit takes the opening scan's parse while the file holds the text it was made of, the read after the write takes the check's parse, and it parses no other file whose text is unchanged. A front end that keeps its parses shall parse a file it wrote before once per write, to check it, with the same additions.

```xml tyr
<tyr-field name="key">SW-SCAN-3</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0403e48c-a1ae-4bfe-bdfe-5a4568555461" type="sw-req" status="implemented" uses="U5">
```

### Same files, same report

The same files and model shall give byte-identical `check`, `coverage` and `info` results (timings apart) whatever the number of threads, the run and the system: items in path and position order, diagnostics in file, line and column order, paths project-relative with `/`; with `stamp` (`--stamp`, SW-CLI-23) the same also for the same binary and commit.

```xml tyr
<tyr-field name="key">SW-SCAN-4</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="91e9c913-8c07-44fb-b99d-dbb07c6777b8" type="sw-req" status="implemented" uses="U2">
```

### Every file read or reported

Every file below the root whose extension, in any letter case, a scanned file type has shall be read, or named by a diagnostic: `unreadable`, an error, for a file the scan cannot read and for a directory its walk cannot enter (in a long-running front end as in a one-shot check, gone once the path can be read); an `unreadable` warning for a line of an ignore file that is not a pattern; `not-utf8` at the first byte that is not UTF-8 for a file that is not, an error when it holds the start of a tyr tag in ASCII or UTF-16, else a warning; `item-not-read`, an error, for a file that holds the start of a tyr tag and whose only line ends, but for its last, are CR, of which nothing is read or written; and `unclosed-code`, an error, for a code fence or a string literal of several lines that runs to the end of the file with the start of an item tag after its opener. Hidden and ignored paths, symbolic links and nested projects are not read; `tyr check --unscanned` (SW-CHECK-25) reports tags in files skipped for their type.

```xml tyr
<tyr-field name="key">SW-SCAN-5</tyr-field>
<tyr-link type="refines" target="b7ff2d46-23e3-473f-bc2f-b548faed99f3"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8e721373-ecee-409d-b970-4d04673ed49a" type="sw-req" status="implemented" uses="U2">
```

### Tell an item in a string

In a language whose strings tyr reads only roughly (shell, kotlin, js, ts, csharp, swift, lua, sql) an item whose opening tag stands behind a comment's mark that lies in a string literal, on the tag's line or that of a block comment still open, shall be read or give the warning `item-not-read` at its tag, naming the line on which the string opens; so also one on a single line, after code, with no id or closing itself: the string may be none, opened by a quote in a regular expression, in the text of a JSX page or escaped as one database alone has it. No warning shall be given where the tag is plainly text: in a string on one line between two quotes, between backticks, without a closing tag, without attributes or not well formed, or with a placeholder for its id or type (`$ID`, `{id}`). A string that nothing closes is told as `unclosed-code` alone, and strings of the other languages, which are read exactly, give no warning.

```xml tyr
<tyr-field name="key">SW-SCAN-6</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e027db37-cc87-4262-a221-6eab95dd17ce" type="sw-req" status="implemented" uses="U2">
```

### Tag styles in Markdown

In Markdown, tyr shall read tags written plainly, in `xml tyr` blocks, or as code spans alone on their lines. It shall write them in `xml tyr` blocks by default (`tags: fenced`), so that GitLab and GitHub show an item's tags together when rendering the file, and as plain tags with `tags: hidden` on the markdown file type.

```xml tyr
<tyr-field name="key">SW-PARSE-4</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0803e489-969c-45b5-8a62-42f15333469e" type="sw-req" status="implemented">
```

### Title of an item

tyr shall give every item a title taken from its text, as the item's format defines it: in Markdown files and in comments (whose text tyr reads as Markdown) the first heading in the item (ATX or setext, not inside a code fence), else, in Markdown files, the first non-empty line (a list entry's without its bullet), and in comments, which wrap a sentence over lines, the first sentence: when the first line ends no sentence, the paragraph's lines joined by spaces up to the first `.`, `?` or `!` before a space or the end (not in an abbreviation such as `e.g.`), if that is at most 200 characters, else the first line; the paragraph ends at a line starting a list item, fence, heading, quote, table or tag. The title shall be that line as CommonMark renders it: emphasis markers that pair and link syntax (`[label](address)`) removed, an escaped character as itself, a list entry's task box left out, and every other character as written (`Range [°C]`, `Multiplies 2 * 3`, `t_max_`); code spans shall be kept with their backticks, and in a comment a name with two underscores around it (`__init__`) shall be kept as written. A Markdown document's title shall be found the same way in the whole file, without its references, lists, queries and tables: its first heading outside front matter, comments and code, else its first line outside these and outside tags of tyr's, else its name.

```xml tyr
<tyr-field name="key">SW-PARSE-5</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="67d96271-b176-4936-8a8c-e4d06e01fb5c" type="sw-req" status="implemented" uses="U2">
```

### Tag blocks in Markdown

In Markdown, tyr shall read the content of a fenced code block whose info string starts with the word `xml` and holds the word `tyr` as tyr tags, shall not count the fence lines as item text, and shall keep treating every other code block as an example. `tyr check` shall warn about text in such a block that is not a tag. In a blockquote tyr does not read tag blocks: `tyr check` shall warn `item-in-quote` at the opening tag of an item with a tag in one, but not for a quote in an item's text.

```xml tyr
<tyr-field name="key">SW-PARSE-6</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0ce1465f-f8ce-4256-afb6-9d33d78c0715" type="sw-req" status="implemented" uses="U2">
```

### The document tag

A document shall be able to carry one self-closing `<tyr-doc tyr-layout="…"/>` outside its items, in an `xml tyr` block or as a plain tag, naming the layout of the document view with its built-in attribute `tyr-layout` (the prefix `tyr-` keeps built-in attributes apart from field names). The document view shall show neither it nor any other tyr tag, and `tyr check` shall report one inside an item, a second one or one not self-closing (`misplaced-doc-tag`), and a layout the model does not define (`unknown-layout`). Where item tags are rewritten in the model's style, so shall it be, with its attributes as written.

```xml tyr
<tyr-field name="key">SW-PARSE-7</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb" type="sw-req" status="implemented" uses="U4">
```

### Fingerprint of a reviewed link

A `<tyr-link>` shall accept the attribute `reviewed="v2:sha256:…"`: the fingerprint of its target when it was last reviewed, starting with the version of its calculation. The fingerprint shall be the first 16 hex digits of a SHA-256 over the target's item type, its cleaned text and its field values in name order, except fields marked `suspect: false` in the target's own model or derived. It shall change with a word, the title, letter case, a list, a heading level, the wrapping of a paragraph, a blank line where none was, the indentation of one line against the others, the spaces inside a line (a no-break space for a space too), an HTML comment, the key, a counted field (one the model does not have too) or one of its values, the target of a reference and the item type (a blank field counts as none); it shall not change with trailing spaces, more blank lines where one is, blank lines at the ends, an indentation that all lines share, line endings, a byte-order mark, fenced or plain tags, comment markers, the file the target is in, a reference's text, the order of attributes, a field written as an attribute or as a tag of its own, the order of a multiple field's values, a field marked `suspect: false` or derived, the target's own links, or its being made obsolete. A fingerprint written by another tool with 8 to 64 hex digits shall be compared by its first digits. A fingerprint of the older form, without a version (`sha256:…`, the item type not counted), shall be compared by that calculation: a link whose one still matches stays reviewed and shall be reported as `old-fingerprint` (a warning), and `tyr check --fix` shall write it in the current form; one that no longer matches is suspect.

```xml tyr
<tyr-field name="key">SW-PARSE-8</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="07c34bad-d990-4338-913a-ce915300d82f" type="sw-req" status="implemented" uses="U2">
```

### Document fields in the document tag

A document's fields shall be written as attributes of its `<tyr-doc>` tag beside `tyr-layout`, and the tag may give the document an `id`. Without an id the document shall be known by its path. `tyr check` shall report a field the model does not declare for documents (`unknown-field`, naming `tyr-layout` for a `layout` attribute), a value its type refuses, a required field missing from a document `documents: paths` covers (`missing-field`, at line 1 without a tag), an id that is not a UUID (`invalid-id`) or that an item or another document also has (`duplicate-id`), and a link that names a document (`dangling-link`, saying that links point to items).

```xml tyr
<tyr-field name="key">SW-PARSE-9</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="98528988-7c72-4855-aa67-73ae704a90df" type="sw-req"
  status="implemented"
  uses="U2, U3, U7">
```

### Values read as written

The value of an attribute, in every tag of tyr's, shall be read as it is written, backticks and what stands between them included, in Markdown files and in source comments and also where the tag goes on over several lines. Where the tag of an item or of the text could be read only without a code span in it, such as one that holds the quote the value ends with, it shall not be read, and shall be reported as `malformed-tag`, naming the attribute and how to write the quote (`&quot;`): no value shall be read as less than what is written.

```xml tyr
<tyr-field name="key">SW-PARSE-10</tyr-field>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```
