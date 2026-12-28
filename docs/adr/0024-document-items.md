# ADR 0024: Documents as items of a built-in type

Status: accepted (2026-12). Amends ADR 0010 for document ids.
Amended by ADR 0039 (which files open as documents).

## Context

A document (a file with items, references, lists or a `<tyr-doc>` tag) was only a path.
Projects want to describe documents as they describe requirements: an owner, a status, a
version; and to find the items of a released document, or the documents of one owner,
with the same queries. Items written inside other items, as a second structural relation,
were considered and left out (below).

## Decision

- **A built-in item type, `tyr-doc`.** Every document is one, with the built-in fields
  `name` (file name), `key` (its path in the project) and `dir` (its directory). The model
  declares further fields under `documents: fields:` as an item type declares its own;
  `documents: paths:` limits where required fields are checked.
- **Names starting with `tyr-` are tyr's own.** The model refuses item types, link types
  and fields named so. The document tag's built-in attributes are `id` and `tyr-layout`
  (formerly `layout`, renamed without a transition: tyr had no outside users), so a field
  never meets them. `doc`, `parent` and `children` are reserved field names.
- **Fields are attributes of `<tyr-doc …/>`.** The tag stays self-closing, once per file,
  outside items. `tyr set PATH NAME=VALUE` writes them, adding the tag where there is none
  (Markdown: below the first heading; a source file: a line comment at the top). In
  Markdown the tag follows the file type's `tags` style as item tags do: `tag-style` warns
  about a plain one under `fenced` (a fenced one under `hidden`), and `tyr check --fix`
  rewrites it, in a block of its own or with the item tags it stands next to.
- **The id is optional.** A document is known by its path; `<tyr-doc id="UUID">` may give
  it an id, checked as an item's (a UUID, unique among items and documents). Nothing
  writes one on its own.
- **Queryable, not linkable.** `tyr list --type tyr-doc` lists documents (fields, select,
  count, group-by, a query over their variables); a query of items sees `doc`; `show` and
  `doc` name the fields. A `<tyr-link>` to a document is refused (`dangling-link` says
  why), and coverage does not count documents.
- **Kept apart from `Project::items`.** About 150–180 places iterate the items and assume
  a tag of its own: an id to write, text, links, fingerprints, edits. Documents are
  `Project::docs` instead, each item naming its document (`Item::doc`), and each operation
  that offers documents does so on purpose.
- **History lists them (amended 2026-12).** `log`, `diff`, `impact` and the reports on a change
  list a document whose own fields changed as a row of type `tyr-doc`, with the old and new
  values. It affects nothing downstream and makes no link suspect. A document is the same in
  two versions by its path, unless both tags give an id and these differ; else by its id;
  else when the new file holds more than half of the items of the one that went; else,
  without items, by its text. One without fields is not listed, nor a change of `id` or
  `tyr-layout` alone: they are tyr's own, and say nothing of the document.

## Not done: items inside items

An item written inside another item would have been its child. A missing `</tyr-item>`
would then no longer be an error at the next item (`nested-item`) but silently make every
later item a child; moving a closing tag would change ownership and fingerprints without a
diagnostic; and the depth cannot be seen in rendered Markdown. Decomposition is already
expressed by typed links (`refines`), which are reviewed, cross documents and are checked
by coverage. Grouping inside a document is given by headings; a derived, read-only
`section` (an item's heading path) may come later.

## Consequences

- Front ends name documents by path and show their fields; a document's own fields are
  edited through the core `set`, as an item's are.
- A link type or item type named `tyr-…` in an existing model must be renamed.
- Front ends also open Markdown files without items yet, to make items of their text
  (ADR 0039); they count as documents once they hold one.
