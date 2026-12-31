# Software requirements: file formats

```xml tyr
<tyr-item id="0781995f-0aa2-4c75-9b0b-b27dac824628" type="sw-req" status="implemented">
```

### One format interface

tyr shall read and write every file format through one interface that gives the file's scan and data views, byte-aligned with the file, and how new tags are laid out; every registered format shall pass the same conformance tests (offsets and line endings kept, tags in comments found and in string literals ignored, edits round-trip).

```xml tyr
<tyr-field name="key">SW-FMT-1</tyr-field>
<tyr-link type="refines" target="7b99f779-e7f9-415f-bc23-00e01d848a05"/>
</tyr-item>
```

```xml tyr
<tyr-item id="987ccdba-1c4d-4dc8-a183-51b9bbe9833f" type="sw-req" status="implemented" uses="U2">
```

### Built-in comment languages

tyr shall have built-in comment formats for markdown, cpp, c, py, js, ts, rust, java, go, csharp, kotlin, swift, shell, yaml, toml, sql and lua, each defined by its comment markers and string-literal rules, the cpp format reading `.cpp .cc .cxx .h .hpp .hh .hxx .ipp .inl .tcc .tpp .ixx .cppm .cu .cuh`. Of the languages whose strings hold code or end in ways of their own these shall be read as the language does, up to 16 within each other:

- shell: a backslash outside quotes, `$'…'`, quotes within `$(…)`, `${…}` and backquotes in `"…"`, here-documents with their word quoted in any way and several on a line;
- js and ts: the code of `${…}` in a template, with its strings, comments and regular expressions;
- kotlin: `"""…"""` without escapes;
- csharp: `@"…"`, with the code of `{…}` in `$@"…"`, and `"""…"""` with as many quotes as open it;
- lua: `[[…]]`, `[=[…]=]`;
- sql: `$tag$…$tag$`, where the body of a function (`AS $$`), a `DO` block or that of an `EXECUTE IMMEDIATE`, also with a comment before it, is code and its comments are read, Oracle's `$$PLSQL_UNIT` and its like open none, `E'…'` with escapes, and no string where MySQL's `DELIMITER` names the tag.

What such an opener does not close shall be read by the plain rule of its quote, in linear time.

```xml tyr
<tyr-field name="key">SW-FMT-2</tyr-field>
<tyr-link type="refines" target="7b99f779-e7f9-415f-bc23-00e01d848a05"/>
</tyr-item>
```

```xml tyr
<tyr-item id="48fc231b-f20e-4fac-aa00-41744680c545" type="sw-req" status="implemented" uses="U2">
```

### Comment formats declared in the model

A file type in the model shall be able to declare a comment format with `comments:` (line markers, block marker pairs, quote characters), instead of `syntax:`; tyr shall read and write items in such files, and report a model error for an invalid declaration.

```xml tyr
<tyr-field name="key">SW-FMT-3</tyr-field>
<tyr-link type="refines" target="7b99f779-e7f9-415f-bc23-00e01d848a05"/>
</tyr-item>
```

```xml tyr
<tyr-item id="77f37c01-2445-45ce-874b-d3bd59ce5253" type="sw-req" status="implemented">
```

### Comment style of new items

tyr shall write new items into every comment format, in line comments (`//`, `///`, `#`) or in a block comment (`/* … */`, with ` * ` continuation lines where the language uses them). The style shall be, in this order: the one a file type sets with `comment:` in the model; else the style of the items already in the file (the anchor item, or the file's last item); else the format's primary style, which is its first line comment. Inside a block comment that stays open after the anchor item, a new item shall continue that comment. Comment markers, doc-comment markers and continuation stars shall not be part of an item's text.

```xml tyr
<tyr-field name="key">SW-FMT-4</tyr-field>
<tyr-link type="refines" target="7b99f779-e7f9-415f-bc23-00e01d848a05"/>
<tyr-link type="refines" target="909cbe54-5fcc-400a-889b-a514d2688fec"/>
</tyr-item>
```
