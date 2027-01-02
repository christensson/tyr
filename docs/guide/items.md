# Items

How requirements, tests and other items are written: as `<tyr-item>` tags in Markdown
and in source-code comments, made from a document that exists already, and referred to
from text as references, lists, queries and tables. The model that says which items,
fields and links are allowed is in [The model](model.md).

## An item

````markdown
```xml tyr
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req" asil="D" status="approved">
```

### Pedal to actuator latency

When the pedal sensor reports a press, the brake software shall command the actuator
within 10 ms.

```xml tyr
<tyr-field name="key">SW-BRK-1</tyr-field>
<tyr-link type="refines" target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6"/>
</tyr-item>
```
````

- `id` is a UUID, assigned by `tyr create` (or by `tyr check --fix` for items written by hand
  without one, or with `id=""`).
- `type` is an item type from the model.
- **Fields** are any other attribute on the tag (`asil="D"`), or
  `<tyr-field name="…">value</tyr-field>` (or `<tyr-field name="…" value="…"/>`) inside the
  item. Use the node form for values that readers of the rendered Markdown should see.
- **Links** are `<tyr-link type="…" target="ID"/>` inside the source item. A link may also
  have a body (`<tyr-link …>text</tyr-link>`), for example a readable Markdown link.

Writing a link by hand, `target` may name the target by key (`target="SYS-BRK-1"`), unique
field value or short id: `tyr check` reports it (`link-by-key`, an error: the link counts
for nothing yet) and `tyr check --fix` writes the id, with `project="…"` for an item of
another project. Where two items have that id, or it is no UUID, the id would name another item
or none: the link stays as you wrote it, and `tyr check` says which item to settle first.

With `link_text: true` in the model, the body is the target's key, written and kept current
by tyr (`stale-link-text`, fixed by `tyr check --fix`), so that raw files and diffs show
what each link points to; the id alone decides the target ([ADR
0016](../adr/0016-link-text.md)).

The item's **text** is everything else inside it. Its **title** is its first Markdown
heading (`### …`, or a line underlined with `===`/`---`), else its first line; in a source
comment without a heading, its first sentence, which may run over several lines. A model
can take titles from elsewhere with `title:` ([Titles](model.md#titles)).

**Retiring an item.** `tyr obsolete ITEM` writes `obsolete="true"` on the tag and keeps the
item (`--undo` takes it back). It keeps its id, key and links, so references and history
stay valid and the key is never handed out again.

`list`, `trace`, `info`, `coverage`, both UIs and completion leave obsolete items out.
`list` and `trace` show them with `--obsolete`, `list` also when its query uses `obsolete`,
the terminal UI with `z o` and the web UI with **Show obsolete**. `check` still validates
them, but they neither need nor give coverage, and a link to one from an active item is a
`link-to-obsolete` warning.

## In Markdown

Tags are written in **tag blocks**: fenced code blocks whose info string is
`xml tyr`. GitLab, GitHub and other renderers show them as highlighted XML, with all of an
item's fields and links together in one block; a plain tag would be dropped as unknown
HTML.

tyr writes one block with the opening tag above the item's text and one with the
fields, links and closing tag below it. The fence lines are not part of the item's text,
and only tags belong inside a block (`text-in-tag-block` warns otherwise).

Any other fenced code block, and `inline code`, is an example, in Markdown files and in
source comments alike, so documentation can show tags without making items. An `xml tyr`
block only holds tags in Markdown files, not in source comments. An item in an HTML comment
(`<!-- … -->`) or in an indented code block is no example: it is read and counted.

Of a tag and a code span, the one that starts first counts. So backticks within the quotes of a
value are part of it: ``key="`can0`"`` reads as `` `can0` ``. A `"` between them would end the
value: write it `&quot;`, or `tyr check` gives a `malformed-tag` error.

An example stands in one block, whole. In Markdown, a `<tyr-item>` with an id that opens in
another code block, such as an `xml` one, and closes outside it is most likely an item whose
blocks were opened wrongly: tyr reads no item there, and `tyr check` says so with an
`item-not-read` warning (`--strict` fails). Write `xml tyr` at both of its blocks, or, for an
example, close the item in the same block.

A tag that starts with `tyr-` and is none of tyr's is read as text, so the item, link or field
in it is not there: `tyr check` gives an `unknown-tag` error, for `<tyr-lnik>` with the tag that
was probably meant, for `<tyr-comment>` saying that a newer tyr may have written it. So is one of
tyr's tags in capitals (`<TYR-ITEM …>`) or with `_` for `-`: the names are written in small letters. Put an
example of a tag in backticks within a line, or in a code block; alone on its line, a tag in
backticks is read ([How tyr writes tags](#how-tyr-writes-tags)).

Tags can also be written without blocks, so that a rendered document hides them, and over
several lines: see [How tyr writes tags](#how-tyr-writes-tags).

Keep an item out of a blockquote (`>`): tyr does not read tag blocks there, so the item's title
and text would be wrong. `tyr check` warns (`item-in-quote`), and refuses edits of such an item
or next to it. A quote in an item's text is fine.

## In source files

In source files, items are only recognised inside comments. Comment markers are stripped
from the text:

```cpp
// <tyr-item id="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" type="test">
// Measures the time from a simulated pedal press to the actuator command.
// <tyr-link type="verifies" target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8"/>
// </tyr-item>
void test_pedal_latency() { … }
```

Built-in formats (the `syntax` of a file type, and the name of its built-in file type):

| Format | Extensions | Comments |
|---|---|---|
| `markdown` | .md | the whole file is text; code blocks and code spans are examples, except `xml tyr` blocks |
| `cpp` | .cpp .cc .cxx .h .hpp .hh .hxx .ipp .inl .tcc .tpp .ixx .cppm .cu .cuh | `//`, `/* */` |
| `c` | .c | `//`, `/* */` |
| `py` | .py | `#` |
| `js`, `ts` | .js .mjs, .ts .tsx | `//`, `/* */` |
| `rust` | .rs | `//`, `///`, `//!`, nested `/* */` |
| `java`, `csharp`, `go` | .java, .cs, .go | `//`, `/* */` |
| `kotlin`, `swift` | .kt .kts, .swift | `//`, nested `/* */` |
| `shell`, `yaml`, `toml` | .sh .bash, .yaml .yml, .toml | `#` |
| `sql`, `lua` | .sql, .lua | `--`, and `/* */` or `--[[ ]]` |

String literals are skipped (including raw, template and triple-quoted strings), so a
comment marker inside a string does not start a comment, also a string within the code of
another: a shell's `"$(echo "it's")"`, a TypeScript template. In SQL the body of a function
(`AS $$ … $$`) or of an `EXECUTE IMMEDIATE` is code, and items in its comments are read. Any
other comment-based language is declared in the model with `comments:`. Files of other extensions
are not read: add an extension to a file type in the model with `files:` (see
[the model](model.md)).

tyr changes comments only, never code. Put each closing tag above the code, as here: where code
stands between two tags (`// </tyr-link>` below the function), an edit that would write these tags
anew, such as `tyr unlink`, is refused and nothing is written, naming the line: `a.rs:4 holds code
between two tags, which this would change; put the closing tag above the code first (tyr edit
T-1)`. `tyr check --fix` leaves such a fix out and says so in a note.

### Comment styles

New items in source files are written in line comments (`// …` on each line) or in one
block comment (`/*`, ` * …` lines, ` */`). A file type can set the style with `comment:`
(`//`, `///`, `/*`, `/**`, `#`, …). Otherwise tyr uses the style of the items already in
the file, and in a new file the language's first line comment. A text for a block comment
cannot hold `*/`, which would end it: tyr refuses it; write it with a space, `* /`.

In a documentation comment (`///`, `//!`, `/**`, `/*!`) tyr writes tags without content
paired, `<tyr-link …></tyr-link>`: rustdoc warns about a self-closing tag it does not know
(`invalid_html_tags`). `tyr check` warns about a self-closing tag there
(`self-closing-tag`) and `tyr check --fix` writes it paired. Doxygen shows tyr's tags as
text.

## Referring to items

Commands accept, in this order: a full id, the value of a **unique** field (a requirement
key such as `SW-BRK-1`), or a unique id prefix (`8b8e724f`). Displayed short ids are the
shortest unique prefix, at least 8 characters. An item of [another
project](several-projects.md) is found the same way; `PROJECT:REF` names its project when
several match.

## Where a new item goes

The files and keys here are examples: the model says where a type may be written and which
fields it requires (in `examples/brake`, a `sw_req` in `requirements/software/` with
`-f asil=B`).

```sh
tyr create sw_req reqs/brakes.md --title "Pedal travel" -f key=SW-PED-#    # at the end of the file
tyr create sw_req --after SW-BRK-1 --title "Pedal travel" -f key=SW-PED-#  # next to an item
tyr create sw_req reqs/brakes.md --under "Limits" --title "Pedal travel" -f key=SW-PED-#
tyr create sw_req reqs/brakes.md --under "Limits" --first --title "Pedal travel" -f key=SW-PED-#
tyr move SW-BRK-4 --under "Limits"                                         # in its own document
tyr move SW-BRK-4 SW-BRK-5 --to reqs/lamps.md --under "Rear lamp"
```

`key=SW-PED-#` takes the next free number ([Next free key](model.md#keys)).

`--under HEADING` puts the item last in the heading's own text: after what stands under it,
before its first subheading, also under a heading with nothing below it yet. Two uses are
said otherwise:

- before the other requirements but after the chapter's introduction: `--before` the first one;
- right below the heading, above its introduction: `--under HEADING --first`. The chapter's
  introduction then follows the item; in a plain Markdown viewer it reads as part of it.

HEADING is the heading's text, or its whole line with the `#`s. When several headings of the
document read the same, tyr names their lines and `--line N` takes the first one on or after
line N. The answer says where the item went, `place` in JSON:

```text
created SW-PED-2 under Limits, after SW-PED-1, reqs/brakes.md:36
created SW-PED-3 first under Limits, above its text, reqs/brakes.md:8
created SW-PED-4 under Tests (in Limits), reqs/brakes.md:52
```

In the terminal UI, `n` on a heading makes the item under it, and `space` `m` moves one there
([The terminal UI](terminal-ui.md#add-an-item)). In the web UI, **New item** stands beside each
heading and **Move…** in the item pane ([The web UI](web-ui.md#add-an-item)). In a source file both UIs offer the next test function
without an item first.

### The level of a title

In a document, a new item's title is a heading one level below the one it goes under, or at
the level of the item it goes next to; a level the text gives (`--text "#### Title"`) is
kept. Many documents hold `###` items right under their `#` title: there a new item under
the title is `##`, and the answer says so
(`its title is level 2; SW-BRK-1 beside it is level 3`); put it `--after` one of the items
to get their level. `tyr move` never changes an item's text, so a moved title keeps its
level, and the answer says when the item beside it has another.

An item that shares a tag block with another, one closed and the next opened in it, gets
blocks of its own when it moves, and when it is deleted the other keeps its tags.

## An item like another one

For a requirement beside one that is there, with the same parent and values:

```sh
tyr create --like SW-1 --title "Warn before the limit"                     # right after SW-1
tyr create --like SW-1 --title "Warn early" -f prio=low -l refines=STK-2   # what you give wins
```

```
created SW-9 after SW-1, reqs/sw.md:42
  as SW-1: component=pump, prio=high, refines → STK-1 (to review)
  not taken: status (outside a review), acceptance (long text)
  3 items link to SW-1, none to SW-9: T-1, T-2, T-3
    one that belongs to SW-9: `tyr link T-1 SW-9 --instead-of SW-1`; to both: `tyr link T-1 verifies SW-9 --unreviewed`
```

Taken are the type, the short field values and the links upstream. The answer names each, and
each it left out with the reason:

- **the key** and other unique fields: they get their own (a required key the next free number);
- **title, text** and fields of several lines: they say what SW-1 says;
- **the status**: a field with `suspect: false`, or one whose type says which values are `done`.
  Nobody has approved the new item;
- **what excuses SW-1 from a link** by an [exception](model.md#coverage) (`except`): the new item needs its
  own test until someone decides otherwise. Where it is excused all the same, by a value you give
  or by its document, the answer says so;
- links downstream, and links to an item that is obsolete or gone. A link type that leads from a
  requirement to its tests needs `direction: down` in the model: without it the test counts as
  upstream, and the link is taken, to be reviewed.

`NAME=` leaves a value out, and `-l refines=` the links of that type. A required field that is
not taken has to be given, and the refusal says why it was not taken.

**The links taken are not reviewed**: nobody has compared the new text with the parent.
**No test comes along**: a test of SW-1 is none of SW-9, so `tyr coverage` shows SW-9 without one
until you write it, or point one of SW-1's there.

In a source file the new item needs a place (`--line N`, the line of its test function).

### Splitting a requirement

SW-1 says two things, and each is to have its own tests. **Split…** in the [web
UI](web-ui.md#split-a-requirement-in-two) and `space` `S` in the [terminal
UI](terminal-ui.md#split-a-requirement-in-two) do it in one form, tests and links included, and can
undo it. On the command line it takes a step for each. First the piece gets an item of its own:

```sh
tyr create --like SW-1 --title "Warn before the limit" \
  --prose "It shall warn 5 K before the limit."
```

```
created SW-9 after SW-1, reqs/sw.md:42
  as SW-1: component=pump, prio=high, refines → STK-1 (to review)
  not taken: status (outside a review)
  3 items link to SW-1, none to SW-9: T-1, T-2, T-3
    one that belongs to SW-9: `tyr link T-1 SW-9 --instead-of SW-1`; to both: `tyr link T-1 verifies SW-9 --unreviewed`
  SW-1 no longer has this text: 3 links to it need a review: `tyr review --list --to SW-1`
  SW-1's own links were judged with its old text, 1 needs a review: `tyr review SW-1 --list`
    one that no longer fits: `tyr unlink SW-1 refines STK-1`
```

The text goes to SW-9 and out of SW-1, both or neither. Give it as it is written in the file
(`tyr show SW-1`); `--prose -` reads it from standard input. It has to stand there once, and to be
whole: words, list entries, tables, code, formulas, links and references are never cut in two. If it
starts with a heading, that is the title. Where the piece doesn't stand alone ("It shall warn …"),
`--text` gives SW-9 other words; the answer names the words that are in neither text then. It also
says when SW-1 is left with words that lead a list ("… when:") and the list is gone.

Then **read each test** that links to SW-1, and decide what it tests now. The `tyr review` steps
here are for links that are [reviewed](review-and-history.md#reviewed-links) (`review: true` in the
model): leave them out where none are.

| The test covers | Do |
|:--|:--|
| what stayed in SW-1 | `tyr review T-1 --to SW-1` |
| what went to SW-9 | `tyr link T-2 SW-9 --instead-of SW-1`, then `tyr review T-2 --to SW-9` |
| both | `tyr link T-3 verifies SW-9`, then `tyr review T-3 --to SW-1` |

SW-1's own links lose their review too, since they were judged with the text it had: `tyr diff` says
`(review removed)` of them. The form in the UIs asks which part keeps which where SW-1 has two or
more upstream; on the command line both have them. Look whether SW-1 still refines what it refined,
remove a link that only SW-9 needs now, and review the others (`tyr review SW-1`). A link that was
suspect stays so, and where the text of SW-1 is the same after the split no review goes.

Last, give SW-9 its status and whatever else the answer names as not taken, and review its links
upstream (`tyr review SW-9`). `tyr check --strict` and `tyr coverage` name what is still open: a
part without a test shows up as missing one, which it did not while both stood in one item.

A piece that is not to have a requirement of its own is taken out with
`tyr set SW-1 --replace TEXT --with ""`.

## Linking a test to a requirement

```sh
tyr create test tests/test_brake.py -l SW-BRK-1 --title "Measures the pedal latency."   # a new test item, linked
tyr create test tests/test_brake.py --line 12 -l SW-BRK-1 --title "Measures the pedal latency."   # above the test at line 12
tyr link 1cb97a70 verifies SW-BRK-1                                                     # items that are there
tyr link 1cb97a70 SW-BRK-1 SW-BRK-2                                                     # to several at once
tyr link -q 'type == "test" && !links_to("verifies")' SW-BRK-1                          # from all a query finds
```

The link is written into the test's item: the requirement's file does not change. `tyr check`
then no longer reports the requirement's missing link, and `tyr coverage` counts it.

Where the link type is [reviewed](review-and-history.md#reviewed-links), one item linked to one
target counts as reviewed: you had both before you. A new item whose title or text is
still a `placeholder` for `tyr check` is not that yet: its links wait for a review. **Several links written at once wait for a
review**: one item to several targets, and whatever `-q` finds, also a single item. Nobody read
each pair.

```
added 40 links in 40 items, 3 files
  verifies → SW-BRK-1  40: T-1, T-2, T-3 and 37 more
  40 links to review: read both items, then `tyr review --list --to SW-BRK-1`
```

### Pointing a link at another item

When a requirement is replaced or [split](#splitting-a-requirement), its tests and other links have to lead to another item:

```sh
tyr link T-1 T-2 SW-9 --instead-of SW-1                     # their links to SW-1 lead to SW-9
tyr link T-1 verifies SW-9 --instead-of SW-1                # only this type of link
tyr link -q 'links_to("verifies")' SW-9 --instead-of SW-1   # of all a query finds
```

```
pointed 2 links in 2 items, 1 file
  verifies → SW-9 (was SW-1)  2: T-1, T-2
  2 links to review: read both items, then `tyr review --list --to SW-9`
```

Here the last word is the one new target, the word before it may be the link type, and **all
others are sources**. Each link is changed in its place in one step, so there is no moment
without it, and it is all or nothing: when T-2 has no link to SW-1, nothing is written and the
refusal names it. (Of what a query finds, items without one are counted.)

- **A link pointed elsewhere always needs a review** where its type is reviewed, also when the
  old one was reviewed and both requirements read the same: choosing a target for many links is
  no reading of each. Where the type is not reviewed, `tyr check` has nothing to remind you
  with, so the answer says to read both items.
- An item that links to SW-9 already keeps that link as it is, with its review; only its link to
  SW-1 goes.
- SW-1 may be obsolete or gone already; one that is gone is named by the id its links hold.
- Attributes tyr does not know on the old link, such as a `reviewer`, belong to it: they are not
  taken over, and the answer names them.

### A test that is gone

When a test goes, delete its item too, with `tyr delete`, before or after the function: only the
item's own comment lines go, never code ([`tyr delete`](commands.md#tyr-delete)).

When a test is deleted and its comment stays, the item still counts as a test of its requirement.
Mark the item type in the model and `tyr check` warns of it:

```yaml
items:
  - name: unittest
    test_function: true
```

```
warning[no-test-function]: 11111111 stands above no test function, but above int main: move it above its test (`tyr move 11111111 --line N`) or, if the test is gone, delete it (`tyr delete 11111111`)
```

An item is at its test when it stands above it, with only comments, attributes, decorators,
conditions such as `#ifdef` and other items between, or first in its body. A blank line parts the
two: the warning then names the test below it. A warning fails `tyr check --strict`.

A test below `#if 0` (C and C++) or `#if false` (C++, C# and Swift), up to the `#else` or `#endif`,
never runs, and counts as gone; the warning names the condition's line. Of `#ifdef` and other
conditions tyr says nothing: only a build knows them.

A requirement that only such items link to still counts as covered, and `tyr coverage` names it:

```
  Every req needs a verifies link from unittest: 2/2 (100%)
    1 of these counts only through a test that isn't there: REQ-2

covered: 1 rule, every item has its links; 1 item is covered only through a test that isn't there (`tyr check`)
```

With `--strict` that fails. Nor does such a link close a [known
gap](model.md#a-rule-that-starts-softly). tyr writes no code: write the function first, then its item.

When the key of such a type may be a function's name (a field without a `pattern`), no next number
is offered for it.

tyr reads no code beyond that. It tells a test by

- its attribute: `#[test]`, `@Test`, `[Fact]`, `[Theory]`, `@Property` or any with `test` in its name;
- its macro or call: `TEST_F(…)`, `SCENARIO(…)`, `it(…)`, `test.each(…)`;
- the word `test` in the name of the function or macro: `def test_opens`, `void opens_test`,
  `func TestOpens`; in Go also `Benchmark…`, `Example…` and `Fuzz…`.

**What it does not see:**

- When the next function moved up to the comment and is, or looks like, a test, nothing is said:
  two items on one test are allowed, and a helper called `make_test_dir` has the word in its name.
  `tyr create --line` says when a test has an item of the type already.
- When a test is renamed, nothing is said: a field that holds the function's name is not compared with it.
- Only Rust, C, C++, Python, Java, Kotlin, C#, Swift, Go, JavaScript and TypeScript are looked at. In
  Markdown, scripts, data files and languages declared in the model nothing is said, nor of an
  obsolete item.
- A class, a `describe(…)` block or a step in the middle of a test is no test function. Leave
  the key out for a type whose items stand there, and for a framework whose tests are named
  otherwise.

## Changing a key

An item's id never changes, so its key may: links name the id, and stay. From giving
`SW-BRK-1` the key `SW-BRK-9`:

```sh
tyr set SW-BRK-1 key=SW-BRK-9 --check   # what would change; nothing is written
tyr set SW-BRK-1 key=SW-BRK-9    # or key=SW-BRK-#, the next free number
tyr review .                     # with `review: true`: the links to the item are suspect now
```

The references, lists, tables and link texts that show the key get the new one in the same
write, and the answer says how many, in which files. It is all or nothing: a merge conflict
in one of those files, or one that cannot be written, refuses the change. A reference whose text was out of date already
stays so for `tyr check --fix`, and is named.

The answer also lists where the old key stays: in plain words, in a query, in the model.
Those are yours to change, since a text may mean the old name; the lists that lose the item,
since their query names it by the old key, are named apart. For each other project the
model lists it names the command that writes the new key there. After changing a key in an
editor, or one that is [derived](model.md#derived-fields) from the title or a document's
field, `tyr check --fix` writes the references.

`tyr review .` confirms every link that waits for review, so run it only when nothing else
does (`tyr review --list` shows it); `tyr review ITEM --to SW-BRK-9` confirms one. Keys written in other places (test
reports, the issue tracker, documents tyr does not read) stay as they are: for an item that
was released, keep the key.

## Items of an existing document

A specification that exists already (a customer's document converted to Markdown, a
design document) becomes items where its text stands, its wording unchanged:

```sh
tyr doc --all                                        # the documents, and every other Markdown file
tyr doc specs/legacy.md --outline --format json      # the prose, each part with its line and hash
tyr create sys_req specs/legacy.md --prose "The brake shall engage within 100 ms." -f key=SYS-BRK-# -f asil=QM
```

`--prose` takes whole blocks of the text outside every item (paragraphs, headings,
lists, tables, code, quotes; or one entry of a list), as `tyr doc FILE --outline` shows
them: a text starting or ending inside a paragraph is refused, and so is a heading alone
or one with a heading after its first line (headings stay the document's structure: make
one item per section, its heading first).

The item's text is that text byte for byte, without the type's template; the tags go around
it, so a diff shows only added lines. A heading it starts with is the title, else its first
line; `--title` adds a heading one level below the section's.

`--line N` picks the place on or after line N where the text stands twice, `--expected HASH`
refuses a text changed since it was read. `--from FILE` makes several items of one file's
text in one write, all or nothing, keys counting up down the document.

`--check` looks first: it writes nothing and says which items the same command would make, with
their keys and what `tyr check` would report. With `--from`, the answer names the text between the
items that is in none, with and without `--check`:

```text
$ tyr create req old.md --from items.json --check
would make R-1 of the text at old.md:3
  its text begins with R-5, but its key is R-1
would make R-8 of the text at old.md:9
left out, between these items and in none:
  line 5  R-6 The lamp shall light at dusk.
  line 7  R-7 The lamp shall go out at dawn.
nothing written
```

Both UIs do it by choosing the text: in the web UI with **Make items…** ([The web
UI](web-ui.md#make-items-of-existing-text)), in the terminal UI as follows. `V` in Document chooses blocks of the text (`↑` `↓` move, `Shift+↑`
`↓` extend, a click chooses, Shift+click extends) and `c` makes items of them: the type,
one item, one per section, one per paragraph or one per list entry (a paragraph or entry
without the type's `required_words` joins the requirement before it as its note), or every
paragraph whatever its words, a
title, the required fields (a choice has nothing chosen until you choose one), the
links, then one write. `space` `b` turns an item back into text.

Before the write both UIs list every chosen paragraph: the item it becomes, or `joined (no
shall or must)` or `left out (…)`, so you see what ends in no item of its own.

**Numbers in the text.** A paragraph that starts with a number of the key's form (`R-5 The lamp
can …`) is an item whatever its words. When every item has one, all differ and none is
taken, both UIs offer them as the keys first (`from the text (R-5 … R-9)`), counting up second;
else they say why not (`not from the text: R-7 is taken by 1a2b3c4d`). With other keys, a row says
`≠ R-6 in the text`. The number stays in the text. Only the form written counts: `R 5`, or a sentence such as
"R-5 applies here", is no number.

`tyr delete ITEM --keep-text` turns an item back into text: its tags, fields and links go,
its text stays byte for byte (a heading `--title` added stays, and the answer says so). It is refused
for a released item, as every [`tyr delete`](commands.md#a-released-item-stays).

`tyr diff`, `tyr log`, `tyr impact` and `tyr report --base` mark an item made from the text
that stood in the same file in the version compared with ("made from the text, wording
unchanged", or how many words changed, and "title added"; `prose` in JSON) and compare its
text with that prose, so a reviewer sees only the words that changed; an item turned back
into text likewise ("turned back into text"). A text counts when its words, whitespace
aside, are the same, or keep two thirds of the words of both; items made from one paragraph
split by hand count together. Both UIs say the same.

### Files without items

A Markdown file without items is not a document yet. `tyr doc --all` lists every one of the
project, and `tyr doc FILE` shows its text ([`tyr doc`](commands.md#tyr-doc)). Both UIs open
it too, and follow a relative link in its text to another Markdown file of the project.

## References in text

A `<tyr-ref>` names another item in an item's text, or in a document's text outside items:

```markdown
The pedal signal is filtered as <tyr-ref target="8454cb39-8c77-495a-a5b4-a4a71848f773" show="key-title">[SW-BRK-3: Debounce pedal input](../software/brake-sw.md#debounce-pedal-input)</tyr-ref> requires.
```

A reference is not a link: it counts for no coverage rule, and its text is left out of the
item's fingerprint, so a reviewed link to the item does not become suspect when the
reference's target changes. A file with references or lists is a document even without
items: `tyr doc` lists it and `tyr check` checks it.

### Write and remove references

`tyr ref ITEM SW-BRK-3` turns the item's mention of `SW-BRK-3` into such a reference, and
`tyr ref FILE SW-BRK-1 SW-BRK-2 --list` lists items in a document; `--query` and `--columns`
write the [queries](#lists-from-a-query) and [tables](#tables) below; `--after HEADING`
places a new list or table at the end of that heading's section.

Elsewhere in a text, write a list or table as its tags (`tyr set ITEM --replace`,
`tyr doc FILE --replace`) and `tyr check --fix` writes its content where it stands.

`tyr ref FROM SW-BRK-3 --remove` takes the references to `SW-BRK-3` out again (a mention
keeps its text, a list entry goes, a list left empty too; a target no item has is given by
the id the reference writes; with `--line N` only from the list or table on line N, which
`tyr doc FILE --outline` gives), and `tyr ref FILE --remove --line N` removes that list or
table. With `--expected HASH`, the `list_hash` that `tyr doc FILE --outline --format json` gives, it goes only
as it was read, also from the line it moved to; one changed meanwhile is refused.

You can also write a reference with the target alone, by id, key or short id
(`<tyr-ref target="SW-BRK-3"/>`): `tyr check --fix` writes the target's id and the text.

The text is tyr's: the target's key (else its short id), with `show="key-title"` also its
title. In a Markdown file it is a link to where the target is written, relative to the file:
with the anchor of the target's first heading, or `#L12` (the line of its opening tag) for
an item in a source file. Code hosts drop the unknown tag and keep the link, so keep a
reference on one line, inside a paragraph.

In a source comment the text is plain (`SW-BRK-3`). Add `project="…"` for an item of an
[external project](several-projects.md); it is linked when the model gives the project's
`path`. Anchors are named as GitHub names them; set `anchors: gitlab` on the markdown file
type for GitLab's (runs of `-` made one).

### Keys as plain text

Keys typed as plain text are not kept current. With `plain_keys: warn` in the model, `tyr
check` warns (`plain-key`) about each key of this project's items written as a word of its
own in an item's text or a document's prose, and names the `tyr ref` that makes it a
reference (with `--all` where the key stands there several times). It leaves out keys in code, links, headings, tags, paths, addresses, HTML and
front matter, an item's own key, an obsolete item's key and the keys in an obsolete item, and
the key of an item whose id another item has or is no UUID.

With `plain_keys: fix`, `tyr check --fix` writes them all as references. A reviewed link to
an item whose text it changed stays reviewed if it was current before, also in files outside
the PATHs given ([ADR 0018](../adr/0018-plain-keys.md)).

Without the setting too, `tyr ref FROM --all` does it for one item, or for a file with its items,
all or nothing:

```text
$ tyr ref plan.md --all
referred: plan.md
  7 keys became references in 3 items and the text of plan.md: R-1, R-2, R-4
  2 reviewed links stay reviewed: the text means the same
  left R-9: project acme/platform has an item with this key too; `tyr ref plan.md R-9` refers to this project's, `tyr ref plan.md acme/platform:R-9` to the other
  at plan.md:3
```

`--check` shows this and writes nothing. It leaves what the check leaves, and names a key that an
item of an external project has too, since the text may mean either (`check --fix` takes such a key
for this project's). Links that were suspect stay suspect. A link from another project to a changed
item turns suspect, as tyr writes only in this project: review it there.

### Ordinary links that lead nowhere

An ordinary link (`[limits](other.md#limits)`) is your text: tyr never rewrites it, also not when
the heading it names gets another name. With `broken_links: warn` in the model, which `tyr init`
writes, `tyr check` warns (`broken-link`) about each link and picture whose file or heading is not
there, and gives the command that changes it (`--strict` fails on it, as on every warning):

```text
requirements/app.md:3:5: warning[broken-link]: the link firmware.md#warning leads nowhere: requirements/firmware.md has no anchor #warning; did you mean #warnings? Mend it with `tyr doc requirements/app.md --line 3 --replace '(firmware.md#warning)' --with '(firmware.md#warnings)'`
```

**Only Markdown files that hold items are looked at**, their prose and their items. A link that
leads nowhere in a README without items, or in a source comment, is not told, so a check without
warnings does not say that every link of the project works. The file a link leads to may be any.

A link is told only where it is sure to lead nowhere:

- A heading counts by the anchor that GitHub, GitLab or tyr gives it, and so does an anchor the
  document writes itself (`<a id="limits"></a>`, `## Limits {#limits}`).
- Capitals count on every system: `Firmware.md` for `firmware.md` works on Windows and macOS, and
  not on Linux or the code host.
- Not told are: web addresses, paths out of the project, lines (`#L10`), files that `.gitignore` or
  `.tyrignore` names, there or not, what is in a submodule or, with `vcs: git` in the model, left out by a sparse checkout,
  addresses without a file's ending (`guide/`), pages of HTML beside the text they are made from,
  and anchors of a document that a template completes (`{% include … %}`).

`tyr check --fix` mends none of them: which heading was meant only you can say. A
[reference](#references-in-text) follows by itself. ([ADR
0067](../adr/0067-broken-links-are-told-where-asked.md))

### Lists

A `<tyr-list>` holds references whose items are shown as a list:

```markdown
<tyr-list>

- <tyr-ref target="SW-BRK-1" show="key-title"/>
- <tyr-ref target="SW-BRK-2" show="key-title"/>

</tyr-list>
```

### Lists from a query

A `<tyr-query>` in a list adds the items a [query](commands.md#queries) finds, after and
among the list's references in file order: `q` is the query as `tyr list -q` takes it,
`sort="key"` orders them by key (numbers as numbers; else by file and line), `limit="N"`
keeps the first N, `project="…"` queries an external project and `show` says how they read
(`key-title` by default). Obsolete items are left out unless the query uses `obsolete`.
`tyr check --fix` writes the items between the tags, one per line, so that the code host
shows them and a change shows in the diff:

```markdown
<tyr-list>

<tyr-query q='has(fields.status) && status != "approved"' sort="key">

- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)
- [SYS-BRK-2: Brake light](system/brake.md#brake-light)

</tyr-query>

</tyr-list>
```

In a source comment the items are plain lines (`- SYS-BRK-2`) with the comment's prefix.
`tyr check` warns when the text is not what the query finds now (`stale-query`), and reports
a query that fails, or that [can never match](commands.md#queries), as an error
(`invalid-query`).

While a query can't be answered, tyr leaves its text as it is written, and a table's rows
too: `tyr check --fix`, `tyr ref` and a new key take nothing out of your files because a
project isn't there, a query has a mistake, or a product renamed the value it asks for.
`tyr check` tells what stands in the way; mend that, and the next `tyr check --fix` writes
the text. A query that is answered and finds nothing empties its text.

A query that names items by key (`key in ["SW-BRK-1", "SW-BRK-2"]`) loses an item whose key
changes, since tyr never rewrites a query. `tyr check` warns of a key that no item has
(`unknown-key`): write the present key, or take it out. So it does of a file that no item is
in (`doc.key == "requirements/wash.md"`, `file == …`), such as one that was renamed. The rows
are written as the query finds them now, except in a [selection item](#selections), where they
stay until the query names what is there. To list certain items
whatever their keys become, use `<tyr-ref>`s, which name the id. A query by a part of the key
(`key.startsWith("SW-BRK-")`) lists what has such a key now, and nothing warns when an item
gets another.

With `write_results: false` in the model, or on the file type (which wins), the text stays
empty and tyr shows the items only in its own views. The text is left out of the item's
fingerprint; the query itself counts. The rows of a [selection item](#selections) are written
whatever `write_results` says: they are what was reviewed.

### Tables

A `<tyr-table columns="…">` shows the items its references name and its queries find, in
file order, one row each, with the columns it names: those `tyr list --select` takes
(`key`, the key or else the short id; `title`, `type`, `file`, `links`, …) and the fields
of the project it lists items of. References and queries in a table hold no text; `tyr check --fix` writes the rows
after them. In a Markdown file they are a pipe table, the key a link to the item:

```markdown
<tyr-table columns="key, title, asil">
<tyr-query q='type == "sys_req"' sort="key"/>

| Key                                               | Title                | Asil |
| ------------------------------------------------- | -------------------- | ---- |
| [SYS-BRK-1](system/brake.md#brake-on-pedal-press) | Brake on pedal press | D    |
| [SYS-BRK-2](system/brake.md#brake-light)          | Brake light          | B    |

</tyr-table>
```

A table of [another project's](several-projects.md) items takes that project's fields, under the
names that project gives them. One that lists items of several projects takes the fields of each:
an item whose project has no such field has an empty cell, and where the projects name a field
differently both names stand above it (`Paint grade / Safety grade`). A column that none of them
has is an error, and the table's text stays as it is. While a project it asks isn't on this
machine, `tyr check` counts the columns it can't judge in the warning about that project.

Where a table is shown (`tyr doc`, `tyr show` on a terminal, both UIs), a line above it says what
its queries ask and how many items they find now:

```text
4 items · demo/lamp where type == "req" && doc.key == "light.md" · and 1 more query
```

The count is over all its queries, and rows named by a reference are counted apart. It says
`nothing found` only of queries that have an answer, else `not known`: a project that isn't
there, or a mistake in the query.

In a source comment they are plain ASCII: a grid, columns two spaces apart, when it fits
the file type's `line_width` (100 when it has none), else one record per row, the values
aligned and wrapped, `---` between records. In a documentation comment (`///`, `//!`,
`/**`, `/*!`) the rows go in a text fence, so that rustdoc and Doxygen show them as
written; the comment style decides, and other comments get no fence:

```rust
/// <tyr-table columns="key, title, status">
/// <tyr-query q='type == "sys_req"'/>
///
/// ```text
/// Key        Title                 Status
/// ---------  --------------------  --------
/// SYS-BRK-1  Brake on pedal press  approved
/// SYS-BRK-2  Brake light           review
/// ```
///
/// </tyr-table>
```

For C and C++ documented with Doxygen, prefer `///` comments: Doxygen renders their
Markdown, the fence included.

When the grid is too wide for the line, each row is a record:

```rust
/// Key:    SYS-BRK-1
/// Title:  Brake on pedal press
/// Status: approved
/// ---
/// Key:    SYS-BRK-2
```

`tyr check` warns when the rows are not as tyr writes them now (`stale-table`; they stay as
they are while a query of the table can't be answered), and `write_results` keeps them out of
files as it does a query's items. The rows are left out of the item's fingerprint; the columns and children count.

### What check, show and doc say

`tyr check` reports a reference to an item that does not exist (`dangling-ref`), and warns
about one whose text is empty or out of date (the target's key, title, file, anchor or line
changed) or that names its target by key or short id (`stale-ref`), about one to an obsolete
item (`ref-to-obsolete`), and about one in an `xml tyr` block or over several lines, where
it does not render (`misplaced-ref`). `tyr check --fix` rewrites stale references and leaves
every other byte alone.

`tyr show` lists an item's references (`ref →`), those that name it (`ref ←`) and the
queries that find it (`query ←`), and its rendered text shows each reference as its target's
label as it is now and each query as the items it finds. `tyr doc FILE` shows the items a
list names and its queries find where the list stands, with a dashed bar `╎` and where each
is held, by the list's `layout="…"` or else the document's, and a table's rows as they are
now; where a query fails, each says why. Another project's item in a list has the key and the
values' names that its own project gives it. `tyr doc --containing ITEM` also lists the
documents that only refer to ITEM.

### Selections

An item type marked `selection: true` in the model selects items: the lists and tables
written in its items name its selection, the targets of their references and the items
their queries find, here or in a project the model lists (`project="…"` on a query). A project that uses
part of a configurable product states that part in such an item, with a query per product
document and the project's features, and the rows written below it show what it selects:

```markdown
<tyr-item type="platform_scope" key="SCOPE-1">
The vehicle uses the platform's wiping and washing, with a heated nozzle.

<tyr-table columns="key, title">
<tyr-query project="tyr/wiper-platform" q='doc.key == "requirements/wash.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>
…
</tyr-table>
</tyr-item>
```

`selected("platform_scope")` in a query is true for an item that some item of that type in
the opened project selects, whichever project the query runs over: lists, tables,
`tyr list --project ID -q 'selected("platform_scope")'` and the `out_of_scope` rules of
[events](events.md#out-of-scope-of-a-run) read it.

The rows are written even with `write_results: false`, and when the item selects something else
than they say, `tyr check` names what came and went (`+PRD-WASH-5, −PRD-WASH-4`), as `tyr check
--fix` does of what it writes.

The queries run live, never from the rows written; an obsolete selection item selects
nothing, and where no other is in force, `tyr check` and `tyr events` warn (`no-selection`). A type that is no selection type of the opened model is refused, naming the
selection types, so `!selected("typo")` never matches every item (an `out_of_scope` rule
must give the type in quotes, so that it is checked when the model is read).

A selection that can't be read is never taken for an empty one. While a query of it can't be
answered (a mistake in it, a value the product renamed, a `project` that is not listed), or a tag in
the item is not read (not closed, misspelt), what
the item selects of that project is not known. The same holds for an item that isn't read itself:
its own tag or its type is misspelt, or its file can't be read or holds a merge conflict. Then `selected` is refused there, naming the item
and the reason, a rule that reads it excuses nothing, and `tyr events` fails. A query in a
selection item may not call `selected` itself (`invalid-query`), and `tyr ref` refuses to
write one. A selection whose queries are sound and find nothing is empty, which is an answer.

A query that names a file or key that isn't there (`unknown-key`) is answered: the rules judge
by what it finds, `tyr check` and `tyr events` warn, and the rows of the selection stay as they
were reviewed until the query names what is there or the name is taken out of it.

`tyr ref ITEM --table -q QUERY --query-project ID` writes a selection's query. [Product
lines](product-lines.md) tells the whole story with an example pair.

## How tyr writes tags

### Plain tags in Markdown

Plain tags (`<tyr-item …>` without a tag block) are always read. To have tyr write them, and
have the item tags hidden when the Markdown is rendered, set `tags: hidden` on the markdown
file type:

```yaml
files:
  - name: markdown
    tags: hidden      # default: fenced
```

`tyr check` warns (`tag-style`) about items not written in the model's style (the other
style, code spans, or a mix), and about a document's `<tyr-doc>` likewise, and
`tyr check --fix` rewrites them; ids, fields, links, text and any attributes tyr does not
know stay as they are. In plain form, keep a blank line after the opening tag and before
`</tyr-item>`, or the text inside will not render as Markdown.

Tags written as `inline code` alone on their line, as tyr did before tag blocks, are still
read; `tyr check` reports them (`tag-style`) and `tyr check --fix` moves them into blocks.

Markdown reads no fence behind four spaces or a tab, such as under a list item `1.  `. Tags
there stay plain (or in code spans), and `tyr check` doesn't ask for blocks.

### Long opening tags

An opening tag may span lines. With `line_width: N` on a file type (or at the top of the
model, for every file type that sets none), tyr writes an opening tag that would be longer
than N characters with id and type on the first line and every other attribute on a line of
its own:

```xml
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req"
  asil="D"
  status="approved"
  latency_ms="10">
```

The width counts the whole line, comment marker included (a tab counts as one character).
In source comments, each continuation line takes the comment's prefix: `//   asil="D"`
for line comments (also after code on the tag's line), ` *   asil="D"` in a `/* */` or
`/** */` comment, and the indentation alone in other block comments. In Markdown list
items, the continuation lines keep the item's indentation. `tyr check` warns (`long-tag`)
about existing tags with a longer line, and `tyr check --fix` wraps them, copying every
attribute as written. Marking an item obsolete keeps the layout. A first line of about 60
characters (the id and type) is unavoidable, so useful widths start at 80.
