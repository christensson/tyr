# Several projects

Linking into another tyr project, such as a customer's requirements or a library of
regulations, in the same repository or another one, with git worktrees and several agents
at once.

## Your first minutes in a project that needs another

You cloned a project, and its first command says:

```
$ tyr check
error: this project needs the project demo/lib, which tyr can't find on this machine
Get a copy of it from https://example.com/demo/lib.git, then say where it is: `tyr projects add demo/lib PATH`
For one run: `--project-path demo/lib=PATH`. Needed because /home/me/app/tyr-model.yaml takes definitions from it: field types verdict
Looked for it: not given for this run (--project-path, TYR_PROJECTS); no tyr-projects.yml in /home/me/app or above; the model gives no `path:`; not in /home/me/.config/tyr/tyr-projects.yml
```

Nothing is wrong with the model: part of it stands in the other project. Clone that one, and
say where it is, once per machine:

```sh
git clone https://example.com/demo/lib.git ../lib
tyr projects add demo/lib ../lib
tyr check
```

`tyr projects` answers before that too. It lists each project the model names, where it was
found, and what to run for one that is missing:

```
demo/app  ~/app      this project  not read until the projects it needs are found
demo/lib  not found                needed for field types verdict; get it from https://example.com/demo/lib.git; record it with: tyr projects add demo/lib PATH
```

The address stands in the model, where the project's owner gave one:

```yaml
externals:
  - id: demo/lib
    url: https://example.com/demo/lib.git   # where to get it; tyr never opens it
    uses: {field_types: [verdict]}
```

Where the place is known but wrong, the first line says what is wrong with it, and the command
is the one that comes before that place. A project that is only linked to is no error: `tyr
check` warns, and everything else works ([below](#links-into-another-project)).

## Projects and where they are

A project can name other tyr projects, each with its own model, by id:

```yaml
id: acme/brake-controller        # this project's id
externals:
  - id: acme/customer-reqs
    path: ../customer-reqs       # optional: a project in the same repository
  - id: acme/hw-reqs             # in another repository: found as described below
    url: https://example.com/hw-reqs.git   # optional: where to get a copy, shown when it is missing
    readonly: true               # maintained elsewhere: not changed from here
    version: v2.0                # optional: the version this project needs (see below)
```

An id is lower-case parts joined by `/`. The model never says where another repository is
cloned, since that differs per person and per checkout. tyr takes a project's directory
from the first of these that names its id:

1. `--project-path ID=PATH` or the `TYR_PROJECTS` environment variable (`ID=PATH` entries
   separated like `PATH`): for one run or one session, such as CI or an agent.
2. A `tyr-projects.yml` in the project's directory or any directory above it, nearest
   first: for one checkout, or for a folder holding the checkouts that belong together.
3. `path:` in the model: a project in the same repository (or a git submodule, which also
   pins its version).
4. `tyr-projects.yml` beside your `tyr-config.yml`: the usual place of each project on
   this machine.

```sh
tyr projects                          # this project and its externals, where and at which commit
tyr projects add                      # record the project here in your tyr-projects.yml
tyr projects add ../customer-reqs     # record the project in that directory
tyr projects add --local ../hw-reqs   # in ./tyr-projects.yml: this checkout only
```

The `path:` of a model comes before your `tyr-projects.yml`: a project you record there while the model
names another directory is not used. `tyr projects add` and `tyr projects` then say so, with the
`tyr projects add --local` command that has it used in this checkout.

The directory must hold a model with the expected id. A project that is not found is
listed as unavailable, and everything else still works. One with version control is listed with
the version of the copy found: `at v1.0 (0427f7fd), uncommitted changes`, or
`at v1.0-3-g0427f7fd` for the third commit after that tag.

`readonly: true` on an entry says the project is maintained elsewhere: from this project
tyr changes nothing in it, in any front end (`tyr --project ID`, the terminal and web UIs,
MCP even with `--write-externals`), and a write there is refused with the command that
makes it in the project's own directory, `tyr -C DIR COMMAND`. Only the opened project's
model counts: run in its own directory, or reached as an external of an external, the
project is written as usual; a server started there with `--project` serves it
read-only. `tyr projects`, `tyr info` and `tyr model` mark such an external "read-only
from here". It guards against a change by mistake; it is not access control.

What the opened project's model says of another project counts from the moment it is saved,
also in a `tyr webui`, `tyr mcp` or terminal UI that runs, whether you save it there or in an
editor. With `readonly: true` the next write is refused; taken away, the next one goes
through. After a new `path` the project is read and written in the new folder, and one taken
out of the model is only read. While the model can't be read, nothing is written in the
projects it lists: tyr can't tell whether it may.

Three things still need a new start: a tyr started with `--project`, where the project was
marked at the start (servers) or is listed in another folder now; a changed `id` of the
opened project; and a changed `tyr-projects.yml`.

## Links into another project

A link names its target's project by id. The other project is never changed from here:

```xml
<tyr-link type="satisfies" target="b87445d4-…" project="acme/customer-reqs"/>
```

Link rules name the other project's item types as `<project id>:<type>`, or
`<project id>:*` for any of them, as targets:

```yaml
links:
  - name: satisfies
    from: sys_req
    to: acme/customer-reqs:customer_req
    direction: up
    require_incoming: true     # every customer requirement there is satisfied here
```

```sh
tyr list --project customer-reqs       # what can be linked to (the id's last part is enough)
tyr link SYS-BRK-1 CUS-BRK-1           # found in the other project; writes project="…"
tyr link SYS-BRK-1 customer-reqs:REQ-7 # PROJECT:REF when several projects match
tyr trace SW-BRK-1 --up                # crosses into the other project
tyr show CUS-BRK-1                     # its text, and what links to it from here
```

`show`, `trace` and `list --linked-to` follow links across projects in both directions;
an item of another project is marked with its project id. `list`, `coverage` and `check`
are about this project, with two exceptions that the rules ask for: `check` verifies
every link into an available project (the target exists, is not obsolete, and the link is
allowed), and a `require_incoming` rule on an external type counts that project's items,
so `check` and `coverage` report those that nothing here links to. The other way round, links
written in a project that uses this one's types count for the items here
([below](#coverage-in-the-project-that-others-use)).

When a project is not available, `check` gives one `external-unavailable` warning with the
number of links it could not check (`--strict` fails on it); more than four that are absent, with
nothing here pointing into them, are told in one line and counted one by one. `coverage` and `info` do not
count what lies there as covered: a rule on that project's item types reads `not checked`,
items whose link goes into it are left out of the counts, and each such rule and the last
line say `not checked: links into PROJECT (not available)`. `events` gives the warning where the
missing project holds items that the run is judged by, such as the requirements its tests
verify, and says nothing of any other. An item here that lacks a link
stays missing it, and the project is named, as the link may be there
([below](#coverage-in-the-project-that-others-use)). Use `tyr check
--require-externals` in CI and for releases, where every link must have been checked.

### Which version of it

A project may write down which version of another one it needs, as a tag or a commit of that
project's repository:

```yaml
vcs: git
externals:
  - id: demo/lib
    version: v2.0
```

`tyr check` then compares the copy it finds with that version and warns
(`external-version-differs`) when it is another one, naming the version. `tyr projects` shows
both: `at v1.0 (0427f7fd)  wants v2.0, which this copy does not have`. While the copy is
another version, the messages about links into it say to get that version first, and give no
command that would change your links; `tyr review FILE` leaves them unreviewed. `tyr coverage` says below
each rule that counts by the copy `the copy of demo/lib here is not version v2.0, which the model
names`, and with `--strict` fails. `tyr check --fix` leaves the text of references, lists and
tables from it as it is. `--require-externals` makes the warning an error.

- **What is compared** is the texts: the model and the files with tyr tags. A later commit
  that changed only other files is still v2.0, and so is one with other line ends. An
  uncommitted change, an untracked file with items or a missing file makes it another version.
- **For test results the commit counts**, since they are of the code too: with `version: v2.0` a
  run on a later commit is of another version, though only code differs, and a run on v2.0 counts
  wherever the copy is ([events](events.md#another-projects-items)). `tyr projects` and the
  manifest of a report call only v2.0's own commit that version; of a later one with the same
  items they say so: `wants v2.0, whose items this copy has`.
- **Name a tag or a commit**, not a branch: a branch names another commit tomorrow, so tyr says
  that it is not compared. A tag that was moved names what it names now; name the commit where
  that may happen. Put a commit of digits only, or like `12e4567`, in quotes if other programs
  read the file; tyr keeps it as written.
- **What tyr cannot know it says**: the copy has no such version (it is older, or a shallow
  clone), a submodule of it is not checked out, it is in no git repository, or neither project
  sets `vcs: git`. It never calls such
  a copy the version you need.
- **Only this project is told.** Projects that need different versions of one product each name
  their own, and one `tyr webui` or `tyr mcp --port` can serve them all: each is checked
  against the version it names, also where they share one copy.
- tyr fetches and checks out nothing. A project that needs an older version than the copy its
  neighbours use gets a copy of its own (`git worktree add ../lib-1.0 v1.0`), named in its
  `tyr-projects.yml`.

The version also tells tyr what a change was judged against. When the project is in another
repository, `tyr report --base`, `tyr diff --base` and `tyr impact --base` read it at the version
your model named then, and list what the step from v1.0 to v2.0 changed and which of your links
it makes suspect:

```sh
tyr report --base HEAD                # the model's version went from v1.0 to v2.0
tyr impact --base HEAD                # what that reaches here
```

So does a run's judgement: `tyr events --head v0.9` and `tyr report --head v0.9` judge the results
of a release with each project at the version your model named in v0.9, and warn
(`external-version-unnamed`) of one whose version then is not known
([Judging a version](events.md#judging-a-version-that-was-released)).

Without a named version, a change report says of a project in another repository that what
changed in it is not known.

### When the other project's copy is older

Links are judged against the copy of the other project that tyr finds on this machine. One
that is behind, say a library whose new version you have not fetched, lacks items that your
links name, or has them with an older text: `check` reports `dangling-link` and `suspect-link`
for links that are right. So both messages first ask whether that copy is up to date. Look
with `tyr projects`, which shows where each project was found:

```sh
tyr projects                          # ../lib is still at v1.0
git -C ../lib checkout v2.0           # the version the links were made for
tyr check                             # clean, with every link as it was
```

With the version named in the model ([above](#which-version-of-it)), `check` says so itself.

Removing the link (`tyr unlink`) or confirming it (`tyr review`) would make the check clean
too, and lose the trace or the review. Do that only when the copy is the right one: link what
took the item's place; remove the link when nothing did.

A project that states which part of another it uses in selection items (an item type
marked `selection: true`, see [Selections](items.md#selections)) also gets a
`link-outside-selection` warning for a link into that project to an item no selection item
selects, such as a need allocated to a function of a product the project does not have.
Links into a project no selection looks in, or to an item of a type the selections aren't about,
are not checked so, nor are links whose rule says `outside_selection: true`.
[Product lines](product-lines.md) tells the whole story.

`examples/brake` and `examples/brake-customer-reqs` show this: two projects with different
models side by side, the first linking into the second.

**Git worktrees and several agents.** In one repository, `path:` is relative, so every
worktree sees its own copy and nothing needs configuring. With separate repositories, put
the worktrees that belong together in one folder with a `tyr-projects.yml` (or run
`tyr projects add --local` in each), or set `TYR_PROJECTS` for the session. Both win over
your machine-wide file, so several agents can work on different branches of the same
projects at once. Keep `tyr-projects.yml` out of version control unless every checkout
has the same layout.

### A file that is broken there

An item of the other project that could not be read, because its file is not UTF-8 or its tag is
misspelt, is missing here without a trace: no rule counts it. `tyr check` says so once for each
project, whatever the number of places, and `coverage`, `events`, `info` and `report` repeat it:

```text
tyr-model.yaml:1:1: warning[items-not-read]: 2 places of acme/regulations could not be read, so items of it may be missing here; `tyr --project acme/regulations check` names what is wrong
```

It is a warning, so `tyr check --strict`, `tyr coverage --strict` and `tyr events --strict` fail.
Repair it there, or get a copy that is sound. You hear only of a project that an item here links
to, or that a link rule or event type of your model names. A product that lists the projects using
it hears nothing of their mistakes.

### A project made by copying another

Copying a project's folder to start a new one copies the ids of its items. An id means one item
everywhere: reviews, known gaps and results are kept by it, so those of one project are taken for
the other's. `tyr check` warns, at the copy's entry in your model:

```text
tyr-model.yaml:3:1: warning[shared-ids]: 7 of the 7 items of demo/copy have ids of items of demo/lamp: was one copied from the other? What is kept by id, such as reviews and known gaps, is taken for both
```

It compares your project and those your model lists under `externals`; an id that several of them
hold is counted against the first, so of three copies you get two warnings. A copy that no model
lists beside its origin is told by nobody, so start a new project with `tyr init` and create its
items there. Of two projects that another one lists you hear nothing.

## Definitions from another project

A model can take field types, item types, link types, event sources and event types from a
project it lists under `externals`, so that projects of one product line check their items and
runs the same way:

```yaml
externals:
  - id: tyr/wiper-platform
    path: ../wiper-platform
    uses:                            # taken as they are
      field_types: [verdict]
      event_sources: [rig-run]
events:
  - name: testrun
    from: tyr/wiper-platform         # taken, and added to
    out_of_scope:                    # before the platform's own rules
      - items: 'type == "prd_req" && !selected("platform_scope")'
        reason: Not in the vehicle's part of the wiper platform (SCOPE-1).
```

- Each time the model is read, tyr reads the other project's model file (not its items):
  a change there applies at once, and `tyr check` reports the items that no longer fit. For a
  value that a taken field type refuses it names that project ("values from tyr/wiper-platform
  as found here"): your copy may be older than the value.
- A taken definition keeps its name. The field types it uses come with it; the item types
  and links an event type names are the other project's (`test` reads
  `tyr/wiper-platform:test`), unless you take those too (below).
- Field types and event sources are taken as they are, but for one key: an event source taken
  with `from:` may name its own `expect_each`, the fields in whose every value this project
  [needs a result](events.md#a-result-in-each-run), in place of the other project's. An event
  type taken with `from:`
  may add `out_of_scope` rules, which come first: where one of them and one of the other
  project's both hold, the project's own reason is shown. Nothing else taken can be changed but
  the key's type of an item type (below).
- A name defined here and taken (but for rules of a link type, which add up) and a name in
  both `uses:` and `from:` are refused.
- Projects may list each other as externals and take from each other; tyr follows a
  definition to the project that defines it. One whose way leads back to itself is refused,
  naming each project on the way. Item types and links a taken event type names and you
  don't take are the defining project's, so list that project under `externals` too; take
  the event sources that make it as well (the error names what to add).
- A project the model takes definitions from must be found: otherwise no command but `tyr
  projects` works, and the error names the project first, then what to do and where tyr looked
  ([Your first minutes](#your-first-minutes-in-a-project-that-needs-another)).
  `tyr projects add --local ID PATH` works then: it comes before a `path:` in the model. An
  external the model takes nothing from is only a warning, as above.
- `tyr model` lists what each external gives (`takes field types verdict; event sources
  rig-run; event types testrun`), and each taken event source and event type says `taken
  from …`.
- `tyr diff` and `tyr report --base` read the other project at the same commit when it is
  in the same repository, at the [version](#which-version-of-it) the model named then when it
  is in another, as it is now otherwise, and say so; they list a change of a
  taken definition also when this model's file did not change. `tyr log` lists the commits
  that changed a taken definition, with a line such as `field_types[verdict] (from
  acme/platform).values: … → …`; the other project's further model changes are in `tyr
  --project ID log`. Commits of a project in a repository of its own are compared by what
  this model takes now, so they may be older than its `uses:`. A project that has moved
  since can't be read at commits before the move: `tyr log` says from which commit on it
  doesn't compare what is taken (the Log of the UIs doesn't show such notes).
- Each project's CI needs the other project too; check against its main branch, so that a
  change there that breaks this project is seen at once.

### Item types and link types from another project

A product project often owns what a software requirement is and which links it needs, and each
project that uses it writes its own requirements and tests. Take the types, and say where your
items are:

```yaml
externals:
  - id: acme/pump
    path: ../pump
    uses:
      items: [test]                  # taken as it is: allowed in any file
      links: [satisfies, verifies]   # every rule of these
items:
  - name: sw_req
    from: acme/pump                  # taken, and added to
    paths: [requirements/**]         # always this project's own
    fields:
      - {name: key, type: {type: pattern, regex: 'CTL-SW-\d+'}}    # this project's prefix
      - {name: bus, type: {type: enum, values: [can, lin]}}       # added
  - name: inspection                 # this project's own type
links:
  - {name: verifies, from: inspection, to: sw_req}                # one more rule
```

For the item types:

- **Taken:** the fields with their field types, the title source, the wording rules
  (`required_words` and the rest), `selection` and `test_function`.
- **Never taken:** `files`, `paths`, `template` and `autolinks`. Where your items are is
  yours: give them in an entry with `from:`. A type under `uses:` is allowed in any file.
- **Added:** fields with new names, and the type of the key field, so that a key says whose
  item it is and `tyr create` numbers your prefix. The key stays required and unique as the
  other project has it. Anything else in the entry is refused.
- The items are this project's: seen from here, the other project's are `acme/pump:sw_req`.
- A type that is gone stops the model of every project that takes it, with an error that
  names it. So to rename one, the project that owns it adds the new name first, the others
  change their models and the `type` of their items, and then it removes the old one.

For the link types:

- Every rule of the name is taken, with its required links and exceptions. Rules you write
  under the same name add to them, with the same direction and `review`.
- **A type you take too is yours, one you don't take is theirs.** With `verifies` from `test`
  to `sw_req` and `satisfies` from `sw_req` to `prd_req` in the pump's model, this project's
  tests verify its own requirements, and those satisfy `acme/pump:prd_req`. A type of your own
  that only has the same name is not the pump's.
- A rule that starts at a type you don't take is left out, and `tyr model` lists it, in the
  other project's names (`left out of verifies, taken from acme/pump: hw_test → sw_req`).
  When no rule is left, the model is refused, and the error says which item type to take.
- What the rules ask of your items is asked here, also a link into the other project
  (`require_outgoing`). What they ask of the other project's items (`require_incoming`) is
  that project's to check ([below](#coverage-in-the-project-that-others-use)), and
  `tyr events` reads those items as `no link needed`.
- **A taken event type judges your tests when you take their type.** With `events: [testrun]`
  alone, a run is judged on the pump's tests. With `items: [test]` and `links: [verifies]`
  too, it is judged on yours, through your links. `tyr model` shows the targets, and a result
  for the other project's test is then an error, not left out.
- An exception (`except`) whose query names a type you don't take is refused: take the type
  too, or write the rule yourself. So is a link type that another one's rule names, under
  `any_of` or in an exception (`linked_from("analyses")`), and that you don't take, also when
  you have one of your own of that name.

### Coverage in the project that others use

In the pump's own project, a rule such as "every `prd_req` needs a `satisfies` link from
`sw_req`" is met by the projects that use it. List them under its `externals`, and `tyr
check`, `coverage`, `info` and `report` there, and both UIs, count the links written in them:

```yaml
# acme/pump
externals:
  - {id: acme/controller, path: ../controller}
  - {id: acme/display, path: ../display}
links:
  - {name: satisfies, from: sw_req, to: prd_req, require_incoming: true}
```

```
  Every prd_req needs a satisfies link from sw_req: 2/3 (67%)
    covered by links in acme/controller (1 item), acme/display (1 item)
    missing: PRD-3 a0000003 prd_req  Need 3  p.md:15
```

- **What counts:** a link in a project the pump lists itself, whose link type and item type
  that project has taken from the pump (or both from the same third project), and that the
  pump's rule allows. `tyr report` names each linking item, as `acme/controller:CTL-SW-1`.
- **What doesn't:** a link type or an item type of the other project's own, also when it has
  the same name; an item type that project added to the rules; an item type that lacks a field
  the pump adds to one both take; an obsolete item; an item with
  no valid id, with the id of an earlier item, or with a link its own project doesn't allow;
  a project only another one lists. `tyr check` says why such a link doesn't count, but says
  nothing of a project that yours doesn't list.
- Other faults of the linking item, and a review its link waits for, are told by `tyr check` in
  its own project, not here: run it there too.
- **While such a project is not available**, an item without the link here is missing it, as
  if the project had none: `tyr check` reports the error, so it never passes because a
  project isn't cloned. The message, and `tyr coverage` under the rule, name the project,
  since the link may be there; `tyr projects` says where it is looked for:

  ```
  error[missing-incoming-link]: PRD-2: needs at least one incoming 'satisfies' link from sw_req; it may be in acme/display, which is not available (see `tyr projects`)
  ```

  tyr names every project under `externals` that isn't available, also one that only the pump
  uses.
- Each project lists its own [known gaps](model.md#a-rule-that-starts-softly), about its own
  check: the pump's list excuses nothing in the display, nor the other way. When the pump adds a
  rule that others take, tag it: a project that names the `version` it uses stays green, and
  accepts its old gaps in the change that raises the version. A gap that only a project using
  this one closes is not told as closed.
- `tyr coverage --strict` also fails for a rule without items, such as the pump's rules on
  `sw_req` when it has none itself: use `tyr coverage --strict --type prd_req`.

### What a change reaches in the projects that use this one

With the projects that use it listed under its `externals`, the pump's own project answers
which of them a change reaches:

```
$ tyr impact
Changed from the last commit to the working tree
  modified  PRD-1 a0000001 prd_req  Deliver 5 l/min  reqs/prd.md:3  (text)
Affected downstream (links away)
  1  T-1 b0000001 test  Measure the flow  verifies PRD-1
  1  CTL-SW-1 c0000001 sw_req  Start at low level  [acme/controller]  satisfies PRD-1
Upstream, linked to a change
  1  DSP-N-2 d0000002 need  Show the flow  [acme/display]  allocates PRD-1
Reaches acme/controller (1 item), acme/display (1 item)
```

- Any link between the projects counts here, also one that does not count for coverage, by
  the direction it has in the project that writes it. An item that depends on a change is
  downstream; one whose own link goes down to it, such as a need allocated to a requirement
  of the pump, is listed apart.
- In the controller's project, `tyr impact` lists its own items that a change in the pump
  reaches, also through other items of the pump. It names nothing of the display's project,
  which only the pump lists. A command run for the pump, also from the controller's project
  (`--project acme/pump`), or the pump chosen in the web UI's selector, answers as the pump.
- While your model names another `version` of a project than your last commit does, `tyr impact` and
  `tyr diff` list what changed there from the old version to the copy you have, before you commit.
- `tyr report --since` and `tyr report --base` list the same items. A report of the pump
  given to one customer therefore names the others' items: use one made in that customer's
  project.
- While a listed project is not available, `tyr impact` says that items affected may be
  there.

Retiring a requirement of the pump (`tyr obsolete`) lists the items in those projects that
still link to it, and `tyr delete` is refused while there are any. With one of the projects
not available, both do their work and end with the line
`warning[external-unavailable]: links to PRD-3 may be in acme/display, which is not
available`: tyr can't read the links there.

## How many projects

Any number of projects may use one product. A project loads what it lists under `externals`,
and what those projects list in turn:

- The product lists none of the projects that use it: each of them loads the product and no
  other, however many there are.
- The product lists them, to see their links (above): opening any one of them, or the product,
  loads them all.

### Other customers of a product

Only the projects your own model lists count for yours. When the product lists its customers,
your project loads the others too, and takes no notice of them, whether they are there or not:

- Their links count in no query: `linked_from("allocates")` over the product's requirements finds
  what *your* project, the product and the others you list allocate. So another customer never
  puts a requirement into or out of the scope of your run, or excuses one from a link.
- The column `linked_from` of a table or of `tyr list --select` leaves their items out too.
- `check`, `coverage`, `events`, `report`, `diff`, `log`, `impact`, `review` and `info` don't
  name them, nor do the stamp and the manifest of a report. Two exceptions, since your evidence
  rests on them: a project that a definition you take comes through, and one whose items a
  run is judged by.
- `tyr projects`, and `tyr show` and `tyr trace` of an item of the product, still show them where
  they are on your machine: these say what is there.

Where another customer's links should count, list that project under your `externals`. The product
lists its customers, so it sees them all.

On the command line, and for an assistant over standard input, 50 listed projects are no
burden: `tyr check` took 0.4 s and 200 MB. The web UI's server, and MCP over HTTP, answer for
every project they load and keep them all open:

| Projects the product lists | 20 | 50 |
|---|---|---|
| Ready to open after | 0.6 s | 1.5 s |
| Memory at the start | 190 MB | 500 MB |
| Memory after 15 changes, every project asking the product by queries | 230 MB | 580 MB |
| The same with the web UI open in two browsers | 260 MB | 610 MB |
| Processor while nothing changes | under 1 % | 3 % |
| A change in another program is shown everywhere within | 0.4 s | 1.0 s |
| A write in the product is answered after | 0.1 s | 0.2 s |
| A write in a listed project is answered after | 0.1 s | 0.2 s |

Measured in December 2026 on a laptop with 16 processors running Linux, doing little
else: a product and its projects of 1,000 items in 100 files each, three of ten items
linked to the product. The time counts from the moment the file is saved. Where the system
tells tyr of no changes (a network drive, WSL's `/mnt/c`), add up to 2 s, and for a file that
gets its first item the time of `watch.walk_every`, 15 s unless you set another.

Time and memory follow the number of projects and of items: plan about 10 MB for each 1,000
items at the start and 13 MB later. On Windows and macOS, where the system manages freed
memory in its own way, that wasn't measured. List the projects in the product only if you need
their links, for its coverage or for what a change reaches. For more than 50, or on a small
machine, use the command line for the whole family, or start `tyr webui --no-externals`,
which loads the opened project alone and checks no links into others.

A change is listed once in the web UI's activity (`A`), in the project that changed, however
many projects use it. A window that shows another project names the changed one, and its files:
"Pump: changed reqs/pump.md"; where it changed items, a click opens the first. A second copy of a
project that only one of the others uses is not served itself: a change there makes no row. When the change made that window's own check
worse, a notice says so: "A change in Pump: check finds 2 more warnings"; Check and Review then
list the links. The terminal UI shows one project: it lists that project's changes alone, and
says the same of its check in the status line.

A project that is missing (not cloned here, or its model invalid) doesn't slow the others
down, and is joined within a few seconds once it is there.
