# Software requirements: documentation

```xml tyr
<tyr-item id="0ea71a82-b8e0-41f7-92c9-7a619c85f6de" type="sw-req" status="implemented">
```

### Examples

The repository shall ship examples that check clean with `tyr check --strict`, each with a README saying what to try: `brake` and `brake-customer-reqs`, two projects with different models where one links into the other and an item refers to a standard with a link field; `markdown`, a specification whose requirements are each written in the Markdown syntax they describe, showing how tyr presents it; and `tractor` and `tractor-regulations`, the stakeholder level of a product with several engineering disciplines, written by an AI assistant, whose requirements from authorities link into a library of regulations kept as a project of its own; and `wiper-platform` and `wiper-vehicle`, a configurable product whose requirements and documents name the features they need, with test results of two rigs, and a project that states its part of it in a selection item and is judged on the product's results for that part.

```xml tyr
<tyr-field name="key">SW-DOC-1</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
<tyr-link type="refines" target="d0c9ab27-4b24-4ca6-a0ae-347ac0b044fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="54d9e751-8e2c-467d-875b-e37699396cd2" type="sw-req" status="implemented">
```

### The guide names the help's flags and keys

The row for each command in `docs/guide/commands.md` shall name every flag the command has, apart from flags listed with a reason, and its synopsis no flag the command lacks; the keys tables of `docs/guide/terminal-ui.md` and `docs/guide/web-ui.md` shall name the keys of each UI's help, and each table no key its UI's help lacks, apart from keys listed with a reason. The whole-model example of `docs/guide/model.md` shall load, every `tyr` command in the `sh` blocks of README and the guide shall parse, a sample of output there that is marked with an example shall be what its command prints in that example, and each perspective's section of the terminal UI's help shall name the number key that opens it.

```xml tyr
<tyr-field name="key">SW-DOC-2</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```

```xml tyr
<tyr-item id="faed23c0-f1d3-4930-a789-edc328865630" type="sw-req" status="implemented">
```

### Documentation from one page

README shall say what tyr is, what it does and what it enables, give an overview of its parts and front ends, how to install it and a short start, and link every document under `docs/` (the decisions through their index, `docs/adr/README.md`, which lists every decision by number and title), each with a line on whom it is for. Every relative link in README, the changelog, each `AGENTS.md` (the root's, whose first lines say to read a crate's before that crate is changed, and those beside the crates and `xtask`), `skills/` and `docs/` shall lead to a file of the repository and, with an anchor, to a heading of that file.

```xml tyr
<tyr-field name="key">SW-DOC-3</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```
