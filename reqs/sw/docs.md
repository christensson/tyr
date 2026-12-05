# Software requirements: documentation

```xml tyr
<tyr-item id="0ea71a82-b8e0-41f7-92c9-7a619c85f6de" type="sw-req" status="implemented">
```

### Examples

The repository shall ship examples that check clean with `tyr check --strict`, each with a README saying what to try: `brake` and `brake-customer-reqs`, two projects with different models where one links into the other and an item refers to a standard with a link field; `markdown`, a specification whose requirements are each written in the Markdown syntax they describe, showing how tyr presents it; and `tractor` and `tractor-regulations`, the stakeholder level of a product with several engineering disciplines, written by an AI assistant, whose requirements from authorities link into a library of regulations kept as a project of its own.

```xml tyr
<tyr-field name="key">SW-DOC-1</tyr-field>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```
