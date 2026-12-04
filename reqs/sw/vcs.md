# Software requirements: version control

```xml tyr
<tyr-item id="b3159d90-1ad6-4bfe-b206-039018dfd8c8" type="sw-req" status="implemented">
```

### Version control in the model

tyr shall use version control only when the model sets `vcs: git`, shall work without it otherwise, and `tyr init` shall set `vcs: git` when the project directory is inside a git repository.

```xml tyr
<tyr-field name="key">SW-VCS-1</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3f17f373-2016-43c0-b2c0-37ca165fcff6" type="sw-req" status="implemented">
```

### Impact of a change

`tyr impact` shall list the items added, modified (its lines changed, or it moved to another file; text moved by changes above it does not count) or removed between two versions, by default the last commit and the working tree including files not committed yet, limited to paths when given, and every item downstream of them or linking to a removed one, nearest first.

```xml tyr
<tyr-field name="key">SW-VCS-2</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="913dddf3-1468-464f-b49e-7a8fe91f86e2" type="sw-req" status="implemented">
```

### History of an item

`tyr log` shall list the commits that changed an item, newest first, following the item by its tags when lines above it move, and shall say when the item has uncommitted changes.

```xml tyr
<tyr-field name="key">SW-VCS-3</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9" type="sw-req" status="implemented">
```

### Clear errors without version control

`impact` and `log`, with an item or without, shall fail with a not-allowed error that says how to set `vcs:` when the model has none or the project is not in such a repository, and with a not-found error when the program cannot be run.

```xml tyr
<tyr-field name="key">SW-VCS-4</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="06f582b8-bc8f-4e29-963b-3ce5fba1cb67" type="sw-req" status="implemented">
```

### History of a project or folder

`tyr log` without an item, or with paths, shall list the commits, newest first and without merges, that added, modified or removed items in the project or under the paths, each with those items as they were in it, after the items changed and not committed yet; `-n` shall limit the number of commits listed. The text format shall print each commit as it is found, and no more history shall be read once `-n` commits are found or the output is closed. One argument that is not an existing path shall be taken as an item.

```xml tyr
<tyr-field name="key">SW-VCS-5</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```
