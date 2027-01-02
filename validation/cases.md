# Validation cases

Each case of `validation/cases` is a small project with a fault, usually beside a near miss that must not be reported, and the reports it must give (`expected.json`). These are the reports of `check`, `coverage`, `info` and `report`, of `review --list` for a model that reviews links, and of `events` for a case with a run's files (`--events`). Each item below describes one case: its fault, its near miss, what is expected and the malfunction of tyr it would reveal, and it verifies the requirements the case pins. The requirements of the classified uses (field `uses`: U2 structure and fields, U3 coverage, U4 suspect links, U5 reports, U7 outcomes from events) each have at least one case; `validation/index.json` lists them by use, for the binary to carry (`tyr self-test`).

```xml tyr
<tyr-item id="dd461d98-f900-4257-8646-ed618482dfcd" type="case">
```

### What is checked over every case

Every case is run in a directory of its own, the model at its root found as the project, and gives `check`, `coverage`, `info`, `report` and, with `--events`, `events` as JSON objects, each compared whole with its `expected.json`: every diagnostic with its code, severity, place, item and message, the counts, the coverage of each rule with its uncovered items, what `info` counts, and the baseline report with its manifest (tyr's version and build left out), verdicts, items with their hashes, trace matrices and what is open. A change case (`report-change-*`) holds its base in `base/`: its history is built in git when it runs, and it gives `report --base HEAD` and `report --since HEAD` instead. A case of links reviewed in an earlier version (`review-*`) holds that version in `base/` in the same way, and gives `review --list` instead. Paths are relative to the project and written with `/`; CI runs every case on Linux, macOS and Windows against the one `expected.json`. `tyr self-test` runs every case through the binary it is, as separate processes with `--format json` and tyr's environment variables cleared, compares each report and exit status, and runs it twice, the two reports the same; first a control case whose expected report is wrong on purpose, which it must find to differ.

Malfunction it reveals: a report that differs between systems, a path written with `\`, or a field of the JSON lost, renamed or added without a case saying so.

```xml tyr
<tyr-field name="case">*</tyr-field>
<tyr-link type="verifies" target="63192457-75ca-4ffd-9ff7-91138bca2a03"/>
<tyr-link type="verifies" target="282b3a55-8604-4b5d-ac10-b637776107a7"/>
<tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"/>
<tyr-link type="verifies" target="430f6f47-3f8e-48a5-a9b6-d01b99596632"/>
<tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"/>
<tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
<tyr-link type="verifies" target="c45c2b5b-ca82-4af9-b793-141727e33326"/>
<tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bb1135d3-65fc-4a9e-b48f-b2c8c81e7e86" type="case">
```

### Blank values of a unique field are no duplicates

Fault: none; the case holds only near misses.

Near miss: Three items of a type with a unique `key`: one has `key=""`, one `key=" "`, one no key at all.

Expected: `check` reports nothing; `coverage` has no rules.

Malfunction it reveals: An empty or blank value compared for uniqueness, so that `duplicate-unique-value` is reported between items that have no key.

```xml tyr
<tyr-field name="case">blank-unique-values</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cd4e7d7c-769f-476d-80ca-2c283a44ede6" type="case">
```

### An empty or blank required field is missing, not invalid

Fault: A required string `owner` is `""` in one item and `" "` in another; a required int `level` is `""` in a third.

Near miss: A fourth item has every required field and an empty `size`, an int field that is not required.

Expected: Three `missing-field` errors (`required field ... is empty`), one per faulty item, and nothing for the fourth.

Malfunction it reveals: A blank value taken as given, or an empty int checked as a number (`invalid-field-value`), or an empty optional field reported.

```xml tyr
<tyr-field name="case">blank-values</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3ff3b754-a56c-4585-ae13-12e0d3bb842d" type="case">
```

### A link of an alternative name covers the rule

Fault: A requirement has no link of the rule's name or of its `any_of` alternative.

Near miss: One requirement is verified by a test, one inspected by an analysis, the alternative.

Expected: Both count as covered; the third, `R-3`, is reported missing by `coverage` (2 of 3) and by `check` (`missing-incoming-link`, an error), also with `--rule inspects`.

Malfunction it reveals: Alternatives ignored, so that a covered item is reported missing or an uncovered one passes; or `--rule` failing to keep a rule whose `any_of` names the link.

```xml tyr
<tyr-field name="case">coverage-any-of</tyr-field>
<tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8b33f0c2-f09a-44b1-9949-e2655491ed70" type="case">
```

### Items excepted from a required link

Fault: `R-2` is to be verified by a test and has none, `R-5` is not applicable but gives no rationale as its exception asks, nobody said how `R-6` is verified, and `R-7` is verified by an analysis, which no exception names.

Near miss: `R-3` is verified by a review and `R-4` is not applicable with its rationale; each is excepted by an exception of the rule, and has no test.

Expected: `check` reports `missing-incoming-link` on `R-2`, `R-5`, `R-6` and `R-7` only; `coverage` counts 1 of 5 and, apart, one item under each exception with its reason.

Malfunction it reveals: An item no exception names, or without a value, left out of the gaps; or an excepted one counted as covered.

```xml tyr
<tyr-field name="case">coverage-except</tyr-field>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c7c332b7-d7f3-47d5-a529-dc24e3931541" type="case">
```

### An exception by the order of an enum's values

Fault: the exception asks for `status <= "draft"`; `R-2` is approved, the last value of the list though its letters come before `draft`, and has no test; `R-4` has a value that the list lacks, which also comes before `draft` by its letters; the status of `R-5` was never said.

Near miss: `R-1` is a draft and needs no test; `R-3` is in review and has one.

Expected: `check` reports `missing-incoming-link` on `R-2`, `R-4` and `R-5`, and `invalid-field-value` on `R-4`; `coverage` counts 1 of 4 and, apart, `R-1` under the exception, and its query for the uncovered items also finds `R-4`; `--strict` is not met.

Malfunction it reveals: Values compared by their letters, so that an approved requirement without a test is excused, or a value without a place taken for the lowest.

```xml tyr
<tyr-field name="case">coverage-except-order</tyr-field>
<tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"/>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ee7e8c56-61f5-4149-bbc0-2c618e5427f6" type="case">
```

### An exception does not excuse an item without a value

Fault: The exception's query is `!("test" in kinds)`; `R-2` has a test among its kinds and `R-3` has no kinds at all, `R-4` a list without a value (`kinds=","`), and no test verifies them.

Near miss: `R-1` is verified by a review only and is excepted.

Expected: `check` reports `R-2`, `R-3` and `R-4`; `coverage` counts 0 of 3 with one item excepted.

Malfunction it reveals: A list that is not set read as an empty one, so that a requirement nobody decided on disappears from the gaps.

```xml tyr
<tyr-field name="case">coverage-except-multiple</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9071610c-0710-4dcd-82c8-d1fa4c9001fd" type="case">
```

### Exceptions of an outgoing rule with alternatives

Fault: `R-4` comes from a need and links to nothing; `R-5` does not say where it comes from.

Near miss: `R-1` and `R-2` have one of the two links that meet the rule; `R-3` is internal, which the rule's exception names.

Expected: `check` warns `missing-outgoing-link` on `R-4` and `R-5`; `coverage` counts 2 of 4, one item excepted.

Malfunction it reveals: `except` ignored beside `any_of`, or on `require_outgoing`.

```xml tyr
<tyr-field name="case">coverage-except-outgoing</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="431c4d78-b9d7-420b-bfca-5e8b74aec9a0" type="case">
```

### Exceptions over another project's items

Fault: `PRD-3` of the project `product`, which nobody said how to verify, has no test in this one.

Near miss: `PRD-2` is verified by a review, by the field of its own project, and is excepted.

Expected: `check` reports `PRD-3` only; `coverage` counts 1 of 2, one item excepted.

Malfunction it reveals: An exception that is not applied, or excuses all, over the items of another project.

```xml tyr
<tyr-field name="case">coverage-except-external</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a7fc7e13-38db-435d-8ea0-6d5c377ca947" type="case">
```

### Another customer's link asks for none here

Fault: `PRD-2` of the product is needed by `other` alone, a customer that only the product lists; the exception excuses what no link `met_by` names.

Near miss: `PRD-3` is needed by `part`, which the opened model lists itself, and nothing here is allocated to it.

Expected: `check` reports `PRD-3` only; `coverage` counts 1 of 2, one item excepted; `other` named nowhere.

Malfunction it reveals: A gap, or an excuse, that comes from another customer of the product.

```xml tyr
<tyr-field name="case">coverage-except-unlisted</tyr-field>
<tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"/>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6781e8b3-b879-42df-b2c8-956deb2b97b3" type="case">
```

### An exception reads a field that one of its types lacks

Fault: `PRD-1` of the project `product` and `R-6` here have no test; the type of `PRD-1` has no field `verified_by`, which the exception reads.

Near miss: `R-3` is verified by a review and is excepted.

Expected: `check` reports `PRD-1` and `R-6` and nothing about the exception; `coverage` counts 0 of 2, one item excepted.

Malfunction it reveals: A valid exception reported as wrong, or an item excepted for want of the field.

```xml tyr
<tyr-field name="case">coverage-except-mixed</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3cbc480f-8a54-47f7-ad9b-c738daafecac" type="case">
```

### An excepted item that has the link all the same

Fault: none; `R-3` is verified by a review and a test verifies it too.

Near miss: `R-4` is verified by a review and has no test.

Expected: `check` reports nothing; `coverage` counts 1 of 1 and 2 items excepted, and names `R-3` as having the link.

Malfunction it reveals: An excepted item with a link counted as covered, so that the share is of other items than those that need the link; or the link not told.

```xml tyr
<tyr-field name="case">coverage-except-linked</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3e3541c3-d456-4d1a-aaad-9d6fbf7d1ba6" type="case">
```

### A rule that excepts every item is not met

Fault: The rule's exception is `true`; the case runs with `--strict`.

Near miss: none.

Expected: `coverage` counts 0 of 0 with one item excepted and no share, and exits 1; `check` reports nothing.

Malfunction it reveals: A gate emptied by an exception that is too broad, and passing.

```xml tyr
<tyr-field name="case">coverage-except-all-strict</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dbe72164-3d4c-42b0-acfe-1d778d9ff08f" type="case">
```

### A rule per way of verifying

Fault: `R-4`, verified by a review, has no review record; `R-7`, verified by an analysis, no test; `R-6`, which nobody said how to verify, neither.

Near miss: `R-1` has its test and `R-3` its review record; each is excepted from the other rule.

Expected: `check` reports `R-4` for `reviews`, `R-7` for `verifies` and `R-6` for both; each rule counts 1 of 3, two items excepted.

Malfunction it reveals: The exception of one rule applied to another.

```xml tyr
<tyr-field name="case">coverage-except-two-rules</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3368fe2f-ddb4-4d02-9d28-31a920aa71dc" type="case">
```

### An exception that names no value of its enum

Fault: An exception's query compares `verified_by` with `reveiw`, which is none of its values.

Near miss: none; a model is refused as a whole.

Expected: Every command fails with the model error, which names the values and `review`.

Malfunction it reveals: An exception that can never apply taken without a word.

```xml tyr
<tyr-field name="case">invalid-exception</tyr-field>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="12b8ddbf-5e4f-434c-be65-4f11466b5a50" type="case">
```

### An exception that names no value of another project's enum

Fault: An exception over `product`'s requirements compares `verified_by` with `reveiw`, which is none of its values there.

Near miss: `PRD-1` has its test and is not reported.

Expected: `check` reports `invalid-query` at the model file, naming `review`, and `missing-incoming-link` on `PRD-2` and `PRD-3`: the exception excuses nothing.

Malfunction it reveals: A mistake that cannot be seen when the model is read never told.

```xml tyr
<tyr-field name="case">invalid-exception-external</tyr-field>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c5cb0305-93a3-4012-b96d-72b292f99724" type="case">
```

### An exception that asks for a link type that no project has excepts nothing

Fault: Exception (a) names `verifes`, which is no link type, so that `!linked_from("verifes")` is true of `R-1`, which has no test.

Near miss: Exception (b) names `reviews`, which is one: `R-2`, reviewed, needs no test.

Expected: `check` reports `invalid-query` at the model file, naming `verifies`, and `missing-incoming-link` for `R-1`; `coverage` counts one item excepted, `R-2`.

Malfunction it reveals: A gap excepted by a misspelt link type, with coverage at 100 %.

```xml tyr
<tyr-field name="case">except-link-type</tyr-field>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
</tyr-item>
```

```xml tyr
<tyr-item id="baa315f0-2510-4062-a3ba-dfc068f06eb1" type="case">
```

### An exception that fails on an item is told

Fault: The exception is `!safe`, and `R-1` has `safe="maybe"`, which is neither true nor false: the exception has no answer about it.

Near miss: `R-2` has `safe="false"`: it is excepted.

Expected: `check` reports `missing-incoming-link` for `R-1` and `invalid-query` at the model file, naming `R-1`, beside the value itself; the query `coverage` gives for the rule lists `R-1`.

Malfunction it reveals: A gap that the query offered for it does not list.

```xml tyr
<tyr-field name="case">exception-wrong-value</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0eccae6d-567c-4193-9948-3b8ed7692ad1" type="case">
```

### A rule naming no type applies to items of every type

Fault: The link `owned_by` has no `from` or `to` and `require_outgoing: true`; requirement `R-2` has no such link.

Near miss: `R-1` and a `note` each have an `owned_by` link, so the note, of another type, is a covered subject too.

Expected: One `missing-outgoing-link` error on `R-2`; `coverage` counts 2 of 3, for `any`, with no other types.

Malfunction it reveals: A typeless rule applied to no items or only to some types, giving a wrong total or missing `R-2`.

```xml tyr
<tyr-field name="case">coverage-any-type</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="788cf976-5938-439f-8c1e-e3028c83ddb3" type="case">
```

### Coverage counts items in every file format alike

Fault: Requirement `R-2` sits in a C++ comment and `R-3` in a Python comment; no test verifies them.

Near miss: `R-1` is in Markdown `xml tyr` blocks and is verified by a test written in a C++ block comment.

Expected: Two `missing-incoming-link` errors, on `src/a.cpp` and `src/b.py` at their comment columns; `coverage` counts 1 of 3.

Malfunction it reveals: Items or links in source comments left out of coverage, or a link from a comment not counted, giving a wrong count or a missed fault.

```xml tyr
<tyr-field name="case">coverage-every-format</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"/>
<tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
<tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b6f3b479-fdbe-406e-9884-12978ab146e8" type="case">
```

### Items of an external project are subjects of a rule on their type

Fault: A `require_incoming` rule names the external type `up:need`; need `N-2` in project `up` has no `satisfies` link from this project.

Near miss: `N-1` is satisfied by `R-1`; `N-3` is obsolete and not counted.

Expected: One `missing-incoming-link` error on `up:N-2`, in `[up] n.md`; `coverage` counts 1 of 2.

Malfunction it reveals: External items not counted for the rule, so `N-2` passes, or the obsolete external item counted.

```xml tyr
<tyr-field name="case">coverage-external-subject</tyr-field>
<tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b20a53b7-1bc5-44bc-9cdb-bebb4ec203f7" type="case">
```

### An obsolete item covers no item of another project

Fault: Need `N-1` in project `up` is satisfied only by `R-1`, which is obsolete.

Near miss: `N-2` is satisfied by the same obsolete `R-1` and by the current `R-2`.

Expected: One `missing-incoming-link` error on `up:N-1`, in `[up] n.md`; `coverage` counts 1 of 2.

Malfunction it reveals: A link from an obsolete item counted as cover for an item of another project, though not for one of its own.

```xml tyr
<tyr-field name="case">coverage-external-obsolete</tyr-field>
<tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9a015637-caae-43c6-9d7f-ad618db92d07" type="case">
```

### A link into an external project covers, unless its target is obsolete

Fault: `R-2` links only to an obsolete external need; `R-3` has no link at all.

Near miss: `R-1` links to a current need in project `up` and is covered.

Expected: `missing-outgoing-link` errors on `R-2` (naming the obsolete link that does not count) and `R-3`, plus a `link-to-obsolete` warning on `R-2`'s link; `coverage` counts 1 of 3.

Malfunction it reveals: A link into another project not counted, or a link to an obsolete external item counted as cover.

```xml tyr
<tyr-field name="case">coverage-external-target</tyr-field>
<tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="77b4dd04-c460-47a7-bfb4-774170e4254a" type="case">
```

### A required incoming link is missing on an unverified item

Fault: Requirement `R-2` has no `verifies` link from a test.

Near miss: `R-1` is verified by a test.

Expected: One `missing-incoming-link` error on `R-2`; `coverage` counts 1 of 2 (50 %).

Malfunction it reveals: The basic incoming rule not applied, or a covered item reported.

```xml tyr
<tyr-field name="case">coverage-incoming</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ef06909a-08b6-4e1c-93d9-aeb57ea1eb72" type="case">
```

### A link written by key gives no coverage until fixed

Fault: A test links to `R-1` by its key (`target="R-1"`) rather than its id.

Near miss: The same test links to `R-2` by id, which covers it.

Expected: One `link-by-key` error naming the id that `tyr check --fix` writes; `coverage` lists `R-1` as uncovered (1 of 2), with no `missing-incoming-link` for it.

Malfunction it reveals: A link by key counted as cover, or reported twice (also as a missing link), or not reported at all.

```xml tyr
<tyr-field name="case">coverage-link-by-key</tyr-field>
<tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4d81e62b-827a-418b-9100-682e5dbcdf87" type="case">
```

### Links in a cycle still cover their items

Fault: `R-1` and `R-2` refine each other, `R-3` refines itself, and `R-4` refines nothing.

Near miss: The items in cycles each have an outgoing `refines` link, so they are covered.

Expected: Two `link-cycle` warnings (`R-1 → R-2 → R-1` on `R-2`, `R-3 → R-3` on `R-3`) and one `missing-outgoing-link` error on `R-4`; `coverage` counts 3 of 4.

Malfunction it reveals: A cycle missed or reported twice, a self-link not seen as a cycle, or items in a cycle treated as uncovered.

```xml tyr
<tyr-field name="case">coverage-link-cycle</tyr-field>
<tyr-link type="verifies" target="fc356e8c-6451-4f9b-abf1-71e43cf13722"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a5ec297f-9d00-4521-8e40-33bea284e176" type="case">
```

### A rule over no items is not called met

Fault: The model has a `require_incoming` rule, but the project holds no item.

Expected: `check` gives a `no-items` warning on `tyr-model.yaml`; `coverage` gives the rule a total of 0 and no `percent`.

Malfunction it reveals: A rule over nothing reported as 100 % covered, or an empty project passing without a warning.

```xml tyr
<tyr-field name="case">coverage-none-written</tyr-field>
<tyr-link type="verifies" target="28009434-ea4b-4c9c-891f-dc8ee79e9fb0"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31876cb6-2bd1-4cd5-b6be-1303211c432b" type="case">
```

### Items decided, and items that are not

Fault: `R-4` has no `status`, and `R-5` has `Approved`, which the model does not have.

Near miss: `R-6` is approved and obsolete; `N-2` holds `approved` in `markets`, a field of several values; `T-1` has `late`, a value of a type without `done`: none of them is counted as done.

Expected: `info` counts `req` by `status` (5 items, 2 done, 1 without a value, 1 with an unknown one), `review` by `outcome` (2, 1 done), and `need` by `state` (2, 1 done) and by `agreed` (2, none done, 1 without a value); `note` is not counted.

Malfunction it reveals: A requirement counted as approved that nobody approved.

```xml tyr
<tyr-field name="case">info-done</tyr-field>
<tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5ffa4a7c-a0f8-4677-b803-b173fddf8199" type="case">
```

### Items decided by another project's type

Fault: `N-1`, of an item type taken from the project `up`, is a draft that nobody has seen.

Near miss: `UP-1`, the item of that type in `up`, is approved and seen: an item of another project, which this one does not count.

Expected: `info` counts `req` by `state`, whose type is taken from `up` (2 items, 1 done), and `need` by `status` and by `seen`, whose type stands on the field (1 item, 0 done in both).

Malfunction it reveals: A project's requirements counted as decided by the items of the project it takes the type from, or not counted because the type is not its own.

```xml tyr
<tyr-field name="case">info-done-shared</tyr-field>
<tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"/>
<tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d6865715-c7c7-4d2e-acfc-219d2d8a8b28" type="case">
```

### Obsolete items neither need nor give coverage

Fault: `R-1` is verified only by an obsolete test.

Near miss: `R-2` is obsolete and has no link: not counted. `R-3` is verified by a current test.

Expected: One `missing-incoming-link` error on `R-1`; `coverage` counts 1 of 2, leaving `R-2` out.

Malfunction it reveals: An obsolete test counted as cover, or an obsolete requirement counted as a subject and reported.

```xml tyr
<tyr-field name="case">coverage-obsolete-ends</tyr-field>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="91b689fa-56cd-4c73-bc54-73653a0de845" type="case">
```

### A link only to an obsolete item does not cover

Fault: `R-1` refines only `S-1`, which is obsolete.

Near miss: `R-2` refines the current `S-2` and is covered.

Expected: A `missing-outgoing-link` error on `R-1` that names the link to `S-1` as not counting, and a `link-to-obsolete` warning on that link; `coverage` counts 1 of 2.

Malfunction it reveals: A link to an obsolete target counted as cover, or the message not saying why the link does not count.

```xml tyr
<tyr-field name="case">coverage-obsolete-target</tyr-field>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="186a04cd-3205-49fd-bb77-f5cc3f6fb9e3" type="case">
```

### A required outgoing link is checked on the source, not the target

Fault: A test has no `verifies` link, under a `require_outgoing` rule.

Near miss: Requirement `R-1`, the target, needs nothing; the other test links to it.

Expected: One `missing-outgoing-link` error on the unlinked test, named by its id; `coverage` counts 1 of 2 tests.

Malfunction it reveals: The rule applied in the wrong direction, so the requirement is reported or the test passes.

```xml tyr
<tyr-field name="case">coverage-outgoing</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2605fe86-66cb-4de8-a37b-f43a3e91e306" type="case">
```

### Paths limit the subjects but links from outside still count

Fault: `check` and `coverage` are run with the path `reqs`; `R-2` in `reqs/r.md` is not verified.

Near miss: `R-1` in `reqs/` is verified by a test in `tests/`, outside the path; `R-3` in `other/` is unverified but out of scope.

Expected: One `missing-incoming-link` error on `R-2`; `coverage` counts 1 of 2 and names the scope (`reqs/`, 2 of 4 items).

Malfunction it reveals: A link from outside the path ignored, so `R-1` is reported, or an item outside the path counted.

```xml tyr
<tyr-field name="case">coverage-path-scope</tyr-field>
<tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe25d689-28b7-4ca1-b109-1365bcc2046b" type="case">
```

### A rule over several types counts each of them

Fault: The rule `verifies` goes to `[req, sys]`; `S-1`, a `sys`, is not verified.

Near miss: `R-1` is verified; a `note` has no link but no rule applies to it.

Expected: One `missing-incoming-link` error on `S-1`; `coverage` counts 1 of 2 for `req|sys`, saying `Every req and every sys needs ...`.

Malfunction it reveals: Only the first listed type counted, or a type with no rule counted.

```xml tyr
<tyr-field name="case">coverage-several-types</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae4f742c-48f8-4022-a54e-f83b131fa797" type="case">
```

### A link counts under any rule of the same name

Fault: Two link rules are named `verifies` (from `test` and from `review`), only the first required; `R-2` has neither.

Near miss: `R-1` is verified only by a review, under the rule that is not required: still covered.

Expected: One `missing-incoming-link` error on `R-2`, naming `test or review`; `coverage` counts 2 of 3.

Malfunction it reveals: A link counted only under the rule it matches, so `R-1` is reported missing.

```xml tyr
<tyr-field name="case">coverage-two-rules-one-name</tyr-field>
<tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cb81eef6-c151-4d92-8f4c-2bcd23946f30" type="case">
```

### `--type` limits coverage, not check

Fault: Requirement `R-1` is neither verified nor refines anything; `S-1` is not checked by a test.

Near miss: With `--type req` the rule on `sys` is left out of `coverage`.

Expected: `coverage` keeps the two rules on `req`, each 0 of 1, and is `narrowed`; `check` still reports all three missing links (two `missing-incoming-link`, one `missing-outgoing-link`).

Malfunction it reveals: `--type` keeping the wrong rules, or an item under two rules counted once.

```xml tyr
<tyr-field name="case">coverage-type</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fc447ffe-9c10-47a6-ae4f-44df84be84a4" type="case">
```

### A rule set to warn reports a missing link as a warning

Fault: Requirement `R-2` has no `verifies` link, under `require_incoming: warn`.

Near miss: `R-1` is verified.

Expected: One `missing-incoming-link` warning (not an error) on `R-2`; `coverage` counts 1 of 2 and gives the rule `severity: warning`.

Malfunction it reveals: A `warn` rule reported as an error, or not reported at all.

```xml tyr
<tyr-field name="case">coverage-warn</tyr-field>
<tyr-link type="verifies" target="a8fc3bda-3070-4e27-aadd-4c12ba1e0073"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e0796a49-fe17-4567-8b5b-6a04d0d85753" type="case">
```

### With --strict, coverage and the list of links to review are gates

Fault: Requirement `R-2` has no `verifies` link under `require_incoming: warn`, and the link to `R-1` was never reviewed; the case runs with `--strict`.

Near miss: `R-1` counts as covered though its link waits for review; the case `coverage-strict-met` gives each gate a project that meets it.

Expected: `check` fails on the `missing-incoming-link` warning on `R-2` and the `unreviewed-link` warning, `coverage` counts 1 of 2 and exits 1, `review --list` lists the link and exits 1, `info` and `report` exit 0.

Malfunction it reveals: A gate that passes with a `warn` rule's gap or a link to review, so CI accepts an incomplete baseline.

```xml tyr
<tyr-field name="case">coverage-strict</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
<tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c4b6a3e3-566f-4290-bbf0-31198a86819e" type="case">
```

### Coverage over a file that cannot be read is not complete

Fault: `R-2`, which no test verifies, stands in `latin1.md`, a file in Latin-1: it is in no total, and `R-1` is covered.

Near miss: `plain.md` is Latin-1 too and holds no tag, so it is no such place.

Expected: `coverage` counts 1 of 1, says in `doubts` that 1 place could not be read, and with `--strict` exits 1, as `check` does; the report's verdict and `info` say it too.

Malfunction it reveals: a gate on coverage alone that is green while a requirement without a test stands in a file nobody read.

```xml tyr
<tyr-field name="case">coverage-unread</tyr-field>
<tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="24ba390e-bc67-49bd-a9de-e57a58a0ea1c" type="case">
```

### With --strict, a project that meets every gate passes

Fault: None: `R-1` is verified by a link reviewed against it as it is, and the case runs with `--strict`.

Near miss: The case `coverage-strict`, the same model with a gap and a link to review.

Expected: No diagnostic; `coverage` counts 1 of 1, `review --list` lists nothing, and every command exits 0.

Malfunction it reveals: A gate that fails a complete project, so that CI is made to ignore it.

```xml tyr
<tyr-field name="case">coverage-strict-met</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
<tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4be6f291-f3c7-4ddb-91f6-42ba97a58a36" type="case">
```

### Files with CRLF line ends or a byte-order mark are read

Fault: none; the case holds only near misses.

Near miss: `crlf.md` has CRLF line ends; `bom.md` starts with a UTF-8 byte-order mark before its tag.

Expected: `check` reports nothing and counts 2 items in 3 files scanned.

Malfunction it reveals: A tag after a BOM not read, or CRLF breaking tag parsing, so that items go missing or a structural error appears.

```xml tyr
<tyr-field name="case">crlf-and-bom</tyr-field>
<tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"/>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b61204cd-5dbc-4d98-ad71-a658fb4331f0" type="case">
```

### A link to an id that does not exist is an error

Fault: A test links to an id no item has.

Near miss: Its second link goes to an existing requirement.

Expected: One `dangling-link` error on the test's first link, giving the `tyr unlink` command.

Malfunction it reveals: A link to nothing accepted, or a valid link reported.

```xml tyr
<tyr-field name="case">dangling-link</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8419dc2f-7f90-4f6e-8e3c-4375ad911e9f" type="case">
```

### A reference to a missing item is an error

Fault: `R-1` holds a `<tyr-ref>` whose target id no item has.

Near miss: `R-2` refers to `R-1`, which exists.

Expected: One `dangling-ref` error on `R-1` at the reference's column, quoting its text and giving the `tyr ref --remove` command.

Malfunction it reveals: A reference to nothing accepted, or a valid reference reported.

```xml tyr
<tyr-field name="case">dangling-ref</tyr-field>
<tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bd5d2aad-67ec-4384-a428-41730eaf1799" type="case">
```

### Items in a comment format the model declares are read

Fault: `src/pump.vhd`, of a file type the model declares with `--` line comments and `"` strings, holds `R-2`, which no test verifies.

Near miss: `R-1` in the same file is verified from `t.md`; a string literal there holds `--` and the start of an item tag, which is neither a comment nor an item.

Expected: one `missing-incoming-link` error on `R-2` at `src/pump.vhd:7:4`; `coverage` gives 1 of 2, `R-2` uncovered with its title read without the comment marker; 3 items.

Malfunction it reveals: items in a declared comment format not read, so that their missing links go unreported; or a tag in a string taken as an item.

```xml tyr
<tyr-field name="case">declared-comments</tyr-field>
<tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"/>
<tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
<tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c199f309-4aee-49da-9d53-658abf18550a" type="case">
```

### A derived value that cannot be computed is a warning

Fault: The derived field `ratio` is `{n / d}` and one item has `d="0"`.

Near miss: The other item has `d="2"` and computes.

Expected: One `derive-failed` warning (division by zero) on the first item; `check` stays ok.

Malfunction it reveals: A failed derivation silently dropped, made an error, or reported for an item that computes.

```xml tyr
<tyr-field name="case">derive-failed</tyr-field>
<tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0891c12a-ff38-496a-bfc4-a238fc96b776" type="case">
```

### A field given both as attribute and as child is an error

Fault: `R-1` gives `asil` as an attribute and again in a `<tyr-field>`.

Near miss: `R-2` gives `asil` once, in a `<tyr-field>`.

Expected: One `duplicate-field` error on `R-1`, at the `<tyr-field>` line.

Malfunction it reveals: One of the two values silently kept, or a single `<tyr-field>` reported.

```xml tyr
<tyr-field name="case">duplicate-field</tyr-field>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe633c63-13bc-49d4-853e-85fc0ae827c9" type="case">
```

### The later of two items with one id is reported

Fault: `a.md` and `b.md` each hold an item with the same id.

Near miss: The first, `R-1` in `a.md`, is not reported, and the test's link to that id covers only it; `R-3`, with an id of its own and no link, is still reported as missing its link.

Expected: A `duplicate-id` error on `R-2` in `b.md` naming `a.md:1`, that the two differ in key and text, and both ways out (the `tyr delete` of each place), and nothing else on `R-2`: the copy is no subject of the coverage rule; a `missing-incoming-link` error on `R-3`; `coverage` counts 1 of 2 (`R-1` and `R-3`) and names `R-2` as not counted for its id, once among the doubts of `coverage`, `info` and `report`.

Malfunction it reveals: The first item reported instead of the later, the copy taking the link meant for the first, the copy also reported as missing its link and counted by `coverage`, or left out of it without a word, or the coverage rule not applied beside a duplicate.

```xml tyr
<tyr-field name="case">duplicate-id</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c2cad6c7-ba64-43c4-a097-7aeac0dd8cae" type="case">
```

### A copy with the id and key of its original is one finding

Fault: `b.md` holds a copy of `R-1` of `a.md`, with its id and its key.

Near miss: `b.md` also has an item with an id of its own and the key `R-3` of an item in `a.md`: no copy, so its key is reported.

Expected: One `duplicate-id` error on the copy at `b.md:1`, naming `a.md:1`, that the two differ in text, and both ways out, and no `duplicate-unique-value` for its key; one `duplicate-unique-value` error on the second item of `b.md`.

Malfunction it reveals: One cause reported twice, with a remedy (`tyr set` on the id) that names the original, or a key that two different items share no longer reported.

```xml tyr
<tyr-field name="case">duplicate-id-copied</tyr-field>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d4fcd8b9-103e-4159-ab03-cac1d915c63d" type="case">
```

### A document that reuses another document's id is a duplicate

Fault: `a.md` and `b.md` both carry a `<tyr-doc>` with the same `id`.

Near miss: `c.md` has a document id of its own, and the item `R-1` in `a.md` has an id no document uses.

Expected: One `duplicate-id` error at `b.md:1`, the later document, naming `a.md` as the one that has the id first.

Malfunction it reveals: Document ids not compared with each other, both documents reported, or a unique document id reported.

```xml tyr
<tyr-field name="case">duplicate-id-documents</tyr-field>
<tyr-link type="verifies" target="07c34bad-d990-4338-913a-ce915300d82f"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7643c672-1d8d-4106-8917-32c1b90b28d6" type="case">
```

### A link given twice by one item is a warning

Fault: A `test` item gives the same `verifies` link to `R-1` twice.

Near miss: The same item links `R-2` once.

Expected: One `duplicate-link` warning on the second link (`r.md:3`); the check still passes (`ok` true).

Malfunction it reveals: A repeated link missed or made an error, or the single link to `R-2` reported.

```xml tyr
<tyr-field name="case">duplicate-link</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c8e72dca-643c-4257-97be-67b13bd5c021" type="case">
```

### A unique key used by two items names the first and the next free

Fault: Two `req` items share `key="R-1"`, a field the model marks `unique`.

Near miss: `R-3` has a key of its own.

Expected: One `duplicate-unique-value` error on the second item, named by short id, pointing at the first (`r.md:1`) and giving `tyr set` with the next free key `R-4`.

Malfunction it reveals: A duplicate missed, the first item reported instead of the later, a wrong next free value, or the unique `R-3` reported.

```xml tyr
<tyr-field name="case">duplicate-unique-value</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="94d90b11-7da4-4ac0-83d2-0b6dbe38d72d" type="case">
```

### An event before any source is an error

Fault: In `run.log`, an event for `T-1` that names its type and says `passed` comes before the first `<tyr-event-source>`.

Near miss: An event for `T-2` after the source.

Expected: One `event-no-source` error at `run.log:1`; the event counts as not concluded, so `T-1` and with it `R-1` are `not_concluded`; `T-2` passes.

Malfunction it reveals: An event of an unknown run taken as evidence, or the events after a source reported.

```xml tyr
<tyr-field name="case">event-no-source</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="94e94eda-56bf-4ef3-a519-c526cdcee86f" type="case">
```

### An event without a type, and no default, is an error

Fault: Under a `bench` source, whose type has no `default_event`, an event names no `type`.

Near miss: An event under the same source with `type="timing"`.

Expected: One `event-no-type` error at `bench.log:2`, asking for `type="…"`; the `timing` section lists `T-1` with no outcome, as `timing` has none.

Malfunction it reveals: An event given a type by guess, or an event with its type reported.

```xml tyr
<tyr-field name="case">event-no-type</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9332606e-ff30-4932-a57f-f3b781bb00c7" type="case">
```

### A result file that is not UTF-8 or holds NUL bytes is an error

Fault: Four result files, each with a failed result: `utf16.xml` is UTF-16, `utf16-no-bom.xml` is UTF-16 without a byte order mark, `latin1.xml` is Latin-1 and `damaged.xml` ends in NUL bytes.

Near miss: `ok.xml` in UTF-8, and `bom.xml` in UTF-8 with a byte order mark and a letter that is not ASCII; each gives a pass.

Expected: Four `not-utf8` errors, one a file; both tests pass by the other two files, and the run does not.

Malfunction it reveals: A run that failed taken as a run without events, since tyr finds no tag in the file.

```xml tyr
<tyr-field name="case">event-not-utf8</tyr-field>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c1b3c6e8-4eac-423b-adfd-e320d715185d" type="case">
```

### A wrapping source inside another is an error

Fault: In `run.xml`, a wrapping `<tyr-event-source>` opens inside another, with an event for `T-2`.

Near miss: A second wrapping source after the first closes, with a passing event for `T-2`, and the outer source's event for `T-1`.

Expected: One `event-source-nested` error at `run.xml:5:3`; the nested source's event is not concluded, so `T-2` passes on the other event alone; `T-1` passes.

Malfunction it reveals: Nested sources read as one run, an event taken from a source that is not sound, or a sibling source reported.

```xml tyr
<tyr-field name="case">event-source-nested</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6a084f0e-2c2b-4a21-bb43-0f6af9823f9c" type="case">
```

### A wrapping source never closed is an error

Fault: In `run.xml`, the second wrapping `<tyr-event-source>` has no closing tag before the end of the file: the file may be cut short.

Near miss: The first source, closed, with a passing event for `T-1`.

Expected: One `event-source-unclosed` error at `run.xml:6`; its passing event for `T-2` is not concluded, so `R-1` is not concluded; `T-1` passes.

Malfunction it reveals: A cut-short file taken as a full run, so that a pass stands though later events are lost.

```xml tyr
<tyr-field name="case">event-source-unclosed</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="31819765-3fba-4867-aa2f-8374a0f568a4" type="case">
```

### An event for no item's full id is an error

Fault: Three events name targets that are not an item's full id: an id no item has, a short id and a key.

Near miss: An event for `T-1` by its full id.

Expected: Three `event-target-missing` errors at `run.log:2`–`4`, the first saying no item has the id, the others that an event names its target by the full id; `T-1` passes and `R-1` is `partly`.

Malfunction it reveals: A result taken for a deleted item, or for an item found by a prefix or key that may later name another.

```xml tyr
<tyr-field name="case">event-target-missing</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="489b7446-5c7d-4f2f-a36f-d6c10c3fbc5b" type="case">
```

### An event for an obsolete item is a warning and judges nothing

Fault: `T-2` is obsolete and failed in the run.

Near miss: `T-1`, current, passed; both verify `R-1`.

Expected: One `event-target-obsolete` warning at `run.log:2`; `T-2` is listed as `fail`, and `R-1` passes, judged by `T-1` alone; `events` is ok (failed with `--strict`).

Malfunction it reveals: A retired test failing its requirement, or its result dropped without a word.

```xml tyr
<tyr-field name="case">event-target-obsolete</tyr-field>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="82216c44-63df-4b4d-aa54-1fd827446994" type="case">
```

### An event for an item of another type is an error

Fault: An event of type `result`, which annotates `test`, names `R-1`, a `req`.

Near miss: An event for `T-1`, a test.

Expected: One `event-target-type` error at `run.log:2`; `R-1` is listed as a target, not concluded; through `verifies` `R-1` is `partly` (`T-1` pass, `T-2` none).

Malfunction it reveals: An event of one kind taken as evidence for an item it cannot speak for.

```xml tyr
<tyr-field name="case">event-target-type</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="db353236-cf52-4611-9639-cf807e18f9c1" type="case">
```

### A source of an unknown type is an error

Fault: A `<tyr-event-source type="rnu">`, misspelt, with an event without a type after it.

Near miss: A source of type `run` with an event for `T-2`.

Expected: One `event-unknown-source` error at `run.log:1` suggesting `run`, and an `event-no-type` error for its event, whose type cannot be known; `T-2` passes.

Malfunction it reveals: The events of an unknown run taken, or the type of a misspelt source guessed.

```xml tyr
<tyr-field name="case">event-unknown-source</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9fd8c6bb-5da0-4bee-83f3-f683fc22c820" type="case">
```

### An event of an unknown type is an error

Fault: An event with `type="reslt"`, misspelt.

Near miss: An event with `type="result"`.

Expected: One `event-unknown-type` error at `run.log:2` suggesting `result`; `T-1` has no outcome, `T-2` passes.

Malfunction it reveals: An event of an unknown type taken, or a known one reported.

```xml tyr
<tyr-field name="case">event-unknown-type</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2efa9e84-083f-49b5-ab19-581cdad69e9e" type="case">
```

### An event from a source its type does not allow is an error

Fault: Under a `bench` source, an event of type `result`, which the model takes only from `run`.

Near miss: An event of type `timing` under the same source, which `timing` allows.

Expected: One `event-wrong-source` error at `bench.log:2`; `T-1` is not concluded, as is `R-1`; `timing` lists `T-2` with `ms=2.25`.

Malfunction it reveals: A result taken from a run that is not meant to give it.

```xml tyr
<tyr-field name="case">event-wrong-source</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2832a441-e8e3-4fde-8a9a-fbe8fa18c86a" type="case">
```

### The fields of sources and events are checked as the model types them

Fault: The source has a field the model does not know (`host`); one event's `status` is `pased`; another has no `status`, which is required.

Near miss: An event whose `note` holds an escaped `<b>`, decoded.

Expected: `unknown-field` at `run.log:1`, `invalid-field-value` at `run.log:2` suggesting `passed`, `missing-field` at `run.log:3`; as the source is not sound, each of its events is not concluded, the near miss too.

Malfunction it reveals: A misspelt verdict taken as some value, or a source with a field nobody defined taken as sound.

```xml tyr
<tyr-field name="case">events-fields</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="81e84eea-3769-4ea9-9fc5-a74223a550b1" type="case">
```

### Each target's outcome, and each item's status through its links

Fault: Two runs, `run.log` and `rerun.log`, named by the glob `*.log`: `T-1` passes twice and fails once, `T-2` is skipped and later passes, `T-3` is only skipped, `T-4` has no event.

Near miss: `R-2`, verified by `T-2` alone, passes.

Expected: `T-1` fail, `T-3` not concluded, `T-2` pass, worst first; through `verifies` `R-1` fail, `R-3` not concluded, `R-4` partly (`T-2` pass, `T-4` none), `R-5` none, `R-6` no link, `R-2` pass, with the counts; `events` is ok. The baseline report holds the events' verdict with these counts, a section for `Test results`, and both files with their SHA-256 in the manifest.

Malfunction it reveals: A pass that hides a failure, a skip taken as a pass or a fail, an item passing on part of its tests, or a report that does not name the files it judged.

```xml tyr
<tyr-field name="case">events-outcomes</tyr-field>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"/>
<tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="54c240c6-ee15-4135-944f-aaeb9b987e26" type="case">
```

### `--strict` fails unless every outcome and status passes

Fault: With `--strict`, `R-2` has no test, so its status is `no link`.

Near miss: `T-1` and `T-2` pass, and so does `R-1`.

Expected: `events` is not ok (`not all pass`) with no diagnostic, while `check` passes.

Malfunction it reveals: A gate in CI that passes while a requirement has no evidence.

```xml tyr
<tyr-field name="case">events-strict</tyr-field>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3d4bdc9-9a7f-4134-b32f-f5d187962a4b" type="case">
```

### A run judged while a requirement could not be read

Fault: `R-2`, which no test verifies, stands in `latin1.md`, a file in Latin-1, so no list shows it without a result.

Near miss: `plain.md` is Latin-1 too and holds no tag; `T-1` and `R-1` pass.

Expected: every status is `pass`, and one `items-not-read` warning, at `latin1.md`, makes `events --strict` fail.

Malfunction it reveals: a release judged by a run that says all passed, while a requirement is missing from it.

```xml tyr
<tyr-field name="case">events-unread</tyr-field>
<tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ab3884cd-2aed-40b3-bfdd-30926b656e38" type="case">
```

### Events escaped in XML and in CDATA are read, those in comments are not

Fault: A JUnit-style `junit.xml` holds its source and `T-1`'s event escaped (`&lt;tyr-event …/&gt;`) in `<system-out>`, `T-2`'s in CDATA, and `T-3`'s failing event in an XML comment.

Near miss: The escaped note `a &amp;lt; b`, read as `a < b`.

Expected: `T-1` and `T-2` pass; `T-3` has no event, so `R-1` is `partly`; no diagnostic.

Malfunction it reveals: Events written by a test framework that escapes its output lost, or an event in a comment taken.

```xml tyr
<tyr-field name="case">events-xml-forms</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7f7d16b4-859f-4c81-9c0d-d86f1336caf7" type="case">
```

### A log in which a test printed `<!--`

Fault: `run.log` starts with a self-closing source; after `T-1` passed, a test printed `<!-- start of the page`, and `T-2`'s failure stands before the `-->`; on the other rig `T-2` passed.

Near miss: `rig.log` starts with a wrapping source, so it is read as XML: `T-3` passes, and its failure in a comment does not count.

Expected: `T-2` fails, so `R-1` does; `T-3` and `R-2` pass; no diagnostic.

Malfunction it reveals: A log that starts with tyr's own tag taken for XML, so that a failure after a printed `<!--` is lost and the run is ok.

```xml tyr
<tyr-field name="case">events-log-comment</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5f5eac0c-1d4e-4418-b9d5-c7a588dfd746" type="case">
```

### A log whose first line starts with `<`

Fault: `boot.log` starts with `<6>[    0.000000] boot`, as a kernel's log does; after `T-1` passed, a page printed `<!--`, and `T-2`'s failure stands before the `-->`; on the other rig `T-2` passed.

Near miss: `rig.trx` starts with a byte order mark, a blank line and an XML declaration, so it is read as XML: `T-3` passes, and its failure in a comment does not count.

Expected: `T-2` fails, so `R-1` does; `T-3` and `R-2` pass; no diagnostic.

Malfunction it reveals: A log taken for XML by its first character alone, so that a failure after a printed `<!--` is lost and the run is ok.

```xml tyr
<tyr-field name="case">events-log-angle</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4f2ffdc1-abb7-4b4a-84a9-b7a96b51b506" type="case">
```

### A comment never closed in XML is an error

Fault: `run.xml` has a comment without its `-->` after `T-1`'s pass; `T-2`'s failure and the end of the file are in it; on the other rig `T-2` passed.

Near miss: `rig.xml` has a closed comment, with a failure of `T-3` in it, which passes.

Expected: One `malformed-tag` error at `run.xml:6`; `T-1` is not concluded, and so is `R-1`; `T-3` and `R-2` pass.

Malfunction it reveals: The rest of a file skipped as a comment without a word, and the failures in it with it.

```xml tyr
<tyr-field name="case">event-comment-unclosed</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de0d87cf-a61a-4134-ad5f-20f372459f46" type="case">
```

### A misspelt event tag is an error

Fault: `run.log` holds `T-2`'s failure as `<tyr-evnt target=… status="failed"/>`; on the other rig `T-2` passed.

Near miss: `rig.xml` has `<tyr-events>` as its root, a name of its own, and `T-3` passes in it.

Expected: One `unknown-tag` error at `run.log:3`; `T-1` is not concluded, and so is `R-1`; `T-3` and `R-2` pass.

Malfunction it reveals: A result lost for a letter without a word, so that a requirement whose test failed on one of two rigs reads as passed.

```xml tyr
<tyr-field name="case">event-misspelt-tag</tyr-field>
<tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5ad31aff-856d-4d8f-959a-95ba53ec7783" type="case">
```

### A project whose requirements a run judges is missing

Fault: `verifies` goes from this project's tests to its own `req` and to `need` of `lib`, which is not there; `T-1` and `T-2` pass, and `T-2` links into it.

Near miss: `horn` is listed and missing too, and the run does not concern it: `events` does not name it.

Expected: With `--strict`, one `external-unavailable` warning that names `lib` and the one link into it, so the run is not ok, though every status listed is a pass; `check` warns of both projects.

Malfunction it reveals: A run called ok on a machine without the project that holds the requirements: those without a test, or with a failed one, are in no list.

```xml tyr
<tyr-field name="case">events-external-unavailable</tyr-field>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aee5a25e-8d2d-4807-ae00-e5bcf066138d" type="case">
```

### No pass counts for an id that two tests have

Fault: `T-2` was made from `T-1` and kept its id; both verify `R-1`, and one result, passed, names the id.

Near miss: `T-3` has an id of its own and passes, and so does `R-2`.

Expected: One `duplicate-id` error at `T-2`; the pass is not concluded, and neither is `R-1`. `check` reports the same code there.

Malfunction it reveals: A requirement called passed on the result of one of two tests, of which the other never ran.

```xml tyr
<tyr-field name="case">events-duplicate-id</tyr-field>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="431c14d8-118c-4954-8f34-84ff9f597b1b" type="case">
```

### A requirement with the id of another is in no list

Fault: `R-2` was made from `R-1` and kept its id; `T-1` verifies the id and passes. Nothing tests `R-2`.

Near miss: `R-3` has an id of its own and passes.

Expected: One `duplicate-id` error at `R-2`; `R-1` and `R-3` keep their status, a pass, and the run is not ok.

Malfunction it reveals: A run called ok over a requirement that nothing tests and that no list names.

```xml tyr
<tyr-field name="case">events-duplicate-item</tyr-field>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="121e9371-53ae-4c55-8457-f99a7cacfde9" type="case">
```

### One safety level of a run

Fault: The run is looked at by `"asil_b" in safety`; `R-2`, of another level, fails, and `R-3`, with no level, has no test.

Near miss: `R-1` matches and has two tests, one without an event; `R-4` has two levels, one of them the one asked for.

Expected: `events` lists `R-1` as `partly` with both its tests, and `R-4` as `pass`, with the targets `T-1` and `T-4`; `matching` counts two items and two targets; `counts` are the whole run's, its `fail` and `no_link` among them, with two items and one target `left_out`.

Malfunction it reveals: A status that changes with the query, a requirement of another level listed, or the numbers of the part given as those of the run.

```xml tyr
<tyr-field name="case">events-query</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c633e2ad-4e7d-42fd-b663-d74347db8561" type="case">
```

### A gate judges the whole run, whatever is shown

Fault: With `--strict`, `R-2`, which the query does not match, fails.

Near miss: `R-1`, all the query matches, passes.

Expected: `ok` is false and the exit status 1, with only `R-1` listed and one `fail` in `counts`.

Malfunction it reveals: A gate a query can turn green.

```xml tyr
<tyr-field name="case">events-query-strict</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3ab781f-309d-4d48-bffa-7f66e53a82f9" type="case">
```

### A requirement is not matched through its test

Fault: `T-1` has the level asked for and verifies `R-1`, which has another and fails by `T-3`.

Near miss: `R-2` has the level and its test `T-2` has not: `T-2` is listed as its evidence.

Expected: `matching` counts one item, `R-2`; the targets listed are `T-1`, which matches itself, and `T-2`.

Malfunction it reveals: A requirement counted in a safety level it does not have, or the evidence of one that has it left out.

```xml tyr
<tyr-field name="case">events-query-tests</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ff6cdfe2-b386-44ff-b86a-09ca27acdfb6" type="case">
```

### A query over another project's items

Fault: `safety` is a field of the product's model alone; `PRD-2` matches, its test failed, and the vehicle's selection leaves it out; `PRD-6`, without a level, has no result.

Near miss: `PRD-1` and `PRD-4` match and are selected, and their tests passed; `PRD-5` matches and is out of scope, without a result.

Expected: `events` lists `PRD-1` and `PRD-4` as `pass` and `PRD-2` as `fail` (a rule never removes a result), `matching` counts `PRD-5` as `out_of_scope` and it is not listed, and `counts` holds `PRD-6` as `none`; the query is not refused for a field the vehicle lacks.

Malfunction it reveals: A query over the product refused, matching nothing, or a failure hidden as out of scope.

```xml tyr
<tyr-field name="case">events-query-external</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5901bffd-ba83-4188-a004-49443b11704c" type="case">
```

### A query that fails over one of two projects

Fault: `market` holds one value in the vehicle and several in the product; `"eu" in market` fails on `VEH-1`, whose test failed.

Near miss: `PRD-1` of the product matches, and its test passed.

Expected: `events` lists `PRD-1` alone, names the vehicle and the error under `query_problems`, and counts `VEH-1`'s `fail` in `counts`.

Malfunction it reveals: A failing requirement left out as if the query had been answered for it.

```xml tyr
<tyr-field name="case">events-query-fails</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="db037c36-2236-4be2-ad7b-13cc17ff8866" type="case">
```

### A label asked for in place of its value

Fault: The query names the label `ASIL B`, not the value `asil_b`; the one requirement of the level fails.

Near miss: The model gives the value that label, which the refusal names.

Expected: `events` gives an error in place of a result.

Malfunction it reveals: A mistyped query answered by an empty list, which reads as nothing failing.

```xml tyr
<tyr-field name="case">events-query-value</tyr-field>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
<tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6489a65a-4beb-4c25-b786-3d747b2eb91d" type="case">
```

### The statuses of a run per safety level

Fault: `R-2`, `qm`, fails, and `R-3`, with no level, has no test.

Near miss: `R-4` has two levels, `qm` and `asil_b`, and passes; `R-1`, `asil_b`, is `partly`.

Expected: `events` and `report` give the groups `qm` (one `fail`, one `pass`), `asil_b` (one `partly`, one `pass`) and `null` (one `no_link`), in that order, with `groups_overlap`; `counts` hold four items. `events` lists no rows, `report` all of them.

Malfunction it reveals: A failure or an item without a level missing from the table, an item with two levels counted in one, or the rows taken for the sum.

```xml tyr
<tyr-field name="case">events-group-by</tyr-field>
<tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cc967404-b203-4d90-914b-706329ead05b" type="case">
```

### The statuses of a product's items per safety level

Fault: `PRD-2`, `asil_b`, fails and is outside the vehicle's selection; `safety` is a field of the product's model alone.

Near miss: `PRD-5`, `asil_b`, is out of scope; `PRD-3` and `PRD-6` have no level.

Expected: The group `asil_b` counts one `fail`, one `out_of_scope` and two `pass`, the group `null` one `none` and one `pass`; no `groups_overlap`.

Malfunction it reveals: A field of the product refused, or an item out of scope left out of its group without a word.

```xml tyr
<tyr-field name="case">events-group-by-external</tyr-field>
<tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="45f04e39-878c-4d4f-9710-04a71f479531" type="case">
```

### A table of what a query matches

Fault: With `--strict` and the query `"asil_b" in safety`, `PRD-2` fails.

Near miss: `PRD-3` and `PRD-6`, without a level, do not match.

Expected: The only group of `events` is `asil_b`, with the four items `matching` counts, `PRD-5`, out of scope, among them; `counts` stay the whole run's and `ok` is false. The `report`, which takes no query, has the group without a level too.

Malfunction it reveals: A table of part of a run given as the whole one, or one that does not add up to what matches.

```xml tyr
<tyr-field name="case">events-group-by-query</tyr-field>
<tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"/>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="806973c4-67cb-44a4-8079-052cfb652bc2" type="case">
```

### The outcomes of targets per value of a field

Fault: Findings on parts go through no link; `P-2`, a `pump`, has a defect, and `P-4`, with no area, is not concluded.

Near miss: `P-1` and `P-3` are clean; `P-5` has no event and is no target of the run.

Expected: The event type itself has the groups `pump` (one `fail`, one `pass`), `lamp` (one `pass`) and `null` (one `not_concluded`), in the model's order.

Malfunction it reveals: An event type without links given no table, or its values in another order than the model's.

```xml tyr
<tyr-field name="case">events-group-by-targets</tyr-field>
<tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b49fd83b-3af4-43cb-ba23-34359c03f71d" type="case">
```

### A rule puts a test out of scope of a run, never a failure

Fault: `T-2` runs on Linux only (`runs_on`), the rule for Windows puts it out of scope, but it ran there and failed; `T-5` has no `runs_on` and no event.

Near miss: `T-1` is out of scope on Windows and has no event, so `R-1` is `out of scope`; `T-3` passed and `T-4` is out of scope without an event, so `R-3` passes.

Expected: `T-2` and `R-2` fail, `R-5` is `none`, `R-1` is `out of scope` with the rule, `R-3` passes; the rule shown with its reason, the source it holds for and 2 items out of scope (`T-1`, `T-4`: `T-2` ran, so it is judged); `events --strict` is not ok.

Malfunction it reveals: A scope that hides a failure, or excuses an item the rule does not name.

```xml tyr
<tyr-field name="case">events-out-of-scope</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b3e920c-7316-44c6-a062-377be466eb31" type="case">
```

### A rule of a run by the order of an enum's values

Fault: in a run on the bench nothing came for `T-2`, which runs on the computer. By their letters `computer` comes after `bench`, so that the rule `needs > "bench"` would excuse `T-2`.

Near miss: `T-1` needs the vehicle, the last value: the first rule, for runs up to the bench, puts it out of scope. The second rule excuses what runs on the computer, for runs in the vehicle only, and holds for no source here.

Expected: `R-1` is `out of scope`, `R-2` is `none` and `R-3`, whose test needs the bench, passes; the first rule holds for the source and puts one item out of scope, the second for none; `events --strict` is not ok.

Malfunction it reveals: Values compared by their letters, in a rule's `items` or `sources`, so that a test that should have run is excused.

```xml tyr
<tyr-field name="case">events-out-of-scope-order</tyr-field>
<tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"/>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="808530ac-e4e8-4531-829e-9e8e363204e8" type="case">
```

### No link needed in a run

Fault: `R-6`, which nobody said how to verify, has no test: `no link`. `R-4` is verified by a review, and a test linked to it failed; the test of `R-5`, verified by a review too, has no event.

Near miss: `R-3` is verified by a review and has no test: `no link needed`; `R-1`'s test passed.

Expected: `events` gives `fail` to `R-4`, `none` to `R-5`, `no_link` to `R-6`, `no_link_needed` to `R-3` by the exception, and `pass` to `R-1`; the exception counts one item.

Malfunction it reveals: A failure, or a missing result, hidden by an exception from the link; or a requirement without a value shown as needing none.

```xml tyr
<tyr-field name="case">events-except</tyr-field>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
</tyr-item>
```

```xml tyr
<tyr-item id="da80d2fa-d6f1-4c72-a9d2-a7bf36593716" type="case">
```

### An exception that fails on some items

Fault: The exception reads `hours` as a number, which it is not on `R-1`, that has a test, nor on `R-3`, that has none; `R-4` has too few hours and no test.

Near miss: `R-2` has more than three hours and is excepted.

Expected: `check` reports `invalid-query` at the model file, and `R-3` and `R-4` as missing the link; `coverage` counts 1 of 3, one item excepted; `events` gives `no_link` to `R-3` and `R-4` and `no_link_needed` to `R-2`.

Malfunction it reveals: Readers that judge an item differently since a query fails on another one, or a failing query that excuses items.

```xml tyr
<tyr-field name="case">events-except-failing</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="85b47f8b-b9a3-463d-936b-a3278fd7580f" type="case">
```

### With --strict, an item that needs no link is accepted

Fault: none; the case runs with `--strict`.

Near miss: `R-3` is verified by a review and has no test; `R-1`'s test passed.

Expected: `events` gives `no_link_needed` to `R-3` and exits 0; `check` and `coverage` exit 0 too.

Malfunction it reveals: A gate that can never pass while a requirement is verified in another way.

```xml tyr
<tyr-field name="case">events-except-strict</tyr-field>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3e16a727-fdae-4d46-9b8d-88051974f80d" type="case">
```

### Exceptions of a link that is not required

Fault: `R-6`, which nobody said how to verify, has no test: `no link` in the run.

Near miss: The requirement is `severity: off`, written without quotes: `check` reports neither `R-6` nor `R-3`; `R-3` is verified by a review.

Expected: `check` reports nothing, `coverage` has no rules, and `events` gives `no_link` to `R-6` and `no_link_needed` to `R-3`.

Malfunction it reveals: `off` read as false with its exceptions lost, as an error, or as a rule that is measured.

```xml tyr
<tyr-field name="case">events-except-off</tyr-field>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
<tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"/>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4772b464-671a-4cc4-97d7-e819fb83652a" type="case">
```

### Excepted by one of two rules only

Fault: Two rules of the name `verifies` ask for a test of `R-3`; only one excepts it.

Near miss: `R-4` is excepted by both.

Expected: `events` gives `no_link` to `R-3` and `no_link_needed` to `R-4`; `check` warns on `R-3` for the second rule.

Malfunction it reveals: An item one rule still asks a link of shown as needing none.

```xml tyr
<tyr-field name="case">events-except-two-rules</tyr-field>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2c125e7b-3db5-46ff-8d6c-2223c98dad5e" type="case">
```

### Exceptions of the project an event type is taken from

Fault: `R-6` of the project `product`, which nobody said how to verify, has no test: `no link`.

Near miss: `R-3` is verified by a review, which an exception of `product`'s own link rule names; the project opened takes the event type and has no link rule.

Expected: `events` gives `no_link` to `R-6`, `no_link_needed` to `R-3` and `pass` to `R-1`; `coverage` has no rules here.

Malfunction it reveals: The exceptions of the project a link is of not read, or read from the opened one.

```xml tyr
<tyr-field name="case">events-except-shared</tyr-field>
<tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"/>
<tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8e502881-e484-4c5c-be33-9d9df1949b0b" type="case">
```

### A source no rule excuses puts the test back in scope

Fault: The project of `events-out-of-scope` judged on `*.log`: beside `windows.log`, a `linux.log` without `T-1's event; no rule holds for the Linux source.

Near miss: The Windows file alone (`events-out-of-scope`), where `R-1` is `out of scope`.

Expected: `R-1` is `none`, the rule holds for the Windows source only and puts no item out of scope; `R-2` fails on its Windows event; `events --strict` is not ok.

Malfunction it reveals: A per-system scope that excuses a missing result in the union of every system.

```xml tyr
<tyr-field name="case">events-out-of-scope-union</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4e8c5275-cd5c-4601-9ebd-d5af0e8fef1a" type="case">
```

### The gate (`--strict`) accepts what a rule puts out of scope

Fault: With `--strict`, on Windows `T-1` and `T-2` (Linux only) have no event, so `R-1` and `R-2` are `out of scope`.

Near miss: `events-strict`, where a requirement without a test (`no link`, no rule) fails the gate.

Expected: `events --strict` is ok: every status is `pass` or `out of scope`, and no diagnostic.

Malfunction it reveals: A gate that fails on a declared scope, or passes one with nothing judged.

```xml tyr
<tyr-field name="case">events-out-of-scope-strict</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c7dfaa40-1e8d-4f0d-bad8-45517adbeacc" type="case">
```

### A rule on tests excuses the requirements only they verify

Fault: Rule (a) matches tests (`runs_on` without Windows): `T-1` has no event on Windows, so `R-1`, which only `T-1` verifies, is `out of scope` through its test, though no rule names `R-1`.

Near miss: Rule (b) names the requirement `R-3` only (`type == "req" && key == "R-3"`): `R-3` is `out of scope` by (b), while `T-3`, which verifies it, keeps no event and leaves `R-4` `none`; `R-2` (`T-2`, every system) is `none`.

Expected: `R-1` out of scope through `T-1` (a), `R-3` out of scope itself (b), `R-2` and `R-4` `none`, `R-5` passes; each rule puts 1 item out of scope.

Malfunction it reveals: A rule that excuses more requirements than it names without saying so, or a requirement-only rule that excuses tests.

```xml tyr
<tyr-field name="case">events-out-of-scope-tests</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1b9dfc16-fac1-472f-987b-7dc61abe0a15" type="case">
```

### A rule excuses no item without a value for the field it reads

Fault: The rule for Windows is `!("windows" in runs_on)`; `T-2` has no `runs_on` and `T-3` one that names no system, so nobody said where they run, and neither has an event.

Near miss: `T-1` runs on Linux only, so it is out of scope on Windows, and `R-1` with it; `T-4` runs on both and passed.

Expected: `R-2` and `R-3` are `none`, `R-1` is `out of scope`, `R-4` passes; the rule puts 1 item out of scope; `events --strict` is not ok.

Malfunction it reveals: A list that is not set read as an empty one, so that a test nobody decided on leaves the gate without a word.

```xml tyr
<tyr-field name="case">events-out-of-scope-unset</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f92c706c-2fd3-4d53-8199-69631681f8d3" type="case">
```

### A pass over a suspect link is no pass

Fault: `T-1` and `T-2` verify `R-1` and passed, but `R-1` was reworded after the link of `T-2` was reviewed: that link is suspect, so `T-2` may test what `R-1` said before.

Near miss: the link of `T-4` to `R-3` was never reviewed, which says nothing of a change; the link of `T-5` to `R-4` is suspect, but `T-5` failed; the link of `T-6` to `R-5` is suspect, but a rule puts `R-5` out of scope; the link of `T-3` to `R-2` is reviewed.

Expected: `R-1` is `outdated_pass`, `T-2` marked `suspect` at it and still `pass` itself, `outdated_for` `R-1`, and counted in `pass_outdated`; `R-4` fails, `R-5` is `out_of_scope`, `R-2` and `R-3` pass; `all_pass` is false.

Malfunction it reveals: a requirement that counts as passed though it was reworded and nobody judged whether the test still fits; or a failure softened by it.

```xml tyr
<tyr-field name="case">events-outdated</tyr-field>
<tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
<tyr-link type="verifies" target="6da6b174-017f-439c-ba38-9b5de7eec5a1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="87039bac-1f91-4082-b1c7-c737a61aee10" type="case">
```

### Who tested is the file's data, not the result's

Fault: The sources and events of two types name who tested (`tester`, `by`), and two sources of `run` have the same day and sheet.

Near miss: of `run` and `result` the model gives `date`, `sheet` and `measured` the key `with_results`, of `bench` and `check`, which have the same fields, none.

Expected: The results, statuses and counts of both types are the same as without the key, and JSON keeps every field of the file, `tester` and `by` among them. What the texts say of these files, the test `no_tester_in_any_text` shows on this case: of `run` the day, the sheet and the measured value, of `bench` none of them, two runs never by one name, and no tester.

Malfunction it reveals: A report that names who tested beside a result though the model didn't ask for it, a value of the file lost from JSON, or a key for texts that changes a verdict.

```xml tyr
<tyr-field name="case">events-fields-beside</tyr-field>
<tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"/>
<tyr-link type="verifies" target="7c851fbb-b225-46c8-8b36-788000df25c9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="46c1bdca-3ee3-4e17-9f0b-7d2fe04a81b5" type="case">
```

### A pass over a link with no review recorded

Fault: The model reviews `verifies`. Both tests of `R-1` passed, and the link of `T-2` has no review recorded.

Near miss: `R-2` passes over a reviewed link through `verifies`, and through `exercises`, which is not reviewed; `R-3` fails over a link with no review recorded; the obsolete `R-4` has such a link from a test that passed.

Expected: `R-1` stays `pass`, with `unreviewed` at `T-2` and nowhere else, and the counts of `verifies` have `pass_unreviewed` 1, the same in `events`, `info` and `report`; those of `exercises` have none. `coverage` counts as before, and beside its rules 2 links `to_review`, those to `R-1` and `R-3`.

Malfunction it reveals: A requirement shown as passed by a test of which nobody has said that it tests it, with nothing that says so, or such a doubt where the model asks for no review.

```xml tyr
<tyr-field name="case">events-link-unreviewed</tyr-field>
<tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"/>
<tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dd7c4c97-f76f-470a-bdae-5c90a0f4f80a" type="case">
```

### The gate (`--strict`) refuses a pass over a suspect link

Fault: With `--strict`, every test passed and the only thing wrong is the suspect link of `T-2` to `R-1`.

Near miss: the link of `T-4` was never reviewed, and `R-5`, whose link is suspect too, is out of scope: neither fails the gate.

Expected: `events --strict` is not ok, without an error or a warning in the events: `R-1` is `outdated_pass`, `R-5` `out_of_scope`, and every other status `pass`.

Malfunction it reveals: a release gate that passes on results from before a requirement was reworded.

```xml tyr
<tyr-field name="case">events-outdated-strict</tyr-field>
<tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3e436f8d-316e-46e4-abf2-8ec319c4603b" type="case">
```

### A requirement or a test reworded since the run

Fault: Two sources name an earlier commit, in which `T-1`, `T-2` and `T-3` passed and `T-4` failed. Since then `R-1`, `R-4` and the text of `T-3` were changed. The link type is not reviewed, so no link is suspect.

Near miss: `R-2` and its test read as they did in the run, which passes; the failure of `T-4` stays one, though `R-4` was reworded.

Expected: `events --strict` is not ok: `R-1` and `R-3` are `outdated_pass`, naming the commit and what changed (`R-1`, `T-3`), `T-3` itself says that it changed, `R-4` is `fail`, and the commit is reported once for both sources (`events-other-commit`).

Malfunction it reveals: a pass of an earlier wording shown as a pass of the present one, or a failure softened.

```xml tyr
<tyr-field name="case">events-change-reworded</tyr-field>
<tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="395ee502-bac3-43c8-b710-22eac040b827" type="case">
```

### The commit that recorded each test's review

Fault: At the head the link of `T-3` is suspect, since `R-3` was reworded, and that of `T-5` was never reviewed: no commit may be named for them. The reviews of `T-2` and `T-4` were recorded in the last commit, that of `T-1` in the one before, with its item.

Near miss: The last commit moved `T-1` with its review to another file, `moved.md`. That recorded nothing.

Expected: `report --events` names the first commit for `T-1`, saying that the item came with it, and the last one for `T-2` and `T-4`, as one of 2 links; `T-3` is `suspect` and `T-5`, the second test of `R-2`, `unreviewed`. No author is named, and `events` says nothing of it.

Malfunction it reveals: An audit is given the commit that moved a test, or that reviewed another link, as the one that recorded a review, or a commit for a link that waits for one.

```xml tyr
<tyr-field name="case">events-change-recorded</tyr-field>
<tyr-link type="verifies" target="a4e7a76f-cf88-490a-b9cc-1134e69218f5"/>
<tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bea6c6d3-c606-45c0-8eb9-071068f549bd" type="case">
```

### A test deleted since the run

Fault: The run names an earlier commit, in which `T-2` failed. Since then `T-2` was deleted, and a new test, `T-3`, verifies its requirement.

Near miss: an event of the same run whose id neither version has, which stays `deleted, or mistyped`; and `T-1`, which is there.

Expected: `events --strict` is not ok: two `event-target-missing` errors, at `run.log:3`, which names `T-2` by its title and file as deleted since, with the command that shows it, and at `run.log:4`; `T-1` passes and `R-2` has no result.

Malfunction it reveals: a deleted test taken for a mistyped id, or an unknown id given the name of a test.

```xml tyr
<tyr-field name="case">events-change-deleted</tyr-field>
<tyr-link type="verifies" target="549e47d4-5a71-4939-b3b0-430240b7986d"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="612a757a-cada-4084-84cb-845df7362b24" type="case">
```

### Changes since the run that no pass is about

Fault: The run was made on an earlier commit, so there is a warning. Since then `R-1` was moved to another file, with CRLF line endings, and its `owner`, a field with `suspect: false`, was changed; `T-2` got a link to `R-1`, `R-3` was added and the model got a comment. What `R-1`, `R-2` and their tests say did not change.

Near miss: `events-change-reworded`, where what they say changed.

Expected: `events` and the baseline report warn once with `events-other-commit`, and no item is `outdated_pass`: `R-1` and `R-2` pass, `R-3` is `no_link`. That the link of `T-2` to `R-1` is younger than the run is told beside the pass.

Malfunction it reveals: a move, a line ending or a new link called a change of the requirement, so that the mark is soon ignored.

```xml tyr
<tyr-field name="case">events-change-other-items</tyr-field>
<tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fcf54fc8-a065-498d-8544-e2a041a682ad" type="case">
```

### A test linked to a requirement after its run

Fault: `T-1` passed on an earlier commit, and only afterwards it was linked to `R-2`: the run says nothing of whether it tests that.

Near miss: The link of `T-1` to `R-1` stood at the run. That of `T-3` to `R-3` did not, but `T-3` passed again on the last commit, which has it.

Expected: all three requirements pass and are counted so. `T-1` at `R-2` alone is `linked since the run`, with its commit, and 1 of the 3 is counted as that.

Malfunction it reveals: a requirement counted as tested by a run that was made before anybody said that the test is about it, without a word; or that word at a link the run had, so that it is soon ignored.

```xml tyr
<tyr-field name="case">events-change-linked-later</tyr-field>
<tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f35a6686-c388-437e-8f21-928eda212527" type="case">
```

### A link that says more of a test than it did at the run

Fault: At the run `T-1` tested a part of `R-1` (`verifies_part`); since then its link is `verifies`, so the old pass counts for the whole.

Near miss: The model renamed the link type `approves` to `confirms`, and with it the link of `T-2` to `R-2`. Nothing else is claimed by it.

Expected: both pass. `T-1` names the type its link had at the run, and 1 item through `verifies` is counted as linked since; of `T-2` nothing is said.

Malfunction it reveals: a test of a part taken for one of the whole without a word, or a renamed link type taken for a new claim.

```xml tyr
<tyr-field name="case">events-change-link-type-later</tyr-field>
<tyr-link type="verifies" target="972214ec-cd5f-4442-a90b-cddc594ecbd6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="58ffcf72-0e03-4fc8-98d1-622f630d8d40" type="case">
```

### An out-of-scope rule that names no value of the enum is refused

Fault: A rule compares `runs_on` with `winodws`, which is none of its values; with `!`, it would put every test out of scope.

Near miss: `events-out-of-scope-unset`, the same rule spelled right.

Expected: Every command fails with the model error, which names the values and `windows`.

Malfunction it reveals: A misspelled rule that excuses every missing result, or none, taken without a word.

```xml tyr
<tyr-field name="case">invalid-out-of-scope</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e20edf18-647b-4cda-b488-ff50b9dccd74" type="case">
```

### A result that a rule puts out of scope of its run

Fault: A run of the basic edition has passed results of `T-2`, which verifies only `R-2` and `R-3`, of the pro edition, and of `T-5`, which verifies `R-2` and `R-4`. Rule (a), with `sources`, puts the pro requirements out of scope of a basic run; `T-5` itself and `R-4` are out of scope by rules (b) and (c) without `sources` too.

Near miss: `T-4` and `T-6`, whose results are out of scope only by rules (b) and (c), without `sources`, which hold for the whole project; `T-1` verifies `R-1`, in scope, beside `R-2`; `T-3`, out of scope as `T-2`, was skipped in the basic run, which is no result; and the pro run has results of the same tests.

Expected: `events` and the baseline report warn once with `event-out-of-scope`, at the basic run's source: `T-2` and `T-5`, by rule (a). Every requirement passes, by those results too, and with `--strict` the run is not ok.

Malfunction it reveals: a project that cannot judge the whole results of a product it selects from; or a run whose source names the wrong edition or system, or a rule that excuses too much, stays unseen as long as its tests pass.

```xml tyr
<tyr-field name="case">event-out-of-scope</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cb3ce080-007f-4290-9566-4e890bc873b2" type="case">
```

### An out-of-scope rule that names an unknown item type is refused

Fault: A rule names the item type `tets`, which the model does not have; with `!=`, it would put every item out of scope.

Near miss: `events-out-of-scope-tests`, whose rules name `test` and `req`.

Expected: Every command fails with the model error, which names the item types and `test`.

Malfunction it reveals: A misspelled item type that excuses every missing result taken without a word.

```xml tyr
<tyr-field name="case">invalid-out-of-scope-type</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a317c34-9c4c-4dea-8f86-32f5602dad1f" type="case">
```

### A misspelled rule over another project's items excuses nothing

Fault: Rule (a), over the tests of `product`, compares `runs_on` with `winodws`, which is none of its values there; `T-1` runs on Windows and has no event. Rule (c) names the item type `rqe`, which no project has: it would match every requirement.

Near miss: Rule (b) names the type `req` and reads `sold_in`, both of `product` only, with one of its values: `PRD-2` is `out of scope` by it. `PRD-3` passes.

Expected: `check` and `events` report `invalid-query` at the model file, naming `windows` for (a) and `req` for (c); these rules put nothing out of scope, so `PRD-1` is `none`; `events --strict` is not ok.

Malfunction it reveals: A mistake that cannot be seen when the model is read never told, and a gate that passes on it.

```xml tyr
<tyr-field name="case">invalid-out-of-scope-external</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="25085383-b30c-45c0-8680-91e3ae94b773" type="case">
```

### A rule for a rig that there is not excuses nothing

Fault: Rule (a) excuses `T-1` where `rig != "hill"`, and the rigs are `hil` and `sim`: it would hold in every run, also on the rig that is to run it. `T-1` has no result.

Near miss: Rule (b), `rig != "sim"`, is spelled right: `T-2` and `R-2` are out of scope on `hil`.

Expected: `check` and `events` report `invalid-query` at the model file, naming `hil`; `R-1` is `none`, and the run is not ok.

Malfunction it reveals: A requirement excused in every run by a slip in the value of a source's field, with an ok.

```xml tyr
<tyr-field name="case">out-of-scope-source-value</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6bd3f1a6-2259-4fcd-946e-3bd83f3da3f3" type="case">
```

### A rule that asks for a link type that no project has excuses nothing

Fault: Rule (a) excuses `R-1` where `!linked_from("verifes")`, which is true of every item. Its test `T-1` has no result.

Near miss: Rule (b) asks for `allocates`, a link type of the listed project `lib` alone: `R-2` is out of scope by it.

Expected: `check` and `events` report `invalid-query` at the model file, naming `verifies`; `R-1` is `none`, and the run is not ok.

Malfunction it reveals: A requirement excused by a misspelt link type, with an ok.

```xml tyr
<tyr-field name="case">out-of-scope-link-type</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="314ed731-3982-4fd0-939c-96842feaa619" type="case">
```

### A rule that compares a number with a text excuses nothing

Fault: Rule (a) compares `slot`, a whole number, with the text `"2"`: with `!=` it would excuse every test that has a slot. `T-1`, in slot 2, has no result.

Near miss: Rule (b) compares it with the number `3`: `T-2` and `R-2` are out of scope.

Expected: `check` and `events` report `invalid-query` at the model file, with `2` to write; `R-1` is `none`, and the run is not ok.

Malfunction it reveals: A test excused by quotes around a number, with an ok.

```xml tyr
<tyr-field name="case">out-of-scope-value-type</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
<tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d174364f-7bac-4a90-998c-978fac0ccb82" type="case">
```

### A rule that names a key no item has any more is told

Fault: The rule excuses every requirement but `R-5` and `R-2`. `R-5` is `R-1` now, so the rule excuses it, and its test has no result.

Near miss: `R-2`, which the rule names too, is there: it is judged, and nothing is said of it.

Expected: `check` and `events` warn with `unknown-key` at the model file, naming `R-5`; `R-1` is out of scope, as the rule says, and `--strict` fails.

Malfunction it reveals: A requirement that a new key moved out of a gate, with an ok.

```xml tyr
<tyr-field name="case">out-of-scope-key-gone</tyr-field>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="29fed57e-5901-4234-b1b9-f8d74f0ca7b3" type="case">
```

### Events judge an external project's items by its own links

Fault: the vehicle's model has no link rule of its own; the product's test `T-2` failed and `PRD-3` has no test.

Near miss: `T-1` passed, so `PRD-1`, which it verifies in the product, passes through `product:verifies`.

Expected: `PRD-2` fails, `PRD-3` has no link, `PRD-1` passes, under the heading `through product:verifies`; no diagnostic.

Malfunction it reveals: An external requirement judged from the wrong links, or missing from the list because the opened model has no rule that reaches it.

```xml tyr
<tyr-field name="case">events-external</tyr-field>
<tyr-link type="verifies" target="535a76ff-a8bd-4a13-b79b-d7f964efd213"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1120e9fb-7f28-4cd2-92b0-54bb6845ca57" type="case">
```

### Another customer's link changes no scope

Fault: `PRD-2` of the product is needed by `other` alone, a customer that only the product lists; the rule leaves out what no link `met_by` names.

Near miss: `PRD-3` is needed by `part`, which the opened model lists itself.

Expected: `PRD-2` is out of scope, `PRD-3` has no link and keeps the run from passing, `PRD-1` passes; no diagnostic, and `other` named nowhere.

Malfunction it reveals: A verdict that depends on another customer of the product, or on whether that project is on the machine.

```xml tyr
<tyr-field name="case">events-unlisted-links</tyr-field>
<tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"/>
</tyr-item>
```

```xml tyr
<tyr-item id="11c8e0cf-396e-4376-9d90-7fc5b0b498c4" type="case">
```

### Events judge with an event type taken from another project

Fault: the vehicle defines no event type of its own: it takes `result` from the product with `from:`, adding a rule that leaves `PRD-3` out, and the event source `rig` with `uses:`. The product's test `T-2` failed.

Near miss: `T-1` passed, so `PRD-1` passes through the product's `verifies`, which the taken event type names as `product:verifies`.

Expected: `PRD-1` passes, `PRD-2` fails, `PRD-3` is out of scope by the added rule, with its reason, under the heading `through product:verifies`; no diagnostic.

Malfunction it reveals: a taken event type judging through the vehicle's own links (none), its targets read as the vehicle's types, or the rule added with `from:` lost.

```xml tyr
<tyr-field name="case">events-shared</tyr-field>
<tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9ca3477c-672e-4940-8a3a-3473631d5609" type="case">
```

### A taken event type judges this project's tests when their type is taken too

Fault: the project takes from `product` the event type `result`, its target type `test`, the link type `verifies` and the item type `req`. Its own test `T-2` failed in the run.

Near miss: its test `T-1` passed. The product's rule also lets a test verify a `prd_req` and requires a test of each; `PRD-1`, of the product, has none here. Case `events-shared` is the same without the target type taken: the product's tests are judged.

Expected: `T-1` and `R-1` pass, `T-2` and `R-2` fail, through this project's `verifies`; `PRD-1` reads `no link needed`, not `no link`.

Malfunction it reveals: this project's tests refused as targets, or judged through the product's links so that its requirements have no result, or the product's requirements missed in this project's run.

```xml tyr
<tyr-field name="case">events-shared-own</tyr-field>
<tyr-link type="verifies" target="f5d0cf16-2250-4819-aedc-9acc4185d4ba"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3fd682c8-d035-4ad6-9805-9bd4a44e96f0" type="case">
```

### An item is checked against a field type taken from another project

Fault: `R-2` has `asil="E"`, and the field type `asil`, taken from the project `base` with `uses:`, has the values `QM`, `A`, `B`, `C` and `D`.

Near miss: `R-1` has `asil="B"`, one of them.

Expected: one `invalid-field-value` error on `R-2`, naming the values `base` gives, and that they are from `base` as found here.

Malfunction it reveals: a taken field type not applied, an item of it accepted with any value, or the model refused because the type is not defined in it.

```xml tyr
<tyr-field name="case">shared-field-type</tyr-field>
<tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a00bcf8f-9a83-4761-8fd9-ffa91cd0ea9b" type="case">
```

### An item is checked against an item type taken from another project

Fault: `PART-2` has no `status`, which the item type `req`, taken from the project `product` with `from:`, requires; the third item has the key `REQ-3`, the product's prefix, where this project gives its own.

Near miss: `PART-1` has a `status`, this project's key prefix and the field `bus`, which only this project adds, and is in a file the product's `paths` do not allow.

Expected: a `missing-field` error on `PART-2` and an `invalid-field-value` error on `REQ-3`, naming this project's pattern.

Malfunction it reveals: a taken item type whose required fields are not asked for, its key still checked against the product's pattern, or the product's `paths` applied here.

```xml tyr
<tyr-field name="case">shared-item-type</tyr-field>
<tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7e08ce2b-4186-468c-9221-c86d66e3a5b1" type="case">
```

### An item type the other project no longer has stops the model

Fault: the project takes the item type `req` from `product`, where it is now called `requirement`.

Near miss: case `shared-item-type`, where the type is there.

Expected: the project does not open: the error says that `product` has no item type `req` and names those it has.

Malfunction it reveals: the items of the lost type passed as of an unknown type nobody checks, or the type read as one without fields.

```xml tyr
<tyr-field name="case">shared-item-type-missing</tyr-field>
<tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="007b3cb8-6560-49c9-b296-f81cb198b0dd" type="case">
```

### The rules of a link type taken from another project hold for this project's items

Fault: the link types `satisfies` and `verifies` are taken from `product` with the item types `req` and `test`, but not `prd_req`. `R-2` has no test, and `R-3` satisfies no product requirement; the product's rules require both.

Near miss: `R-1` has both. Nothing here links to `PRD-2`, which the product's rule requires of its own project, not of this one.

Expected: a `missing-incoming-link` error on `R-2` and a `missing-outgoing-link` error on `R-3`; `coverage` has two rules, both at 2 of 3, and none for the product's items.

Malfunction it reveals: a required link lost on the way so that a requirement without a test or without its link upstream passes, the rules read as the product's own items', or this project asked to satisfy every requirement of the product.

```xml tyr
<tyr-field name="case">shared-link-type</tyr-field>
<tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c7c4b8d1-e94a-4846-b527-ba06f53452de" type="case">
```

### A taken rule into item types of both projects asks for the link of this project's only

Fault: the product's rule lets a `test` verify a `req` or a `prd_req` and requires a test of each. This project takes `req` and `test`. `R-2` has no test.

Near miss: `R-1` has one, and `T-1` verifies a requirement of the product too, which is allowed; `PRD-2` has no test here, which is not asked for.

Expected: one `missing-incoming-link` error on `R-2`; the link into the product is no finding, and `coverage` has one rule, at 1 of 2.

Malfunction it reveals: the rule dropped because one of its targets is another project's, or the product's requirements reported here.

```xml tyr
<tyr-field name="case">shared-link-type-split</tyr-field>
<tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"/>
</tyr-item>
```

```xml tyr
<tyr-item id="468b956a-3c09-4f0d-b7da-c6ae36cb9488" type="case">
```

### Only links of this project's own types count from the projects that use it

Fault: `PRD-2` to `PRD-7` have no link that counts: `PRD-2` is satisfied by an obsolete requirement of `part`; `PRD-3` from `other`, whose `satisfies` and `req` are its own of the same names; `PRD-4` from the item type `note`, which `part` added to the taken link type; `PRD-5` in `stranger`, which only `part` lists; `PRD-6` by an item with the id of an earlier one; `PRD-7` by nothing.

Near miss: `PRD-1` is satisfied by a requirement of `part`, which has taken both types, and `PRD-8` in this project.

Expected: a `missing-incoming-link` error on each of `PRD-2` to `PRD-7`, saying why a link does not count but of `PRD-5`, as `stranger` is named nowhere, and of `PRD-7`; `coverage` at 2 of 8, 1 item by links in `part`.

Malfunction it reveals: a requirement shown as covered by a link that only looks like the rule's: of another meaning, retired, from a project nobody named, or from an item that is not the one its id names.

```xml tyr
<tyr-field name="case">coverage-from-users</tyr-field>
<tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dca0d52c-3ff0-419f-9cc6-04acc1f50316" type="case">
```

### An item without a link is missing it while a using project is not available

Fault: `PRD-2` has no `satisfies` link here or in `part`; `away`, which the model lists too, is not available, so its link may be there.

Near miss: `PRD-1` is satisfied by a requirement of `part` and stays covered.

Expected: a `missing-incoming-link` error on `PRD-2` that names `away`, beside the `external-unavailable` warning, so that a plain `check` fails; `coverage` at 1 of 2, `away` named as where the missing link may be (`may_be_in`); the report counts one gap and no rule as met.

Malfunction it reveals: a check that passes, or a requirement that reads as met, only because a project is not at hand.

```xml tyr
<tyr-field name="case">coverage-from-users-unavailable</tyr-field>
<tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6c591300-fea2-4433-9df6-4bd742037d34" type="case">
```

### A test of a project that uses this one gives no result in a run here

Fault: a run of `product` with one event, on its own test `T-1`. `R-2` is verified only by `T-7`, a test of `part`, which has taken the item type `test` and the link type `verifies`. `R-3` has no test anywhere.

Near miss: `R-1` is verified by `T-1`, which passed, and by `T-7`; `R-4` is verified by a review, which the rule excepts, and by `T-7`.

Expected: `R-2` is `none` with `part:T-7` named, `R-3` `no link` and the one `missing-incoming-link` error, `R-1` `pass`, `R-4` `no link needed`; `coverage` counts `R-2` as covered.

Malfunction it reveals: a requirement passed or excused by a test whose result nobody gave, or called unlinked where coverage has its link.

```xml tyr
<tyr-field name="case">events-from-users</tyr-field>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
<tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e4a8248e-4862-4cdd-a524-e0a332d9c6dd" type="case">
```

### A model whose project to take from cannot be found is refused

Fault: the model takes the field type `asil` from `base`, whose `path` does not exist. The event source `bench` names an event type `reslt` that is not there: a fault of its own.

Near miss: `external-unavailable`: an external the model takes nothing from, whose absence is only a warning. The event type `result` uses `asil`, and the event source `rig` names `result`: neither is a fault of its own.

Expected: the project does not open: every report is the error that says first that `base` is needed and what is wrong with its place, with the `tyr projects add` command that gives the right one, and after it `reslt` as the model's one problem of its own.

Malfunction it reveals: the model read without the definitions it takes, so that the items of a missing type are checked against nothing, or the run passing as if the project gave nothing; a fault hidden behind the missing project, or one named that is not there.

```xml tyr
<tyr-field name="case">shared-unavailable</tyr-field>
<tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2d7691a8-65a9-4144-b9cb-b5fa2772c4b1" type="case">
```

### A definition taken in a circle is refused

Fault: the project `a` takes the field type `verdict` from `p`, and `p` takes it from `a`; neither defines it.

Near miss: the two list each other as externals, which is allowed.

Expected: the project does not open: the error says `verdict` leads back to itself, naming `a` and `p` on the way.

Malfunction it reveals: a load that never ends, or the type read as defined by one of them.

```xml tyr
<tyr-field name="case">shared-circle</tyr-field>
<tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="afa2af03-2a6c-4210-968d-a86a915e9cb4" type="case">
```

### A project's selection of a product puts the rest out of scope, never a failure

Fault: `PRD-6` is in the vehicle's selection (`SCOPE-1`: wiping and washing, with a heated nozzle) and its test has no event; `PRD-2` needs the rain sensor, which the vehicle does not select, but its test ran and failed.

Near miss: `PRD-5` is in a document all of which needs the rain sensor, so no query of `SCOPE-1` selects it, and its test has no event; the rule `type == "prd_req" && !selected("platform_scope")` puts it out of scope.

Expected: `PRD-2` fails and `PRD-6` is `none`; `PRD-5` is `out of scope` with the rule and its reason, 1 item out of scope; `PRD-1`, `PRD-3` and `PRD-4` pass.

Malfunction it reveals: A selection that hides a failure, or that excuses a requirement the project selected.

```xml tyr
<tyr-field name="case">events-selection</tyr-field>
<tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"/>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="49642c71-3348-41e6-92f8-dc91330cd009" type="case">
```

### A selection's query that compares with a code span

Fault: The second query of `SCOPE-1` selects the requirements whose text holds `` `can0` ``, with its backticks: `PRD-6`, whose test has no event.

Near miss: `PRD-5` holds no such text, no query selects it, and its test has no event either.

Expected: `PRD-6` is `none`, so the gate fails; `PRD-5` is `out of scope`; `check` finds the rows of the selection current.

Malfunction it reveals: A query read without what stands between its backticks, which selects nothing, so that a requirement without a result is out of scope, and nothing asks for it once the rows are written.

```xml tyr
<tyr-field name="case">events-selection-code-span</tyr-field>
<tyr-link type="verifies" target="98528988-7c72-4855-aa67-73ae704a90df"/>
<tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"/>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="89956a5e-3adf-4415-8374-e01dd83839cf" type="case">
```

### A change of the product that moves the project's scope is not missed

Fault: since `SCOPE-1`'s rows were written, the product gained `PRD-7` in a selected document, and `PRD-6` now also needs the rain sensor, which the vehicle does not select; the rows were not written again.

Near miss: `events-selection`: the same project with its rows current gives no warning.

Expected: `stale-selection` on `SCOPE-1` naming `+PRD-7` and `−PRD-6`, and `stale-table` in check; the run is judged by the selection as it is now: `PRD-7` is `none`, `PRD-6` `out of scope`; `events --strict` is not ok.

Malfunction it reveals: A product change that moves a requirement into or out of a project's gate unseen.

```xml tyr
<tyr-field name="case">events-selection-stale</tyr-field>
<tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"/>
<tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c6e85e27-a3ac-4c99-8e9f-3714c9f80b25" type="case">
```

### A missing external project is one warning, its links unchecked

Fault: The model lists an external project `up` at a `path` that does not exist, and `R-1` has a `satisfies` link into it that a `require_outgoing` rule asks for.

Expected: One `external-unavailable` warning at `tyr-model.yaml:1` counting 1 link not checked; the check passes. `coverage` names `up` as unavailable and leaves the item out: 0 of 0, 1 `unchecked`.

Malfunction it reveals: The run failing on an absent external, the link reported as dangling or missing, or coverage counting an unchecked link as covered.

```xml tyr
<tyr-field name="case">external-unavailable</tyr-field>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"/>
<tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"/>
<tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c4ea55bd-c592-405d-8eff-4a598e9c4842" type="case">
```

### With `--require-externals` a missing external project is an error

Fault: The same project as `external-unavailable`: external `up` at a missing path, with one `satisfies` link into it.

Expected: With `--require-externals`, one `external-unavailable` error at `tyr-model.yaml:1` and `ok` false. `coverage` is as without the flag: `up` unavailable, 1 item `unchecked`.

Malfunction it reveals: The flag ignored so the check passes, or the flag changing coverage.

```xml tyr
<tyr-field name="case">external-unavailable-required</tyr-field>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a94cd50a-3771-4aa4-8258-47be2b6fea09" type="case">
```

### An item type is refused in a file type its model does not allow

Fault: The model allows `req` only in `markdown`, but `t.py` holds `R-2` in a Python comment.

Near miss: `R-1` is a `req` in `r.md`.

Expected: One `file-type-not-allowed` error at `t.py:1:3` on `R-2`, naming the allowed file types.

Malfunction it reveals: The `files` list of an item type not applied, or applied to the allowed Markdown file.

```xml tyr
<tyr-field name="case">file-type-not-allowed</tyr-field>
<tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6b4810bc-fd61-417d-b590-2f5fa83a8d2d" type="case">
```

### The target's own model decides what its fingerprint counts

Fault: after the review, the note of `R-1` here and a word of `N-2` in the external project `up` changed; and `up` holds a link of its own into this project that was never reviewed.

Near miss: the note of `N-1` in `up` changed too, but `up`'s model marks the note `suspect: false`, while this model counts the note of its own `R-1`.

Expected: `suspect-link` warnings for `R-1` and `N-2` only; `review --list` lists those two and counts the link from `up` apart, as waiting for review there, with the `tyr --project up review --list` command.

Malfunction it reveals: a target's fingerprint taken by the wrong model, which makes a link suspect for a field its owner left out or misses a change; or another project's links listed or counted as this project's.

```xml tyr
<tyr-field name="case">fingerprint-across-projects</tyr-field>
<tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"/>
<tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="77c85db0-73f6-446d-b106-d68dc2d06eec" type="case">
```

### A reviewed link turns suspect with each of these changes

Fault: a test's 16 `verifies` links were reviewed, then each target was changed in one way that counts: a number in the text, the title, letter case, a list item, a list marker, the heading level, a paragraph wrapped again, two spaces, an HTML comment, a no-break space, the key, a field changed, added or removed, a value of a multiple field added, and the item type.

Expected: `check` gives 16 `suspect-link` warnings, one per link, and a hint with the `tyr trace` command; `review --list` lists the 16 links as `suspect`.

Malfunction it reveals: a change to a reviewed target that leaves its link reviewed, so that a test is never looked at again after the requirement it verifies changed.

```xml tyr
<tyr-field name="case">fingerprint-differs</tyr-field>
<tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
<tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3263b967-1ad5-408c-bb89-9d450286788e" type="case">
```

### A reviewed link stays reviewed when only the layout changes

Near miss: a test's 10 `verifies` links were reviewed, then each target was changed in one way that does not count: trailing spaces, blank lines, line endings, a byte-order mark, the order of attributes, a field written as a tag of its own, the order of a multiple field's values, a field marked `suspect: false`, the target's own links, and the file it is in.

Expected: `check` reports nothing; `review --list` lists no link.

Malfunction it reveals: links made suspect by changes of layout or of what the target's model leaves out, which teaches a team to confirm suspect links without reading them.

```xml tyr
<tyr-field name="case">fingerprint-same</tyr-field>
<tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
<tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="182b7fe1-ce28-4ac7-bbc8-198793e51f2d" type="case">
```

### A heading inside a Markdown field is a warning

Fault: A `markdown` field `rationale` starts with the heading `# Why`.

Near miss: Another item's `rationale` uses bold text `**Why**` instead.

Expected: One `heading-in-field` warning on the first item (`r.md:2`), saying to use bold text; the check passes.

Malfunction it reveals: A heading in a field missed, or bold text taken for a heading.

```xml tyr
<tyr-field name="case">heading-in-field</tyr-field>
<tyr-link type="verifies" target="9f34370f-20fb-4bce-9466-6effe82bd3b6"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="34a49188-4b8f-4a6b-94d4-c4e2a6eb34a2" type="case">
```

### Enum values are compared with their letter case

Fault: `R-1` has `asil="d"` and `R-3` `asil="qm"`, where the enum lists `D` and `QM`.

Near miss: `R-2` has `asil="D"` as the model writes it.

Expected: Two `invalid-field-value` errors, on `R-1` and `R-3`, each listing the allowed values and asking `did you mean` the value in its case.

Malfunction it reveals: Enum values compared without case, the hint missing, or the exact value `D` refused.

```xml tyr
<tyr-field name="case">invalid-field-value</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a1ac420b-3d7b-4190-a9ea-ab1abb4985f0" type="case">
```

### Int, float, bool and pattern values are checked against their type

Fault: `R-1x` has a key off its pattern, `priority` 6 over the range 1..5, `weight` -1 under 0 and `done="yes"`; `R-2` has `priority="one"` and `weight="x"`.

Near miss: `R-3` has each value at its bound (`priority` 5, `weight` 0, `done` false), and `R-2`'s key and `done` are valid.

Expected: Six `invalid-field-value` errors: four on `R-1x` (pattern, range, range, bool) and two on `R-2` (not an integer, not a number).

Malfunction it reveals: A range bound treated as outside, a type not checked, or a wrong message for a kind.

```xml tyr
<tyr-field name="case">invalid-field-value-kinds</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8b768190-7719-493f-bff0-a5078c44f325" type="case">
```

### An id that is not a UUID is an error

Fault: An item has `id="R-1"`, which is not a UUID.

Near miss: `R-2` has a UUID.

Expected: One `invalid-id` error at `r.md:1` on `R-1`.

Malfunction it reveals: Ids not checked for shape, or a valid UUID refused.

```xml tyr
<tyr-field name="case">invalid-id</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e22e5bf9-76f0-4a51-a6cf-fbc498402adf" type="case">
```

### A model that is not valid is refused, with what is wrong

Fault: the model gives the field `colour` the type `shade`, which it does not define.

Expected: the project does not open: every report is the error `invalid model …: items 'req' field 'colour': unknown type 'shade'`, and no item is read.

Malfunction it reveals: a model with a mistake loaded anyway, so that a check passes on rules that were never what the team wrote.

```xml tyr
<tyr-field name="case">invalid-model</tyr-field>
<tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"/>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="77ae9659-a2dc-4d90-874a-155070738d69" type="case">
```

### An enum value that no field can have

Fault: The type `status` has the value ` approved` with a space before it, `colour` an empty one, and `side` lists `left` twice.

Near miss: The type `level` has a value with a space within it, and two that differ in the letter case alone.

Expected: The project does not open: the error names the three values, each with its type.

Malfunction it reveals: A value of the model that no item can have, so that a rule or an exception written for it never holds.

```xml tyr
<tyr-field name="case">invalid-enum-value</tyr-field>
<tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f062502b-6a94-4751-a575-589b08654ec4" type="case">
```

### A merge conflict in the model is told as one

Fault: The model holds an unresolved merge conflict, so that it is no YAML.

Near miss: The marker lines in the block of text above it are indented, and so are part of that text.

Expected: The project does not open, and the error names the file, the first and the last line of the conflict, and to keep one side, or what both changed, and to delete the marker lines; nothing of what YAML makes of it.

Malfunction it reveals: A model that a merge left in pieces reported as a mistake of YAML, whose repair drops what one branch changed.

```xml tyr
<tyr-field name="case">model-conflict</tyr-field>
<tyr-link type="verifies" target="99424988-9c5a-4c92-9ffb-b88473168c9b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="af84e8f1-5e2a-4ee1-81c1-4a422f53e62b" type="case">
```

### A field type cannot take a built-in one's name

Fault: the model defines field types named `markdown` (an enum) and `text` (a string), which are built in. Near miss: its field type `note`, a name of its own for the built-in `text`.

Expected: the project does not open: every report is the error `invalid model …` that names `markdown` and `text` as built-in type names, and not `note`; no item is read.

Malfunction it reveals: a built-in field type replaced by the model without a word, so that a field declared `markdown` or `text` is checked by other rules than those the documentation gives.

```xml tyr
<tyr-field name="case">built-in-field-type-name</tyr-field>
<tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"/>
</tyr-item>
```

```xml tyr
<tyr-item id="834bf2a8-8542-40b9-97fd-6ff41b2b3822" type="case">
```

### An obsolete attribute other than true or false is an error

Fault: `R-1` has `obsolete="yes"`.

Near miss: `R-2` has `obsolete="true"`.

Expected: One `invalid-obsolete` error on `R-1` saying the value must be `true` or `false`.

Malfunction it reveals: Any value read as obsolete without a report, or the valid `true` reported.

```xml tyr
<tyr-field name="case">invalid-obsolete</tyr-field>
<tyr-link type="verifies" target="d13da0f9-f315-45e6-a2a5-2762294f361f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9f6e9c57-77e8-4b14-8450-d5fcddc8fda4" type="case">
```

### A query that fails is an error, a tag sought in text a warning

Fault: One `<tyr-query>` has `type ==`, which does not compile; another looks for `<tyr-link` in `text`.

Near miss: A third query `type == "req"` holds the one item it finds, as tyr writes it.

Expected: An `invalid-query` error at `r.md:3` with the syntax error, and an `invalid-query` warning at `r.md:9` saying to use `data`; the valid query gets no `stale-query`.

Malfunction it reveals: A broken query passed, a query on `text` for tags not flagged, or a correct query reported stale.

```xml tyr
<tyr-field name="case">invalid-query</tyr-field>
<tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"/>
<tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b975b6f1-ead1-4b19-a924-a0d356a13197" type="case">
```

### A query for what the project cannot have is an error

Fault: Five `<tyr-query>`s ask for what no item can have: a label in place of the enum's value, the same negated, a misspelt field behind an `&&`, an item type the model lacks, and an unknown value in one of two lists added up.

Near miss: Queries for a value no item has yet, for any text in a field that is an enum in one type and free text in another, and for a value only the second of two lists added up can have.

Expected: `invalid-query` errors at `r.md:3`, `:9`, `:19`, `:25` and `:31`, each naming what is wrong; the negated query holds the item it finds and gets no `stale-query`; `info` counts five invalid queries; nothing on the near misses.

Malfunction it reveals: A query that can never match passed as an empty or a full list, or a possible one refused.

```xml tyr
<tyr-field name="case">invalid-query-value</tyr-field>
<tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"/>
<tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4c755978-c888-411a-9c8d-6be125a9e490" type="case">
```

### A list that asks for a link type or a kind of value there is not

Fault: Three lists: `!linked_from("verifes")`, a link type of no project; `slot != "2"`, a number compared with a text; `key == 1`, a text compared with a number.

Near miss: The same questions spelled right, in one query: it finds `R-1`, as is written there.

Expected: `invalid-query` at each of the first three, with the link type meant or the value to write, and no `stale-query`.

Malfunction it reveals: A list of every requirement, or of none, that reads as the answer to what was asked.

```xml tyr
<tyr-field name="case">invalid-query-never</tyr-field>
<tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6c5e66fb-39f7-4e2b-bbf3-c542de5ee919" type="case">
```

### An item in a blockquote is a warning

Fault: `R-1` stands in a blockquote, its tag blocks and all.

Near miss: The text of `R-2` holds a quote, and the wrapped opening tag of `R-3` ends in a line that starts with `>`: neither item is in a quote.

Expected: One `item-in-quote` warning at the opening tag of `R-1` (`a.md:4`), whose title and text are read with the quote's marks; the check still passes (`ok` true). `R-2` and `R-3` are not reported.

Malfunction it reveals: An item read with a fence as its title without a word, or an item reported for a quote in its own text.

```xml tyr
<tyr-field name="case">item-in-quote</tyr-field>
<tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="43e38fab-de38-4b0e-909c-ea5850c455b4" type="case">
```

### An unresolved merge conflict is an error

Fault: The marker lines of a merge conflict stand in `a.md` around prose and, with the merge base, in the text of `R-2`, and in the code of `b.rs`.

Near miss: `R-1`, between the two conflicts of `a.md`, is read as it is; what only looks like a conflict is the case `no-conflict-marker`.

Expected: Three `conflict-marker` errors, at the first line of each conflict and with its last (`a.md:3`, `a.md:14` and `b.rs:4`), the second naming `R-2` as the item both sides are read as; the check fails (`ok` false).

Malfunction it reveals: A file left half merged that passes the check, both sides read as one text.

```xml tyr
<tyr-field name="case">conflict-marker</tyr-field>
<tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d13bf179-b599-4861-9ea9-38f34c504c53" type="case">
```

### A conflict around items says how to keep both sides

Fault: Five files, each with an unresolved merge conflict around items: two new items that share the closing tag below (`a-two.md`), two whole ones (`b-whole.md`), one item with another key on each side (`c-same.md`), and one that one branch changed and the other moved further down, with the old text between (`d-moved.md`).

Near miss: The conflict of `e-one-side.md` has an item on one side alone, and `R-7` in `d-moved.md` stands outside the conflict once: neither is named.

Expected: One `conflict-marker` error per file: for `a-two.md` both items by line, to keep both and the line to copy; for `b-whole.md` to keep both, one after the other; for `c-same.md` to keep one tag; for `d-moved.md` the line where the item also stands, to carry over what differs, and the old text to delete; for `e-one-side.md` to keep one side or both joined. `nested-item` in `a-two.md` and `c-same.md`; two `duplicate-id` errors in `d-moved.md` that name the conflict to resolve first and no command.

Malfunction it reveals: Advice that makes one item of two, leaves an item twice or drops what one branch changed; a conflict without items on both sides taken for one of these; or a command to delete an item whose file is not resolved yet.

```xml tyr
<tyr-field name="case">conflict-marker-items</tyr-field>
<tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="01f07e42-3da6-4535-bed3-7c104ef07965" type="case">
```

### A conflict inside a tag keeps the values of both sides

Fault: Two branches changed the tag of `R-1`, whose attributes stand on lines of their own, so that both sides of the conflict end it (`a-tag.md`): `owner` and `release`, which takes several values, on both, `since` on one. In `c-field.md` both sides of a conflict hold the field `owner`, and each something else.

Near miss: In `b-whole.md` each side holds the whole tag of `R-2`, no value on both: nothing is named beside the tag.

Expected: One `conflict-marker` error per file: for `a-tag.md` the tag of 11111111 by line, to keep the attributes of both once, one value of `owner` and both of `release`, with one `>` after the last; for `b-whole.md` to keep one tag; for `c-field.md` one side or both joined with `owner` only once, and the item both are read as.

Malfunction it reveals: Advice to join the two sides, by which the first `>` ends the tag and what the other branch wrote stands as text: a value gone while the check passes, or a field twice.

```xml tyr
<tyr-field name="case">conflict-in-a-tag</tyr-field>
<tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
</tyr-item>
```

```xml tyr
<tyr-item id="36385a6c-ffe9-4f74-bf5d-513d336f24df" type="case">
```

### What only looks like a merge conflict is not reported

Fault: None: this is the near miss of `conflict-marker`.

Near miss: `a.md` holds a heading underlined with seven `=`, seven `<` alone, and an example of a conflict in a code fence (`R-1`), indented and quoted (`R-2`); `b.rs` holds one in a string literal.

Expected: No diagnostic; the check passes.

Malfunction it reveals: A document that explains merge conflicts, or a heading, taken for a conflict.

```xml tyr
<tyr-field name="case">no-conflict-marker</tyr-field>
<tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
</tyr-item>
```

```xml tyr
<tyr-item id="22c61b0d-c886-46b8-9b36-a6450600004b" type="case">
```

### A link whose target is a key is an error that `--fix` repairs

Fault: A `test` item links `R-1` with `target="R-1"`, the key, not the id.

Near miss: Its second link names `R-2` by id.

Expected: One `link-by-key` error at `r.md:2` naming the id to write and that `tyr check --fix` writes it; no `dangling-link`.

Malfunction it reveals: A key target reported as dangling or taken silently, or the link by id reported.

```xml tyr
<tyr-field name="case">link-by-key</tyr-field>
<tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a806840f-93c7-4bb8-bbad-6263e79eae27" type="case">
```

### A link by key to an item whose id another item has

Fault: A `test` item links `R-2` by key, and `R-2` has the id of `R-1`: written as the target, that id would name `R-1`.

Near miss: Its second link names `R-3` by key, whose id no other item has.

Expected: Two `link-by-key` errors: at `r.md:2` that `R-2` shares its id with `R-1` and to settle that first, with no word of `tyr check --fix`; at `r.md:3` the id that `tyr check --fix` writes. One `duplicate-id`.

Malfunction it reveals: A fix promised, and then made, that turns the link to `R-2` into one to `R-1`.

```xml tyr
<tyr-field name="case">link-by-key-shared-id</tyr-field>
<tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"/>
<tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"/>
</tyr-item>
```

```xml tyr
<tyr-item id="747c27cd-f5f9-449a-83ff-62f8736debc5" type="case">
```

### A cycle of typed links is warned once, untyped links not at all

Fault: `R-1` refines `R-2` and `R-2` refines `R-1`.

Near miss: `R-3` refines `R-1` without closing a cycle, and `R-1` and `R-3` relate to each other with `relates`, which names no types.

Expected: One `link-cycle` warning on `R-2` (`r.md:8`), the link that closes it, naming the path `R-1 → R-2 → R-1`; the check passes.

Malfunction it reveals: A cycle missed or reported twice, a chain without a cycle reported, or `relates` checked for cycles.

```xml tyr
<tyr-field name="case">link-cycle</tyr-field>
<tyr-link type="verifies" target="fc356e8c-6451-4f9b-abf1-71e43cf13722"/>
</tyr-item>
```

```xml tyr
<tyr-item id="40c52aee-5b81-4b0c-9da7-40bd37915dd4" type="case">
```

### A cycle of two items with one key

Fault: Two items have the key `R-1` and refine each other.

Near miss: `R-3` and `R-4`, with keys of their own, refine each other too.

Expected: A `duplicate-unique-value` error, and two `link-cycle` warnings: the one of the items with a shared key names them by short id, the other reads `R-3 → R-4 → R-3`.

Malfunction it reveals: A cycle told as `R-1 → R-1 → R-1`, which finds no item.

```xml tyr
<tyr-field name="case">link-cycle-shared-key</tyr-field>
<tyr-link type="verifies" target="fc356e8c-6451-4f9b-abf1-71e43cf13722"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="40fc2abd-ad9b-4b9f-84ea-d5cdccd9075b" type="case">
```

### A link from a type the rule does not allow neither passes nor covers

Fault: A `note` item links `R-1` with `verifies`, a link the model allows only from `test`.

Near miss: A `test` item verifies `R-2`.

Expected: A `link-not-allowed` error on the note and a `missing-incoming-link` error on `R-1`, since the refused link does not count. `coverage` gives 1 of 2 (50 %), `R-1` uncovered.

Malfunction it reveals: A link from the wrong type allowed, or counted toward coverage.

```xml tyr
<tyr-field name="case">link-not-allowed</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="548a0a87-8f94-4e5b-9b32-9e9bbf3a88b0" type="case">
```

### An active item linking an obsolete one is warned

Fault: An active `test` verifies `R-1`, which is obsolete.

Near miss: An obsolete `test` also verifies `R-1`, and the active test verifies the current `R-2`.

Expected: One `link-to-obsolete` warning at `r.md:10` with the `tyr unlink` command; the check passes. `coverage` counts only `R-2`: 1 of 1, as the obsolete `R-1` needs no link.

Malfunction it reveals: A link to an obsolete item not warned, an obsolete source warned, or an obsolete item counted as uncovered.

```xml tyr
<tyr-field name="case">link-to-obsolete</tyr-field>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a144ed6d-ca19-420a-ad55-d1788d2cb3ca" type="case">
```

### A link into a part of a product the project does not select

Fault: `VEH-3` allocates a need to `PRD-2`, the product's rain function, which the vehicle's selection `SCOPE-ALPHA` does not select.

Near miss: `VEH-1` allocates to `PRD-1`, which `SCOPE-ALPHA` selects; `VEH-2` complies with `REG-1` of a regulations project from which no selection selects.

Expected: one `link-outside-selection` warning, on `VEH-3`, naming the link type `allocates`, `product:PRD-2` and `SCOPE-ALPHA`; none for `VEH-1` and `VEH-2`.

Malfunction it reveals: A project whose needs are allocated to a part of the product it does not use reads clean; or a warning on every link into an external project, which teams learn to ignore.

```xml tyr
<tyr-field name="case">link-outside-selection</tyr-field>
<tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f55507d2-6070-44fe-a5b5-99a79e5b5351" type="case">
```

### An opening tag longer than the line width is a warning

Fault: With `line_width: 60`, `R-1`'s opening tag is on one line past 60 characters.

Near miss: `R-2` has the same attributes wrapped, one per line.

Expected: One `long-tag` warning on `R-1` saying `tyr check --fix` puts each attribute on a line of its own; the check passes.

Malfunction it reveals: The width not applied, or a wrapped tag measured as one line.

```xml tyr
<tyr-field name="case">long-tag</tyr-field>
<tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d159b90e-0159-486b-b562-d11f690d58be" type="case">
```

### An unquoted attribute is malformed and its item is not read

Fault: `R-1`'s opening tag has `key=R-1` without quotes.

Near miss: `R-2` is well formed.

Expected: A `malformed-tag` error at `r.md:1` and a `stray-close` error at `r.md:3`, as the item's close has no open; 1 item read.

Malfunction it reveals: A malformed tag read as an item, or the scan stopping before `R-2`.

```xml tyr
<tyr-field name="case">malformed-tag</tyr-field>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a63f1e2a-d208-4363-a315-3700d9cc041c" type="case">
```

### A value in backticks is read with them

Fault: Two `req` items share the unique key `` `f` ``, written with its backticks.

Near miss: The third has the key `` `g` ``.

Expected: One `duplicate-unique-value` error on the second item, naming the key with its backticks; the report names all three by their keys.

Malfunction it reveals: What stands between backticks in an attribute read as blank, so that a value, and what a check would find in it, is missing without a word.

```xml tyr
<tyr-field name="case">attribute-code-span</tyr-field>
<tyr-link type="verifies" target="98528988-7c72-4855-aa67-73ae704a90df"/>
<tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="73f1c9c5-1059-48fa-9442-923564203423" type="case">
```

### A quote between backticks ends the value, and is told

Fault: The `rationale` of `R-1` holds `"on"` between backticks, whose first quote ends the value.

Near miss: `R-2` has the same value with its quotes written `&quot;`.

Expected: A `malformed-tag` error at `r.md:1`, naming `rationale` and `&quot;`, and a `stray-close` error at `r.md:3`; only `R-2` is read.

Malfunction it reveals: An item read with a value that lacks what is written between the backticks.

```xml tyr
<tyr-field name="case">attribute-code-span-unread</tyr-field>
<tyr-link type="verifies" target="98528988-7c72-4855-aa67-73ae704a90df"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de7ab8d5-2430-4312-9682-2d4fa643e3ad" type="case">
```

### A document tag inside an item or written twice is misplaced

Fault: `a.md` has a `<tyr-doc>` inside `R-1`; `b.md` has two `<tyr-doc>` tags.

Near miss: The first `<tyr-doc>` of each file, outside every item.

Expected: Two `misplaced-doc-tag` errors: on `R-1` at `a.md:4` and at `b.md:2`, the second tag.

Malfunction it reveals: A document tag inside an item or a second one taken silently, or the first, valid tag reported.

```xml tyr
<tyr-field name="case">misplaced-doc-tag</tyr-field>
<tyr-link type="verifies" target="0ce1465f-f8ce-4256-afb6-9d33d78c0715"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2dc6bedf-281a-434e-b9c0-e76cf539f464" type="case">
```

### A reference inside a field is misplaced

Fault: `R-1`'s `note` field holds a `<tyr-ref>`, which is read as plain text there.

Near miss: `R-2` has a `<tyr-ref>` in its text.

Expected: One `misplaced-ref` error at `r.md:2:24` on `R-1`, saying to move it into the item's text; `refs` counts 1.

Malfunction it reveals: A reference in a field counted or missed, or the reference in the text reported.

```xml tyr
<tyr-field name="case">misplaced-ref</tyr-field>
<tyr-link type="verifies" target="859d7fd0-797e-46b2-ba96-ea0868558036"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d5ada4db-3021-4ad0-ad1e-feb2e58e23ca" type="case">
```

### A required field that is absent is an error

Fault: The model makes `key` required, and the first `req` has none.

Near miss: `R-2` has its key.

Expected: One `missing-field` error on the first item, by short id, naming the field and its type.

Malfunction it reveals: A required field not enforced, or an item with the field reported.

```xml tyr
<tyr-field name="case">missing-field</tyr-field>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ff973780-ba83-4e6f-bbac-1b90853d66d7" type="case">
```

### A required multiple field with only separators is empty

Fault: A required `multiple` field `tags` is `""` on one item and `" , "` on another.

Near miss: A third item has `tags="x"`: one value is enough.

Expected: Two `missing-field` errors saying `tags` is empty, at `r.md:1` and `r.md:5`.

Malfunction it reveals: Separators taken for values, an empty value checked as a value, or one value refused.

```xml tyr
<tyr-field name="case">missing-field-multiple</tyr-field>
<tyr-link type="verifies" target="63055caa-f339-48c7-9f5a-6b7646c7cf0b"/>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
<tyr-link type="verifies" target="cc795d23-362b-4ae5-963b-8ad5aa21415e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bef7056a-0578-4dfc-b4f5-b30b3b5599f5" type="case">
```

### An item without an id is an error that `--fix` repairs

Fault: The `req` with `key="R-1"` has no `id`.

Near miss: `R-2` has an id.

Expected: One `missing-id` error on `R-1`, named by key, saying `tyr check --fix` assigns one.

Malfunction it reveals: An item without an id skipped or not named.

```xml tyr
<tyr-field name="case">missing-id</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="50b49d8a-5db0-44a3-83ce-71cb8af2b63b" type="case">
```

### A blank id is no id

Fault: `R-1` has `id=""` and `R-2` `id=" "`.

Near miss: `R-3` has an id.

Expected: Two `missing-id` errors, on `R-1` and `R-2`, saying `tyr check --fix` assigns one; no `invalid-id` and no `duplicate-id`.

Malfunction it reveals: Two blank ids taken for one id that the items share, or a blank id that no command puts right.

```xml tyr
<tyr-field name="case">blank-id</tyr-field>
<tyr-link type="verifies" target="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b2a80bf1-5854-4fd8-8778-393b40fa7ecd" type="case">
```

### A required incoming or outgoing link that is missing is an error

Fault: `R-1` has no `verifies` link from a test (`require_incoming`); one `test` has no `traces` link (`require_outgoing`).

Near miss: `R-2` is verified, and the other test traces `R-2`.

Expected: A `missing-incoming-link` error on `R-1` and a `missing-outgoing-link` error on the first test with the `tyr link` command. `coverage` gives each rule 1 of 2 (50 %) with that item uncovered.

Malfunction it reveals: A missing link in either direction not found, the satisfied items reported, or a wrong coverage share.

```xml tyr
<tyr-field name="case">missing-links</tyr-field>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
<tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8fbecf55-baed-46ca-8f2a-b5f7629110c1" type="case">
```

### An item without a type is reported, and not checked against a type's rules

Fault: One item has no `type` (and an `asil` not in the enum); another has `type=""`.

Near miss: `R-3` has a type.

Expected: Two `missing-type` errors, at `r.md:1` and `r.md:5`; the bad `asil` of the first is not reported.

Malfunction it reveals: An empty type taken as a type, or an untyped item checked against a type's fields.

```xml tyr
<tyr-field name="case">missing-type</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="996ead1b-e123-4b81-bd2a-9a461bce75f5" type="case">
```

### An item missing its close gives one nested-item error

Fault: `R-1` has no `</tyr-item>`, so `R-2` starts inside it.

Near miss: `R-3` stands on its own after them.

Expected: One `nested-item` error on `R-1` at `r.md:4`, naming the item read as part of it by short id and asking whether `</tyr-item>` is missing; 2 items read.

Malfunction it reveals: Several errors for one cause, the inner item counted twice, or `R-3` swallowed too.

```xml tyr
<tyr-field name="case">nested-item</tyr-field>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ad3c0045-c108-4342-bd80-e687d23a6465" type="case">
```

### A check over paths that hold no item warns and fails when strict

Fault: `check --strict notes` names a directory whose one file holds no item.

Near miss: `r.md` holds an item, outside the paths given.

Expected: With `--strict notes`, one `no-items` warning naming `notes/`, and `ok` false. `coverage` gives 0 items in scope of 1 in total.

Malfunction it reveals: A check over nothing passing, or items outside the paths counted in scope.

```xml tyr
<tyr-field name="case">no-items</tyr-field>
<tyr-link type="verifies" target="28009434-ea4b-4c9c-891f-dc8ee79e9fb0"/>
<tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"/>
<tyr-link type="verifies" target="42212ede-3b50-45c3-9f68-a364464a6708"/>
</tyr-item>
```

```xml tyr
<tyr-item id="82078d17-4e70-48bf-b21e-f3c467d6c330" type="case">
```

### A file not in UTF-8 is an error when it holds a tag, else a warning

Fault: `latin1-tag.md` is Latin-1 and holds an item; `utf16.md` is UTF-16 and holds an item; `latin1-plain.md` is Latin-1 without a tag.

Near miss: `ok.md` is UTF-8 and is read.

Expected: `not-utf8` errors for `latin1-tag.md` (at the first bad byte) and `utf16.md`, a `not-utf8` warning for `latin1-plain.md`; 1 item read.

Malfunction it reveals: A file not in UTF-8 skipped without a word, a UTF-16 tag not seen, or a file without tags made an error.

```xml tyr
<tyr-field name="case">not-utf8</tyr-field>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7ec1d126-ce83-41a9-a7ab-25891ab70440" type="case">
```

### A fingerprint in the older form stays reviewed while it matches

Fault: Three `verifies` links of a reviewed type record fingerprints. The link to `R-1` records an older-form `sha256:` fingerprint that still matches; the link to `R-2` records an older-form one that no longer matches.

Near miss: The link to `R-3` records a current `v2:sha256:` fingerprint that matches: nothing is reported for it.

Expected: `check` gives an `old-fingerprint` warning on the link to `R-1`, saying it stays reviewed and `tyr check --fix` writes the current form, and a `suspect-link` warning on the link to `R-2`.

Malfunction it reveals: Links reviewed before the fingerprint changed form turning suspect all at once, an older-form fingerprint that no longer matches passing as reviewed, or a current one reported.

```xml tyr
<tyr-field name="case">old-fingerprint</tyr-field>
<tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
<tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="75a2c9f9-6c99-47a1-9d14-26c028d3c0a9" type="case">
```

### Other markup beside items is text

Near miss: a Markdown file holds HTML (a heading with `<small>`, a `<div>` with `<br>` and an anchor, `<b>` and `<em>` inside an item, an HTML comment) and comparisons such as `p < 2 bar`; a C++ file holds `#include <vector>`, templates and `a < b` in and beside an item's comment.

Expected: `check` reports nothing and counts 2 items.

Malfunction it reveals: markup that is not tyr's read as a tag, which gives false errors or cuts an item's text.

```xml tyr
<tyr-field name="case">other-markup</tyr-field>
<tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"/>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
<tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ec0e7a17-8cd7-4294-9edb-8ba58544b34a" type="case">
```

### A link outside any item is a structural error

Fault: A `<tyr-link>` stands at the top of `r.md`, before any `<tyr-item>`.

Near miss: Item `R-1` below holds a `<tyr-field>` inside it: that one is read and not reported.

Expected: `check` gives one `outside-item` error at line 1 of `r.md`.

Malfunction it reveals: A stray link silently dropped or attached to the next item, or a field inside an item reported as outside.

```xml tyr
<tyr-field name="case">outside-item</tyr-field>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="89353d3b-f7d8-4951-8a22-07e7137f1398" type="case">
```

### An item outside its type's paths is reported

Fault: The `req` type allows only `reqs/**`, but item `R-2` is in `other/r.md`.

Near miss: Item `R-1` in `reqs/r.md` lies within the allowed paths and is not reported.

Expected: `check` gives one `path-not-allowed` error on `R-2`, naming the file and the allowed glob `reqs/**`.

Malfunction it reveals: Path globs of an item type not applied, or applied so that an item inside them is refused.

```xml tyr
<tyr-field name="case">path-not-allowed</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3b12753-b58a-4621-8bca-47679bcbbd09" type="case">
```

### A title still holding the template placeholder is reported

Fault: Item `R-1` still has the template's `TODO: title` heading and `TODO: describe the requirement.` text.

Near miss: Item `R-2` has a real title and text and is not reported.

Expected: `check` gives one `placeholder` warning on `R-1`, naming `tyr set R-1 --title TITLE`.

Malfunction it reveals: An item left as `create` wrote it passing unnoticed, or a written item taken for a placeholder.

```xml tyr
<tyr-field name="case">placeholder</tyr-field>
<tyr-link type="verifies" target="76ab6d7b-da3e-4fbc-8ea0-2ca070d519f5"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a61f1728-c608-4de9-b95b-18fff6687b3e" type="case">
```

### A key typed as plain text is offered as a reference

Fault: With `plain_keys: fix` in the model, the text of `R-1` names `R-2` as plain text.

Near miss: `R-2` names its own key in its text, and `R-1` in a code span: neither is reported.

Expected: `check` gives one `plain-key` warning in `R-1` at line 2, column 9, saying `tyr check --fix` writes it as a reference.

Malfunction it reveals: A plain key missed, or an item's own key or a key in code reported.

```xml tyr
<tyr-field name="case">plain-key</tyr-field>
<tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7e503186-f777-46b1-b91e-1e9770cefcc7" type="case">
```

### A link between documents that leads nowhere

Fault: With `broken_links: warn` in the model, `r.md` links to headings that `limits.md` and the README do not have, to a file and a picture that are not there, and in the text of `R-1` to another missing heading.

Near miss: Its other links lead to headings of the same document, of a document with items and of a README without; the link that leads nowhere in the README itself, which holds no item, is not looked at.

Expected: `check` gives five `broken-link` warnings in `r.md`, at the line and column of each link, naming `#limits` and `#warning` as near, `parts/flow.md` as the file of that name, and for each the `tyr doc` or `tyr set` command that changes it; none in `README.md`.

Malfunction it reveals: A link that leads nowhere passed as good, one that works called broken, or a document taken for checked that is not.

```xml tyr
<tyr-field name="case">broken-link</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
<tyr-link type="verifies" target="13140b9d-c4c2-4f8b-ab10-c4906235a050"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c84d2f22-4702-48bf-945f-1fb588230451" type="case">
```

### Links not looked at without the key

Fault: The files of the case `broken-link`, whose links lead nowhere.

Near miss: The model does not say `broken_links`.

Expected: `check` reports nothing.

Malfunction it reveals: A gate that turns red, or a report that changes, with an update of tyr and no change of the project.

```xml tyr
<tyr-field name="case">links-not-looked-at</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
<tyr-link type="verifies" target="13140b9d-c4c2-4f8b-ab10-c4906235a050"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3a2a23dc-b4cf-49c6-8d9f-1e288fc5e546" type="case">
```

### Anchors as the code hosts and the text make them

Fault: `r.md` links to a third heading of the same text where there are two, to an anchor and a heading that stand in a block of code, and to a heading in a comment.

Near miss: Links to headings by the anchors of GitHub and of GitLab (`#a--b`, `#a-b`), with letters of other scripts, numbered (`#equal-1`), in HTML and in a list, and to anchors the document writes itself (`<a id>`, `<a name>`, `{#explicit}`).

Expected: `check` gives three `broken-link` warnings, for `#equal-2`, `#in-code` and `#in-a-comment`, each without a near anchor to take.

Malfunction it reveals: A link that works on a code host called broken, or one to what no page shows passed as good.

```xml tyr
<tyr-field name="case">broken-link-anchors</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bd50d8f3-0490-47bb-83f3-2fb43b9c7096" type="case">
```

### Links that cannot be told to lead nowhere

Fault: `r.md` links to `gone.md`, `gone.html` and `not-made/api.md`, which are not there.

Near miss: Links to a folder that `.tyrignore` leaves out, a hidden one, a path out of the project or from the root, web and mail addresses, bare words, a folder, a version number, an address and a document that a template completes, a page of HTML beside its text, lines of a file, a definition no link uses, and links in code, a formula and a comment.

Expected: `check` gives three `broken-link` warnings, for the three files.

Malfunction it reveals: A report that is red on one machine and green on another, or a link called broken that works.

```xml tyr
<tyr-field name="case">broken-link-not-judged</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="78c2fe9e-ba27-420f-89fb-e958813b89d5" type="case">
```

### A link in other capitals than the file

Fault: `r.md` links to `Parts/pump.md` and shows `parts/Photo.PNG`; the files are `parts/Pump.md` and `parts/Photo.png`.

Near miss: A link with the capitals of the file, and one whose anchor alone has others, which every host follows.

Expected: `check` gives two `broken-link` warnings, each with the path as it is written, on Linux, macOS and Windows alike.

Malfunction it reveals: A link that works on the machine of its author and nowhere else, or a report that differs between systems.

```xml tyr
<tyr-field name="case">broken-link-letter-case</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="06c1fcfc-3b0d-4384-a607-e99e3d0633c5" type="case">
```

### A reference to an obsolete item warns only from an active item

Fault: Active item `R-2` holds a `<tyr-ref>` to `R-1`, which is obsolete.

Near miss: Obsolete item `R-3` holds the same reference to `R-1`: not reported.

Expected: `check` gives one `ref-to-obsolete` warning in `R-2` at line 6.

Malfunction it reveals: A reference to a retired item going unnoticed, or a retired item warned about its own references.

```xml tyr
<tyr-field name="case">ref-to-obsolete</tyr-field>
<tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"/>
<tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7f3aec23-3104-42b6-bd36-50ab355b12a4" type="case">
```

### A value given twice in a multiple field warns

Fault: Item `...0001` gives the multiple enum field `market` as `eu, uk, eu`, with `eu` twice.

Near miss: Item `...0002` gives `us, eu`, each value once: not reported.

Expected: `check` gives one `repeated-value` warning on the first item, naming field `market` and value `eu`.

Malfunction it reveals: A duplicate silently merged without a finding, or distinct values taken for repeats.

```xml tyr
<tyr-field name="case">repeated-value</tyr-field>
<tyr-link type="verifies" target="63055caa-f339-48c7-9f5a-6b7646c7cf0b"/>
<tyr-link type="verifies" target="cc795d23-362b-4ae5-963b-8ad5aa21415e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="52275c55-5eb1-4f77-8b72-c1af29f425b3" type="case">
```

### A change's findings, gaps, suspect links and reviews

Fault: Between the base (in `base/`, committed at run time) and the head, `R-1`'s text changes under a reviewed link from `T-1`, `R-3` is added without a test, `R-2` gets its test `T-2`, and the link of `T-4` to `R-4`, unreviewed at the base, is reviewed.

Near miss: `T-4`, whose only change is the review, is not among the changed items; the findings that stay are not listed as introduced or closed.

Expected: `report --base HEAD` gives the three changed items with their word diffs, `T-1` affected and its link made suspect, the findings on `R-3` and `T-1` introduced and those on `R-2` and `T-4` closed, the rule's gap on `R-3` introduced and on `R-2` closed (2 of 3 before, 3 of 4 after), and two reviews done; `report --since HEAD` lists the four items changed, of which one with only a review, and `T-1` affected.

Malfunction it reveals: A finding of the base taken for one of the head (or the other way round), a review counted as a change of the text, or a gap compared across rules.

```xml tyr
<tyr-field name="case">report-change-findings</tyr-field>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9f65a219-a515-4c90-96bd-8070f332e727" type="case">
```

### What a change affects after its reviews

Fault: Between the base and the head the text of `R-1` changes, which three tests verify by reviewed links. `T-1` is reviewed again; `T-3` gets another text and is not. `R-2` gets back the text of which `T-4` was reviewed before the base.

Near miss: `T-2`, untouched, is affected as `T-1` is, but its link still waits. `T-4` is affected too and its link waits no longer, although nobody reviewed it.

Expected: `report --base HEAD` lists `T-1` as affected and reviewed since, `T-2` as suspect and `T-4` without a mark, counts one more item that changed itself, `T-3`, and lists its link and that of `T-2` as made suspect; `report --since HEAD` marks and counts the same.

Malfunction it reveals: A change reported to affect nothing once its links are reviewed, or an item that still waits for a review shown as done.

```xml tyr
<tyr-field name="case">report-change-reviewed</tyr-field>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
<tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="10a95d10-6fa7-4262-868e-27c3afec3939" type="case">
```

### One of two items with one id removed

Fault: At the base `R-1` and `R-2` have one id, and `R-3` and `R-4` another one. At the head `R-2` and `R-4` are gone; the file of `R-1` is untouched, and `R-3` has another text.

Near miss: `R-5` has its id alone, and at the head it stands in another file, with another key and text: it is one item still.

Expected: `report --base HEAD` and `report --since HEAD` list `R-2` and `R-4` as removed, `R-3` and `R-6` as modified, `R-6` moved from `e.md`, and `R-1` not at all. `T-1`, `T-2` and `T-3` are affected: a link to the shared id may have meant either.

Malfunction it reveals: The removal of a requirement told as a change of another one, or not at all.

```xml tyr
<tyr-field name="case">report-change-duplicate-id</tyr-field>
<tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"/>
<tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"/>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="de56ed82-5eeb-48e6-867a-81807310c7ab" type="case">
```

### A review taken away

Fault: Between the base and the head the links of `T-1` and `T-2` to `R-1`, and that of `T-5` to `R-2`, lose the review they had, as `tyr review --undo` leaves a link that had none before. `T-2` has another link that is reviewed meanwhile, and the text of `T-5` changes too.

Near miss: the review of `T-3` is the same, written with other quotes and at another place in the tag; that of `T-4` is new.

Expected: `report --base HEAD` lists `T-1`, `T-2` and `T-5` among the changed items, each with `review removed`, `T-3` as changed only in the way it is written, and `T-4` not, but under the reviews done, with that of `T-2`; `report --since HEAD` names `review removed` for the same three. The three links are unreviewed.

Malfunction it reveals: A review that was taken away shown as a change of layout, or its item as reviewed.

```xml tyr
<tyr-field name="case">report-change-review-lost</tyr-field>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="verifies" target="fe646c77-3bc7-48a0-8f27-79fede5f5410"/>
<tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a2ee6a59-44c9-4eb0-b570-3c6d6b3af061" type="case">
```

### What a review followed

Fault: Between the base and the head the text of `R-1` changes and the links of `T-1` and `T-2` to it are reviewed again; that of `T-6` to `R-3`, suspect at the base, is reviewed. `T-3` gets a link, `T-4`'s first review is recorded, and `T-7` is new.

Near miss: `T-2`'s own text changes too. The review of `T-5` was recorded of a text of `R-1` that neither version has.

Expected: `report --base HEAD` lists seven reviews done: `R-1` changed and `T-1` did not; both changed for `T-2`; `R-3` had changed before the base; the link of `T-3` and `T-7` itself new; no review before for `T-4`; and the link of `T-5` suspect. The verdict counts them so.

Malfunction it reveals: A review said to follow a change of the requirement alone when the test changed too, or to follow a change made after it.

```xml tyr
<tyr-field name="case">report-change-why</tyr-field>
<tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"/>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="81dad449-68f3-4702-a349-b28d3cc72e46" type="case">
```

### Reviews that stand though their item changed

Fault: Between the base and the head the text of `T-1` and the rationale of `R-2` change; each has a link to `R-1` that was reviewed before. The link of `T-6` to `R-1` was `verifies_part` and is `verifies` now, with the review it had.

Near miss: Of `T-2` only the status changes, which does not count in a review (`suspect: false`), and `T-3` gets another link. `T-4` is reworded, whose link has no review, and so is `T-5`, whose requirement changed too, so that its link is suspect.

Expected: `report --base HEAD` names two reviews that stand though their item changed, `R-2` (rationale) and `T-1` (text), in the verdict and in `reviews_kept`; one review done, that of `T-6`, whose link was `verifies_part`. `check` and the count of what waits are as without them.

Malfunction it reveals: A reviewed link of a test whose text is another one passing unseen in the report of the change, or so many named whose review nothing touches that nobody reads them.

```xml tyr
<tyr-field name="case">report-change-reviews-kept</tyr-field>
<tyr-link type="verifies" target="7b8dcfbd-f80f-4d1a-81cc-71e6502dfc44"/>
<tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5f6f0a51-0c0e-4b7e-9f0b-6a9d1d7f3b52" type="case">
```

### What became of the agreed requirements

Fault: Eight requirements were agreed at the base. Of `R-2` the text is another one and it is still agreed, `R-9` has another limit, and `R-3` lost its link to `R-1`; `R-4` is obsolete, `R-6` was reworded and set back to `in_review`, and `R-7` is gone.

Near miss: `R-1` is as it was. Of `R-5` only the owner changes, which does not count (`suspect: false`), its text is wrapped otherwise, its limit is written `10.0` for `10`, and it gets another link. `R-10` is a draft in both versions, with another text, and `R-8` was a draft and is agreed now.

Expected: `report --base HEAD` says in the verdict that of eight agreed two are the same, three changed and still agreed, one no longer agreed, one obsolete and one gone, and one newly agreed; `decided_changed` has the six with what changed, `R-2` (text), `R-3` (link refines R-1) and `R-9` (limit) first. `check` and every other count are as without it.

Malfunction it reveals: A requirement taken for agreed as it is now though the yes was given to another text, or one that was retired or is gone counted among those that are the same.

```xml tyr
<tyr-field name="case">report-change-decided</tyr-field>
<tyr-link type="verifies" target="2a8fb65d-30d0-4481-a5cb-84d32872994f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="18398c3a-c812-4a79-bbc5-30c20c05b429" type="case">
```

### Every link whose review stands

Fault: none; an auditor asks when each link of a baseline was reviewed. `R-1` refines `N-1` and `T-1` verifies `R-1`, reviewed in the base, after which `R-1` moved to another file. `T-2` verifies `R-2`, reviewed and not committed.

Near miss: `R-2`, whose need changed since the review, `R-3`, whose need is obsolete now, `R-4`, reviewed by nobody, and the link of `R-1` of a type that is not reviewed.

Expected: `report --since HEAD` lists the links of `R-1` and `T-1` with the base's commit and that of `T-2` as not in a commit yet, and no other.

Malfunction it reveals: A reviewed link left out of the list for its type or because no run is given, one that waits for review shown as reviewed, or the commit that moved an item named as that of its review.

```xml tyr
<tyr-field name="case">report-change-all-reviewed</tyr-field>
<tyr-link type="verifies" target="6ff295cc-f98c-4a5d-b021-414d23871023"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c983047f-b875-41cd-b78a-8ab145b0d0f8" type="case">
```

### A test's code changed below an unchanged item

Fault: Between the base and the head the body of the test at `T-1` is emptied, and its item says the same.

Near miss: only comments of the code at `T-3` change, and its place; `T-2` and its test move, indented, to another file with a blank line more. `T-4` loses an assertion, and its own text changes with it.

Expected: `report --base HEAD` and `report --since HEAD` name `T-1` alone as a test whose code changed; `T-2` is a changed item since it stands in another file, and `T-4` since its text did. No finding is introduced.

Malfunction it reveals: A test that checks nothing any more and still reads as it was, or tests told as changed that only stand elsewhere.

```xml tyr
<tyr-field name="case">report-change-test-code</tyr-field>
<tyr-link type="verifies" target="ece980a0-5ada-4d14-ab0b-f40f3dd2d080"/>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5fb8d914-460d-43a2-8aea-abb2d854a082" type="case">
```

### An item that only got another key

Fault: Between the base and the head `R-2` and `R-3` swap their keys, and the link that the old `R-3` had goes to the old `R-2`. Both versions lack the link of an item called `R-2`, and it is not the same item.

Near miss: `R-1`, which lacks its link in both versions, becomes `R-10` and nothing else of it changes. The command in its finding names the new key.

Expected: `report --base HEAD` gives the missing link of today's `R-2` as introduced and that of the old one as closed, among the findings and the gaps alike, and the one of `R-10` as unchanged: one finding, in neither list.

Malfunction it reveals: a new key told as a fault repaired and a fault made, or a new fault passed over since the item with it is called as another was.

```xml tyr
<tyr-field name="case">report-change-new-key</tyr-field>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
<tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f79d0414-eead-4cdd-bf52-eaa4058bbc2b" type="case">
```

### Files changed beside the items

Fault: between the base and the head five files with items or events change in what no item holds: a table between the requirements `R-1` and `R-2`, the body of a test below `T-1` in `test.rs`, and the results in `run.log`, in `gone.log`, removed, and in `new.log`, which version control does not know yet. `own/` has a model of its own: the results in `own/run.log` change too, which is counted and not named.

Near miss: `code.c`, `gone.c`, `new.c` and `own/part.c`, which change likewise and hold no item and no event; `words.md`, where only the text of `R-3` changes, `blank.md`, where a blank line comes between two items, and the model.

Expected: `report --base HEAD` counts six files with items or events outside of items, names the first three in the verdict and five in the list, and says that one is in the folder of another project; `report --since HEAD` has the same count. No file of code is counted or named. No finding and no gap is introduced.

Malfunction it reveals: a change of a table, of an emptied test or of results that a change report passes over in silence, a file named that is no business of tyr's, or an item's own change told twice.

```xml tyr
<tyr-field name="case">report-change-outside</tyr-field>
<tyr-link type="verifies" target="0cef1961-6854-454e-8f48-d0cd2c152c83"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0463f516-a918-4e41-8c59-a1ef88e6d0ea" type="case">
```

### A requirement made obsolete

Fault: Between the base and the head `R-1` is made obsolete and nothing else of it changes. `R-3` is made obsolete too, its class goes from 3 to 1 and its text changes.

Near miss: `R-4`, obsolete in both, has another text and `R-5` another key: both are modified. `R-2` only gets its test.

Expected: `report --base HEAD` and `report --since HEAD` give `R-1` and `R-3` as `retired`, with `became: now_obsolete`, before all others, and `R-4` and `R-5` as modified; `--since` has the old and the new class of `R-3` and key of `R-5`.

Malfunction it reveals: a requirement that is no longer in force, or a class that was lowered, told as an ordinary change, or differently by the two reports.

```xml tyr
<tyr-field name="case">report-change-obsolete</tyr-field>
<tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"/>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="55f23e37-2af7-4ddf-b8fc-0b5ca246de1c" type="case">
```

### A requirement put in force again

Fault: Between the base and the head `obsolete` is taken off `R-1`, and nothing else of it changes.

Near miss: `R-3` stays obsolete and unchanged. `R-2` only gets a lower class, from 2 to 1; `R-4` is deleted, and `R-5` is new and obsolete from the start.

Expected: `report --base HEAD` and `report --since HEAD` give `R-1` as `modified` with `became: in_force`, below the removed `R-4` and above the added `R-5` and the modified `R-2`, which have no `became`; `--since` has the old and the new class of `R-2`. `R-3` is not listed.

Malfunction it reveals: a requirement that binds again told as an ordinary change, or an item added or removed told as if its state had changed.

```xml tyr
<tyr-field name="case">report-change-in-force</tyr-field>
<tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"/>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bd0f8a52-6789-430d-b908-2d82efb3fd83" type="case">
```

### A rule that is gone closes no gap

Fault: Between the base and the head the rule that every req needs an `explains` link is taken out of the model, `R-1` is made obsolete and `R-2` is deleted. None of the five had a test or a note.

Near miss: `R-3` gets a test and `R-4` a note: both are closed, `R-4` though its rule went in the same change. `R-5` still has no test.

Expected: `report --base HEAD` gives 2 gaps closed and 6 no longer asked for, each with why (`it is now obsolete`, `it was removed`, `the rule is gone`), and the same of the findings; `R-5` without its test is unchanged; the rule is under those weakened.

Malfunction it reveals: a missing link told as closed because its rule or its item went, or one really closed told as no longer asked for.

```xml tyr
<tyr-field name="case">report-change-rule-gone</tyr-field>
<tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"/>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c2a504a3-4f64-4a23-85c0-df254f71f879" type="case">
```

### Wording rules that ask for less

Fault: Between the base and the head the model takes a second required word, lets `easily` through, turns `one_requirement` off, allows the items in one more file and lets the enum `class` be any text. `R-1` uses `easily` in both versions.

Near miss: `appropriate` in place of `as appropriate`, and the paragraph start `Why: since` in place of `Why:`, ask for as much: neither is named. `R-2` gets the required word that it lacked.

Expected: `report --base HEAD --strict` names five rules weakened; the forbidden word of `R-1` is no longer asked for, and the missing word of `R-2` is closed.

Malfunction it reveals: a model that asks for less of a requirement's text changed without the tool owner being told, or its findings told as repaired.

```xml tyr
<tyr-field name="case">report-change-wording-weaker</tyr-field>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
<tyr-link type="verifies" target="aac77f9e-ab36-4691-a7f9-71126b94211d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2e1a154f-b5df-48e7-b52a-2db80299ee5e" type="case">
```

### A document's fields changed

Fault: Between the base and the head the document `a.md` goes from draft to approved and gets another `domain`, which the derived keys of its two items read. The test `T-1` verifies one of them by a reviewed link.

Near miss: The tag of `b.md` has its attributes in another order and names another `tyr-layout`: its fields say the same, so it is not listed. The two items of `a.md` have new keys, but nothing of their own changed: they are not listed either, and the link of `T-1` stays reviewed.

Expected: `report --base HEAD` lists one changed item, the document `a.md`, with the old and new value of both fields and that `key` of 2 items changes; it names no item as affected and no link as made suspect. `report --since HEAD` lists the same one.

Malfunction it reveals: A document approved, or its items given other keys, by a change whose report says that nothing changed; or its items' links called suspect for it.

```xml tyr
<tyr-field name="case">report-change-document</tyr-field>
<tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"/>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
<tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3ba146d2-f90b-4ba1-8772-de7f487e9773" type="case">
```

### More values that mean done

Fault: At the head the project `up`, from which the model takes the field type `status`, has `implemented` among the values of its `done`, beside `approved`; this model's own file says nothing of it.

Near miss: The type `grade` of this model loses `mid` from its `done`: fewer items count, which is stricter.

Expected: `report --base HEAD` names `field_types[status] (from up).done` among the changed lines and says that `implemented` counts as done now; of `grade` it gives the changed line alone.

Malfunction it reveals: `R-1`, which nobody approved, counted as decided by a change in another project that the report does not name.

```xml tyr
<tyr-field name="case">report-change-done</tyr-field>
<tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"/>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e6ee6673-6ca9-4cce-9827-9b0694bec941" type="case">
```

### A model made weaker by a change

Fault: At the head the rule `refines` is set from `require_outgoing: true` to `warn`, its review is turned off, and the field `asil` is no longer required.

Near miss: The finding on `W-1`, an error at the base and a warning at the head, is the same finding: neither introduced nor closed.

Expected: `report --base HEAD` says the model changed, with its three changed lines, and names the three rules made weaker for the tool owner.

Malfunction it reveals: A weakened gate that a change report does not flag, or a finding counted again because its severity changed.

```xml tyr
<tyr-field name="case">report-change-model</tyr-field>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b4ad3a6a-ead5-41d4-ba8b-18637ccc3d05" type="case">
```

### A base whose model does not load

Fault: The base's `tyr-model.yaml` is not valid YAML; the head's is.

Near miss: The head is reported as usual: its check, coverage and changed items; its reviewed link from `T-1` is not called a review done.

Expected: `report --base HEAD` says that findings, gaps, suspect links and reviews were not compared, with the base model's error in a note, and that the model changed.

Malfunction it reveals: A base that cannot be checked reported as having no findings, so that every finding of the head reads as introduced and every reviewed link as a review done, or the report failing as a whole.

```xml tyr
<tyr-field name="case">report-change-base-model</tyr-field>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b5714be9-00a0-47a3-8b29-565ae6c60ed7" type="case">
```

### An input project's changes and what they ask here

Fault: The external project `up`, in the same repository, rewords `N-1`, which `R-1` satisfies through a reviewed link, and adds `N-2`, which a rule requires a `satisfies` link to.

Near miss: The project's own items do not change.

Expected: `report --base HEAD` lists `up` under the inputs with `N-1` modified (`suspect now: R-1 satisfies up:N-1`) and `N-2` added (`needed now:` the rule), names `up` at the base's commit, and gives the finding and the gap on `N-2` and the suspect link as introduced.

Malfunction it reveals: An external project read as it is now when the base is meant, or an input's change that the project must answer left out of the report.

```xml tyr
<tyr-field name="case">report-change-input</tyr-field>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
<tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7ec0a16-3470-44a1-9868-85da815c3348" type="case">
```

### Requirements that leave the project without a change of their file

Fault: since the base, the directory of `R-3` got a model of its own, so that the project no longer reads it, and `R-3`'s file is the same. Near miss: `R-2`'s directory got a file too, which is no model and holds no item. Expected: the report on the change lists `R-3` as removed and nothing else, and no file changed outside of items.

Malfunction it reveals: a requirement that is in no check and no count any more, in a report that lists no change.

```xml tyr
<tyr-field name="case">report-change-nested-model</tyr-field>
<tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"/>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5298bee6-3736-484f-a59d-b43017258711" type="case">
```

### Exceptions of a rule changed both ways

Fault: At the head the rule `verifies` excuses `how == "review"` where it excused every `req`, so that `R-2` and `R-3` need their link again; and the rule `satisfies` gets a first exception, `how == "legal"`.

Near miss: The rule `refines` loses its only exception: stricter, named neither as weaker nor as changed both ways.

Expected: `report --base HEAD` names the exception of `satisfies` as making the model weaker, and says apart that the exceptions of `verifies` excuse 0 more items and 2 fewer; the gaps on `R-2`, `R-3` and `N-1` are introduced.

Malfunction it reveals: An exception made narrower called weaker, so that the tool owner learns to pass over the line, or one made wider or added not named.

```xml tyr
<tyr-field name="case">report-change-exceptions</tyr-field>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8a2206d5-71ac-4d43-b3f3-7730e0fa5e6b" type="case">
```

### Rules for a run's events made weaker

Fault: At the head the outcome of `testrun` also passes `skipped` and no longer fails `error`, and a second rule of `out_of_scope` excuses every test from every run.

Near miss: The first rule of `out_of_scope` has only its reason reworded, and the outcome of `audit` passes one value less: neither is named as weaker.

Expected: `report --base HEAD` names the three weaker rules of `testrun` for the tool owner, beside the model's changed lines; no finding or gap changes. (The first rule names `T-2`, which no item has: an `unknown-key` warning at both versions.)

Malfunction it reveals: A run that needs to show less than before, with no line that asks the tool owner to look.

```xml tyr
<tyr-field name="case">report-change-event-rules</tyr-field>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b43a53b2-ddff-4420-aab1-89dd9e141e96" type="case">
```

### The reviewed version of a target whose value was renamed in the model

Fault: `goals` of `R-1`, a field with several values, held `safety` when its link was reviewed; the head renames that value to `protection` in the model and in the item. Read by the head's model, the version at the base does not have the fingerprint the link records.

Near miss: `R-2` has only the value `comfort`, which was not renamed, and another text since: its version is found by either model. `R-3` was reviewed with a text that no commit has.

Expected: `review --list` lists the three links as suspect and names the base as the version reviewed for those to `R-1` and `R-2`, and none for that to `R-3`.

Malfunction it reveals: A reviewed version said not to be in the history though it is, so that what changed since the review is not shown, or a version named that is not the one reviewed.

```xml tyr
<tyr-field name="case">review-renamed-value</tyr-field>
<tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"/>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="201d68b2-1e57-443b-971f-60300a2af537" type="case">
```

### Only the same renamed value is grouped

Fault: The links to `R-1` to `R-5` were reviewed at the base. The head renames the value `high` of `priority` to `essential`, in the model and in `R-1` to `R-4`. The text of `R-4` also says 6 s instead of 5 s, and `R-5` changes from `should` to `must`, two values that the model had before.

Near miss: `R-1`, `R-2` and `R-3` have the renamed value and no other change.

Expected: `review --list` puts the links to `R-1`, `R-2` and `R-3` in one group (`priority: high → essential`) and leaves those to `R-4` (`text`, `priority`) and `R-5` (`priority`) in none.

Malfunction it reveals: A requirement with another number or another rating confirmed unread with those that only had a value renamed.

```xml tyr
<tyr-field name="case">review-same-change</tyr-field>
<tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"/>
<tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a4fae2d8-6716-4c20-9896-45b73204f820" type="case">
```

### Only the same change of layout is grouped

Fault: The links to `R-1` to `R-4` were reviewed at the base; in the head every heading of the four is a level deeper and their paragraph breaks its line elsewhere, and in `R-3` an entry of a list is moved into the entry above it, and in `R-4` a line of code is indented.

Near miss: `R-1` holds the same list and `R-2` the same code, laid out as before.

Expected: `review --list` puts the links to `R-1` and `R-2` in one group (`heading level ### → ####; line breaks`) and leaves those to `R-3` and `R-4` in none, though the words of all four are the same.

Malfunction it reveals: A list or code that says something else after its layout changed, confirmed unread with others.

```xml tyr
<tyr-field name="case">review-same-layout</tyr-field>
<tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"/>
</tyr-item>
```

```xml tyr
<tyr-item id="78bb9822-b982-4a3f-8940-fd415784e9e3" type="case">
```

### A reviewed link is suspect, unreviewed or malformed by its fingerprint

Fault: Links of the reviewed type `verifies` record a fingerprint that no longer matches `R-1`, no fingerprint for `R-3`, and `not-a-fingerprint` for `R-4`.

Near miss: The link to `R-2` records its current `v2:sha256:` fingerprint; `R-2`'s `status` field is `suspect: false` and left out of it. Not reported.

Expected: `check` gives a `suspect-link` warning (link to `R-1`), an `unreviewed-link` warning (link to `R-3`) and a `malformed-tag` error (link to `R-4`), each naming the `tyr review` command.

Malfunction it reveals: A changed target not making the link suspect, a missing or malformed fingerprint passing, or a field marked `suspect: false` counted in the fingerprint.

```xml tyr
<tyr-field name="case">reviewed-links</tyr-field>
<tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
<tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"/>
<tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9f935466-1851-421b-abef-135b87f26ca0" type="case">
```

### A self-closing tag warns only in a documentation comment

Fault: In `t.rs`, a `///` documentation comment holds a self-closing `<tyr-link .../>`.

Near miss: A paired `<tyr-link></tyr-link>` in a `///` comment, and a self-closing link in a plain `//` comment: neither is reported.

Expected: `check` gives one `self-closing-tag` warning at `t.rs` line 3, saying `tyr check --fix` writes it paired.

Malfunction it reveals: A tag rustdoc warns about going unnoticed, or plain comments and paired tags reported.

```xml tyr
<tyr-field name="case">self-closing-tag</tyr-field>
<tyr-link type="verifies" target="574e53ed-e40e-4856-9f02-9eca58442892"/>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="123a3972-bc13-412b-a392-7796c8e2eefc" type="case">
```

### A test item whose test is gone

Fault: In `valve_test.c` an item of a type marked `test_function: true` stands above `int main`, and another above the end of the file; in `test_valve.py` one is parted by a blank line from the test below it. All three link to `R-2`.

Near miss: Two items above one test with an `#ifdef` between, one above a decorator over several lines and a comment, one first in its test's body, one in Markdown, one obsolete, and one of a type without the key.

Expected: `check` gives three `no-test-function` warnings: naming `int main`; naming no code; and naming `def test_closes` with its line. `coverage` counts `R-2` as linked, as without the key, and names it in `test_gone_items`: `coverage --strict` exits 1.

Malfunction it reveals: A requirement shown as tested by a test that was deleted, or a test that is there reported as gone.

```xml tyr
<tyr-field name="case">no-test-function</tyr-field>
<tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f1bec66e-b981-41e0-acb2-7c13a0ccc605" type="case">
```

### A test item whose test is switched off

Fault: in `valve_test.c` the test of the only item that links to `R-2` stands below `#if 0`, and is never compiled.

Near miss: an item in the `#else` of it, one below `#ifdef` and `#if 1`, of which nobody can tell, and one below a comment that holds the line `#if 0`.

Expected: one `no-test-function` warning, naming `#if 0` and its line; `coverage` names `R-2` in `test_gone_items`.

Malfunction it reveals: a requirement shown as tested by a test that no build runs, or a test that runs reported as switched off.

```xml tyr
<tyr-field name="case">no-test-function-off</tyr-field>
<tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"/>
<tyr-link type="verifies" target="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf"/>
</tyr-item>
```

```xml tyr
<tyr-item id="38e8bb1c-6489-4a13-a707-11e58ed0f3fa" type="case">
```

### A requirement covered only by a test that is gone

Fault: the only item that links to `R-2` stands above `int main`, since its test was deleted.

Near miss: `R-1` has such an item too, and one above a test that is there.

Expected: two `no-test-function` warnings; `coverage` counts 2 of 2, names `R-2` alone in `test_gone_items`, has `test_gone` 1 in `doubts`, and with `--strict` exits 1.

Malfunction it reveals: a coverage of 100 % that is green over a requirement nothing tests any more.

```xml tyr
<tyr-field name="case">coverage-test-gone</tyr-field>
<tyr-link type="verifies" target="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bb009adb-9b1e-4ec0-b76e-52125e20a8a2" type="case">
```

### A test that is gone beside a copy that is another version

Fault: `R-1`, a known gap, is linked by an item whose test is gone and by a test of `part`, whose copy is not known to be the version `v2.0` that the model names.

Near miss: `R-2` has the same two links and one from a test that is there.

Expected: `coverage` counts 2 of 2 and names `part` in `other_version`, and `--strict` exits 1; no `stale-known-gap` for `R-1`.

Malfunction it reveals: two links, neither of which proves anything, that hide each other and leave the coverage green.

```xml tyr
<tyr-field name="case">coverage-gone-beside-other-version</tyr-field>
<tyr-link type="verifies" target="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf"/>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eabd8fb2-7cf3-40b0-baf1-1e01a5c78e0c" type="case">
```

### A known gap whose only link is from a test that is gone

Fault: `tyr-known-gaps.yaml` accepts that `R-1` has no test; an item now links to it, but stands above `int main`, at no test.

Near miss: `R-2` is on the list too, and the item that links to it stands above its test: `stale-known-gap`.

Expected: one `no-test-function` and one `stale-known-gap`, for `R-2` alone; `coverage` counts 2 of 2 with `R-1` in `test_gone_items`.

Malfunction it reveals: a gap taken off the list, and forgotten, by an item for a test that nobody wrote.

```xml tyr
<tyr-field name="case">known-gaps-test-gone</tyr-field>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
<tyr-link type="verifies" target="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf"/>
</tyr-item>
```

```xml tyr
<tyr-item id="04018d4c-b419-4405-8849-c6b9d3f3506c" type="case">
```

### A link's text must carry its target's key with link_text

Fault: With `link_text: true`, a link to `R-1` reads `R-9`, and a link to `R-3` has no text.

Near miss: The link to `R-2` reads `R-2`, its target's key: not reported.

Expected: `check` gives two `stale-link-text` warnings, on lines 2 and 4 of `r.md`, saying `tyr check --fix` writes the key.

Malfunction it reveals: A link text naming the wrong key or none passing, or current text reported.

```xml tyr
<tyr-field name="case">stale-link-text</tyr-field>
<tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="539e5045-7f7d-4a52-b2ed-704a3fab360c" type="case">
```

### A query whose written result is out of date warns

Fault: A `<tyr-query>` in a `<tyr-list>` lists `- R-9`, but the query now gives `R-1`.

Expected: `check` gives one `stale-query` warning at line 3, quoting the line written and the line the query gives, and saying `tyr check --fix` rewrites it.

Malfunction it reveals: A list that no longer matches its query passing as current.

```xml tyr
<tyr-field name="case">stale-query</tyr-field>
<tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="041119ff-db38-4879-860f-065aedd52b70" type="case">
```

### A reference with old text or a key target is stale

Fault: In `R-1`, a `<tyr-ref>` to `R-2` reads `R-9`, an old key, and a second `<tyr-ref>` names its target by key (`target="R-2"`).

Expected: `check` gives two `stale-ref` warnings in `R-1` on line 2: one saying the text is out of date, one that the target is named by key and `--fix` writes its id.

Malfunction it reveals: Outdated reference text passing, or a reference by key accepted without asking for the id.

```xml tyr
<tyr-field name="case">stale-ref</tyr-field>
<tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="09b34dcb-244e-47d4-92af-cc9ccd372293" type="case">
```

### A table without its rows written warns

Fault: A `<tyr-table>` with a query that matches `R-1` has no text written.

Expected: `check` gives one `stale-table` warning at line 1, saying `tyr check --fix` writes its 1 row.

Malfunction it reveals: A table whose rows were never written passing as current.

```xml tyr
<tyr-field name="case">stale-table</tyr-field>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0474976f-cdf0-497d-999b-adb3a376fdae" type="case">
```

### A column is one of the project that a table asks

Fault: The first table asks `lib` for its needs and names the column `neds`, which no type of `lib` has.

Near miss: The second table asks the same and names `needs`, a field that only `lib` has, not the opened project.

Expected: One `malformed-tag` error at `r.md:5` that names `lib` and `needs` as the nearest name; its written rows stay. Nothing on the second table.

Malfunction it reveals: A misspelt column taken since it is of another project, or a right one refused since the opened model lacks it.

```xml tyr
<tyr-field name="case">table-column-external</tyr-field>
<tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"/>
</tyr-item>
```

```xml tyr
<tyr-item id="daf208db-582b-4fdb-8854-d9d3ae687380" type="case">
```

### A column of a project that the table does not ask is an error

Fault: The first table lists only items of `lib` and names `owner`, a field of the opened project alone: every cell would be empty. The second names `needs`, a field of `lib`, and its query asks no project, so it lists the opened one.

Near miss: The third table asks both projects and names both columns; each item has an empty cell where its project has no such field.

Expected: Two `malformed-tag` errors, at `r.md:5` (this project has it) and `r.md:9` (`lib` has it, with the `project` to write). Nothing on the third table.

Malfunction it reveals: A column that stays empty without a word, or one accepted because some project has it.

```xml tyr
<tyr-field name="case">table-column-not-asked</tyr-field>
<tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"/>
</tyr-item>
```

```xml tyr
<tyr-item id="04b63191-4a78-41e1-83a3-5a159f8c1b13" type="case">
```

### A column of a project that is not there is counted, not judged

Fault: The first table asks `lib`, whose `path` does not exist, for the column `needs`; its rows were written while it was there.

Near miss: The second table names `neds` and asks only the opened project, which is there.

Expected: One `external-unavailable` warning that counts 1 query and 1 table column, no `stale-table`, and one `malformed-tag` error for the second table alone.

Malfunction it reveals: A column called wrong, or passed without a word, since its project is not at hand; written rows called out of date for the same reason.

```xml tyr
<tyr-field name="case">table-column-unavailable</tyr-field>
<tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"/>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7c3b136e-6b52-4695-97e7-9f128b904803" type="case">
```

### A column is headed by the project whose values it shows

Fault: Above the grades of `lib`, which calls them "Safety grade", the first table has "Paint grade", the name of the opened project for its own field `grade`.

Near miss: The second table has "Safety grade" there; the third asks both projects and has "Safety grade / Paint grade".

Expected: One `stale-table` warning, at `r.md:5`.

Malfunction it reveals: The value of one project read as what another project means by the same name.

```xml tyr
<tyr-field name="case">table-heading-external</tyr-field>
<tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"/>
<tyr-link type="verifies" target="0ed77831-e271-41c6-8494-ac56f34c3bd1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="73cf8872-b0e2-448b-9cb5-142b8da49a76" type="case">
```

### A closing item tag without an opening one is an error

Fault: `r.md` closes item `R-1` and then has a second `</tyr-item>`.

Near miss: The first `</tyr-item>` closes `R-1` as it should: `R-1` is read and not reported.

Expected: `check` gives one `stray-close` error at line 4 of `r.md`.

Malfunction it reveals: An extra close ignored silently, or the matching close taken as the stray one.

```xml tyr
<tyr-field name="case">stray-close</tyr-field>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ec4856eb-2f10-48eb-872b-219c0df25b9d" type="case">
```

### Plain tags warn where the model wants them fenced

Fault: The model leaves the markdown file type at its default `tags: fenced`, but item `R-1` is written with plain tags.

Near miss: Item `R-2` is written in ```` ```xml tyr ```` blocks: not reported.

Expected: `check` gives one `tag-style` warning on `R-1`, saying `tyr check --fix` rewrites the tags.

Malfunction it reveals: Plain tags passing where fenced ones are asked for, or fenced tags reported.

```xml tyr
<tyr-field name="case">tag-style</tyr-field>
<tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
<tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9545288d-1549-456e-9639-114c5424af32" type="case">
```

### Text inside an xml tyr block warns

Fault: Item `R-1`'s ```` ```xml tyr ```` block holds the line `Text inside the block.` after its open tag.

Near miss: Item `R-2` keeps its text outside the blocks: not reported.

Expected: `check` gives one `text-in-tag-block` warning in `R-1` at line 5.

Malfunction it reveals: Text hidden as code in rendered Markdown going unnoticed, or text outside the block reported.

```xml tyr
<tyr-field name="case">text-in-tag-block</tyr-field>
<tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
<tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4a3c4863-d64b-4d6c-8fbe-46ff25b3fa67" type="case">
```

### A fence or string never closed hides the items after it

Fault: In `open.md` a ```` ```text ```` fence is never closed, so the item after it is not read; in `open_test.py` a `"""` string is never closed, so the item in the comment after it is not read.

Near miss: `closed.md` and `closed_test.py` close their fence and string, and `closed_test.sh` has a quote inside a here-document: their items are read and not reported.

Expected: `check` gives two `unclosed-code` errors: `open.md` line 3 and `open_test.py` line 1, each naming the line of the first `<tyr-item` not read. Three items are read.

Malfunction it reveals: Items lost silently behind an open fence or string, or a here-document's quote taken as an open string.

```xml tyr
<tyr-field name="case">unclosed-code</tyr-field>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
<tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
<tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bcf5fef6-3891-4c07-b35b-f58f61a31b05" type="case">
```

### Items after strings that hold quotes

Fault: Shell, Kotlin, TypeScript, C#, Lua and SQL files hold strings in which a quote or a backslash is not what it is elsewhere: a string within a command within a string, a here-document whose word is quoted, a raw string that ends in a backslash or in one quote more, a template within a template, a long string, a string between dollars. An item stands in a comment after each, two in and after the body of an SQL function, one between the `$$` that MySQL's `DELIMITER` names, and one in the block of an `EXECUTE IMMEDIATE`, with a comment before its `$$`.

Near miss: Such a string holds a comment's mark and an opening `<tyr-item` of a made-up id: text, neither read nor reported.

Expected: 16 items are read, and `check` reports nothing.

Malfunction it reveals: A requirement or test lost without a word since a string was thought to be open, or one read from the text of a string.

```xml tyr
<tyr-field name="case">items-after-quotes</tyr-field>
<tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"/>
<tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bdb324ad-87ed-4bfb-af20-b41bc36c974e" type="case">
```

### An item taken for text of a string

Fault: In `wrong.ts` a regular expression holds a backquote, which tyr takes for the start of a template up to the next one: the item in the comment lines between them is not read. Nor is a second one, on one line after code between two such expressions.

Near miss: In `right.ts` the backquote stands in a string and the item after it is read; a template there holds an item without comment marks, and `right.py` a string with one in comment lines, in a language whose strings are read exactly: text, and not reported.

Expected: Two `item-not-read` warnings, at `wrong.ts` lines 2 and 10, naming lines 1 and 9 as where the string opens; 2 items are read.

Malfunction it reveals: A requirement or test lost without a word since tyr misreads a language's quote.

```xml tyr
<tyr-field name="case">item-in-string</tyr-field>
<tyr-link type="verifies" target="8e721373-ecee-409d-b970-4d04673ed49a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="495c45ff-7ab1-4016-b777-b573e6fc4f77" type="case">
```

### An item in a code block that is no tag block is told

Fault: In `wrong.md`, the tags of three items stand in code blocks that say `xml`, `tyr` and nothing, so that none of them is read.

Near miss: `R-1` in `xml tyr` blocks; in `guide.md` an item whole in one `xml` block, half an item without an id, and an item in tag blocks that a longer fence shows.

Expected: Three `item-not-read` warnings, at the opening tags of `R-2`, `R-3` and `R-4`; 1 item read.

Malfunction it reveals: A requirement that a reader sees and tyr does not, with no word; or a guide's example told as one.

```xml tyr
<tyr-field name="case">item-in-other-fence</tyr-field>
<tyr-link type="verifies" target="9bf6d0f6-cf22-4aa1-9898-f76ef6b8678d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fd1b0458-e435-4b2b-b159-b2c98c0a0fd0" type="case">
```

### A file with old Mac line ends is an error when it holds a tag

Fault: `mac.md` holds an item and its lines all end in CR.

Near miss: `crlf.md` with CR LF, `lone.md` with a lone CR in a file with LF, and `plain.md` with CR line ends and no tag.

Expected: One `item-not-read` error, at `mac.md` line 1; 2 items read; the coverage says that one place could not be read.

Malfunction it reveals: A file of items skipped without a word because of the program that saved it.

```xml tyr
<tyr-field name="case">old-mac-line-ends</tyr-field>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
<tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"/>
</tyr-item>
```

```xml tyr
<tyr-item id="59b8a8b8-278f-4497-a5df-763a50b645cd" type="case">
```

### A project copied from another is told

Fault: `copy` was made by copying this project's folder: two of its three items have the ids of items here.

Near miss: `apart` has items with the same keys and texts, and ids of its own.

Expected: One `shared-ids` warning at the entry of `copy` in the model, for 2 of its 3 items.

Malfunction it reveals: A review or a known gap of one project taken for one of another, with no word.

```xml tyr
<tyr-field name="case">shared-ids</tyr-field>
<tyr-link type="verifies" target="5add034e-8efa-410a-8149-4c09e477bf25"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8e51223e-0c0a-4aec-9f6b-739f0583729f" type="case">
```

### A misspelt link attribute warns and suggests the right one

Fault: A `<tyr-link>` in a test item carries `reviewd="x"`, which no link takes.

Near miss: A second test item's link carries only `type` and `target`: not reported.

Expected: `check` gives one `unknown-attribute` warning at line 2, naming the attributes a link takes and asking `did you mean 'reviewed'?`.

Malfunction it reveals: A typo in an attribute ignored silently, or no suggestion for a near name.

```xml tyr
<tyr-field name="case">unknown-attribute</tyr-field>
<tyr-link type="verifies" target="ce13f460-8685-474f-a122-23b32e2f33be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cb110e51-f61b-4a49-a467-4878c271f706" type="case">
```

### A field the model does not declare is an error

Fault: Item `R-1` carries `asl="B"`, a field the `req` type does not have.

Near miss: Item `R-2` carries the declared field `asil="B"`: not reported.

Expected: `check` gives one `unknown-field` error on `R-1`, naming the known fields and asking `did you mean 'asil'?`.

Malfunction it reveals: A misspelt field read as data without a finding, or a declared field refused.

```xml tyr
<tyr-field name="case">unknown-field</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="ce13f460-8685-474f-a122-23b32e2f33be"/>
<tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d9788c1a-947f-4f47-b01d-4c13bd122a09" type="case">
```

### An item of a type the model lacks is an error

Fault: An item is written with `type="reqq"`, which the model does not define.

Near miss: Item `R-2` has the defined type `req`: not reported.

Expected: `check` gives one `unknown-item-type` error on the first item, naming the types the model defines (`req`, `test`).

Malfunction it reveals: An item of a misspelt type accepted or skipped without a finding.

```xml tyr
<tyr-field name="case">unknown-item-type</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="61eb4de2-3573-4212-a0b6-589da372e273" type="case">
```

### A document naming an undefined layout is an error

Fault: `a.md` has `<tyr-doc tyr-layout="nope"/>`, a layout the model does not define.

Near miss: `b.md` names the defined layout `spec`: not reported.

Expected: `check` gives one `unknown-layout` error at `a.md` line 1, naming the layouts the model has.

Malfunction it reveals: A misspelt layout ignored silently, or a defined one refused.

```xml tyr
<tyr-field name="case">unknown-layout</tyr-field>
<tyr-link type="verifies" target="0ce1465f-f8ce-4256-afb6-9d33d78c0715"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b8f6f59d-0995-4764-a362-d46d2e0a8991" type="case">
```

### A link of a type the model lacks is an error

Fault: A test item has a link of type `verfies`, which the model does not define.

Near miss: The same item's second link, of type `verifies`, is not reported.

Expected: `check` gives one `unknown-link-type` error at line 2, naming the link types the model defines.

Malfunction it reveals: A misspelt link type accepted, or counted, without a finding.

```xml tyr
<tyr-field name="case">unknown-link-type</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2089a140-d465-4045-bbb6-f3bbe29e8ebf" type="case">
```

### A link to a project not listed under externals is an error

Fault: Item `R-1` has a `satisfies` link with `project="upp"`, which the model does not list under `externals`.

Near miss: A second link names `project="up"`, a listed and available external with the target: not reported.

Expected: `check` gives one `unknown-project` error at line 2, naming `upp`.

Malfunction it reveals: A link into an unlisted project accepted or reported as dangling, or a link into a listed one refused.

```xml tyr
<tyr-field name="case">unknown-project</tyr-field>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="verifies" target="dc40fe3d-50aa-4978-bd26-0b6c7328ad53"/>
</tyr-item>
```

```xml tyr
<tyr-item id="757d7707-1ae1-46f5-b225-8135f58aae7c" type="case">
```

### A broken ignore line is not applied and warns

Fault: `notes/.gitignore` has the line `[z-a]`, which is not a valid pattern.

Near miss: The comment line above it is no finding, and the item in `notes/a.md` is still read.

Expected: `check` gives one `unreadable` warning at `notes/.gitignore` line 2, naming the glob error. One item is read.

Malfunction it reveals: A broken ignore file failing the scan, hiding files, or going unreported.

```xml tyr
<tyr-field name="case">unreadable-ignore-line</tyr-field>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
<tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
</tyr-item>
```

```xml tyr
<tyr-item id="52c423fb-d440-4271-975f-661ddc21ea7d" type="case">
```

### With --unscanned, a tag in a file no type reads is an error

Fault: `notes.txt` holds a `<tyr-item`, but no file type reads `.txt`.

Near miss: `plain.txt` has no tag, and `.hidden/n.txt` is in a hidden directory, never searched: neither is reported. `r.md` is read as usual.

Expected: With `args` `--unscanned`, `check` gives one `unscanned-tag` error at `notes.txt` line 3, saying to add the extension or ignore the file.

Malfunction it reveals: Items in unread files going unnoticed, or files without tags or in hidden directories reported.

```xml tyr
<tyr-field name="case">unscanned-tag</tyr-field>
<tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"/>
<tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ce50c94f-b849-49a5-9edd-ddbeafa88dc3" type="case">
```

### An item never closed is an error

Fault: Item `R-2` in `b.md` is never closed with `</tyr-item>`.

Near miss: Item `R-1` in `a.md` is closed: not reported.

Expected: `check` gives one `unterminated-item` error on `R-2` at `b.md` line 1.

Malfunction it reveals: An open item read on silently to the end of the file, or the error spilling into another file.

```xml tyr
<tyr-field name="case">unterminated-item</tyr-field>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0f4b3ec6-fd3b-4291-b08b-35cb8bd7cd90" type="case">
```

### A link neither self-closing nor closed is an error

Fault: A `<tyr-link>` in a test item ends in `>` and has no `</tyr-link>`.

Near miss: A second test item's link is self-closing: not reported.

Expected: `check` gives one `unterminated-node` error at line 2, saying to write it self-closing or close it.

Malfunction it reveals: An open link swallowing the item's text without a finding, or a well-formed link reported.

```xml tyr
<tyr-field name="case">unterminated-node</tyr-field>
<tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"/>
<tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4ed81185-6ccb-420a-87ca-9cbab7ec0a5d" type="case">
```

### Files with upper-case extensions are read

Fault: None: `doc/R.MD` and `src/T.CPP` carry their extensions in upper case.

Expected: `check` reports nothing; both items are read (two documents, `markdown` and `cpp`).

Malfunction it reveals: Files skipped because the extension's letter case differs from the file type's.

```xml tyr
<tyr-field name="case">upper-case-extension</tyr-field>
<tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="336e6c3e-ba9c-4abc-958e-f5bd3ed20904" type="case">
```

### Strict wording rules are applied per item type

Fault: `req` sets `required_words`, `forbidden_words`, `required_paragraphs` and `one_requirement`. `R-1` has no `shall` or `must`, says `easily` and has no `Acceptance:` paragraph; `R-2` says `as appropriate` and holds two requirement sentences; a `note` item is empty.

Near miss: `R-3` has one `shall` sentence and an `Acceptance:` paragraph: not reported.

Expected: With `args` `--strict`, `check` gives errors: `missing-required-word`, `forbidden-word` and `missing-paragraph` on `R-1`; `forbidden-word` and `several-requirements` on `R-2`; `missing-title` on the note.

Malfunction it reveals: A wording rule not applied, applied to a type that does not set it, or a compliant item reported.

```xml tyr
<tyr-field name="case">wording</tyr-field>
<tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"/>
<tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"/>
<tyr-link type="verifies" target="42212ede-3b50-45c3-9f68-a364464a6708"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4defe6ac-3297-464b-ab2d-78117866f638" type="case">
```

### A second requirement behind a number or a closing mark

Fault: `R-1` to `R-5` each hold two sentences with `shall`, the first ending after a number, in emphasis, in a bracket, in a quote and before the mark of a footnote.

Near miss: `R-6` and `R-7` go on with a small letter behind `4.1.` and `"Stop."`, with an abbreviation before a capital; `R-8` has more sentences, one of them with `shall`.

Expected: One `several-requirements` error on each of `R-1` to `R-5`, none on the others.

Malfunction it reveals: Two requirements in one item that pass as one, so that a test of the first covers the second.

```xml tyr
<tyr-field name="case">wording-sentence-ends</tyr-field>
<tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b362744-6bc9-4ef5-b654-506f8586d156" type="case">
```

### What only the strict check finds is counted in the check without it

Fault: The text of `R-1` has no `shall`, and `R-2` has no title.

Near miss: `R-3` has both; `R-4` has the template's title, a warning of `check` without `--strict` too.

Expected: Without `--strict`, `check` gives the one `placeholder` warning on `R-4`, is `ok`, and counts apart from it what `--strict` finds (`only_strict`); `info` and `report` count the same.

Malfunction it reveals: A check that reads as ok while the gate with `--strict` would fail on a finding that nothing names, or a warning counted twice.

```xml tyr
<tyr-field name="case">only-strict</tyr-field>
<tyr-link type="verifies" target="4116197f-04d5-4822-be54-026f28577949"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4bebfa81-a207-4180-984e-1b0a43600c87" type="case">
```

### Wording rules read no code and no comments

Fault: The only `shall` or `must` of `R-1` stands in code within a line, that of `R-2` in a code block in a list, that of `R-3` in HTML comments, one over a blank line; the `Acceptance:` paragraphs of `R-4` are an indented code block and one that starts with code.

Near miss: `R-5` has `easily`, `as appropriate` and a second requirement sentence only in code and comments, and `as` and `appropriate` with code between them; in `R-6` the `shall` follows a backtick without an end, far in on a list entry's next paragraph, above a `<!--` in code: neither is reported.

Expected: With `args` `--strict`, `check` gives `missing-required-word` on `R-1`, `R-2` and `R-3`, saying that words in code or a comment do not count, and `missing-paragraph` on `R-4`.

Malfunction it reveals: A requirement passes by a word that is not in its text, a word in code or a comment is reported, or a word of the text is taken for code and missed.

```xml tyr
<tyr-field name="case">wording-code</tyr-field>
<tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"/>
<tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b00880d3-cbc1-4133-8356-da9f66e6be8c" type="case">
```

### A value written for a derived field is an error

Fault: Item `...0001` writes `code="R-9"`, but `code` is derived from `R-{n}`.

Near miss: Item `...0002` writes only `n` and lets `code` be computed: not reported.

Expected: `check` gives one `written-derived-field` error on the first item, saying the written value is ignored.

Malfunction it reveals: A written value overriding the derived one, or passing unnoticed.

```xml tyr
<tyr-field name="case">written-derived-field</tyr-field>
<tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"/>
<tyr-link type="verifies" target="9286a9e8-96a3-4909-a4e0-a84845168d3f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="59092c20-55cc-4a38-ab87-65965968ed0f" type="case">
```

### A thousand files forty directories deep, built at run time

Fault: tyr self-test builds a project of 1,000 Markdown files, one item each, in a tree 40 directories deep, every hundredth file's extension written in upper case (`.MD`). Expected: `check` and `info` count 1,000 items, no diagnostic, and every command exits 0, twice. Not committed: a thousand files would make the cases' bundle large for one fact.

Malfunction it reveals: a file left out of the scan in a deep tree, a walk that stops early, or an extension read in one letter case only.

```xml tyr
<tyr-field name="case">run-time/scale</tyr-field>
<tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7893ba28-ef47-4857-b302-e26fb1a83e51" type="case">
```

### Symbolic links are not followed, built at run time

Fault: tyr self-test builds a project of three files with an item each, a symbolic link to a file outside the project and one to a directory outside it, each holding an item. Expected: `check` and `info` count 3 items, no diagnostic. Not run on Windows, where a symbolic link needs a privilege; git cannot be relied on to keep a link in the cases.

Malfunction it reveals: a link followed, so that items outside the project count, or counted twice.

```xml tyr
<tyr-field name="case">run-time/symbolic-links</tyr-field>
<tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"/>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="34f2002c-8812-4ac5-96ca-18d9c6ab5288" type="case">
```

### Paths the scan cannot read, built at run time

Fault: tyr self-test builds a project of three files with an item each, then takes away the permission to read one file and to enter the directory of another. Near miss: the third file, readable. Expected: `check` fails with an `unreadable` error at line 1 of the file and of the directory, and counts the one item it read. Not run on Windows (file modes do not deny reading there) nor as root (they deny root nothing); git keeps no such permissions in the cases.

Malfunction it reveals: a file or a directory left out without a word, so that a check passes over items it never read.

```xml tyr
<tyr-field name="case">run-time/unreadable</tyr-field>
<tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aa2120d2-f939-4241-8012-3593fd0090d3" type="case">
```

### A link is not reviewed for a text that was not read, built at run time

Fault: tyr self-test builds a project with two reviewed links whose targets changed, reads the hash of each target, changes the first target once more and reviews both links with the hashes read (`tyr review ITEM --to TARGET --expected HASH`). Near miss: the second target, unchanged since it was read. Expected: the first review is refused with exit status 2 and `check` still warns `suspect-link` for its link; the second is made and its link is not reported. Built at run time, since a case in git holds one state of its files.

Malfunction it reveals: a link confirmed for a wording nobody read, so that a check passes over a target that changed.

```xml tyr
<tyr-field name="case">run-time/review-as-read</tyr-field>
<tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8312f373-0506-4568-824f-4b24ccc27566" type="case">
```

### A group is not confirmed after one of its targets changed, built at run time

Fault: tyr self-test builds a project with version control and three reviewed links whose targets had a value renamed in the model, lists their group, changes the text of one target and confirms the group with the id listed (`tyr review --group ID`); then it lists again and confirms the group that is left. Expected: the first confirmation is refused with exit status 2 and marks nothing; the second marks the two links whose targets changed only by the renamed value, and `check` still warns `suspect-link` for the third. Built at run time, since a case in git holds one state of its files.

Near miss: the two other targets, unchanged since they were listed, though in the same group as the third.

Malfunction it reveals: a link confirmed with a group for a change of its target that nobody read, so that a check passes over a target that changed.

```xml tyr
<tyr-field name="case">run-time/review-group-changed</tyr-field>
<tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f1ffe08c-c15f-472c-9e1b-4c0d56db830e" type="case">
```

### A link whose review was taken back waits, built at run time

Fault: tyr self-test builds a project with version control and two links that were reviewed and committed, and again after the text of their targets changed; then it takes the second review of the first link back (`tyr review ITEM --to TARGET --undo`). Expected: the command says that the link is suspect, its mark being that of the first review, and `check` warns `suspect-link` for it. Built at run time, since a case in git holds one state of its files.

Near miss: the second link, reviewed as often and not taken back: it is not reported.

Malfunction it reveals: a link that still counts as reviewed after its review was taken back, so that a check passes over a target that nobody stands by.

```xml tyr
<tyr-field name="case">run-time/review-undone</tyr-field>
<tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"/>
</tyr-item>
```

```xml tyr
<tyr-item id="76bdf172-d9c7-422c-934e-d921394e86d3" type="case">
```

### A change that git was told not to look at, built at run time

Fault: tyr self-test builds a project with version control, two requirements with a test of each and a run on its first commit in which both passed. Then it marks the file of the first requirement as `assume-unchanged`, leaves a third file out of the work tree as a sparse checkout does, and changes the text of the first requirement. Expected: `events` gives `outdated_pass` for that requirement and `pass` for the other, and says that a file is left out; `report --base HEAD` lists the first requirement as modified and nothing else; the stamp says that there are uncommitted changes and one file is left out. Built at run time, since git keeps such a mark for one work tree only.

Near miss: the same project before the text is changed, with the marks in place: both pass, the report lists no change and the stamp is clean. The requirement in the file left out is not called removed.

Malfunction it reveals: a pass of an earlier wording shown as a pass of the present one, or a change left out of a report, because git was told not to look.

```xml tyr
<tyr-field name="case">run-time/hidden-changes</tyr-field>
<tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"/>
<tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"/>
<tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"/>
<tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cae9ee4b-aecd-43a2-ac2c-169af8e1b9af" type="case">
```

### A link to an item that another project's copy lacks is an error

Fault: `R-2` links to an id that the external project `up` lacks, in the copy that the model's `path` leads to, and refers to it in its text.

Near miss: `R-1` links to a need that is there.

Expected: One `dangling-link` and one `dangling-ref` error for `R-2`, both asking whether that copy is up to date before anything else, with removing the link named last, as the end of its trace; and `missing-outgoing-link` for `R-2`, which names that link in place of a command that would add it again.

Malfunction it reveals: A link that is right taken for a wrong one because the copy of the other project is old: missed, reported as another fault, or answered with only the command that removes it.

```xml tyr
<tyr-field name="case">dangling-link-external</tyr-field>
<tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"/>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7b2f588c-7d35-485a-8ba1-d41b6d420e14" type="case">
```

### A link into a file with an open conflict is not to be repaired yet

Fault: `r.md` holds an unresolved merge conflict whose sides are two new items, of which one is not read. A test links to that one and refers to it; another test's reviewed link goes to an item of the same file whose text changed.

Near miss: A third test's link is suspect too, and its target's file holds no conflict.

Expected: `conflict-marker` in `r.md`, naming both items and the line to copy; `nested-item` at the hidden item, which is read as part of the other; `dangling-link` and `dangling-ref` for the hidden item and `suspect-link` for the second test, each naming the file with the conflict to resolve first and no command; `suspect-link` for the third test with the command that confirms the link.

Malfunction it reveals: A link to an item that a merge hides answered with the command that removes it, a link confirmed against a text with both sides of a conflict in it, or a finding left out while a conflict is open.

```xml tyr
<tyr-field name="case">dangling-in-conflict</tyr-field>
<tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"/>
<tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"/>
<tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fb2335f7-6c71-4f1b-961c-6955d21ff65d" type="case">
```

### A query for a key that no item has is a warning

Fault: A list's query asks for the keys `R-1` and `R-8`, of which no item has `R-8`; another asks for `R-7` or, written the other way round, `R-9`, behind an `&&`: no item has either.

Near miss: Queries for the key of an obsolete item, for all but keys that no item has (`!=`, `!( )`), for a prefix, for a pattern, for another field with such a text and for the key compared with a field, and one for a key of a project that is not available.

Expected: `unknown-key` warnings at `r.md:3` and `:13`, naming `R-8`, and `R-7 or R-9`, and what to do; nothing on the near misses; the check passes (`ok` true).

Malfunction it reveals: A list that silently lost an item whose key changed, or a warning for a query that lacks nothing.

```xml tyr
<tyr-field name="case">unknown-key</tyr-field>
<tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"/>
<tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="50b7e3d9-9678-4fc0-adb2-6bd92beb774e" type="case">
```

### A title is shown with the characters it is written with

Fault: Two items have the title `Range [°C]`, and the list row of `R-2` reads `Range °C`, as earlier versions of tyr wrote it.

Near miss: The list row of `R-1` reads `Range \[°C\]`, which Markdown shows as `Range [°C]`; an emphasised word and a link in the title of `R-3` are shown without their markup.

Expected: One `stale-query` warning at `r.md:9`, quoting both rows; the report names `R-1` and `R-2` `Range [°C]` and `R-3` `Keep t_max_ and the limit`.

Malfunction it reveals: A title in a report or a list that is not what the requirement says.

```xml tyr
<tyr-field name="case">title-as-written</tyr-field>
<tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"/>
<tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"/>
<tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="180749cb-7d62-40e8-8c34-aec3320e6b5b" type="case">
```

### A misspelt tag in an item is an error

Fault: Item `R-1` holds `<tyr-lnik>`, a misspelt link, and `<tyr-comment>`, which no tyr has written; `R-2` holds a field whose closing tag is misspelt.

Near miss: `R-3` shows both tags in backticks within a line and in a code fence, beside a mail address and `&lt;tyr-lnik>`: nothing is reported for it.

Expected: `check` gives three `unknown-tag` errors, two of them naming the tag meant, and nothing else.

Malfunction it reveals: a link, a field or a tag of a newer tyr that was not read, missed because the check passes.

```xml tyr
<tyr-field name="case">unknown-tag</tyr-field>
<tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2b622f90-3ee0-442d-be5f-f17d2cfe41cc" type="case">
```

### An item with a misspelt tag is not missed by coverage

Fault: The opening and closing tags of `R-2`, which refines nothing, are both written `tyr-itme`, so the item is not read and the rule that every requirement refines one says nothing of it.

Near miss: The document shows the tags of events files, `<tyr-event-source>` and `<tyr-event>`, which are tyr's: nothing is reported for them. `R-1` beside it is read and refines `N-1`.

Expected: `check` gives one `unknown-tag` error, at the opening tag of `R-2`, naming `<tyr-item>`; coverage counts one requirement.

Malfunction it reveals: a requirement that was not read, missed because the check passes and coverage is complete.

```xml tyr
<tyr-field name="case">unknown-tag-item</tyr-field>
<tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"/>
<tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="324075ef-6adb-42a4-9ef8-6fcdce823417" type="case">
```

### A requirement in capitals is not missed by coverage

Fault: The tags of `R-2`, which no test verifies, are written `TYR-ITEM`, and the link of the test to it `Tyr-Link`.

Near miss: HTML in capitals, the placeholder `<TYR-HOME>`, and `<TYR-ITEM>` in a code span within a line and in a code block.

Expected: One `unknown-tag` error at the opening tag of `R-2`, naming `<tyr-item>`, and one at the link, naming `<tyr-link>`; coverage counts one requirement and says that two places could not be read.

Malfunction it reveals: a requirement that looks right to its writer and was not read, missed because the check passes and coverage is complete.

```xml tyr
<tyr-field name="case">unknown-tag-letter-case</tyr-field>
<tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"/>
<tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"/>
</tyr-item>
```

```xml tyr
<tyr-item id="50e80af9-cdca-442a-87e7-f69cccc24b15" type="case">
```

### A test that has no result of one of the machines

Fault: The model expects a result on each machine. The log of `bench-1` stops before `T-2`, `T-3` was skipped there and `T-5` failed there; each passed on `build-1`.

Near miss: `T-4` was skipped on `bench-1` too, and passed there when run again; `T-1` passed on both.

Expected: `T-2` and `R-2` are `partly`, `T-2` missing in `bench-1`; `T-3` and `R-3` are `not_concluded`, `T-5` and `R-5` fail; `T-1`, `T-4` and their requirements pass; `runs` counts the five targets of each machine.

Malfunction it reveals: A run cut short, or a test skipped on one machine, hidden by the pass on another.

```xml tyr
<tyr-field name="case">events-runs</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"/>
<tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2a334335-6e61-4b1f-812c-bc68db199dc9" type="case">
```

### A machine whose file is empty, or never came

Fault: With `--strict`, the file of `build-1` has a pass of the only test, and that of `bench-1` is empty: a run that wrote nothing.

Near miss: `T-1` passed in an audit too, whose source type names no `expect_each`: one result is enough there.

Expected: `T-1` and `R-1` are `partly`, missing in `bench-1`, a run without a source; the audit passes; `events` is not ok, with no diagnostic.

Malfunction it reveals: A gate that passes with an empty result file, or without the file of a machine, since another machine passed.

```xml tyr
<tyr-field name="case">events-runs-missing</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a1bcd1af-d15a-4c20-b0c1-944660e4d0f7" type="case">
```

### What a rule excuses from some runs

Fault: Runs differ by machine and variant. `T-3` verifies `R-2`, of the pro edition only, and `R-3`, of every edition, and has a result of `bench-1 pro` only.

Near miss: `T-2`, with the same result, verifies `R-2` only, which rule (b) puts out of scope of the basic runs; rule (a) puts every test out of scope of `build-1 pro`, a combination that does not exist, so `T-1` passes without it.

Expected: `T-3` and `R-3` are `partly`, missing in `build-1 basic` and `bench-1 basic`; `R-1` and `R-2` pass, `R-2` by `T-3` too; `build-1 pro` has three targets out of scope.

Malfunction it reveals: A result asked for where a rule excuses it, or not asked for in a run that needs it.

```xml tyr
<tyr-field name="case">events-runs-scope</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="103374c1-a5ee-47c5-ab32-2fec4cc8ee61" type="case">
```

### A requirement that no test is expected for in one order

Fault: With `--strict`, `R-1` holds for both orders, and its only test, `T-1`, is written for order b: rule (a) puts it out of scope of order a.

Near miss: `T-2` is written for order b too, but rule (b) says that order a does not have what it verifies, `R-2`; and `R-3` has beside such a test another one, `T-4`, that passed in each order.

Expected: Every requirement passes and `events` is ok; `R-1` alone is named as untested in order a (`untested_in`, `untested`).

Malfunction it reveals: A requirement that passes for an order in which nobody tested it, without a word, or an order that does not have it named as a gap.

```xml tyr
<tyr-field name="case">events-runs-untested</tyr-field>
<tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d59fd5ea-cc6c-4f3d-b31b-68083ada3de1" type="case">
```

### A failed test of a part beside a pass

Fault: `T-2`, which failed, links to `R-1` with `verifies_part` only, a link that gives no status, and `T-1` passed for all of `R-1`.

Near miss: `T-3`, which passed, and `T-4`, without a result, link so to `R-2`.

Expected: `R-1` and `R-2` pass; `R-1` names `T-2` with its link (`beside`), `R-2` nothing. `T-2` fails, so `all_pass` is false; `T-4` is the one without a result and without a `verifies` link.

Malfunction it reveals: A requirement that passes without a word though a test of a part of it failed.

```xml tyr
<tyr-field name="case">events-part-failed</tyr-field>
<tyr-link type="verifies" target="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063"/>
</tyr-item>
```

```xml tyr
<tyr-item id="aec46c5c-6969-4517-9bee-2269a1fdc5e5" type="case">
```

### A result of a requirement out of scope

Fault: A rule puts `R-2` out of scope of every run, and `T-1`, which verifies it beside `R-1`, passed: `R-2` passes.

Near miss: `R-3`, which the rule matches too, has a test without a result, and is out of scope.

Expected: `R-2` stays `pass` and says by which rule no result was expected (`matched_by`), the rule counts one item out of scope and one judged; no warning, as the rule names no `sources`.

Malfunction it reveals: A pass of a requirement that the model excuses, which nobody can tell from one it asks for, or that the rule took away.

```xml tyr
<tyr-field name="case">events-out-of-scope-judged</tyr-field>
<tyr-link type="verifies" target="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063"/>
</tyr-item>
```

```xml tyr
<tyr-item id="269dc08a-4c60-495c-844c-0ed92ab6d3d6" type="case">
```

### A baseline that was given no results

Fault: The model judges test results, every requirement has a test, and the report is made without the files of a run.

Near miss: `events-out-of-scope-judged`, whose model is alike and whose report is given a run, says nothing of it.

Expected: The check is ok, the coverage rule met, and the verdict of the report says `events_not_given`.

Malfunction it reveals: A report of a release that reads as if its requirements were tested, though nobody gave it a result.

```xml tyr
<tyr-field name="case">report-no-events</tyr-field>
<tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bb48f24c-bdeb-45d7-bd59-7902df4c0dcb" type="case">
```

### The gate accepts a result in every run that needs one

Fault: `T-1` was skipped on `bench-1 basic` first, `T-2` has no result of the basic runs, no file came from `build-1 pro`, and `T-3` has no result at all.

Near miss: Each is accounted for: `T-1` passed there when run again, rules put the basic runs out of scope of `R-2` and every test out of scope of `build-1 pro`, and `T-3` is obsolete.

Expected: `events --strict` is ok: every target and requirement passes.

Malfunction it reveals: A gate that fails on what the model excuses, so that it is turned off.

```xml tyr
<tyr-field name="case">events-runs-strict</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9474ed61-f417-435e-8fcb-6646fd912b28" type="case">
```

### A test without any result that verifies nothing

Fault: With `--strict`, `T-2` links to nothing and has no result of any machine, so no requirement shows it.

Near miss: `T-3` links to nothing and has no result either, and a rule puts it out of scope of every run; `T-1` passed on both machines.

Expected: `events` is not ok: `T-2` is the one target `without_result`, and `none` in each run; every status is `pass`. The report counts it in its verdict (`without_result`), and names the options it was made with, `--strict` and `--events run.log`.

Malfunction it reveals: A test expected on every machine that ran on none, and a gate that passes.

```xml tyr
<tyr-field name="case">events-runs-unlinked</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"/>
<tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"/>
<tyr-link type="verifies" target="f13b4e0e-d871-40a6-8a66-76b412b7835f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="94c76bfb-24ab-4ed1-887e-4da8a304ddc3" type="case">
```

### A query does not hide a missing run

Fault: With `--strict` and a query for `R-1`, `T-2` has no result of `bench-1`; the query does not show it.

Near miss: `R-1` and its test, which are shown, pass on both machines.

Expected: The rows of `R-1` and `T-1` only; `runs` and `counts` are of the whole run, and `events` is not ok.

Malfunction it reveals: A part of a run without a missing result taken for the whole.

```xml tyr
<tyr-field name="case">events-runs-query</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="52fa6936-23ff-4384-b894-7654962a6c38" type="case">
```

### A project that expects results its product does not ask for

Fault: The event source is taken from `product`, which names no `expect_each`; the project names machine and variant itself. `T-2` has no result of `bench-1 pro`.

Near miss: `T-1` passed in all four runs.

Expected: `T-2` and `R-2` are `partly`, missing in `bench-1 pro`; `R-1` passes; the model of `product` is as it was.

Malfunction it reveals: A project that cannot say which runs it needs, or whose `expect_each` is dropped without a word.

```xml tyr
<tyr-field name="case">events-runs-shared</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f65aa295-a4b2-4665-b2b5-e2b3e80aba01" type="case">
```

### A run that never came could not be named

Fault: `expect_each` names `machine`, a field of type `string`, whose values the model does not know.

Near miss: `events-runs`, where it is an enum.

Expected: Every command fails with the model error, which names the field and asks for an enum type.

Malfunction it reveals: A model that seems to expect every machine, and can miss one without a word.

```xml tyr
<tyr-field name="case">invalid-expect-each</tyr-field>
<tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"/>
<tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ebd22594-d0fa-4141-99d3-1f4dd5583e27" type="case">
```

### Results committed after the run are no other version

Fault: The run names the commit before the last one, and `--strict` fails on another version. The last commit adds only the file of this run.

Near miss: `events-change-results-and-code`, where the commit also changes a line of code.

Expected: No `events-other-commit`; a note names both commits; `R-1` passes and `events --strict` is ok.

Malfunction it reveals: A gate that no project can pass that keeps its results beside its requirements, since a commit cannot name itself.

```xml tyr
<tyr-field name="case">events-change-results-only</tyr-field>
<tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="15ca2f00-d659-40fd-9f8b-6cc614042ade" type="case">
```

### Results committed with one other change are of another version

Fault: The last commit adds the file of the run, which names the commit before, and changes one digit in `lib.c`, which holds no item.

Near miss: `events-change-results-only`, the same but for that digit.

Expected: One `events-other-commit` warning at the source, no note that takes it for the version tested, and `events --strict` is not ok.

Malfunction it reveals: Results of other code taken for those of the last commit.

```xml tyr
<tyr-field name="case">events-change-results-and-code</tyr-field>
<tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="856c6e3f-cd5e-4cde-8390-5731db7529d9" type="case">
```

### A run on a later commit than the version named

Fault: The model names `v1.0` of `lib`. The run was made one commit later, which is also the copy here, and only `lib/f.c`, a file without items, differs.

Near miss: `events-change-version-tested`, the same but for the commit the run names.

Expected: One `events-other-commit` warning at the source that names `v1.0` and its commit, and `events --strict` is not ok; the manifest of the report does not call the copy `v1.0`.

Malfunction it reveals: Results of changed firmware counted for the version named, as its requirements read the same.

```xml tyr
<tyr-field name="case">events-change-version-code</tyr-field>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4a5f17b1-23f3-4979-9aff-4912569013f8" type="case">
```

### A run on the version named, while the copy has moved on

Fault: The run was made on the commit of `v1.0`, which the model names; the copy here is one commit later, where only `lib/f.c` differs.

Near miss: `events-change-version-code`, the same but for the commit the run names.

Expected: No `events-other-commit`; `R-1` passes and `events --strict` is ok.

Malfunction it reveals: The right evidence refused, because somebody updated the copy.

```xml tyr
<tyr-field name="case">events-change-version-tested</tyr-field>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a7a8cab-19a7-4ecc-adb2-7c95d38406be" type="case">
```

### A run on the version named and the results of it

Fault: The run names a commit later than `v1.0`, which the model names; that commit only adds the file of the run.

Near miss: `events-change-version-code`, where the commit also changes a digit of `lib/f.c`.

Expected: No `events-other-commit`; a note names the version and both commits; `events --strict` is ok.

Malfunction it reveals: Results of the version named refused, because those of another machine were committed first.

```xml tyr
<tyr-field name="case">events-change-version-results</tyr-field>
<tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"/>
<tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"/>
</tyr-item>
```

```xml tyr
<tyr-item id="074a7bca-555d-49dd-b45a-1dab891ec8de" type="case">
```

### Events judged by another version than the one named

Fault: The model names `v1.0` of `lib`; the copy here is a later commit, where `R-1` is reworded. The run was made on that commit.

Near miss: `events-change-version-code`, where no file with items differs.

Expected: One `external-version-differs` warning at the model, in the words of `check`, and `events --strict` is not ok.

Malfunction it reveals: A pass counted for a requirement that reads otherwise in the version named, without a word.

```xml tyr
<tyr-field name="case">events-change-version-items</tyr-field>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
</tyr-item>
```

```xml tyr
<tyr-item id="430d5f94-8efd-4293-a419-ee264aa3bc9c" type="case">
```

### Results of a release judged from a copy of them

Fault: The commit after the run's adds the file of the run in the folder of the release, `release/run.log`, which is not given; the same text is read from `run.log`.

Near miss: `events-change-results-and-code`, where another file differs too; a copy with one byte changed is in the unit tests.

Expected: No `events-other-commit`; a note names both commits; `events --strict` is ok.

Malfunction it reveals: The evidence of a release refused, because it is judged from another place than the one it is kept at.

```xml tyr
<tyr-field name="case">events-change-results-moved</tyr-field>
<tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"/>
</tyr-item>
```

```xml tyr
<tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2e01" type="case">
```

### A run judged at the version it was made on

Fault: At the version judged (`--head`), `R-2` has a test without a result; both are gone since.

Near miss: `R-1` is reworded since, and `R-3` is added since without a test.

Expected: `events --strict --head` is not ok for `R-2` alone, whose status is `none`; `R-1` passes and is not outdated, `R-3` is not there, and no `events-other-commit`; the manifest of the report names the version judged.

Malfunction it reveals: The evidence of a release judged by the requirements of another version.

```xml tyr
<tyr-field name="case">events-change-at-version</tyr-field>
<tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"/>
<tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"/>
</tyr-item>
```

```xml tyr
<tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2e02" type="case">
```

### A project whose version then is not known

Fault: At the version judged, the model lists `lib`, whose need `N-1` the test verifies, and the version holds no such project.

Near miss: `other` is not there either, and nothing is judged by it.

Expected: One `external-version-unnamed` warning, for `lib`, with the reason; `N-1` is left out, as in a checkout of that version, and `events --strict` is not ok.

Malfunction it reveals: A pass for a version, judged by another version of a project it depends on.

```xml tyr
<tyr-field name="case">events-change-external-unnamed</tyr-field>
<tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f3b3284f-994a-4d49-a840-b863b662097b" type="case">
```

### A version judged without word of another customer

Fault: The product lists `other`, another customer, which the version judged does not hold; a rule of the run follows links.

Near miss: `part` is not in that version either, and the opened model lists it.

Expected: One `external-version-unnamed` warning, for `part`; `events --strict` is not ok; `other` named nowhere, also not in the manifest and the notes of the report.

Malfunction it reveals: A gate that is red because of a project the opened one has nothing to do with, a report that tells one customer of another, or a warning lost for a project the run rests on.

```xml tyr
<tyr-field name="case">events-change-unlisted</tyr-field>
<tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"/>
<tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c4b1f0a2-7d35-4e0c-9a51-3f2d8e6b7a10" type="case">
```

### A named version of a project that cannot be compared is not taken for a match

Fault: the model names version `v2.0` of the project `lib`, whose copy has no version control to compare with.

Near miss: `other` is listed without a version, and `away`, listed with one, is not there: neither gets a warning about a version.

Expected: one `external-version-differs` warning at `tyr-model.yaml:1` saying that it is not known and why, beside the `external-unavailable` one of `away`; the link into `lib` is checked, and the check passes.

Malfunction it reveals: a copy called the version the project needs when nothing was compared, or a project that names no version told about one.

```xml tyr
<tyr-field name="case">external-version-differs</tyr-field>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
</tyr-item>
```

```xml tyr
<tyr-item id="05ac4699-d626-45e5-b2c0-6c1535733511" type="case">
```

### What another project could not read is told where it is used

Fault: of the project `lib`, whose needs a rule here asks tests for, `N-2` stands in a Latin-1 file and `N-4` has a misspelt type, so neither is counted.

Near miss: `other` is listed too and has a Latin-1 file with an item, but nothing here links to it and no rule names it: not a word.

Expected: one `items-not-read` warning at `tyr-model.yaml:1` with 2 places of `lib`; `coverage` counts 1 of 1, says the same in `doubts`, and with `--strict` exits 1.

Malfunction it reveals: a requirement of a product that disappears here without a word because its file broke there, or a product that hears of every mistake of the projects that use it.

```xml tyr
<tyr-field name="case">external-unread</tyr-field>
<tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ecfb7c7d-e35c-4654-b99b-bf700eb510cf" type="case">
```

### A full coverage counted by a copy not known to be the version named

Fault: the model names version v2.0 of `lib`, whose needs a rule here asks tests for, and the copy cannot be compared with it, as it is in no repository.

Near miss: `other` has no version named, and a second rule counts its needs: nothing is said of it below its rule.

Expected: `external-version-differs`; the first rule is full, 1 of 1, and names `lib` in `other_version`, as do `doubts`; the second has 1 of 1 alone; `coverage --strict` exits 1.

Malfunction it reveals: a coverage of 100 % that is green over the requirements of another version than the one a project is released against.

```xml tyr
<tyr-field name="case">coverage-other-version</tyr-field>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
<tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c4b1f0a2-7d35-4e0c-9a51-3f2d8e6b7a11" type="case">
```

### Findings judged against another version than the one named

Fault: the model names the version of the last commit for the project `lib`, whose copy has changed since: `N-1`, which `R-1` satisfies through a reviewed link, is reworded, and `N-3`, which `R-2` satisfies, is gone.

Near miss: the project `other` is named at the same version, and its copy is that version: no warning.

Expected: `report --base HEAD` gives one `external-version-differs` warning, for `lib`, the suspect and the dangling link with the advice to get that version first and no command that would confirm or remove the link; the manifest gives both copies against the version named; at the base no version is named.

Malfunction it reveals: links judged against texts of another version without a word, so that a review is confirmed or a link removed for a copy that is only out of step.

```xml tyr
<tyr-field name="case">report-change-external-version</tyr-field>
<tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"/>
<tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a6b24bc-abb5-405c-92be-cf8c0e7d9533" type="case">
```

### A known gap beside new ones

Fault: `R-3` has no test and is not on the list; `R-4` is listed for its test and also lacks the need it refines, which is not listed.

Near miss: `R-2` lacks the test it is listed for: no diagnostic. `R-1` has a test.

Expected: A missing incoming link on `R-3` and a missing outgoing one on `R-4`, nothing else; `coverage` counts 1 of 4 for the first rule, with `R-2`, `R-3` and `R-4` uncovered and `R-2` and `R-4` as known gaps; `report` lists them with their reason and both verdicts count them.

Malfunction it reveals: A gap that nobody listed passing for a known one, or a known gap that is counted as covered or left out of the total.

```xml tyr
<tyr-field name="case">known-gaps</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
<tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"/>
<tyr-link type="verifies" target="c192f7f2-3a0d-4e84-9462-4c1214cd55c7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8197e180-8eb8-4273-92ed-bc0bcbcbff47" type="case">
```

### With --strict, only known gaps are left

Fault: None; the case runs with `--strict`.

Near miss: `R-2` lacks its test and is on the list.

Expected: `check` and `coverage` exit 0; the rule is not met, its share is 50 % and `R-2` is still uncovered.

Malfunction it reveals: A strict gate that fails over a gap the project has accepted, or one that passes and calls the rule met.

```xml tyr
<tyr-field name="case">known-gaps-strict</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="09445c00-a237-45a3-a960-513b5357a202" type="case">
```

### A known gap of one of two rules

Fault: `R-2` is listed for `verifies` from a test and has no analysis either, which nobody listed.

Near miss: `R-3` lacks only the test it is listed for.

Expected: One missing incoming link, on `R-2` for the analysis; one rule with two known gaps, the other with none.

Malfunction it reveals: An entry that excuses an item from every rule.

```xml tyr
<tyr-field name="case">known-gaps-two-rules</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0bfba9e3-ef27-4614-93db-e78f5aab725d" type="case">
```

### A known gap of a required field

Fault: `R-3` has no `acceptance` and is not listed; `R-4` is listed for it and has a `level` that is none of the values.

Near miss: `R-2` lacks the field and is listed.

Expected: `missing-field` on `R-3` and `invalid-field-value` on `R-4`; `info` counts two known gaps in required fields.

Malfunction it reveals: A listed item whose other mistakes are not reported, or a new item without the field that passes.

```xml tyr
<tyr-field name="case">known-gaps-field</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2b75cad6-e015-42d4-bafc-dd70ba47cd60" type="case">
```

### Entries that are no gap any more

Fault: `R-1` has its test now, `R-3` is obsolete, `R-4` is excepted, `R-5` is gone, and no rule asks for `checks`.

Near miss: `R-2` still lacks its test.

Expected: A `stale-known-gap` warning for each of the four items and one for the entry of the unknown rule; `R-2` stays a known gap.

Malfunction it reveals: A closed gap left on the list, so that the same gap opened again later passes without a word; or an open one called closed, so that taking it off fails the check.

```xml tyr
<tyr-field name="case">known-gaps-stale</tyr-field>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e21e43e7-b97a-4bda-8031-a112301a99d1" type="case">
```

### An outdated known gap of another file, with a path

Fault: With the path `b.md`: its `R-2` has its test now and is still on the list, and no rule asks for `checks`.

Near miss: `R-1` in `a.md` has its test now too, `R-4` is gone, and `R-3` in `b.md` still lacks its test.

Expected: A `stale-known-gap` warning for `R-2` and one for the entry of the unknown rule, none for `R-1` and `R-4`; `R-3` stays a known gap. With `--strict` the check fails for these two.

Malfunction it reveals: A check of one file that fails for what is outdated about another, or that passes over an outdated entry of its own file or a mistake in the list.

```xml tyr
<tyr-field name="case">known-gaps-stale-path</tyr-field>
<tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"/>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
</tyr-item>
```

```xml tyr
<tyr-item id="39e01c78-b2e8-4452-98d5-5d94399e6dfa" type="case">
```

### A known gap that only a using project closes

Fault: None.

Near miss: `PRD-1` is satisfied from the project `part` only, and is on the list; `PRD-2` lacks its link and is listed.

Expected: No diagnostic: `PRD-1` is covered and its entry is not called stale; `PRD-2` is the one known gap.

Malfunction it reveals: An entry called stale because a project is at hand, so that the check fails where it is not.

```xml tyr
<tyr-field name="case">known-gaps-from-users</tyr-field>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8eaf6e1f-eaea-40cf-9bcb-2762beb7ec30" type="case">
```

### Known gaps and a project that is not available

Fault: The project `away` is not available.

Near miss: `R-1`, listed, links into it, and the list names an item of it: neither can be judged; `R-2` lacks its link and is listed.

Expected: `external-unavailable` alone; `R-1` is not checked, `R-2` a known gap, and nothing is called stale.

Malfunction it reveals: An entry taken for closed, and removed, because a project could not be read; or an unchecked link counted as a known gap.

```xml tyr
<tyr-field name="case">known-gaps-unavailable</tyr-field>
<tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"/>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d5cc9bcc-2684-4cb5-ab1f-703efa88467c" type="case">
```

### A known gap of another project's item

Fault: `P-3` of `product` has no test here and is not listed.

Near miss: `P-2`, listed as `product:` and its id, has none either.

Expected: One missing incoming link, on `P-3`; `coverage` counts 1 of 3 with one known gap.

Malfunction it reveals: An entry that excuses every item of the other project, or none.

```xml tyr
<tyr-field name="case">known-gaps-external</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
<tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="eb68ca66-6c88-460d-b5f6-8dc8b9375066" type="case">
```

### The list of a project whose rules are shared

Fault: `R-2` has no test; only the list of `product`, whose rule this project uses, names it.

Near miss: `R-1` has its test; the product's own gap is not of this project.

Expected: One missing incoming link, on `R-2`, and no known gap.

Malfunction it reveals: The list of another project that excuses a gap here.

```xml tyr
<tyr-field name="case">known-gaps-shared</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
<tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="87403ad0-8aed-4167-a645-7b56a8cae052" type="case">
```

### A list with mistakes accepts nothing

Fault: `R-2` is listed twice for one rule, the entry of `R-3` has an empty reason, and `R-4` is named by its short id.

Near miss: `R-5` is listed as it should be, in the same file.

Expected: `invalid-known-gaps` for each mistake at its line, and a missing incoming link on each of `R-2` to `R-5`.

Malfunction it reveals: A list that is read in part, or as if it were empty of mistakes, so that a gap passes that nobody accepted.

```xml tyr
<tyr-field name="case">invalid-known-gaps</tyr-field>
<tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"/>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="591c616b-b7d3-4c52-8508-c0d5e9c22348" type="case">
```

### A conflict in the list of known gaps keeps the gaps of both

Fault: The list of known gaps holds two unresolved merge conflicts. In the second each side is an entry of its own, with its reason, and git wrote the line `- missing: …` of both once above it.

Near miss: The sides of the first conflict are two items of one entry, which the lines of both sides joined give right.

Expected: `invalid-known-gaps` at each conflict: for the first to keep the lines of both sides; for the second to copy line 11 below the `=======` first; and a missing incoming link on each of `R-1` to `R-5`, since a list with a conflict accepts nothing.

Malfunction it reveals: Advice to join the two sides that gives a list that cannot be read, or one that accepts a gap for another reason or rule than the branch gave.

```xml tyr
<tyr-field name="case">known-gaps-conflict</tyr-field>
<tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bbf6d83b-8d54-4d13-bd54-3723a112413a" type="case">
```

### A known gap in a run

Fault: None.

Near miss: `R-2` has no test and is on the list; the test of `R-1` passed.

Expected: `check` reports nothing; `events` gives `no_link` to `R-2` as without the list, and `pass` to `R-1`.

Malfunction it reveals: A requirement shown as tested, or as needing no test, because its gap is accepted.

```xml tyr
<tyr-field name="case">events-known-gaps</tyr-field>
<tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2073d94e-9fda-4705-a55a-c1927df5b359" type="case">
```

### Known gaps that a change adds

Fault: The change puts `R-2` and `R-3`, which had no test before either, on the list.

Near miss: `R-1` and `R-5` have a test now: closed; `R-4` was on the list before.

Expected: `report --base HEAD` names two findings accepted and one closed, the two gaps accepted with their reason among the weakened rules, `R-1` and `R-5` as gaps closed, and the count of known gaps 2 to 3; the model file did not change.

Malfunction it reveals: A gap that was only accepted told as closed in the review of the change that accepts it.

```xml tyr
<tyr-field name="case">report-change-known-gaps</tyr-field>
<tyr-link type="verifies" target="c192f7f2-3a0d-4e84-9462-4c1214cd55c7"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4f309e26-e9e4-4aa5-bec7-4f66f01fd516" type="case">
```

### A link that a change breaks

Fault: The change renames the heading of `limits.md` that `r.md` links to.

Near miss: The link to `flow.md` led nowhere before the change; it stands two lines further down now.

Expected: `report --base HEAD` names one finding introduced, the link to `limits.md#limits`, and one unchanged.

Malfunction it reveals: A change that breaks a link reviewed as if it broke none, or an old finding told as new because its line moved.

```xml tyr
<tyr-field name="case">report-change-broken-link</tyr-field>
<tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8714c8f7-60a0-4142-8c83-5609eb960f4f" type="case">
```

### Rows written from a project that is missing are left

Fault: The product that `SCOPE-1` selects from does not exist at its `path`. The rows of its table, by a query and by a reference, are written.

Near miss: A list whose query over this project can be answered has no text.

Expected: One `external-unavailable` warning at `tyr-model.yaml:1` counting 1 reference and 1 query not checked; no `stale-table` for the rows; `stale-query` for the list alone.

Malfunction it reveals: The rows called out of date because the product is not there, which `check --fix` would take out of the file.

```xml tyr
<tyr-field name="case">selection-project-missing</tyr-field>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
<tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4b63c3a9-9457-4baa-acdc-e4b0f0e9ab06" type="case">
```

### A selection with a query that cannot be read excuses nothing

Fault: The product renamed the feature `heated_nozzle` to `nozzle_heater`, and the second query of `SCOPE-1` still asks for the old name. The row of `PRD-2`, which it ordered, was taken out by hand. The run has no result for `T-2`, which verifies `PRD-2`.

Near miss: The first query, over the other document, finds `PRD-1`, which passes.

Expected: `events` fails without `--strict`: an `invalid-query` error at `scope.md:6` naming the unknown value and saying that nothing is left out of the run; `PRD-2` is `none`, and the rule puts 0 items out of scope. `check` gives the same error once, and no `stale-table`.

Malfunction it reveals: A requirement excused as not ordered because the query that orders it could not be read.

```xml tyr
<tyr-field name="case">events-selection-unknown-value</tyr-field>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2a806830-7370-4b4c-b094-518dbd29b90f" type="case">
```

### A selection with a wrong column excuses nothing

Fault: The table of `SCOPE-1` names the column `neds`, which the product does not have, so its rows wait and a change of the selection would not be seen in them.

Near miss: The table of `BENCH-1`, of another selection type, names `needs`, a field that only the product has: its rule is judged as without the column and puts `PRD-5` out of scope.

Expected: `events` fails without `--strict`: an `invalid-query` error at `scope.md:5` naming the column and saying that nothing is left out of the run by it; its rule puts 0 items out of scope and `PRD-6` is `none`. `check` gives `malformed-tag` once. No `items-not-read`.

Malfunction it reveals: A requirement excused by a selection whose written rows nobody can trust, or a run judged by none since a selection shows a field of the product.

```xml tyr
<tyr-field name="case">events-selection-column</tyr-field>
<tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"/>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4181e9f3-f80d-4bac-89f2-ba115294f2cf" type="case">
```

### A selection over a project that is not listed excuses nothing

Fault: The second query of `SCOPE-1` names the project `prodcut`, which the model does not list. The run has no result for `T-2`, which verifies `PRD-2`.

Near miss: The first query names `product` and finds `PRD-1`, which passes.

Expected: `events` fails without `--strict`: an `invalid-query` error at `scope.md:6`; `PRD-2` is `none`, and the rule puts 0 items out of scope. `check` reports `unknown-project` at the query, and no `stale-table`.

Malfunction it reveals: A mistyped project read as an order of nothing.

```xml tyr
<tyr-field name="case">events-selection-unknown-project</tyr-field>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="96f6f5ad-dd08-46fc-824f-230e00852c5a" type="case">
```

### A second product that is missing leaves the first judged

Fault: `SCOPE-1` selects from two products, and `horn`, which the run is not judged by, does not exist at its `path`; its row is written.

Near miss: `product` is there: `PRD-1` is ordered and passes, `PRD-2` is not ordered and has no result.

Expected: `events` passes with `--strict`: `PRD-1` passes, `PRD-2` is out of scope, and nothing is said of the selection. `check` warns of `external-unavailable` alone.

Malfunction it reveals: A gate that fails, or a rule that excuses nothing, because of a product that the run does not concern.

```xml tyr
<tyr-field name="case">events-selection-one-of-two</tyr-field>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6b21acec-0212-49ef-9693-57f1d3da7f93" type="case">
```

### A selection of a document that the product renamed

Fault: The product renamed `wash.md` to `washing.md`; the second query of `SCOPE-1` still names the old file, and its row is written. The run has no result for `T-2`, which verifies `PRD-2` in that file.

Near miss: The first query names `wipe.md`, which is there.

Expected: An `unknown-key` warning at `scope.md:6` in `check` and in `events`, naming `wash.md`; `check` gives no `stale-table`, since the row stays. `events` judges by what is found, `PRD-2` out of scope, names it in `stale-selection` and fails with `--strict`.

Malfunction it reveals: A gate that passes, its requirement no longer ordered, because a file of the product has another name.

```xml tyr
<tyr-field name="case">events-selection-document-gone</tyr-field>
<tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"/>
<tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="972a9b6c-09c7-47d5-8c63-dcea8205fc3a" type="case">
```

### A selected requirement that the product deleted

Fault: The product deleted `PRD-2` and its test; the row of `PRD-2` is still written in `SCOPE-1`.

Near miss: `PRD-1`, written too, is there and passes; `PRD-3` in the file that held `PRD-2` is not ordered.

Expected: `events` warns `stale-selection` at `scope.md:1` naming `PRD-2` alone, as no longer there, and fails with `--strict` though every item left passes. `check` gives `stale-table`.

Malfunction it reveals: A requirement that leaves the project's gate, since the product dropped it, without a word.

```xml tyr
<tyr-field name="case">events-selection-item-gone</tyr-field>
<tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2221ebae-bb98-459f-946e-05667975105f" type="case">
```

### A query of a selection that is not closed excuses nothing

Fault: The second query of `SCOPE-1` ends in `>` where `/>` was meant, so it is read as no query. The run has no result for `T-2`, which verifies `PRD-2`, the item it orders.

Near miss: The first query is closed and finds `PRD-1`, which passes.

Expected: `check` reports `unterminated-node` at `scope.md:6`, and no `stale-table`, since the row of `PRD-2` stays. `events` fails without `--strict`: an `invalid-query` error there; `PRD-2` is `none`, and the rule puts 0 items out of scope.

Malfunction it reveals: A slip in a tag that takes an ordered requirement out of the project's gate, and `check --fix` its row with it.

```xml tyr
<tyr-field name="case">events-selection-tag-not-closed</tyr-field>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9b101a07-cae2-4b77-a4d3-5be2488b5a59" type="case">
```

### A selection item whose own tag is misspelt excuses nothing

Fault: The tag of `SCOPE-1` is written `<tyr-itme`, so the item is not read. The run has no result for `T-2`, which verifies `PRD-2`, an item that only `SCOPE-1` orders.

Near miss: `SCOPE-2`, another selection in force, is read; it orders `PRD-1` alone, which passes.

Expected: `check` reports `unknown-tag` at `scope.md:1`, and neither `no-selection` nor `stale-table`. `events` fails without `--strict`: an `invalid-query` error there; `PRD-2` is `none`, and the rule puts 0 items out of scope.

Malfunction it reveals: A slip in the tag of a selection that takes all it orders out of the project's gate, which passes.

```xml tyr
<tyr-field name="case">events-selection-item-not-read</tyr-field>
<tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"/>
<tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1a51192a-b855-47b0-9615-85e6cc6a3cd9" type="case">
```

### A rule reads a selection, and the only one is obsolete

Fault: `SCOPE-1`, the vehicle's only selection item, is obsolete, so the rule leaves every requirement out of the run that has no result, `PRD-2` among them.

Near miss: None in this case: in `events-selection-empty` the item is in force and selects as little.

Expected: One `no-selection` warning at `tyr-model.yaml:1` in `check` and in `events`, naming the rule and `SCOPE-1`; `events` judges by the empty selection and fails with `--strict`.

Malfunction it reveals: A gate that passes since nothing says any more what the project uses.

```xml tyr
<tyr-field name="case">events-selection-obsolete</tyr-field>
<tyr-link type="verifies" target="d757a4fc-09fe-4c73-941a-ce82f29269e6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="27ae92c8-7234-4186-ac33-c4e390b873ac" type="case">
```

### A selection that rightly finds nothing

Fault: none; the case holds only a near miss.

Near miss: `SCOPE-1` is in force, both of its queries are sound, and no requirement of the product needs what they ask for.

Expected: No warning in `check` nor in `events`: a note in `events` that `SCOPE-1` selects nothing, with its 2 queries over `product`; `PRD-2` is out of scope.

Malfunction it reveals: A gate that turns red, or an error, for a project that uses nothing of the product.

```xml tyr
<tyr-field name="case">events-selection-empty</tyr-field>
<tyr-link type="verifies" target="d757a4fc-09fe-4c73-941a-ce82f29269e6"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dd0a808b-548c-4699-bc57-1b014ca27e31" type="case">
```

### A link to a type of which nothing is selected any more

Fault: `VEH-3` allocates a need to `PRD-2`, the product's rain function. The query of `SCOPE-ALPHA` asks for the `prd_req` that need a heated nozzle, and the product has none left.

Near miss: `VEH-2` answers `HAZ-1`, a hazard: no selection is about hazards.

Expected: One `link-outside-selection` warning, on `VEH-3`.

Malfunction it reveals: The last requirement to leave a selection takes the warning about links to requirements with it; or a warning on every link to a hazard.

```xml tyr
<tyr-field name="case">link-outside-selection-type</tyr-field>
<tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fb0adae1-9313-42a0-828e-75d667aa8263" type="case">
```

### A replaced requirement that is still selected

Fault: `ORDER-1` replaces `PRD-2`, the product's rain function, and its query still takes it.

Near miss: `ORDER-2` replaces `PRD-2` too and does not take it, though `ORDER-1` does.

Expected: one `link-inside-selection` warning, on `ORDER-1`, naming `product:PRD-2` and `ORDER-1`.

Malfunction it reveals: Two requirements that contradict each other in one order, unseen; or a warning on an order that replaces as it should.

```xml tyr
<tyr-field name="case">link-inside-selection</tyr-field>
<tyr-link type="verifies" target="8af1db25-4ff9-4b65-a2f0-17c955b9b82c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a1a63649-4a60-4036-996d-8cee0858d649" type="case">
```

### A link meant to leave the selection

Fault: the rule of `replaces` says `outside_selection: true`. `ORDER-2` allocates a need to `PRD-3`, which no order takes, and `ORDER-3` replaces `PRD-4`, which is obsolete, and a requirement that the product does not have.

Near miss: `ORDER-1` replaces `PRD-2`, which no order takes.

Expected: `link-outside-selection` on `ORDER-2` alone; `dangling-link` and `link-to-obsolete` on `ORDER-3`; nothing on `ORDER-1`.

Malfunction it reveals: A key for one link type that silences the warning of another, or that hides a replaced requirement which is obsolete or gone.

```xml tyr
<tyr-field name="case">link-outside-on-purpose</tyr-field>
<tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"/>
<tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fd584a13-bd25-4f7a-bdef-4c99d2240967" type="case">
```

### A selection's rows where the model keeps rows out of files

Fault: the model says `write_results: false`, and since `SCOPE-1` was reviewed the product gained `PRD-7` and `PRD-6` needs the rain sensor too.

Near miss: the table of `notes.md`, which asks the same document, holds no rows, as the model says.

Expected: `stale-table` in check and `stale-selection` in events, both naming `+PRD-7` and `−PRD-6`; nothing on `notes.md`.

Malfunction it reveals: A setting for quiet files that hides a change of the selection, so that a requirement leaves the gate unseen.

```xml tyr
<tyr-field name="case">selection-rows-kept-out</tyr-field>
<tyr-link type="verifies" target="319f5f52-c081-494c-9458-8eb74bd3c9f2"/>
<tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4d616877-d907-48ce-b62b-1fcaa0b50290" type="case">
```

### A condition that drops a requirement for want of a value

Fault: `SCOPE-1` selects of `wipe.md` what is not rejected, by `status != "rejected"`, and `PRD-2` has no status: the query does not find it, and the run leaves it out of scope.

Near miss: of `wash.md` it selects what is approved, by `status == "approved"`: that `PRD-5`, which has no status, is not found is what the query says. `PRD-3` is rejected.

Expected: One note in `check`, on the first query, that 1 item without a status is not found, with the condition that takes it in; no warning.

Malfunction it reveals: A requirement that leaves the project's gate since nobody gave it a status, without a word; or a note on every query that reads a value.

```xml tyr
<tyr-field name="case">selection-unset-value</tyr-field>
<tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7c4a5d2b-2d69-4088-96bf-3007efbf3c18" type="case">
```

### What a merge did not keep, built at run time

Fault: tyr self-test builds a project with version control in which one branch changes the text of a requirement, another makes it obsolete and a third changes another requirement. Then it merges the first branch into the third with `-s ours`, which drops the changed text, and into the second, which git does without a conflict and leaves the requirement obsolete with the new text. Expected: `diff --commit` of the first merge names the requirement, its text and the commit of the branch in `not_kept`, and that of the second merge names it as retired and changed by that branch; `check` is ok in both. Built at run time, since a case in git holds one state of its files.

Near miss: the same first merge made by git's own rules, which keeps both changes: `not_kept` is absent.

Malfunction it reveals: a requirement that a merge set back or retired against another branch's change, with nothing that tells of it.

```xml tyr
<tyr-field name="case">run-time/merge-not-kept</tyr-field>
<tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"/>
</tyr-item>
```

```xml tyr
<tyr-item id="88c8efe8-bc34-4569-9485-56edf7c8d2ef" type="case">
```

### A report between two versions made again later, built at run time

Fault: tyr self-test builds a project with version control in which a requirement, to which two others refer by reviewed links, changes between the versions A and B. After B one of the two is deleted and the link of the other is reviewed. Expected: `report --base A --head B`, made at B and made again afterwards, is the same, with both items affected and suspect. Built at run time, since a case in git holds no version after its head.

Near miss: `report --base A` after B, up to the working tree: the one item that is left is affected, and reviewed since.

Malfunction it reveals: a report of an old change that says nothing was affected since the items are gone by now, or that names a review which the released version did not have.

```xml tyr
<tyr-field name="case">run-time/report-change-later</tyr-field>
<tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="01d6aca5-0e2d-4d0b-8e1a-3f1e8e388c23" type="case">
```

### A chosen field beside each gap

Fault: `R-2` (`safety` written with a `|`), `R-3` (no value), `R-4` (a known gap), `PL-1` (a type without the field) and `R-2` of another project, with a value of its own, have no test.

Near miss: `R-1` and `P-1` have a test that passes; their values stand in the lists of the run, not among the gaps.

Expected: `report --field safety` gives each of them its own value in `gaps`, `known_gaps` and `through`, that of the other project's item from there, and none to `R-3` and `PL-1`.

Malfunction it reveals: A gap shown with the safety class of another item, or one left out since it has none.

```xml tyr
<tyr-field name="case">report-fields</tyr-field>
<tyr-link type="verifies" target="5bd670ae-401e-4c56-a4f0-e562c56bd61c"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e64fc3ec-bba5-4a5d-8095-10332f1279d5" type="case">
```

### An exception by a review that was withdrawn

Fault: `R-1` has no test, and the exception asks for `linked_from("reviews")`: the only review linked to it is obsolete.

Near miss: `R-2` has a review in force, `R-3` one in force beside the withdrawn one: both are excepted.

Expected: `coverage` names `R-1` as missing its test and counts `R-2` and `R-3` as excepted; `uncovered_query` finds `R-1` alone.

Malfunction it reveals: A requirement excused by a review that was withdrawn.

```xml tyr
<tyr-field name="case">coverage-except-retired</tyr-field>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="53de60e9-51f8-406a-b127-51fe925928b6" type="case">
```

### A run's scope asks what the orders allocate, and one is withdrawn

Fault: The rule leaves out what no order allocates (`!linked_from("allocates")`), and the only order that allocated `R-1` is obsolete; its test has no result.

Near miss: `R-2` is allocated by an order in force, and its test has no result either; `R-3` is allocated by none and its test passes.

Expected: `R-1` is `out of scope` with the rule's reason, `R-2` is `none`, `R-3` is `pass`.

Malfunction it reveals: A requirement judged, or left out, by an order that is withdrawn.

```xml tyr
<tyr-field name="case">events-scope-retired-order</tyr-field>
<tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"/>
<tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bc28d800-b826-4dd1-b782-bd2c897f17ba" type="case">
```

### A selection that leaned on an order which is withdrawn

Fault: `SCOPE-1` selects what an order allocates, and its rows were written while `ORD-1`, obsolete now, was in force.

Near miss: `SCOPE-2` asks for what `ORD-2` reaches: its rows are as they were.

Expected: `stale-table` in `check` and `stale-selection` in `events`, naming `SCOPE-1` and `−R-1`; the run is judged by the selection as it is now, so `R-1` is `out of scope`; nothing is said of `SCOPE-2`.

Malfunction it reveals: A project's selection that shrank without a word when an order was withdrawn.

```xml tyr
<tyr-field name="case">selection-retired-order</tyr-field>
<tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"/>
<tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"/>
<tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="74ca6688-7aae-4b40-bdeb-6b16a17a72e7" type="case">
```

### A list of the items that have a value

Fault: The list asks for `has(fields.needs)`, a field of several values, and was written with `R-2`, which has no value, and `R-3`, whose list is written empty.

Near miss: The second list asks the same by the size of the list, and holds `R-1` alone, which has a value.

Expected: `stale-query` at the first list, which finds 1 item, `R-1`; nothing at the second.

Malfunction it reveals: Items without a value shown as having one.

```xml tyr
<tyr-field name="case">has-empty-list</tyr-field>
<tyr-link type="verifies" target="5b3c7569-7b97-4016-a6d8-5ff9ee343ffc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cc6f1faa-98a5-41e0-a4cf-cb98f72d62d9" type="case">
```

### A yes or no used as a list

Fault: Exception (a) and the first list ask for `linked_from("reviews").size() > 0`, and rules (a) and (b) of the run for `linked_from("verifies") == 1` and `!linked_from("verifies") != size(links)`: the function answers yes or no, not with a list or a number.

Near miss: Exception (b) asks for `linked_from("reviews")`, rule (c) for `!linked_from("verifies")` and the second list for `linked_from("reviews") == true`.

Expected: `invalid-query` at the first list and for exception (a) and rules (a) and (b), with what to write; the model opens. Nothing is excused by any of them: `R-1` is missing its test, and is `no link` in the run, not out of scope. `R-2` is excepted by (b), and the second list has no finding.

Malfunction it reveals: A list or an exception that finds nothing without a word, or a rule that puts everything out of a run.

```xml tyr
<tyr-field name="case">invalid-query-list</tyr-field>
<tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"/>
<tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"/>
<tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"/>
</tyr-item>
```
