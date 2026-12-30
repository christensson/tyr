# How to write a requirement

Whole, in one block:

```xml
<tyr-item id="00000005-0000-4000-8000-000000000001" type="req" key="R-5">
Text.
</tyr-item>
```

Half of it, without an id:

```xml
<tyr-item type="req">
```

Text.

```xml
</tyr-item>
```

As a document has it:

````markdown
```xml tyr
<tyr-item id="00000006-0000-4000-8000-000000000001" type="req" key="R-6">
```

### An example

The pump shall stop within 6 s.

```xml tyr
</tyr-item>
```
````
