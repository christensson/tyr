# Software requirements: finding and tracing

```xml tyr
<tyr-item id="514dd768-5f27-4bdb-8e32-e5203e941d03" type="sw-req" status="implemented">
```

### Filtered lists

`tyr list` shall list items, filtered by item type, field presence or value, and direct links to an item. A value shall be read by its field's type, so that `10`, `10.0` and `1e1` find the same number, and a text is found as it is written; one that no type's field can read, such as `ten` for a number, shall be refused, but not one that is only out of the field's range, nor one that an item has all the same.

```xml tyr
<tyr-field name="key">SW-LIST-1</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5030f2fc-fe59-4d6b-941c-d3370283eb4d" type="sw-req" status="implemented">
```

### Query language

`tyr list` shall accept a CEL expression over each item's properties, fields and links, the item text as read as `text` (a reference as its text, without tags, ids or link addresses) and as written as `data`, string tests including regular expressions (`matches`), and functions for transitive and direct relations; of these `linked_from` shall count only the links of items that are not obsolete, in every project it looks at, and the others every link that is written; a misspelt name or a query that cannot be evaluated shall be an error that lists the variables and functions there are. `check` shall warn (`invalid-query`) about a `<tyr-query>` that looks for a tyr tag in `text`, which never holds one, and say to use `data`. A query that takes more steps (elements that `exists`, `all`, `filter` or `map` looks at) than a fixed number, the same on every machine and growing with the number of items asked, shall be refused as such, never answered in part: by `check` too, where a document or a rule of the model holds it, and such a rule excuses nothing.

```xml tyr
<tyr-field name="key">SW-LIST-2</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b3c7569-7b97-4016-a6d8-5ff9ee343ffc" type="sw-req" status="implemented">
```

### Queries over multi-valued fields

In queries a multiple field shall be a list, as a variable and in `fields`, and an empty list on an item of a type that has the field but does not set it, so that `"uk" in market`, `size(market)`, `exists`, `all`, `filter` and `map` work on every item. Whether a value is given, `has(fields.market)` and `"market" in fields`, of an item, its document (`doc`, `doc.fields`) or a document listed, shall be false of a field that is not set or whose list is written empty, as of a field of one value, in a list as in a rule of the model. A comparison of a multiple field with one value (`==`, `!=`, `<`, `>`), the field as the element of `in`, or a string function called on it shall be refused before the query runs, naming the list form to use; a comparison with a list, and any comparison of a name that some item type holds as one value, shall be allowed. `select` shall give `[]` for an unset multiple field. `list -f name=a,b` shall match an item whose list holds every value given, and `name=` an item without the field. `group_by` shall count an item once in the group of each of its values and say that the groups overlap; `select` shall give the list. The same holds wherever queries run: `tyr list`, the MCP `list` tool and the TUI's filter.

```xml tyr
<tyr-field name="key">SW-LIST-6</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1735adaf-4ec9-412d-ae62-b6be824ac8f3" type="sw-req" status="implemented">
```

### Show and trace

`tyr show` shall print an item with its fields, data and links in both directions, and `tyr trace` the tree of items upstream and downstream of it, following each link type's direction and marking cycles.

Both shall present links the same way, as the TUI does:
- grouped as Upstream and Downstream by each link type's direction, in the same order;
- an arrow saying which item the link is written in: → in this item, ← in the other;
- an empty side said as `(none)`, since nothing upstream or downstream is information;
- a broken link shown with its target and why it is not found, not left out.

Two differences are intended:
- `show` gives each linked item's location and lists linked obsolete items, marked, because it is the full record of one item;
- `trace` leaves both out (obsolete items unless `--obsolete`), because it is an overview many levels deep.

In JSON, `show` shall give each link once, in `links_out` or `links_in`, with its `direction` (`up` or `down`), so that the answer is not twice its size.

```xml tyr
<tyr-field name="key">SW-LIST-3</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a9f887f-320a-47e1-ab19-8af46625a5ef" type="sw-req" status="implemented">
```

### Document outline

The `doc` operation and `tyr doc FILE --outline` shall give a file as a document outline: its prose with the line each part starts on, and its items in file order by key (else short id), type and title, without their text, so that an assistant reads a document's structure and conventions without reading every item. With `item_text` (`tyr doc FILE --item-text`) each item shall come with its id and text, so that the document reads in one call as a reader sees it, and with the values its layout places, by place and name (not for a table's rows). Without a file the operation shall list the documents with items and their counts.

```xml tyr
<tyr-field name="key">SW-LIST-4</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f770d495-a836-47d4-8f52-a23fde07fea8" type="sw-req" status="implemented">
```

### Read a document from a line

`doc` shall take `from_line` (`tyr doc FILE --from-line N`): what holds that line first, prose cut there, then the rest of the file, with the number of its lines; a line past the end shall be refused. Over MCP, a document larger than an answer should hold (SW-MCP-4) shall come in parts that each fit, never refused for its size: cut before an item, in prose at a heading, a blank line, a line or a word, in a table between its rows, in an item's text as in prose. Each part shall say which lines it gives of how many, and give as `next_line` what the next call takes as `from_line`; reading on until there is none shall give everything once, also where many items or rows come from one line of the file. A part that starts within a text or a table shall say so, and prose shall keep the hash of the whole. The first part shall list the headings with their lines, at most 100 and a fourth of the size, and how many are left out. A value larger than an answer by itself, and long fields of the document, which every part repeats, shall be shortened, saying by how much. On the command line everything shall be written as asked, in one piece. A file of an external project shall be refused with the command that reads it there.

```xml tyr
<tyr-field name="key">SW-LIST-18</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3933be23-2291-4da6-a465-58662a06b0be" type="sw-req" status="implemented">
```

### Answers sized to the question

`list` shall answer with no more than was asked: `select` (`--select`) shall give only the named properties or fields of each item (among them its outgoing links as `type KEY`, as `link_ids` the same naming each target by its whole id, as `linked_from` its incoming ones as `KEY type`, from other projects too, its `hash` and its `end_line`), as column names once and one array of values per item, with their number (`count`); `count` (`--count`) only the number of matches (in text `1 item`, `2 items`); `group_by` (`--group-by`) the number of matches per combination of the named fields' values (or `type`), largest first, and with several fields grouped by the first: its values by their total, largest first, each with its combinations by count; and `limit` (`--limit`) at most that many items, with the number that matched. A name that is neither a property nor a field of the model shall be refused, naming what is allowed.

```xml tyr
<tyr-field name="key">SW-LIST-5</tyr-field>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dedc7ed9-94a7-48dd-b650-da1a4b98e3d6" type="sw-req" status="implemented">
```

### Pages and words

`list` shall take `offset` (`--offset N`) to skip that many matches before `limit`, so that a front end reads a long answer a page at a time, saying how many matched whenever the list is cut, and in a note that an offset past the last match leaves none to list; and `search` (`--search WORDS`, `-s`) to keep only the items whose title, key, text as read or text fields (string, text and markdown as read, one value or several; not values of a fixed set, numbers, patterns, urls or derived fields) hold every one of the words, in any case: those with every word in the title or key first, then those that need the text, then those that need a field, each in project order (the text read only for an item its title and key do not match, the fields only for one its text does not match either). One that needs a field shall say which (`found_in`, and `tyr-found-in` for `select`, a name that no field of a model can have: the names of the fields holding a word that nothing else of it has), or the documents whose title or key holds them, together with every other filter. Words shall never be taken for a query: a rule of the model, a list in a document and a change by `--query` find what they found before.

```xml tyr
<tyr-field name="key">SW-LIST-8</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="55c0ce7f-dce9-4551-9813-0d5565d0abe6" type="sw-req" status="implemented">
```

### Words found in another project

When `list` with `search` as its only filter finds no item in the project, its answer shall name each project the model lists that is loaded and has items with those words, with how many, counted to 100 at most (`elsewhere`); the command line shall say so with the command that lists them, and Search in both UIs where it says that no item matches. A project that only another project lists shall not be named.

```xml tyr
<tyr-field name="key">SW-LIST-17</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe" type="sw-req" status="implemented">
```

### Sorted lists

`list` shall take `sort` (`--sort [-]NAME,…`) to order the matches by these properties (`key`, `id`, `short_id`, `type`, `title`, `file`, `line`, `obsolete`) or fields, each ascending or, written `-NAME`, descending, before `offset` and `limit` page them: numbers by value, booleans false first, an enum's values in the model's order, other text with its digits read as numbers and case aside, a multiple field by its values in that order, `file` by path then line; items without the value after the others in either direction, and items alike in the order `list` gives without `sort`. Other properties, unknown names, and `sort` with `count` or `group_by` shall be refused, naming what sorts.

```xml tyr
<tyr-field name="key">SW-LIST-14</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="21281b2d-e7be-4e1c-919f-98287792a0b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f15b22e5-419f-4aaf-8e40-4f37e4f2a658" type="sw-req" status="implemented">
```

### Placed values in lists

`select` shall also take `laid`: the values the layout of the item's own document places, left, right, before and after its text, as `doc` gives them, so that a front end can show items of many documents as each document shows them.

```xml tyr
<tyr-field name="key">SW-LIST-9</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a5e954e1-4558-4af6-8578-3abbad9956e8" type="sw-req" status="implemented">
```

### Words or a query

The core shall tell words from a query in what a search box holds by one rule that both UIs follow: a query has an operator (`==`, `!=`, `<=`, `>=`, `&&`, `||`, `<` or `>` between spaces, `in [`), a quote, a call (`size(`, `title.contains(`) or a negation (`!obsolete`), or is `obsolete`; anything else is words, `STK-5` and `Brake (front)` among them. Words shall match as `search` does.

```xml tyr
<tyr-field name="key">SW-LIST-10</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9c6847fd-eab3-46a5-8cc2-8808bc15e84c" type="sw-req" status="implemented">
```

### Query builder and query help

The core shall offer the search views a builder of queries from conditions chosen from lists in four sections: this item (the item type, key, title, text, file, obsolete and every field of the model), counts (the number of values of a multiple field, of links, of links of a type), its document (the document's key, title and fields) and other items (has a link of a type, has an incoming link of a type, reaches or is reached by an item along a link type or any, is linked directly with an item), with the comparisons its kind allows (is, is not, is any of; contains, starts with, matches; greater, less; includes, is empty; true, false; is set, is not set where items may lack it; a count is, is not, greater or less), in groups: each row joined to the one before by and or or, and binding tighter than or as in CEL; a row or a whole group negated; a group within a group, up to four levels; a group's quantifier (All of, Any of, None of, Not all of) setting its joiners and its negation at once; rows moved up, down, into the group beside them, out of their group, or wrapped in a new one. It shall write them as a CEL query, tell the query in plain words with its parentheses, and read back any query made only of its conditions, `&&`, `||`, `!( )` and parentheses, by CEL's precedence and keeping its meaning exactly, saying when applying would write it otherwise; it shall not read any other query. The core shall also give the help both views show: words or a query, the variables with the model's own fields and values, the operators, the functions and examples made of the model's types, fields and link types.

```xml tyr
<tyr-field name="key">SW-LIST-11</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bd6e3b5e-c958-4a3d-9b3d-1e975cca6720" type="sw-req" status="implemented">
```

### Query builder in plain words

The query builder shall name fields, built-in properties and fixed values as the model's `display:` gives them (a phrase of tyr's such as "Number of links" capitalised in the names' style, a field inside it in lower case unless a label or `words` spells it), tell the query in plain words with them in lower case unless labelled, and match typed text against the plain words and the written text alike. The conditions it keeps, the CEL query it writes and the query it reads back shall keep the names and values as written; with text as written the builder shall name them as written.

```xml tyr
<tyr-field name="key">SW-LIST-13</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5efaac47-d7c4-4e65-9468-01988658cfac" type="sw-req" status="implemented">
```

### Item references

Wherever an item is expected, tyr shall accept its full id, the value of a unique field, or a unique id prefix, and list the candidates when a reference is ambiguous.

```xml tyr
<tyr-field name="key">SW-REF-1</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3c7ee04c-2ee6-4c6e-836f-025198756b9c" type="sw-req" status="implemented">
```

### The item key

An item's key shall be its field called `key`, else its first unique field; a field called `key` shall be refused unless it is unique, so that the field and the key never differ. Wherever items are queried, selected or laid out, the built-in property `key` shall give the item's key, else its short id, so that a key stands in for the id and every item has one.

```xml tyr
<tyr-field name="key">SW-REF-2</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a9bdcaae-969d-4d03-a558-f1b07483fdec" type="sw-req" status="implemented">
```

### A key that nearly matches

When an item reference matches nothing, the refusal shall offer the key it was probably meant to be (`did you mean 'SYS-1'?`): the same but for upper and lower case, else one at most two letters away, of this project, else of a loaded external one as `PROJECT:KEY`. A key with another number is another item and shall not be offered. A query that names a field in the wrong case shall be answered with the field in the same words.

```xml tyr
<tyr-field name="key">SW-REF-3</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="caa36905-40d6-4f87-8f99-8dde42ceb3e5" type="sw-req" status="implemented">
```

### Documents in lists and queries

`tyr list --type tyr-doc` (MCP `tyr_list` with `type: ["tyr-doc"]`) shall list the documents instead of items, with their path as key, title and fields; paths, `--field`, `--select`, `--count`, `--group-by`, `--limit` and a query shall work on them, the query seeing `id`, `type`, `file`, `line`, `title`, `key`, `name`, `dir`, `fields` and each document field. `--field` shall also match the built-in fields (`dir=tests`); a name documents do not have, `tyr-doc` with other types and `--linked-to` shall be refused. A query of items shall see each item's document as `doc` (`doc.key`, `doc.dir`, `doc.owner`; an unset multiple field `[]`), and `tyr show` shall name the item's document with its fields (JSON `doc`) when the document has fields.

```xml tyr
<tyr-field name="key">SW-LIST-7</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="05c2220d-d174-437a-a0d3-4c2d3b1c4648" type="sw-req" status="implemented">
```

### Derived values read like stored ones

A derived field's value shall be read wherever a stored field's is: in queries, `list`'s `select` and `group_by`, layouts, tables and the item key. An item whose template reads a value it does not have shall have no value for the field. `show` shall name the item type's derived fields under `derived` in its JSON and mark them `name =` in its text, where a stored field reads `name:`.

```xml tyr
<tyr-field name="key">SW-LIST-12</tyr-field>
<tyr-link type="refines" target="324e8fac-eb01-4a84-8867-5f94dacf38a1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a1b83ea4-db0f-47f9-afb2-e1032b3038c9" type="sw-req" status="implemented" uses="U7">
```

### Selections

An item type may be marked `selection: true`; the items named by the lists and tables written in its items (the targets of their references and the items their queries find, here or in a project the model lists, as the queries find them now) are their selection, and `tyr model` shall say which types select. `selected("TYPE")` in a query shall be true for an item in the selection of a non-obsolete item of TYPE of the opened project, whichever loaded project the query runs over. tyr shall refuse a TYPE that is no selection type of the opened model, naming the selection types, in a query (before any item is read) and in an `out_of_scope` rule's `items` when the model is read; `tyr check` shall report a query in a selection item that calls `selected` (`invalid-query`), since no selection depends on another: it has no answer (SW-LIST-19), so its list or table shows no rows of it, the item's text as a reader sees it shall show it refused, in a list and in a table (SW-TREF-17), and `tyr ref` shall refuse to write it. Each project's selections shall be computed once per state of the files. A write that changes what a selection item selects shall name the item with what came into its selection and left it, as `check` does, in what it says the check reports after it, and not only count its table or list among those out of date.

```xml tyr
<tyr-field name="key">SW-LIST-15</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eeff6881-84dc-40f4-99e1-336ee13d4cc5" type="sw-req" status="implemented" uses="U7">
```

### A selection that cannot be read

What a selection item selects of a project shall not be known while one of its queries over that project cannot be answered (SW-TREF-13), or, of any project, while it cannot be told which project is asked: a query that names a project the model does not list, whose attributes are malformed, or that names no project and cannot be answered over this one, a reference into a project that is not listed, and a tag in the item that is not read (not closed, misspelt, a broken quote, a list or table without its end); so also while a table in the item has a wrong column (SW-TREF-28). A reference without a target shall make it not known of the project it names, else of any. Nor shall it be known of any project what the items of a selection type select while an item that may be of it is not read as one: its tag is misspelt, cut short or badly quoted, or stands in an item that is not closed; its type is missing or a slip of a selection type's or of no type's name; or its file cannot be read, is not UTF-8, or holds a merge conflict or a code fence or string that is never closed. An item that the tag shows to be of another type or obsolete, or of a type that does not go in such a file, shall say nothing of a selection. A query into a project that is listed but not available shall leave what is selected of the others known. `selected("TYPE")` over a project of which that is not known shall be refused, with the item, its query and the reason, or with the place of what is not read, never answered as if nothing were selected. An `out_of_scope` rule that reads it shall excuse nothing, and `tyr events` and `tyr report --events` shall report it as an error (`invalid-query`) at the query or that place, saying that nothing is left out of the run for it; `tyr check` shall report the query or the tag alone, and give no `link-outside-selection` for links into that project. A selection whose queries are all answered and find nothing is known, and empty.

```xml tyr
<tyr-field name="key">SW-LIST-19</tyr-field>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="16ddf475-ce61-4183-b342-3f1a4a5dfb4d" type="sw-req" status="implemented">
```

### A query that can never match

A CEL query that asks for what the project cannot have finds nothing, or with a negation everything, which reads as an answer. `tyr list` shall refuse such a `query`, over items or documents, and such a `field`, naming what is wrong and the likely name: a name that is neither a variable nor a field of the listed project's model, also where `&&` or `||` would hide it; a string compared with an enum field (`==`, `!=`, `in`, a macro over its values) that no item type gives the field as a value, unless some type has the field as free text; a comparison of an enum field by order that no item type can answer (SW-LIST-20); a string compared with `type` that is no item type of the model; a value of a kind that no type's field, nor the variable, ever holds (text against a number, `true` against a text, any against a link; not the empty text or `null`, which ask for a missing value), with the value to write; and a link type asked for (`links_to`, `linked_from`, the second argument of `reaches` and `reached_by`) that neither the project nor one the model lists defines or uses, unless one that it lists is not available; and a function that answers yes or no (`linked_from`, `links_to`, `reaches`, `reached_by`, `related`, `selected`) used as a list, a number or an item (`linked_from("verifies").size() > 0`), with what to write, but not one compared with or chosen by as a yes or no. For a text by which a value is shown (its label) the refusal shall name the value, and for a field of several values also the list form to use; for a field or item type that another loaded project has, the command that lists that project. MCP, Search in both UIs and the filters of their trees shall refuse it with the same message, `tyr check` shall report it in a `<tyr-query>` as an error (`invalid-query`) at the query's line, its text left as written (SW-TREF-13), and `tyr ref` shall refuse to write one. A value that no type has any more, but items of the listed project still have in a field of one value, shall not be refused in an equality (`==`, `!=`, `in`) by `tyr list` and the operations that take a query (SW-EDIT-25): the items shall be found, with a note that the model has the value no more and how many items still have it (`notes`). Words searches and queries the query builder writes are not affected.

```xml tyr
<tyr-field name="key">SW-LIST-16</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b" type="sw-req"
  status="implemented"
  uses="U3, U7">
```

### Values compared in the model's order

In every query, `<`, `<=`, `>` and `>=` shall compare the values of an enum field by their places in the model's list, as `sort` orders them (SW-LIST-14), never by their letters: of an item's field, its document's or a document's own, also through a macro's variable, `filter`, an index, `? :` and `orValue`, in `tyr list` and every operation, list, table and selection that takes a query, in the exceptions and `out_of_scope` rules of the model with their `sources`, and in the CEL of a derived field. The list shall be that of the item's own type in its own project's model (of a source, its source type's). A text made of the value (`asil + ""`) shall be compared as text, and a field that the item's type holds as text likewise.

A value that the list lacks shall have no place, lowest and highest included: an item with such a value shall match neither the comparison nor its negation, as one without a value, so that no rule excuses it. A comparison that no type can answer shall be refused as SW-LIST-16 refuses an equality, and a rule that holds one shall excuse nothing: with a text that no type's list has, also the empty text and a value the model has no more though items still have it, a number, `true`, `false` or `null`; of two fields whose lists differ; and of an enum field with a field that holds no text; and of an enum field read in a way that tyr does not follow (`{"a": asil}.a`) or by a computed name (`fields[x]`), of which the order is not known. A value written in `? :` may be one of another type's list. The query that `coverage` gives for the uncovered items shall also find those that an exception does not excuse for want of a place.

```xml tyr
<tyr-field name="key">SW-LIST-20</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```
