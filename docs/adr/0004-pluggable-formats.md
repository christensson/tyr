# ADR 0004: Pluggable file formats

Status: accepted (2026-12).

## Context

File syntaxes were a closed `Syntax` enum. Its values were matched in seven files, a
hand-written lexer had per-language branches, and the editor had eight Markdown special
cases. Adding a language meant touching all of them.

## Decision

- A `Format` trait gives a file's scan and data views, byte-aligned with the file, and a
  `Layout`: whether Markdown block rules apply, and which line-comment marker new items are
  written behind. A `Registry` holds the built-in formats by name, with aliases.
- `MarkdownFormat` is one implementation. `CommentFormat` is the other: one table-driven
  lexer configured by a `CommentSpec` (line comments, block comments with nesting and doc
  markers, and string rules for plain quoted, triple-quoted, Python, Rust and C++ raw
  strings).
- Built-ins: markdown, cpp, c, py, js, ts, rust, java, go, csharp, kotlin, swift, shell,
  yaml, toml, sql, lua.
- `tyr-model.yaml` can declare a comment format with `comments:` (line markers, block
  pairs, quote characters) instead of `syntax:`.
- A conformance suite runs over every registered and declared format: offsets and line
  endings kept, tags found in comments and ignored in strings, and create, link, unlink
  and id assignment round-trip.

## Consequences

- A new comment language is one data entry, or a few lines in the model. Other formats
  implement four methods (`name`, `default_extensions`, `views`, `layout`).
- New items can be written in every comment style a format offers (line or block, with or
  without a doc marker). The style comes from the file type's `comment:` setting, else
  from the items already in the file, else the format's first line comment.
- Output for the previous six syntaxes is byte-identical to the old lexer. This was
  checked on the repository, the example, and about 650 real source files with injected
  tags.
