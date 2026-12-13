# Example: brake controller

A small tyr project. Try, from this directory:

```sh
tyr check
tyr info
tyr coverage
tyr list -q 'asil == "D"'
tyr trace SYS-BRK-1
tyr tui SW-BRK-1
```

`SYS-BRK-1` refers to the standard it follows with a `url` field (`standard`, see
`tyr-model.yaml`). `tyr show SYS-BRK-1` prints it; in `tyr tui SYS-BRK-1` it is underlined,
and `u` or a click opens it in your browser. A query can use its parts:

```sh
tyr list -q 'standard.url.contains("ISO_26262")'
```

The customer's requirements are a second project with its own model, in
[`../brake-customer-reqs`](../brake-customer-reqs). This project lists it under `externals`
and its system requirements link to the customer's with `satisfies`:

```sh
tyr projects                           # both projects and where they were found
tyr list --project brake-customer-reqs # the customer's requirements
tyr trace SW-BRK-1 --up                # up to the customer requirement
tyr show CUS-BRK-2                     # a customer requirement and what satisfies it
```

Links are reviewed: `satisfies`, `refines` and `verifies` have `review: true` in the
model, so each link records the fingerprint of its target as it was reviewed:

```xml
<tyr-link type="refines" target="7712bd70-…" reviewed="v2:sha256:ddcaac33df16733a"/>
```

Change the text of `SYS-BRK-1` and the links to it turn suspect (`status` has
`suspect: false`, so approving an item does not):

```sh
tyr check                     # warning[suspect-link] on SW-BRK-1 and the latency test
tyr review                    # the links to review
tyr review SW-BRK-1           # reviewed: record SYS-BRK-1 as it is now
```

[`requirements/overview.md`](requirements/overview.md) holds no item: it refers to the
requirements with `<tyr-ref>` tags, inline and in a `<tyr-list>`, and `SW-BRK-2` and the
test in `src/lib.rs` refer to the item they follow the same way. tyr writes their text, a
link in Markdown and plain text in code; change a referred item's title and `tyr check`
reports the reference as stale until `tyr check --fix` rewrites it. Its last list holds a
`<tyr-query>`: the requirements not yet approved, which tyr finds and writes into the file;
approve one, and `tyr check` reports the list as stale until `tyr check --fix`. Its last
section is a `<tyr-table>`: the system requirements with their title and ASIL, a row each,
which tyr writes as a pipe table:

```sh
tyr doc                       # overview.md listed with its references, lists and table
tyr info                      # the references counted
```

Item texts are ordinary Markdown: `SW-BRK-1` holds a table and `SYS-BRK-2` a list, which
`tyr tui` renders (`v` shows the text as written). [`../markdown`](../markdown) is a
specification of how tyr shows Markdown, each requirement written in the syntax it
describes.

Documents have fields of their own: the model declares `owner` and `status` under
`documents:`, and [`requirements/system/brake.md`](requirements/system/brake.md) gives them
in its `<tyr-doc>` tag. Documents are listed and queried as items of the built-in type
`tyr-doc`, and an item's query sees its document as `doc`:

```sh
tyr list --type tyr-doc --select key,owner,status   # the documents and their fields
tyr list -q 'doc.status == "approved"'             # the items of approved documents
tyr set requirements/software/brake-sw.md owner="Brake team" status=draft
```
