# Example: Markdown in tyr

A short specification of how tyr shows requirements written in Markdown. Each requirement
is written in the syntax it describes: the table requirement contains a table, the list
requirement is a list, and so on. Try, from this directory:

```sh
tyr check --strict
tyr tui MD-7          # the table, rendered; v shows the text as written, u opens its ref
tyr show MD-7         # the text as written
tyr trace MD-0 --down # every feature requirement refines MD-0
tyr list -q 'status == "draft"'
```

| Requirement | Shows |
|---|---|
| MD-0 | the need they all refine: Markdown shown readably, nothing lost |
| MD-1 | headings, and where an item's title comes from |
| MD-2 | emphasis and strikethrough |
| MD-3 | inline code and code blocks |
| MD-4, MD-5 | bullet, numbered and task lists |
| MD-6 | quotes |
| MD-7 | tables with column alignment |
| MD-8 | links and autolinks |
| MD-9 | images: the picture in the web UI, its description in a terminal; one is missing on purpose |
| MD-10 | rules and hard line breaks |
| MD-11 | what is shown as written: raw HTML, extensions only one forge knows |
| MD-12 | tags in code are examples, not items |
| MD-13 | alerts |
| MD-14 | footnotes |
| MD-15 | bare web addresses, shown as links |
| MD-16 | math: drawn in the web UI, shown as its source in a terminal; one formula is not drawn on purpose |
| MD-17 | diagrams, shown as their source |
| MD-18 | references to other items, inline and as a list |
| MD-19 | the model's autolinks: `BUG-42` shown as a link to the issue tracker (example.com) |

The `ref` field of most requirements is a link field (`type: url`) to the section of the
CommonMark or GitHub Flavored Markdown specification it follows.
