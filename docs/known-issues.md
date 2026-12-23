# Known issues

The malfunctions and limits of tyr known to affect a classified use (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports; see [validation.md](validation.md)), each with the first version it affects (`found_in`) and, once fixed, the version that fixed it (`fixed_in`). A `malfunction` is tyr doing what its requirements say it must not; a `limit` is a behaviour by design that a team must know and work around, and stays open until a change of design lifts it. `tyr self-test` lists those that affect its own version, as known when it was built; this file, on the main branch, is the current list. A problem is reported in the [issue tracker](https://github.com/christensson/tyr/issues); one confirmed to affect a classified use becomes an item here in the commit that confirms it, and the commit that fixes it sets `fixed_in` and names it in the changelog.

```xml tyr
<tyr-item id="48965f9a-5a26-4967-a3b2-9bdfe43fe49c" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Symbolic links are not followed

An item in a file reached through a symbolic link, or in a directory behind one, is not read: `check` neither validates it nor counts it, and `coverage` neither counts it as a subject nor sees its links. Notice it with `tyr check --unscanned`, which reports a symbolic link to a file or directory outside the project that holds `<tyr-item` as an `unscanned-tag` error. Workaround: keep requirement files in the project as plain files, and pass `--unscanned` in CI.

```xml tyr
<tyr-field name="key">KI-1</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="affects" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31c59493-793f-497d-9f97-d7fb81fa6424" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Nested projects are not read

A directory that holds its own model file is a project of its own: the scan of the project above it does not enter it, so its items are neither checked nor counted there. Notice it with `tyr check --unscanned`, which names a nested project whose model does not load. Workaround: run `tyr check` and `tyr coverage` in each project, or make the nested project an external project of the one above ([Several projects](guide/several-projects.md)).

```xml tyr
<tyr-field name="key">KI-2</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
</tyr-item>
```

```xml tyr
<tyr-item id="85f77d82-2847-441d-ac97-9d016a9892a3" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Hidden and ignored paths are never searched

Files under hidden paths (a name starting with `.`) and paths ignored by `.gitignore` or `.tyrignore` are not read, and `tyr check --unscanned` does not search them either, so an item written there is missed without a word. `--unscanned` itself is opt-in. Workaround: pass `--unscanned` in CI, keep items out of hidden and ignored paths, and review changes to `.gitignore` and `.tyrignore` as model changes; a separate script may count tags there.

```xml tyr
<tyr-field name="key">KI-3</tyr-field>
<tyr-link type="affects" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="affects" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="633cde8d-cd77-46df-a241-8f44cfac408b" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3, U4"
  fixed_in="0.2.0">
```

### `tyr coverage` and `tyr review --list` exit 0 whatever they find

`tyr coverage` exits 0 with items missing their links, and `tyr review --list` exits 0 with suspect or unreviewed links waiting: they report, they do not gate. Workaround: gate on `tyr check --strict`, which fails on missing links and on suspect and unreviewed links, or on the JSON of `coverage` (`covered` equal to `total` for every rule).

```xml tyr
<tyr-field name="key">KI-4</tyr-field>
<tyr-link type="affects" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="03b020b5-bf64-4585-bd18-338360abdd96" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U4">
```

### A review fingerprint does not record who reviewed

A reviewed link holds the fingerprint of its target as it was reviewed, not who reviewed it or when; `tyr link` and `tyr create` write the fingerprint themselves, and `tyr review PATH` confirms every link under a path at once. Workaround: let the approval of the change review and the commit author carry who reviewed, and review a diff that writes fingerprints like any other change.

```xml tyr
<tyr-field name="key">KI-5</tyr-field>
<tyr-link type="affects" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="affects" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce18079c-0ffb-4fcb-9ce0-63df52da1399" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U2, U3">
```

### Rules cannot read a linked item's fields

A model rule applies to an item and its links, never to the fields of the item at the other end: "an approved item links only to approved parents", the inheritance of an integrity level or its decomposition are not model rules, and no check reports a breach. Workaround: a small reviewed script over `tyr list --format json` in CI.

```xml tyr
<tyr-field name="key">KI-6</tyr-field>
</tyr-item>
```

```xml tyr
<tyr-item id="33c160fc-539e-423f-98b8-d8d136d937c9" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### Coverage limited to paths shows a rule on external items as none in scope

`tyr coverage PATH` and `tyr info PATH` count only the items in the paths given; a `require_incoming` rule whose subjects are items of an external project then shows `none in scope`, though this project links to them, and its gaps are not listed. Without paths the rule is counted as usual. Workaround: run `coverage` without paths for the rules on external items, as CI does.

```xml tyr
<tyr-field name="key">KI-7</tyr-field>
<tyr-link type="affects" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="affects" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
</tyr-item>
```

```xml tyr
<tyr-item id="99fbd00f-b3f2-4fa4-a388-2d3104f73691" type="known-issue"
  found_in="0.2.0"
  kind="malfunction"
  uses="U2, U3"
  fixed_in="0.2.0">
```

### The copy of a duplicate id is also reported as missing its links

When two items share an id (an item copied with its tag), the later is reported as `duplicate-id`, and the links that point to the id count only for the first, so the copy is also reported as missing its incoming links, by `check` (`missing-incoming-link`) and by `coverage`. The check fails on the `duplicate-id` error in any case, so no error is passed over; the extra findings go once the copy has an id of its own. Workaround: fix the `duplicate-id` first (give the copy a new id: delete its `id` attribute and run `tyr check --fix`).

```xml tyr
<tyr-field name="key">KI-8</tyr-field>
<tyr-link type="affects" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="998de2f8-6529-4126-a9a4-30abaac2a4b1" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### An exception's query counts links of other projects by name

A link requirement's exception whose query asks for links, such as `linked_from("reviews")`, reads the links of every loaded project by the name of the link type alone, as every query does; coverage counts a link from another project only when its types are this model's (SW-PROJ-11). So a project this one lists, with a link type of its own that has the same name, can excuse an item from the link. Notice it in `tyr coverage`, which counts the excepted items under their reason, and list them with `tyr list -q QUERY`. Workaround: write the exception over a field of the item (`verified_by == "review"`).

```xml tyr
<tyr-field name="key">KI-9</tyr-field>
<tyr-link type="affects" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3ae9a2b-f18f-410c-b08a-f8ff92cc6d1c" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### Links from a project not available that this model links into read as missing

When a project is not available, `check` and `coverage` leave an item without its incoming link open, since that project may hold it (SW-PROJ-12), but not when this model's own rules name the project (a link rule or an event type into it): it is then taken for one this project only uses, and the item is reported as missing the link even where that project also links to it. Nothing is wrongly shown as covered. The other way round, a project no rule names but that does not use this one either (only references go to it) leaves such an item open: `tyr check` then passes with the warning, where `--strict` fails. Notice it by the `external-unavailable` warning beside the missing links. Workaround: make the project available (`tyr projects`).

```xml tyr
<tyr-field name="key">KI-10</tyr-field>
<tyr-link type="affects" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1b17b151-6569-42cb-bbaa-f66a4c577de6" type="known-issue"
  found_in="0.2.0"
  kind="limit"
  uses="U3">
```

### Two projects with one id are taken for the same

A project is known by its `id` alone, so that checkouts in different places are one project. If a project that uses this one took its types from another directory whose model has the same id but other definitions, its links count here by the types' names and that id (SW-PROJ-11). The checks of that project find it: a link into this project is a `dangling-link` there. Workaround: give each project an id of its own, run `tyr check` in every project, and compare the model hashes in the stamps of their reports.

```xml tyr
<tyr-field name="key">KI-11</tyr-field>
<tyr-link type="affects" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"/>
</tyr-item>
```
