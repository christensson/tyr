# Product lines: one product, several projects

A configurable product is specified once, with every option (the "150 %" model). Each
project that uses it (a vehicle, a customer) takes part of it, by component and by option,
and has its own requirements. Tests verify the product, so a project's evidence is the
product's test results, judged against the part of the product that project uses: every
requirement of its part must pass, and a requirement outside it is not expected. tyr does
this with what it already has, and four additions ([ADR
0047](../adr/0047-projects-that-use-part-of-a-product.md)):

- the product marks where a requirement applies with a **field of features**;
- the project states its part of the product in **selection items**: an item type
  marked `selection: true`, whose tables and lists name what it selects;
- `selected("TYPE")` in an `out_of_scope` rule puts the rest of the product out of the
  project's scope when its events are judged, with the reason;
- events on the product's tests follow the **product's own links** (`through:
  [PROJECT:LINK]`).

The example pair `examples/wiper-platform` (the product) and `examples/wiper-vehicle` (a
vehicle using it) shows it end to end.

## The product: features on items and documents

The product's model has a feature list and a multiple field that says which features a
requirement needs, on items and on documents (a whole document for one option). An unset
`needs` means every configuration:

```yaml
# examples/wiper-platform/tyr-model.yaml
field_types:
  - {name: feature, type: enum, values: [rain, heated_nozzle]}
items:
  - name: prd_req
    fields:
      - {name: key, type: prd_key, required: true, unique: true, show: true}
      - {name: needs, type: feature, multiple: true}   # applies only with all of these
documents:
  fields:
    - {name: needs, type: feature, multiple: true}     # the whole document
```

```markdown
<tyr-doc needs="rain"/>

# Rain sensor
…
```

A query reads both: `(needs + doc.needs).all(f, f in ["heated_nozzle"])` is true for a
requirement that applies to a configuration with a heated nozzle and no rain sensor.
"Or" and "not" are modelled as features of their own (`market_eu`) or as two
requirements.

The product's CI runs its tests on rigs, each with a configuration, and writes it into
the run's source: `<tyr-event-source type="rig-run" commit="…" rig="bench-1"
features="heated_nozzle"/>`. One `out_of_scope` rule per feature gives each rig's run its
own view (a rule's `items` and `sources` are separate expressions). It asks the item and its
document apart, since in a rule `needs + doc.needs` has no value where one of them is not set
([Events](events.md#out-of-scope-of-a-run)):

```yaml
    out_of_scope:
      - items: 'type == "prd_req" && ("rain" in needs || "rain" in doc.needs)'
        sources: '!("rain" in features)'
        reason: The rig has no rain sensor.
```

## The project: a selection item

The project lists the product as an external project (read-only), marks an item type as
a selection, and writes one selection item: why it uses that part (its item definition),
and a table with one query per product document, with the project's features. tyr writes
the rows below the queries (`tyr check --fix`), so what the project selects is in its
file, reviewed and diffed:

```yaml
# examples/wiper-vehicle/tyr-model.yaml
externals:
  - {id: tyr/wiper-platform, path: ../wiper-platform, readonly: true}
items:
  - name: platform_scope
    files: [markdown]
    selection: true          # the items its lists and tables name are its selection
```

```markdown
<tyr-item type="platform_scope" key="SCOPE-1">
The vehicle uses the platform's wiping and washing, without a rain sensor and with a
heated nozzle.

<tyr-table columns="key, title">
<tyr-query project="tyr/wiper-platform" q='doc.key == "requirements/wipe.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>
<tyr-query project="tyr/wiper-platform" q='doc.key == "requirements/wash.md" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'/>

| Key | Title |
| --- | ----- |
…
</tyr-table>
</tyr-item>
```

`tyr ref SCOPE-1 --table -q 'QUERY' --query-project wiper-platform` writes such a query;
a `<tyr-ref>` in the table adds one requirement by hand. Its columns are the
built-in ones (`key`, `title`, …) and the product's fields, such as `needs`, under the names the
product gives them.

Several selection types keep several kinds of scope apart in one project (the platform's,
a supplier's component). `selected("platform_scope")` reads one of them anywhere a query
is written:

```sh
tyr list --project wiper-platform -q 'selected("platform_scope")'                     # the vehicle's part
tyr list --project wiper-platform -q 'type == "prd_req" && !selected("platform_scope")' # what it leaves out
tyr list --project wiper-platform -q 'linked_from("allocates") && !selected("platform_scope")' # allocated to, but not selected
```

A type that is no selection type is refused, so a typo never selects everything.

An order or a scope item that is withdrawn is marked obsolete (`tyr obsolete ORD-1`). Its links
count no more for `linked_from`, here as in coverage, so a selection whose query asks for
`linked_from("allocates")` loses what only that order allocated, and one that asks for
`!linked_from("allocates")` gains it. `tyr obsolete` and `tyr check` name what came and went
(`stale-table`), `tyr events` warns until the rows are written again, and `tyr check --fix`
writes them once you have looked. An `out_of_scope` rule that asks `!linked_from("allocates")` by
itself has no rows that could be stale: it leaves out more from then on, and only the number of
items `tyr events` shows for the rule tells.

An item without a value doesn't match a query that reads it, also by `!=`: with `status !=
"rejected"` a requirement that has no status yet is left out, and so out of the gates. `tyr
check` says so in a note, which fails no gate, and so does `tyr ref` when it writes the query:

```text
note: SCOPE-1, line 5: 1 item without a status is not found, though status != "rejected" reads as if it was. To take it in: (!has(fields.status) || status != "rejected")
```

Write the condition as the note says to take such requirements in, or `status == "approved"` to
say that only decided ones count.

## Which projects a change reaches

List the projects that use the product under the product's `externals`, and `tyr impact`
there names the items of each that a change of the product reaches, with one line that sums
them up: `Reaches acme/truck (4 items), acme/van (1 item)` ([Several
projects](several-projects.md#what-a-change-reaches-in-the-projects-that-use-this-one)).

## Judging the product's results

The project takes the product's event type, with its source and field types, from the
product's model, and adds one rule that puts what the selection leaves out of scope (see
[Definitions from another project](several-projects.md#definitions-from-another-project)):

```yaml
externals:
  - id: tyr/wiper-platform
    path: ../wiper-platform
    readonly: true
    uses:
      field_types: [verdict]
      event_sources: [rig-run]
events:
  - name: testrun
    from: tyr/wiper-platform      # its targets, outcome and rig rules, as the product has them
    out_of_scope:                 # ours, shown first where a rule of the product also holds
      - items: 'type == "prd_req" && !selected("platform_scope")'
        reason: Not in the vehicle's part of the wiper platform (SCOPE-1).
```

Taken, the event type's `targets: [test]` and `through: [verifies]` read
`tyr/wiper-platform:test` and `tyr/wiper-platform:verifies`: the product's tests, through
the product's links, by its rules. The product's rules for the rigs come with it.

Name the requirement type in the rule: a rule that also matches tests excuses the
requirements only those tests verify, so without `type == "prd_req"` a selected
requirement whose test did not run would read `out of scope` instead of `none`.

Where the product itself expects a result [in each run](events.md#a-result-in-each-run) of its variants, a
requirement whose only test is written for one of them passes there, and `tyr events` names it in
the line `no test in …`. Judged in the project of the other variant, over that variant's results alone,
it reads `out of scope` with the rule, and no longer `pass`.

```sh
cd examples/wiper-vehicle
tyr events ../wiper-platform/test-results/rig-base.log --strict
```

Every selected requirement is listed with its status, and the rain requirements as `out of
scope (a)` with the rule and its reason. A rule removes an expectation, never a result: an
unselected requirement whose test failed still fails, and one whose test passed reads `pass`.
As the rule names no `sources`, such a result is no warning: the product's results can be
judged whole, all files at once. A run's `commit` is compared with the product's: that of the
[`version`](several-projects.md#which-version-of-it) named, else its last commit, since the
targets are the product's.

To see only some of the product's requirements, such as those of one safety level, give
`tyr events` a query: it runs over the product's items as judged here, without `--project`
or `selected(…)` ([Looking at part of a run](events.md#looking-at-part-of-a-run)):

```sh
tyr events ../wiper-platform/test-results/rig-base.log -q '"heated_nozzle" in (needs + doc.needs)'
```

## Requirements and tests of the project's own

A project that also writes software requirements and tests of its own, of the product's
kinds, takes the product's item types and link types, with the product's required links
([Item types and link types from another
project](several-projects.md#item-types-and-link-types-from-another-project)).

Taking the target type of `testrun` changes whose tests it judges: with `items: [test]` a run
is judged on this project's tests, no longer on the product's. To judge both, leave `test`
untaken and give this project a test type and an event type of its own, or judge the
product's results in the product's directory.

## When the product changes

The selection's queries run live: a requirement the product adds to a selected document
is expected at once (it must be verified), and one whose `needs` changed leaves the scope
at once. Neither goes unseen: `tyr check` warns that the table's rows are out of date
(`stale-table`), and `tyr events` and `tyr report --events` warn `stale-selection`, both naming
the requirements added and removed (`+PRD-WASH-5, −PRD-WASH-4`, and `−PRD-WASH-4 (no longer
there)` for one the product deleted or gave another key; ten at most, then how many more; of a
table without a `key` or `id` column the number of rows). A changed title alone is only
`stale-table`. So a gate with `--strict` fails until the project has reviewed the change and
written the rows again. `tyr check --fix` says once more what it wrote:

```text
scope.md: rewrote the rows of 1 table (SCOPE-1: +PRD-WASH-5, −PRD-WASH-4)
```

The rows of a selection are written also where the model keeps others out of files
(`write_results: false`).

A selection that can't be read counts for nothing. When the product renames an option that
the project's query asks for, or the query has a mistake, `tyr check` reports it
(`invalid-query`), `check --fix` leaves the rows as they were reviewed, and `tyr events`
fails and leaves no requirement out of the run until the query is mended:

```text
scope.md:6:1: error[invalid-query]: SCOPE-1: <tyr-query q='… && "storm" in variants'>: 'storm' is no value of variants (basic, gale); what SCOPE-1 selects of demo/lamp is not known, so the rules that read it leave nothing out of this run
```

When the product renames a document, the query that names it finds nothing. `tyr check` and
`tyr events` warn (`unknown-key`), so a gate with `--strict` fails, and the rows stay until the
query has the present path. A query that finds nothing for another reason, such as an option
that no requirement of a document needs, is not reported: a project may order nothing there.
Where the whole selection finds nothing, `tyr check` and `tyr events` say so in a note, which
fails no gate:

```text
note: SCOPE-1 selects nothing: its 2 queries over demo/lamp find no item. Right only if this project uses nothing of it
```

A project without a selection item in force, since the only one was made obsolete, is another
matter: the rule would leave everything out. That is a warning (`no-selection`), and `--strict`
fails. A project that uses nothing of the product says so in a selection item.

A link from the project into a part of the product it does not select (a need allocated
to the rain function of a vehicle without a rain sensor) is a `link-outside-selection`
warning in `tyr check`: the item definition or the selection has a gap. Only links to
items of the types the selections are about are checked so, and not to obsolete ones: the types
they select from that project, those their queries ask for (`type == "prd_req"`), and those the
rule names beside `selected(…)`. So the warning also comes when nothing of a type is selected any
more, and a link to one of the product's tests or hazards is none.

Some links leave the selection on purpose: an `order` of the project that `replaces` a
requirement of the product by one of its own doesn't select the product's. Say so at the link
rule:

```yaml
links:
  - {name: replaces, from: order, to: 'demo/lamp:prd_req', outside_selection: true}
```

Then `check` doesn't warn of such a link, and warns (`link-inside-selection`) when the order still
selects the requirement it replaces, since both would apply. Other link types, and links to an item
that is obsolete or gone, are reported as before.

Which values of a status mean that a requirement is decided ([`done:`](model.md#which-values-mean-done))
is the product's to say: it holds in every project that takes the type, and `tyr report --base`
there names it when the product counts more as done, if the product is in the same repository or
the model names its [version](several-projects.md#which-version-of-it).

A product whose model lists its variants under `externals` shows on its [first
page](web-ui.md#the-first-page) in the web UI how far each of them is.

## What a release changes for one project

Release notes for one customer, or the decision to take a new version of the product, need what
changed *in the requirements that apply*. `tyr diff -q` asks both versions, so it also finds what
began or ceased to apply without a change of its own.

The product's team asks by the features (here a customer with the heated nozzle only), in a
project with `vcs: git` in its model:

```sh
tyr diff --base v1.0 --head v1.1 --only text --field needs --style words \
  -q 'type == "prd_req" && (needs + doc.needs).all(f, f in ["heated_nozzle"])'
```

The project asks by its own selection. Its versions are its own; the product is compared between
the [versions its model names](several-projects.md#which-version-of-it) in them, and the selection is
the one of each version:

```sh
tyr diff --base r1 --head r2 -q 'selected("platform_scope")'
tyr diff -q 'selected("platform_scope")'   # before the commit: what would the new version change?
```

```text
came in   PRD-RAIN-1 5b0c1d7e prd_req  Rain starts the wiper  requirements/rain.md:9
  not changed itself; its document: needs: rain → (none)

The query finds 27 items at 4f101370, 28 at bc8419a7: 4 more (1 new), 3 fewer (1 removed)
Not shown: 6 items it finds, changed only in links, owner or status
Not shown: 5 decision, 7 prd_req, 29 test it does not find; 1 change of the model
```

- `came in` is not `added`: the item was there, and now applies. `went out` is one that applies no
  longer, such as one that needs another feature now, or is obsolete.
- Read the last lines. A query that is too narrow reads like a release that changed nothing: only the
  counts tell. Ask so that a requirement without the field applies, as `.all(…)` does above;
  `variant == "basic"` finds none that names no variant.
- `Incomplete:` at the top means that a version could not be asked, and why. Name the product's
  `version` in the project's model, and later releases can be compared.
- `--only text --field needs` leaves out links, reviews and other fields, and counts them.
- `--markdown --field needs > notes.md` writes the same as a draft of release notes: what is new, changed,
  now applies and no longer applies. Read the comment at its end before you send it.
- For evidence, make the project's own report (`tyr report --base`): it is never limited by a query.

## In CI and in an assessment

Pin the product's version where versions belong (a submodule, or a checkout of a tag): every
report's stamp names the model and commit of each external your model lists. Fetch the product's event files of
that commit, run `tyr events --strict` in each project, and archive `tyr report --events`
per project. In the terms assessors use: the selection item is the project's item definition
of its use of the product (ISO 26262-3 clause 5), the feature field the presence condition
of each requirement, the project's features its configuration, the selected rows the derived
"100 %" set; each run's configuration is in its source's fields, and which configuration's
evidence counts for a project is the reuse argument of its verification plan (ISO 26262-6
Annex C, ISO 26262-8 clause 9, ASPICE SYS.5 and SWE.6). Coverage per scope is not computed:
a project's coverage rules cover its own items, by its own links and by those of the
projects that use it ([Coverage in the project that others
use](several-projects.md#coverage-in-the-project-that-others-use)).
