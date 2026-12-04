# Example: brake controller

A small tyr project. Try, from this directory:

```sh
tyr check
tyr stats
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

Item texts are ordinary Markdown: `SW-BRK-1` holds a table and `SYS-BRK-2` a list, which
`tyr tui` renders (`v` shows the text as written). [`../markdown`](../markdown) is a
specification of how tyr shows Markdown, each requirement written in the syntax it
describes.
