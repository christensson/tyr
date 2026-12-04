# Example: brake controller

A small tyr project. Try, from this directory:

```sh
tyr check
tyr stats
tyr list 'asil == "D"'
tyr trace SYS-BRK-1
tyr tui --id SW-BRK-1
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
