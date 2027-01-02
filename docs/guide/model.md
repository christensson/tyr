# The model: `tyr-model.yaml`

`tyr-model.yaml` at the project root says what a project holds: its item types, fields,
links and coverage rules, its file types, layouts and documents. This chapter is its
reference.

## A whole model

A model for a brake controller, with nearly every setting. A new project needs few of them:
`tyr init` writes a small model to start from.

```yaml
name: Brake controller
version: 1
# Also optional: `id` and `externals` (see the chapter Several projects), `description`, `author`.
vcs: git              # optional: git or none (default); `tyr log`, `diff`, `impact` and
                      # `report --base` or `--since` need git
write_results: true   # optional: tyr check --fix writes what a <tyr-query> finds and a <tyr-table>'s rows (default true; those of a selection item always)
line_width: 100       # optional: the default line_width of every file type that sets none
link_text: true       # optional: each link carries its target's key between its tags (default false)
plain_keys: fix       # optional: warn | fix: keys typed as plain text in texts (see References in text, in Items)
broken_links: warn    # optional: warn: links in documents with items that lead nowhere (see Ordinary links, in Items)
autolinks:            # optional: mentions of other tools' items shown as links (see Autolinks)
  - name: tracker
    match: 'BUG-(\d+)'
    url: https://issues.example.com/browse/BUG-$1
display:              # optional: how views show field names and enum and bool values (see Names in plain words)
  names: sentence     # sentence (default) | title | lower | off
  values: off         # off (default) | sentence | title | lower
  words: [ASIL, EU]   # spelled so wherever they appear (ID and URL are built in)

# File types. Every built-in format has a built-in file type of the same name (see the
# formats table in Items). List one here only to change a built-in one (same name; unlisted keys are
# inherited) or to add a new one (new name) with a built-in `syntax` or declared `comments`.
# An extension listed here is taken from a built-in file type not listed here.
files:
  - name: cpp
    syntax: cpp
    extensions: [.cpp, .cc, .h, .cu]
    comment: "///"        # comment style of new items (optional; see Items)
  - name: vhdl            # a language tyr does not know: declare its comments
    extensions: [.vhd]
    comments:
      line: ["--"]        # line comment markers; the first is the default for new items
      block: [["/*", "*/"]]   # optional [open, close] pairs
      strings: ['"']      # optional quote characters ('"', "'", '"""') of string literals
  - name: markdown
    tags: hidden         # markdown only: plain tags instead of `xml tyr` blocks (fenced, the default)
    line_width: 100      # any file type: wrap longer opening tags (see "Long opening tags"), fit tables
    write_results: false # any file type: overrides the model's write_results for these files
    anchors: gitlab      # markdown only: heading anchors in reference links (github, the default)

# Reusable field types.
field_types:
  - name: asil
    type: enum
    values: [QM, A, B, C, D]     # no empty one, none twice, no space around one
  - name: status
    type: enum
    values: [draft, in_review, approved]
    done: [approved]     # optional, enum: the values that mean an item is decided (see below)
    display: sentence    # optional, enum and bool: how its values read (wins over display.values)
    labels: {in_review: Under review}   # optional: the exact text shown for some values
  - name: priority
    type: int            # int and float take optional min and max
    min: 1
    max: 5
  - name: sw_key
    type: pattern        # the value must match the whole regex
    regex: 'SW-[A-Z]+-\d+'

items:
  - name: sw_req
    # from: acme/pump                     # optional: take the type from another project, then
                                          # give only what is your own (several-projects.md)
    files: [markdown]                     # file types it may live in (default: any)
    paths: [requirements/software/**]     # optional globs, relative to the model file
    template: templates/sw_req.md.j2      # optional, relative to the model file; the file must exist

    title: {regex: '^Summary:\s*(.+)$'}   # optional: where titles come from (see below)
    required_words: [shall, should, must] # optional: `tyr check --strict` wants one in the text
    forbidden_words: [easily, quickly, as appropriate] # optional: --strict refuses them
    required_paragraphs: ["Acceptance:"]  # optional: --strict wants a paragraph starting so
    one_requirement: true                 # optional: --strict wants one sentence with a required word
                                          # (`tyr model` shows each type's rules; check --strict
                                          #  notes the types with none)
    selection: false                      # optional: its items select the items their lists and
                                          # tables name, for selected("TYPE") (items.md, Selections)
    test_function: false                  # optional: in source code its items stand at a test
                                          # function, else `tyr check` warns (items.md, "A test
                                          # that is gone")
    fields:
      - name: key
        type: sw_key
        required: true                    # default false; an empty or blank value is none
        unique: true                      # no two items share a value; usable as a reference
        show: true                        # `tyr create` writes it as a visible <tyr-field>
      - name: asil
        type: asil
      - name: status
        type: {type: enum, values: [draft, approved]}
        suspect: false                    # left out of review fingerprints (see "Reviewed links")
      - name: latency_ms
        type: {type: float, min: 0}       # one-off type, defined inline
        label: "Latency (ms)"             # optional: the text views show for the name
      - name: notes
        type: string                      # string, int, float, bool or url need no definition
      - name: standard
        type: url                         # a link: title <https://…> (see "Web addresses" below)
      - name: market
        type: {type: enum, values: [eu, uk, us]}
        multiple: true                    # several values: market="eu, uk" (see below)
      - name: rationale
        type: markdown                    # several lines, formatted; or text (see "Several lines")
        autolinks: [tracker]              # optional: the autolinks shown here ([] for none)
      - name: sequence
        type: int
      - name: priority
        type: priority
      - name: ref                         # computed, never written (see "Derived fields")
        derive: 'BRK-{doc.domain}-{pad(sequence, 3)}'
        unique: true
  - name: sys_req
    files: [markdown]
  - name: test
    files: [cpp, py, rust]

links:
  - name: refines
    from: sw_req           # one type or a list; omitted means any
    to: sys_req
    direction: up          # the target is upstream of the source (default); or `down`
    require_outgoing: true # every sw_req needs at least one outgoing refines link
    review: true           # links record their target as reviewed (see "Reviewed links")
  - name: verifies
    from: test
    to: [sw_req, sys_req]
    require_incoming: true # every sw_req and sys_req needs at least one incoming verifies link
                           # `warn`: a warning instead of an error, while a level is written
                           # {any_of: [verifies, inspects], severity: warn}: either link will do
                           # except: which items need none, and why (see "Coverage")
                           # outside_selection: true: the target, in another project, is left out of
                           # the selections on purpose (see the chapter Product lines)
  - name: relates          # no from/to: allowed between any two items
    direction: down

layouts:                   # optional: how the Document perspective (2) shows items
  - name: sw-spec
    paths: [requirements/software/**]  # the default for documents here
    items:                 # by item type; "*" for any other type
      sw_req:
        left: [key]        # left margin, first line
        right: [status]    # right edge, first line
        before: []         # a line above the item's text
        after: [priority]  # a line below it

documents:                 # optional: fields of the documents themselves (see "Documents")
  fields:
    - {name: domain, type: string}   # read by the derived field `ref` above
```

## Changing the model

`tyr model --schema` prints the JSON Schema of this file, with a description of every key:
the reference an editor or an assistant can read in one go.

`tyr model --replace OLD --with NEW` changes the file as text, keeping its comments, and
writes it only when the result is a valid model; otherwise it lists every problem and
changes nothing.

`tyr model --from FILE|-` applies several such replacements, a JSON list of
`{"replace": …, "with": …}`, all or nothing.

The web UI edits the file too, in [Model](web-ui.md#model).

### Renaming a type, a field or a value

tyr has no command that renames a name of the model everywhere. Change the model first, then
the files, and let `tyr check` name what is left:

1. **The model**, every place of the name in one step. The commands here rename a
   field of `examples/brake`. A field's name may also stand in
   layouts, derived fields, exceptions and queries, a type's in the link rules; the model is
   refused while one of them has the old name. Change the type's template too, a file of its
   own:

   ```sh
   echo '[{"replace": "name: latency_ms", "with": "name: max_latency"},
          {"replace": "[asil, latency_ms]", "with": "[asil, max_latency]"}]' | tyr model --from -
   ```

2. **The items.** For a value, all of them at once, found by the old name while they have it:

   ```sh
   tyr set -q 'status == "review"' status=in_review --check   # what would change
   tyr set -q 'status == "review"' status=in_review
   ```

   For a field or a type, replace it in the files with your editor: `latency_ms="` by
   `max_latency="` (and `<tyr-field name="latency_ms"` where it is written so),
   `type="sw_req"` by `type="software_req"`.
3. **`tyr check`** names each item with the old name (`unknown-field`,
   `invalid-field-value`, `unknown-item-type`) and each list whose query uses it
   (`invalid-query`). Run `tyr check --fix` only when none is left.
4. With `review: true`, the links to the changed items are suspect, unless the field has
   `suspect: false`. Look at the diff, then confirm them with `tyr review .`.

## Titles

An item's title is its text's first heading, else its first line (without a
list's bullet), unless the model says otherwise. `title:` on an item type or a file type takes titles from a regex over the item's
text (multi-line mode; group `title`, else the first group) or, on item types, from a field:
`title: {regex: '@brief\s+(.+)'}`, `title: {field: name}`. The item type's setting wins;
when it finds nothing, the first heading is used, else the first line (in a comment, the
first sentence, which may wrap over lines).

A Markdown document's title is its first heading outside front matter, comments and code, else
its first line of text outside these, else the file's name.

A title is that line as rendered Markdown shows it: `**bold**` without its stars,
`[the guide](guide.md)` as its label, `\#3` as `#3`, a code span with its backticks. Every
other character stays as written: `Range [°C]`, `Multiplies 2 * 3`, `t_max_`, and in a source
comment a name such as `__init__`. (A title from a regex or a field is taken as it is.) Where
tyr writes a title into Markdown (references, lists, tables, reports), it escapes what would be
markup there: `Range \[°C\]`. The value of a field, also one derived from the title, keeps its
Markdown in a table. `tyr set --title` takes Markdown, and the forms of both UIs offer
the title as written; `tyr show --format json` gives that one as `title_source` where it differs.

## Templates

A template gives a new item its text. Templates use
[MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax) and render the item's
text only; tyr adds the tags, id, fields, links and comment markers. Variables: `id`,
`type`, `title`, `fields` (map of the values given), `file`, `text` (from
`tyr create --text`, else empty), and `level`: the level of the heading that started the
text (`--text "#### Title\n\n…"`), else undefined. The title keeps that level: a template
that does not use `level` gets its title heading set to it, and one that does places it
itself, for example `{{ "#" * (level or 3) }} {{ title }}` (the built-in template, `###`
without a level).

```jinja
### {{ title }}

{% if text %}{{ text }}{% else %}When [trigger], the brake software shall [response]{% if fields.latency_ms %} within {{ fields.latency_ms }} ms{% endif %}.{% endif %}
```

A template that does not use `text` is kept up to its title line, and the text follows it.
Item types without a template get a heading (`###`, or the level given) and a placeholder
line; `tyr check` warns (`placeholder`) while `TODO: title` or that line is left in, and
`--strict` makes it an error. It warns too while an item's text below its title is still
what its type's own template writes when no text is given (`When [trigger], …` above, with
the item's fields).

## Keys

A **key** is the name people use for an item, such as `SW-BRK-1`; its id stays the same when
the key changes ([Changing a key](items.md#changing-a-key)). The key you give an item is its
type's field named `key`, else the first unique field you can type: not a derived field, an
enum or a bool. A type whose only unique field is [derived](#derived-fields) goes by that
field's value.

**Next free key.** A field value ending in `#` becomes the prefix plus the next number after
the highest in use with that prefix, over all items, keeping zero padding (`-f key=SW-ARCH-#`
gives `SW-ARCH-8`; `REQ-007` is followed by `REQ-008`). A required unique field whose pattern
is a fixed prefix and a number (`STK-\d+`) is filled this way when left out. tyr prints the
values it chose. `tyr set ITEM key=SW-ARCH-#` gives an item that is there its next free key.

Both UIs ask for the key whenever they make an item, filled in with the next free one, numbered
like the nearest item of the type: the one it goes next to, else one in the same file. With
`required: true` on the field a key must be given. Without it, emptying the question makes
an item without a key, which is then named by its short id; `tyr create` writes none unless
you give one, and says how to add it:

```text
created 1a2b3c4d-… under Limits, after PED-1, reqs/brakes.md:36
  no key: `tyr set 1a2b3c4d key=PED-#` gives it the next free one
```

`tyr list -q '!has(fields.key)'` finds the items without one.

## Several values

A field with `multiple: true` holds several values of its type, written separated by commas:
`market="eu, uk"`. Only `enum`, `pattern` and `string` fields can be multiple, and not a
`unique` one ([ADR 0014](../adr/0014-multi-valued-fields.md)). Values are kept without
duplicates in one order (the enum's, otherwise sorted), so reordering them changes nothing,
not even a review fingerprint.

`tyr set ITEM market=eu,uk` gives all the values, `market+=us` adds one and `market-=eu`
removes one; adding a value it has, or removing one it lacks, changes nothing. In JSON the
value is a list (`["eu", "uk"]`), and so it is in [queries](commands.md#queries).
`tyr list -f market=uk` finds the items whose list holds `uk`, `-f market=eu,uk` those that
hold both; `--group-by market` counts an item once for each of its values.

In the terminal UI a multiple enum field is set with a checklist: space ticks a value, enter
sets them.

## Several lines

A field of type `text` holds plain text of several lines, one of type `markdown` formatted
text, such as a rationale with a list ([ADR 0027](../adr/0027-multi-line-fields.md)).
Neither can be `unique`, `multiple`, a document's field, or placed `left` or `right` in a
layout. `tyr set ITEM rationale=@why.md` reads the value from a file, `rationale=@-` from
standard input; over MCP and in JSON the value holds its line breaks (`\n`). In a Markdown
file, a `markdown` value is written between two tag blocks, below the item's text, so that
code hosts render it:

````markdown
```xml tyr
<tyr-field name="rationale">
```

Follow the **actuator**:

- drivers behind react

```xml tyr
</tyr-field>
<tyr-field name="key">SW-BRK-2</tyr-field>
</tyr-item>
```
````

A `text` value, and either kind in a source comment, is written inside the tag, line by
line. A heading in a Markdown value would read as a heading of the document, so `tyr check`
warns about it (`heading-in-field`): use bold text instead. `tyr show` prints the value as
a block under its name, as the Document perspective does under the item's text when a
layout places it `before` or `after`; a table cell holds its first 80 characters.

## Web addresses

A field of type `url` points to a web page, such as the standard an item follows.
Write it as `title <address>`, as a Markdown link `[title](address)`, or as the address
alone:

```xml
<tyr-field name="standard">ISO 26262 functional safety <https://en.wikipedia.org/wiki/ISO_26262></tyr-field>
```

Only `http://` and `https://` addresses are accepted. `tyr show` prints `title <address>`,
`--format json` gives `{"title": …, "url": …}`, and queries reach both parts
(`standard.url.contains("ISO")`). The terminal UI shows only the underlined title (the
address when there is no title) and opens the address in your browser with `u` or a click:
`$TYR_BROWSER` or `$BROWSER` when set, else `xdg-open` (Linux), `open` (macOS) or the
system's URL handler (Windows).

## Derived fields

A field with `derive:` is computed from the item's other fields and its document's, never
written in a file ([ADR 0026](../adr/0026-derived-fields.md)). Its template is text with
`{…}` holes, each a [query](commands.md#queries) expression: `{sequence}` reads a field,
`{doc.domain}` one of the document's fields (or `name`, `key`, `dir`, `title`),
`{pad(sequence, 3)}` adds zeros on the left (`007`), and `{weight * 2 + margin}` computes.

An item's `id`, `type`, `file`, `line` and `title` and its other derived fields can be read
too; `{{` and `}}` write braces. A template that is one hole keeps the hole's type, so
`derive: '{weight * 2}'` gives a number; any other gives text. A hole that reads a `float`
field or writes a decimal (`0.5`) computes in decimals; otherwise whole numbers are kept,
and `7 / 2` is `3`. A `type:`, optional, checks the value; `unique: true` makes a derived
key.

Documents' fields can be derived as well, from the document's own:

```yaml
documents:
  fields:
    - {name: domain, type: string}
    - {name: code, derive: 'D-{domain}'}
```

Derived values are computed once each time tyr reads the project (`tyr info` shows how long
it took) and read wherever a field is: queries (`ref.startsWith("BRK-")`), `list --select`,
layouts and tables. An item that lacks a value its template reads has none itself.

`tyr show` marks them `ref = BRK-CHS-007`, where a written field reads `name:`, and its JSON
names them under `derived`. `tyr set` refuses them, naming what to set instead, and
`tyr check` reports one written in a file (`written-derived-field`; `tyr check --fix`
removes it) and one that cannot be computed (`derive-failed`, such as a division by zero).

They are not part of review fingerprints: a change to a document's `domain` changes every
key derived from it, but makes no link suspect.

## Coverage

Several rules may share a link name, and a `require_*` requirement counts a
link of its name under any of them; it applies to the items of its own rule (`to` for
`require_incoming`, `from` for `require_outgoing`). With `any_of`, links of other names
count too ([ADR 0012](../adr/0012-coverage-by-link-name.md)). Rules can be taken [from another
project](several-projects.md#item-types-and-link-types-from-another-project).

**A gap** is a link that a rule requires or wants and an item lacks (or, on the list of [known
gaps](#a-rule-that-starts-softly), a required field). The rule's `severity`
decides how much it weighs: `error` (the default) requires the link, and its gap is an
error of `tyr check`; with `warn` the link is only wanted, and its gap is a warning, which
fails `tyr check --strict` alone. `tyr check` counts it so. The terminal UI and the web UI
list and count gaps apart from the other errors and warnings, and mark the item `✗` for an
error, `!` for a warning.

**Items that need no such link** are named with `except`, a list of queries, each with a
reason of one line ([ADR 0049](../adr/0049-exceptions-to-a-required-link.md)). Requirements
often say in a field how they are verified, and one verified by a review never gets a
link from a test:

```yaml
  - name: verifies
    from: test
    to: sw_req
    require_incoming:
      severity: warn         # error (when left out), warn or off
      except:
        - items: 'verified_by == "review"'   # a query, as `tyr list --query`
          reason: Verified by a review, not by a test.
        - items: 'verified_by == "none" && size(rationale) > 0'
          reason: Not applicable; the requirement's rationale says why.
```

- `tyr check` does not report an excepted item. `tyr coverage`, `tyr info` and `tyr report`
  leave it out of a rule's numbers and count it beside them, under its exception and
  reason, so 100 % is of the items that need the link. `coverage` also names the excepted
  items that have the link all the same. In `tyr events` an excepted item without a test
  reads `no link needed` instead of `no link` ([Events](events.md)).
- **Name what needs no link; everything else still does.** An item whose field has no value,
  or a value added to the enum later, stays a gap until somebody decides on it. So prefer
  `verified_by == "review"` to `verified_by != "test"`, which also excepts every value added
  later. In an exception a field of several values that is not set has no value, where
  `tyr list --query` reads an empty list: `!("test" in kinds)` excepts no requirement
  without `kinds`.
- `status <= "draft"` excepts what is not further than a draft: an enum's values are compared in
  the order of `values:`, and an item whose value is not in the list is not excepted. Moving a
  value in the list, or adding one before the value named, changes what such a rule excepts.
- A field or enum value that does not exist is an error when the model is read (for an
  external project's items, in `tyr check`). So is, in `tyr check`, a link type that no project
  here has, a value of a kind the field never holds or a yes or no used as a list
  (`linked_from("reviews").size() > 0`), and the exception then excepts nothing. A key
  that no item has (`key == "SW-5"`) is a warning.
- A review and "not applicable" are different claims. The first needs evidence of its own:
  a second rule can ask for it, such as `reviews`, from a `review_record`, with `except` for
  every other way of verifying. The second needs a rationale, which the query can ask for.
- A rule that excepts every item is not met, and `--strict` fails: an exception that is too
  broad does not pass a gate. `tyr report --base` lists an exception that was added among
  the weakened rules, and of one whose query changed how many more and fewer items it
  excuses.
- **`severity: off`** requires the link of nothing: `check`, `coverage`, `info` and `report`
  do not measure the rule, and only `tyr events` reads its exceptions. Use it while tests
  are not linked yet, and change it to `warn` when they are. Without `except` write
  `require_incoming: false`.

### A rule that starts softly

A new rule, or a field that is now required, asks for its link or value from every old item at
once. List the gaps there are, with a reason, in `tyr-known-gaps.yaml` beside the model
([ADR 0065](../adr/0065-known-gaps-are-listed.md)):

1. Write the rule as it shall be for good, `require_incoming: true` say.
2. Accept today's gaps:
   `tyr known-gaps --add --rule verifies --reason "The rule came with 1.2; tests follow."`
   (`--field NAME` for a required field; items and paths limit it).
3. Commit both files together.

```yaml
# Known gaps: accepted with a reason, counted by `tyr coverage`. Any other gap fails the check.
# Add with `tyr known-gaps --add`; `tyr check --fix` takes out those that are closed.
gaps:
  - missing: incoming verifies from test
    reason: The rule came with 1.2; tests follow.
    items:
      - 6f1c2a9e-0f5b-4a57-9b0e-2c1d8f4e7a10  # LAMP-12
      - 0c7d55b1-3a8e-4f6c-8d21-91b7e6a0c3f4  # LAMP-15
```

- **A known gap gives no error and no warning**, with `--strict` too, and is counted
  everywhere: `ok: 41 items, 38 links in 6 files; 0 errors, 0 warnings, 2 known gaps`. In
  `tyr coverage` it stays in the rule's total and is never covered; when no other gap is left,
  the last line begins with `known gaps:` and `--strict` passes. `tyr events` does not read the
  list: a requirement without a test reads `no link`.
- **Any other gap fails as before**: of a new item, of another rule, of a listed item that lacks
  something else too. So a new requirement needs its test from the first day.
- **The list only gets shorter.** When a gap is closed, `tyr check` warns that its line is out of
  date (`stale-known-gap`), which fails `--strict`, and `tyr check --fix` takes it out and names
  it with its reason: a link removed later would else be forgiven unseen. When it is removed before
  the next commit, `tyr check`, `tyr delete` and `tyr unlink` give the reason it was accepted with
  and the command to accept it again; tyr never puts it back by itself. A link from a test that
  [isn't there](items.md#a-test-that-is-gone) closes no gap. A gap that only a project using this one closes
  stays on the list. An item of another project that your copy of it does not have is told, and
  its line is yours to take out: the copy may be an older one.
- **An entry is about one rule**, by the words in `missing:`: the direction, the link names (those
  of `any_of` too) and the types at the other end. When you change one of these in the model, the
  gaps are reported again and tyr names the nearest rule; correct the line. The items are named
  by their full ids; what follows `#` is for the reader.
- **A mistake in the file accepts nothing**, and each is an error with its line
  (`invalid-known-gaps`), a merge conflict too, with what to do: mostly to keep the lines of both
  sides, else to copy the line `- missing: …` that git wrote only once. When two branches took
  out neighbouring lines, those of both stand there again; `tyr check --fix` takes out what is
  closed.
- **`except` or a known gap?** An exception says that the item *needs no* such link, and takes it
  out of the total. A known gap says that it *has none yet*.
- **People accept a gap**, never an assistant: no MCP tool writes the file. Review its changes
  as you review the model's, and give it an owner on your code host. `tyr report --base` names
  every gap a change accepts. The UIs show the list, in [Check](terminal-ui.md#check), the Model
  perspective and at the item, and change nothing in it. A release that may have none asks `tyr known-gaps --strict`.

## Which values mean done

`done:` on an `enum` type names the values that mean an item is decided. tyr never guesses it
from a name: without `done` it says nothing of how many are.

```yaml
field_types:
  - {name: status, type: enum, values: [draft, approved, implemented], done: [approved, implemented]}
```

- Every item type with a field of such a type is counted by it, whatever the field is called;
  one with two such fields twice. Two item types that share the type share its `done`: where it
  means something else in one, give that one a type of its own. It works the same for a type
  written on the field: `type: {type: enum, values: [open, ok], done: [ok]}`.
- A field with `multiple: true`, and the fields of documents, event sources and events, are not
  counted; `tyr model` says so beside the field (`not counted: it holds several values`).
- Obsolete items are never counted. An item without a value, or with one the type does not
  have, is not decided. A field given twice, which `tyr check` refuses, counts by its first value.
- A type taken from another project ([Several projects](several-projects.md)) brings its `done`,
  so that it means the same in every project that takes it; an entry with `from:` can give none of
  its own. A project that needs another meaning defines a type of its own.
- What is decided is decided for a text. A write that changes the text and leaves the value says so,
  and a report of a change lists such items
  ([When a decided item changes](review-and-history.md#when-a-decided-item-changes)); tyr sets no
  value back.
- `tyr report --base` names it among the weakened rules when more values mean done, or items are no
  longer counted. Where the type comes from another project, it does so when that project is in the
  same repository or the model names its `version`; else the report says `not known: what
  changed in …` ([Which version of it](several-projects.md#which-version-of-it)).
- A tyr that does not know `done` yet refuses a model with it, and every project that takes
  definitions from that model. Update tyr in those projects before the product adds it.

## Documents

Every document (a file with items, references, lists or a `<tyr-doc>` tag) is
an item of the built-in type `tyr-doc`: its `key` is its path in the project, `name` its file
name and `dir` its directory. The model gives documents fields of their own under
`documents:`, declared as an item type's are; `paths` limits the documents whose required
fields are checked:

```yaml
documents:
  fields:
    - {name: owner, type: string, required: true}
    - {name: doc_status, type: {type: enum, values: [draft, released]}}
  paths: ["requirements/**"]
```

A document's fields are attributes of its `<tyr-doc>` tag, beside `tyr-layout` (names that
start with `tyr-` are tyr's own, so they never meet a field), and the tag may give the
document an `id` (a UUID); without one, a document is known by its path:

````markdown
```xml tyr
<tyr-doc tyr-layout="sw-spec" owner="ana" doc_status="draft"/>
```
````

`tyr set requirements/system/brake.md owner=ana` sets them (and writes the tag below the
heading on the document's first line, else at the top, or in a source file in a comment at its
top). In Markdown the tag follows the `tags` style as item tags do: in a block of its own, or
plain with `tags: hidden`.
`tyr list --type tyr-doc` lists documents (with `--select key,owner`, `--field`, a query and
`--count` as for items), a query of items sees each item's document as `doc`
(`tyr list -q 'doc.owner == "ana"'`), `tyr show` names the document with its fields, and
`tyr doc` shows them. Documents are not link targets, and coverage does not count them. With
`vcs: git`, a change of a document's fields shows [in the history and the
reports](review-and-history.md#version-control).

## Layouts

The document view (the Document perspective of the terminal and web UIs, and
`tyr show --use-layout`) shows a file as a document, each item with its own heading and with
the fields beside it that its layout names, and no others: the item type only where a layout
names `type` (`right: [type, status]` puts it at the right edge, clear of the heading). A
document names its layout with a `<tyr-doc>` tag, in a block of its own outside every item:

````markdown
```xml tyr
<tyr-doc tyr-layout="sw-spec"/>
```
````

Besides the item type's fields, a layout may name the built-in `key` (the item's key, else
its short id), `id`, `type`, `file` and `line`. Without a tag, the first layout whose
`paths` match the file applies, else a built-in one: the item's key on the left and its
status on the right. An item with nothing in the left margin shows its short id there,
unless its layout shows the id elsewhere. `tyr check` reports a layout the model does not
define (`unknown-layout`) and a misplaced tag (`misplaced-doc-tag`).

An item of another project that a list shows is placed by the document's layout too, by its
rules for a type of that name; its key, its values' texts and, without such a rule, the built-in
layout come from its own project's model ([ADR 0070](../adr/0070-an-item-is-read-by-its-own-model.md)).

## Names in plain words

Field names such as `latency_ms`, `latencyMs` or `latency-ms` read "Latency ms" where tyr
shows them to be read, and with `display: {values: sentence}` an enum value `in_review`
reads "In review" ([ADR 0037](../adr/0037-names-and-values-in-plain-words.md)). Only what is
shown changes: files, JSON, MCP results, queries, `tyr set` and completion keep names and
values as written.

- **Styles**: `sentence` ("Latency ms"), `title` ("Latency Ms"), `lower` ("latency ms") or
  `off`. Names default to `sentence`, values to `off`; a field type's `display:` sets its
  values' style, its `labels:` the exact text of some values (a bool type's too: `{true:
  "Yes", false: "No"}`), a field's `label:` the exact text of its name.
- **Decoding**: names split at `_`, `-` and changes of case (`parseHTTPResponse` →
  "Parse HTTP response"), digits staying with their word (`sw_req2` → "Sw req2"); all
  capitals in several words read as lower case (`SNAKE_CASE` → "Snake case"); an all-caps
  word of two letters or more in mixed input, a `words` entry and the built-in `ID` and
  `URL` keep their spelling; a single letter after the first word is a capital (`plan_b`
  → "Plan B"). Text that is readable already stays as written: one with a space or another
  character (`brake pedal`, `B(D)`), one all-caps word or digits (`QM`, `ISO26262`), and
  names starting with `tyr-`.
- **Where**: `tyr show` and `tyr doc` rendered (on a terminal or with `--rendered`), the
  terminal UI with text rendered (`v` shows names and values as written), and the web UI's
  reading views, with the written text as a tooltip. A `<tyr-table>`'s headings follow the
  names' style in the file too once the model sets `display.names` or `display.words`
  (before, they stay as tyr wrote them: `short_id` "Short id"); its cells stay as written.
  Item and link type names, diffs (the change made to the file), `--plain`, piped output and
  JSON show them as written.
- **Choosing**: the terminal UI's pickers (Space s, the create wizards, `f`, Search's `z c`
  and the query builder) and the web UI's forms, Search's columns menu and query builder
  show names and values in plain words with the written text faint beside one that reads
  otherwise; typing finds either, and what is written to the file and every query keep the
  written value. In the terminal UI, `v` shows the written text only.
- Two values of a type, or two fields of an item type, that would read the same are a
  model error: give one a label. Without `display.names` and `display.words` such fields
  show their names as written instead, so that an older model still loads.

## Autolinks

Requirements mention items other tools keep: a bug in the issue tracker, a wiki page. The
model's `autolinks:` shows such mentions as links where tyr renders text, without changing
the files ([ADR 0031](../adr/0031-autolinks.md)):

```yaml
autolinks:
  - name: tracker
    match: 'BUG-(\d+)'                              # a regular expression (Rust syntax)
    url: https://issues.example.com/browse/BUG-$1   # $1 ${1} $name ${name}; $0 the match; $$ a dollar
    text: 'Bug $1'                                  # optional: what the link shows (default: the match)
```

A group's value is percent-encoded in the address. The address must start, written out,
with `https://` or `http://` and a host, before any group, and hold no blank, quote,
bracket or backslash of its own; `tyr model` refuses a rule that breaks this, whose
expression matches empty text, or that names a group the expression lacks (`$1a` names the
group `1a`: write `${1}a`).

Where links appear: an item's text, its `markdown` fields and a document's prose, rendered
(the terminal UI's text pane, Document and reader, `tyr show` on a terminal or with
`--rendered` and the items' text in `tyr doc FILE`, the web UI's reading views).

These stay as written:

- a mention in code, in a link, an address, HTML or a tyr tag;
- one that starts or ends inside a word, where a hyphen joins words (`12-BUG-3` and
  `BUG-3-V2` hold no `BUG-3`);
- one that names an item tyr knows (a key or another unique field's value, an id or a short
  id, also an external project's), or lies inside such a name, in its run of letters,
  digits, `-` and `_` (`REF-24` in `SW-REF-24`). A longer match that holds a key as a part
  (`42-AB-12`) is still a link.

An item type or a `text` or `markdown` field picks rules with `autolinks: [tracker, wiki]`
(in order of precedence where two match at the same place) or none with `[]`; without a list
every rule applies to texts and `markdown` fields, none to `text` fields; one-line fields
take none; a `text` field shows the rule's `text`.

An external project's items show with its own rules in the terminal UI and `tyr show`, as
written in the web UI. `--plain`, JSON, MCP, diffs and `check` see the text as written. In
the terminal UI `u` offers the focused item's autolinks; in `tyr show` and the web UI they
are clicked (the web UI opens a new tab).

## Which files tyr reads

tyr walks up from the current directory to the first `tyr-model.yaml` (or `.tyr-model.yaml`,
or a `tyr-index.yaml` naming one [below](#a-project-below-the-top-of-the-repository)). The
model's directory is the project root: everything below it is scanned, except hidden files,
paths in `.gitignore` and `.tyrignore` files, and subdirectories that contain their own
model (a separate project).

Only files whose extension belongs to a file type an item type may live in are read (every
file type when some item type lists no `files`); a `<tyr-item>` in any other file is
ignored, without a word. To have such files read, add their extension to a file type
(`files:`, in [the model above](#a-whole-model)), or list the file type in the item type's
`files`.

`tyr check --unscanned` names the files tyr skipped that hold a `<tyr-item` (hidden and
ignored paths are never searched), also behind a symbolic link (which tyr does not follow)
to a file or directory outside the project, and in a subdirectory skipped as a nested
project whose model does not load.

A file or a directory tyr cannot read is an `unreadable` error of `tyr check`, so that no
item goes missing without a word; an ignore file's line that is not a pattern is a warning.
A file that is not UTF-8 is skipped with a `not-utf8` warning at its first bad byte, an
error when it holds `<tyr-` (its items are not read; save it as UTF-8). A file with a tag
whose lines end as on old Macs (CR alone) is one line to tyr and not read either: an
`item-not-read` error; save it with LF line ends. A code fence or a
string literal of several lines that is never closed hides the items after it: an
`unclosed-code` error at its opener.

The strings of most languages are read exactly. In shell, Kotlin, JavaScript, TypeScript, C#,
Swift, Lua and SQL some quotes can be taken for the start of a string that is none: in a
regular expression (``/`/``), in the text of a JSX page, before MySQL's `\'`, in a pattern of a
`case` within `"$(…)"`. An item in a comment within such a string, on one line or several, is an
`item-not-read` warning at its tag: move it above that quote, or write the quote in another way.
A real string of several lines that holds a whole item in a comment, such as a file that a script
writes, is told too: put its id in by a variable, or write a placeholder (`$ID`). tyr does not know the text of a JSX page either: with `--line` on a line
of it, an item would become text of the page, so give the line of the function.

### A project below the top of the repository

When the project lies in a sub-directory of the repository, a `tyr-index.yaml` at the
repository's top names it, so that tyr, `tyr tui`, `tyr webui` and `tyr mcp` started there,
or anywhere below with no nearer model, open it as `tyr -C software/reqs` would
(`tyr init --index software/reqs` writes it, and a starter model there if it has none):

```yaml
projects:
  - software/reqs
```

The path is relative, below the index (no `..`, no absolute path, no symbolic link out), and
holds a model; one project for now. Walking up, a directory's model file wins over its
index, and a directory holds one or the other, not both.

Path arguments are looked up under the project root, then where tyr was started; output
paths stay relative to the project root, and `tyr info` names the index ("via tyr-index.yaml
(DIR)"). Restart tyr after editing the index.

Where tyr finds no model, its error names projects it finds up to three directories below,
with the `tyr -C` and `tyr init --index` commands for them.

## Reserved names

Field names `id`, `type`, `file`, `line`, `title`, `data`, `fields`, `links`, `obsolete`,
`doc`, `parent` and `children` are reserved. A field name cannot end in `-` (`NAME-=VALUE`
removes a value). Item types, link types and fields may not start with `tyr-`, and no item
type may be called `any`: coverage says `any` for a rule over every type. A field named
`key` must be `unique`: it is then the item's key, ahead of any other unique field. YAML 1.2
booleans are used, so `yes`, `no` and `on` in enum values stay strings.

## Reviewed links

A link type with `review: true` records, on each link, its target as reviewed, so that a
change of the target makes the link suspect: see [Reviewed
links](review-and-history.md#reviewed-links).

## Events

`event_sources:` and `events:` type what a run says of the items, such as test results: the
run's own fields (a field with `role: commit` names the version), the results' fields (of both, those
with `with_results: true` stand beside each result, as the day, never who tested), the
item types they annotate, and an optional `outcome` (the field that judges, the values that
pass and fail, the links it goes through) with, beside it, optional `out_of_scope` rules:
what a run is not meant to judge, and why. `expect_each` of an event source names the fields
that make runs different, such as the machine: a result is then [expected in
each](events.md#a-result-in-each-run). tyr reads events only from the files `tyr events`
names, never in a check: see [Events](events.md). Field types, event sources and event types
can also be taken from another project: see [Definitions from another
project](several-projects.md#definitions-from-another-project).
