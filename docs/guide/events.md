# Events: what a run says of the items

tyr shows that every requirement has a test that links to it. Events add whether the test
passed, in one run, on one version. A run writes a small tag per result into its own
files (a log, JUnit XML, any text), and `tyr events` reads those files and says, per
requirement, whether every test that verifies it passed.

Events are evidence about a run, not project content. tyr reads them only from the files you
name (`tyr events PATH…`, `tyr report --events PATH…`, `tyr tui --events PATH`); the scan and
`tyr check` never read them, and tyr writes none for your project (only `tyr self-test --events` writes
events, of its own cases). An event has no id: it is known by its file and line. Test
results are the main use, but tyr has no test words built in: reviews, analyses and audits
are events too, and the model names them. The design is in [ADR
0044](../adr/0044-events-records-of-a-run.md).

Not yet: a status carried up `refines`, and reading JUnit or CTest results without tags.

## A first run

In the [brake example](../../examples/brake), two runs wrote their results:
`test-results/run.log` and `test-results/hil.xml`. `tyr events` judges them together:

<!-- sample: brake -->

```text
$ tyr events 'test-results/*'
Test results (testrun, 5 events)
  outcome by status: pass passed; fail failed, error; any other value not concluded
  sources:
    [1] ci-run  commit 3f9a1c2e, environment hil-rig-2, 2026-12-15T11:40Z, 1 more field in the file  test-results/hil.xml:3  2 events on 2 targets (another commit)
    [2] ci-run  commit 3f9a1c2e, environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, 1 more field in the file  test-results/run.log:1  3 events on 3 targets (another commit)
  targets:
    fail  4a31d54d test  The brake light output follows the actuator command.
      [1] not concluded (skipped)  environment hil-rig-2, 2026-12-15T11:40Z, note rig without a light output  test-results/hil.xml:5
      [2] fail (failed)  environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, note light off 30 ms …  test-results/run.log:11
    pass  1cb97a70 test  Measures the time from a simulated pedal press …
    …
  through verifies:
    fail  SW-BRK-2 53f01fb8 sw_req  Brake light output  ← 4a31d54d fail
    pass  SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency  ← 1cb97a70 pass
    …
  3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass
test-results/hil.xml:3:1: warning[events-other-commit]: field 'commit' names commit '3f9a1c2e', …
not all pass: 5 events in 2 files; 0 errors, 1 warning; --strict fails on it
```

The warning says that the runs were made on another commit than the project's last one, once
for both, and that this commit is not in the repository (a copy of the example outside a git
repository has a `note:` instead).

[The tags](#the-tags) are what a run writes, [Reading a run](#reading-a-run) says what the
words mean, and [The model](#the-model) what a project declares first.

## The tags

A run names itself once with a `<tyr-event-source>`, then writes a `<tyr-event>` per
result, with the target's **full id** (a short id unique today may not be tomorrow, and a
key can move to another item) and the fields as attributes. The tags can stand anywhere
in any text file; tyr finds them, also escaped (`&lt;tyr-event …/&gt;`), as JUnit writers
leave `<system-out>`.

**Log form.** A self-closing source applies to the events after it, until the next
source. A log that stops halfway still reads, **and nothing says that it stopped**. To notice
it, write the opening tag first and `</tyr-event-source>` last, in a log too: without the
closing tag the file is an error (`event-source-unclosed`), and none of its events passes. A
machine whose file is empty or never came is noticed when the model says that [a result is
expected in each run](#a-result-in-each-run).

A log without a closing tag:

```text
<tyr-event-source type="ci-run" commit="3f9a1c2e" environment="linux-x86_64" tool="ctest 3.30"/>
1/3 Test #1: test_latency .....................   Passed    0.12 sec
<tyr-event target="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" status="passed" note="worst case 7.9 ms"/>
3/3 Test #3: test_light .......................***Failed    0.40 sec
<tyr-event target="4a31d54d-6205-4eeb-931e-fb5d033a8e4b" status="failed"/>
```

**XML form.** A source wraps its events; with one source the file is a valid XML document,
and several sources sit in any root element (tyr ignores elements not its own):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<tyr-event-source type="ci-run" commit="3f9a1c2e" environment="hil-rig-2">
  <tyr-event target="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" status="passed"/>
  <tyr-event target="4a31d54d-6205-4eeb-931e-fb5d033a8e4b" status="skipped" note="rig without a light output"/>
</tyr-event-source>
```

In an XML file (named `.xml`, or starting with `<`, such as `.trx`), tags in `<!-- … -->`
are skipped and those in CDATA read. A comment that is never closed there is an error, and no
event of its file passes: a failure may stand in it. A file that starts with a self-closing
source, or with a `<` that starts no tag (`<6> boot`, as a kernel's log), is a log (unless named
`.xml`), where a `<!--` that a test printed hides nothing.

A malformed tag (a value never closed, a quote inside a value) is an error, and no event of
its file passes: it may have been a failure. So is a tag that was meant to be one of the two:
`<tyr-evnt target="…"/>`, `<TYR-EVENT target="…"/>`, or one whose `<` is written `&#60;`, or
`\u003c` as in JSON. A name
of your own, such as `<tyr-events>` as a root element, is none, as it has no `target`.

An event's `type` may be left out when its source type has a `default_event`. A source
inside a wrapping source is an error, and so is a wrapping source never closed: the file may
have been cut short, so its events count as not concluded.

## Writing them from a test

The test knows its item's id: it is in the `<tyr-item>` above it. A test cannot write its
own failure when it panics, so the runner (a fixture, a listener, a wrapper) writes the
tag after the test. Escape `&`, `<` and `"` in values as XML does.

Let the runner's own exit status fail the job as well: tyr judges only what was written. The
runners below open the source first and close it at their normal end, so that a run that
crashed is an error, not a shorter run.

C++ (GoogleTest), a listener:

```cpp
// main() prints <tyr-event-source …> first, appends this listener, and prints
// </tyr-event-source> after RUN_ALL_TESTS() returned;
// each test names its item: RecordProperty("tyr", "1cb97a70-cc5a-4ccf-91ee-d78f779ec5da");
class TyrEvents : public testing::EmptyTestEventListener {
  void OnTestEnd(const testing::TestInfo& t) override {
    const testing::TestResult& r = *t.result();
    for (int i = 0; i < r.test_property_count(); ++i)
      if (std::string(r.GetTestProperty(i).key()) == "tyr")
        std::printf("<tyr-event target=\"%s\" status=\"%s\"/>\n", r.GetTestProperty(i).value(),
                    r.Skipped() ? "skipped" : r.Passed() ? "passed" : "failed");
  }
};
```

Python (pytest), in `conftest.py`, with `@pytest.mark.tyr("1cb97a70-…")` on each test
(`report.outcome` is `passed`, `failed` or `skipped`; a failed setup or teardown is
written too, and the worst event wins):

```python
import pytest

EVENTS = open("events.log", "w")
print('<tyr-event-source type="ci-run" commit="…" environment="…">', file=EVENTS)

def pytest_sessionfinish(exitstatus):
    if exitstatus in (0, 1):  # not after an interrupt or an error of pytest itself
        print("</tyr-event-source>", file=EVENTS)

@pytest.hookimpl(wrapper=True)
def pytest_runtest_makereport(item, call):
    report = yield
    mark = item.get_closest_marker("tyr")
    if mark and (report.when == "call" or report.outcome != "passed"):
        print(f'<tyr-event target="{mark.args[0]}" status="{report.outcome}"/>', file=EVENTS)
    return report
```

Rust: libtest prints one stable line per test (`test module::name ... ok`); a step after
`cargo test` maps each name to its item (the `fn` below the `<tyr-item>` comment) and writes
the events. tyr's own tests do this: [`xtask/src/events.rs`](../../xtask/src/events.rs)
([ADR 0045](../adr/0045-own-tests-as-events.md)). JUnit XML from any runner works the same
way: write the escaped tag into the test case's `<system-out>`, or a file of events beside
the report.

## Reading a run

Per event type, under its label: the sources (`[n]`, which each event names), each target
with its outcome and events, and through each `through` link each item's status, the
worst first, then the counts. `--type` keeps some event types; `--format json` gives the
same with each file's SHA-256. A file is named from the project's root, and one outside the project
as you gave it: in CI, give it relative (`../results/*.log`), and an archived report doesn't hold
the machine's paths.

**What each run said, and what is missing.** Each source shows how many events it holds, on
how many targets: a run cut short, or of fewer tests, has fewer than the others. The counts
name what has no result at all, obsolete targets and those [out of
scope](#out-of-scope-of-a-run) aside:

```text
  3 targets: 3 pass; 1 without a result, with no verifies link: T-4; 3 items through verifies: 3 pass
```

A test without a result shows at each item it links to (`none`, `partly`), which fails
`--strict`. One without a link of `through`, whatever others it has, shows only here, and fails nothing (it does where [a
result is expected in each run](#a-result-in-each-run)): to have every test linked, give its
link rule `require_outgoing`. In JSON: `events` and `targets` of each source,
and `without_result` of the event type. `ok` in JSON is the exit status, so it is true over a
failed test without `--strict`; `all_pass` says whether everything passes.

**Which fields stand there.** Beside a result, in text and in both UIs, stand only the fields
that the model gives [`with_results: true`](#the-model), those of the run first. The list of
sources also shows the commit and the fields that tell the runs apart, and says how many more the
file has: `1 more field in the file`. A value missing here, such as a measured one, is in the file,
and stands beside its results once the model names its field. JSON keeps every field.

### A target's outcome

Over all the target's events of the type: `fail` when any event fails,
`pass` when at least one passes and none fails (a rerun after a skip passes), `not
concluded` when every event has another value, `none` when it has no event. An event that
cannot be relied on passes nothing (no source before it; a source of an unknown type,
nested or never closed; a field not as the model says; a source or target type the event
type does not list; in its file a malformed or misspelt tag, or an XML comment never closed; a
target whose id another item has too); a failure in it still stands.

Where the model names what makes runs different, a target passes only when it passed in each
run, and is `partly` when it passed in some ([A result in each run](#a-result-in-each-run)).

### An item's status

An item's status through a link comes from the targets that link to it (obsolete ones
left out):

| Status | In JSON | When |
|---|---|---|
| `fail` | `fail` | A target that links to it failed |
| `not concluded` | `not_concluded` | None failed, and one is not concluded |
| `partly` | `partly` | Some passed, the others have no event; or one is itself `partly` |
| `none` | `none` | No target that links to it has an event |
| `no link` | `no_link` | No target links to it: the coverage gap of that rule |
| `outdated pass` | `outdated_pass` | Every target that links to it passed, but not what is written now ([Outdated passes](#outdated-passes)) |
| `out of scope` | `out_of_scope` | A result is missing, and a model rule says the run is not meant to judge the item ([Out of scope of a run](#out-of-scope-of-a-run)) |
| `no link needed` | `no_link_needed` | No target links to it, and the link's own rules [except it](model.md#coverage) |
| `pass` | `pass` | Every target that links to it passed |

The status goes one step: a system requirement that software requirements refine gets no
status from their tests.

### Outdated passes

A test that passed before its requirement was reworded has not shown that what is written now
holds. Where every test passed, but one of those passes is from before a change, the
requirement is an `outdated pass`, which `--strict` does not accept. A failure stays a failure.

**A suspect link.** With `review: true` on the link type, a link whose item changed since the
link was reviewed is [suspect](review-and-history.md#reviewed-links), and a pass over it is outdated:

```text
    outdated pass  SW-1 53f01fb8 sw_req  Warn in time  ← T-1 pass (link suspect)
  …
  outdated: judge T-1 against SW-1 again (`tyr review T-1 --to SW-1`), then run it again if it changed
```

A link with no review recorded is no such mark: it says nothing of a change. The requirement
passes, and the count and the test say that nobody has recorded whether this test tests it:

```text
    pass  SW-2 9c1d2e3f sw_req  Stop in time  ← T-2 pass (no review recorded)
  2 targets: 2 pass; 2 items through verifies: 2 pass (1 of them over a link with no review recorded)
```

So do `tyr report`, `tyr info` and both UIs, there with a way to Review (`unreviewed` at the test
and `pass_unreviewed` beside the counts in JSON). `tyr events --strict` accepts such a pass;
`tyr check --strict` reports both kinds of link. Of a link type without `review: true` nothing is
said, as nobody is asked for a review.

**A change since the run.** With `vcs: git` and a source field of `role: commit`, tyr reads the
items as the run's commit holds them. Where the requirement or the test read otherwise then,
the pass is outdated, also without `review: true`:

```text
    outdated pass  SW-1 53f01fb8 sw_req  Warn in time  ← T-1 pass (SW-1 changed since the run, 1f731a1)
  …
  outdated: run T-1 again on a later commit: SW-1 changed since it passed
```

Compared is what a review compares ([Reviewed links](review-and-history.md#reviewed-links)):
the type, the text and the fields, not line endings, the place of the item, its links or a field with
`suspect: false`. One run that passed with both as they read now is enough, so running the
test again ends it, on a later commit: the run's own holds the old wording.

The test itself still reads `pass`: it did pass. But its row names the requirement, and the count of
the tests says how many of those that pass are outdated, each once however many of its links are:

```text
    pass  T-1 8d0c41aa test  The warning comes within 5 s.  (outdated for SW-1)
  …
  3 targets: 3 pass, 1 of them outdated; 2 items through verifies: 1 outdated pass, 1 pass
```

So do the report and both UIs. In JSON `suspect`, `changed_since` (the commits) and `changed` (the
names) mark it at the item, `outdated_for` at the test, and `pass_outdated` stands beside the counts.

**A link younger than the run.** A test that passed and was linked to a requirement only
afterwards still passes it: neither reads otherwise than in the run. But nobody looked at that
run as a test of this requirement, so tyr says it at the test, beside the count and in a line of
its own:

```text
    pass  SW-2 99fabbe4 sw_req  Stop in time  ← T-1 pass (linked since the run, 1f731a1)
    pass  SW-3 53f01fb8 sw_req  Warn in time  ← T-3 pass (its link was verifies_part at the run, 1f731a1)
  2 targets: 2 pass; 3 items through verifies: 3 pass (2 of them linked since the run)
  linked since the run: SW-2 ← T-1, SW-3 ← T-3 (verifies_part before): read whether the runs tested these items, or run the tests again on a later commit
```

One run that had the link is enough to end it. A moved test or requirement, a new key, and a link
type renamed in the model are no new link, nor is one that was made on a branch before the run's
commit and merged after it (git no longer knows that of a squashed merge, whose link counts as new).
Where some passes also have no review recorded, the count says only that. In JSON: `linked_since`
and `linked_as` at the test, `pass_younger` beside the counts.

**Where tyr cannot know**, a pass counts as always, and the output says so:

- A run on the last commit is compared with nothing. If the project has uncommitted changes, a
  `note:` says that whether the run saw them is not known, and names up to five of the
  requirements and tests of its passes that read otherwise than in the commit, and tests linked
  since: `the project has uncommitted changes, SW-2, T-2 among them; …`. It names none where only
  other files changed, such as code. A file not added to git counts only when tyr reads items in it.
- In a sparse checkout, a `note:` says how many files of the project are left out: items in
  them are not judged. `--head HEAD` judges all of them.
- Without `vcs: git`, or when no source names its commit, a `note:` gives the reason once.
- A commit that is not in the repository, as in a shallow clone, or that cannot be read, is
  said in its `events-other-commit` warning. In CI, fetch the history for such a comparison
  (`fetch-depth: 0`, `GIT_DEPTH: 0`); a run judged on the commit it was made on needs none.
- For a requirement or test of another project than the one whose commit the run names, and for
  one that the run's commit does not hold or not as text (a test added later, a file in a
  submodule or one that Git LFS keeps elsewhere), a `note:` names the project or the items.
- Code is no item: a change of the code under test, or of a test's code below its item, marks
  nothing. The `events-other-commit` warning says that the run was on another commit, and what
  differs: `its items and model are the same, 1 other file differs (src/pump.c)`.

### What a pass doesn't say

A pass means that every test linked to the requirement passed. A report says so above its items.
Two more things the model can tell, when you write them down:

**Tested in part.** Whether the tests test all that a requirement says, tyr can't know. Give a test
of only a part a link type of its own, without `require_incoming` and not in the `outcome`'s
`through`:

```yaml
links:
  - {name: verifies, from: test, to: sw_req, require_incoming: true}
  - {name: verifies_part, from: test, to: sw_req}    # tests some of what it says
```

A requirement with only `verifies_part` links reads `no link` and stands as missing in
`tyr coverage`, whatever those tests gave, and such a test without a result is counted `with no verifies link`; `tyr show` and `tyr trace` show them. Once the tests
together test all of it, make their links `verifies`. A failure of such a test still fails the
run, but not the requirement, whose row says it beside the pass: `pass  SW-MOT-3 … ← T-4 pass; T-9 fail
(verifies_part)` (`beside` in JSON).

**Tested on each variant.** One pass is enough by default, on whichever variant it was. With
[`expect_each`](#a-result-in-each-run) naming the field that says the variant, a requirement
passes only with a result from each, and one that a single variant has is
[out of scope](#out-of-scope-of-a-run) of the runs of the others:

```yaml
event_sources:
  - name: ci-run
    expect_each: [unit]                      # an enum: [mini, storm]
    …
events:
  - name: testrun
    …
    out_of_scope:
      - items: 'type == "sw_req" && only_on == "storm"'
        sources: 'unit != "storm"'
        reason: Only the storm unit has it.
```

A rule that matches the *tests* of one variant excuses more than it seems: the requirement then passes
without a test on the other one, and `tyr events` [says so](#out-of-scope-of-a-run) in a line of its own.

```text
    partly  R-1 5e6f7a8b sw_req  Stop in time  ← T-1 partly (missing in mini)
    pass    R-2 6f7a8b9c sw_req  Warn of a storm  ← T-2 pass
```

### A test deleted since the run

A result whose test is gone is an error (`event-target-missing`). When the source names its commit
(`role: commit`) and that commit still has the test, the message says which it was, and gives the
command that shows it:

```text
run.log:3:1: error[event-target-missing]: no item has the id 29311f90-…: the run's commit 2ab7576c0d1e has it, "Does not warn at the limit itself." (test/test_alarm.c), so it was deleted since (`tyr diff 29311f90 --base 2ab7576c0d1e`)
```

`deleted since` is said only when the version judged was made on that commit; of a run from another
branch the message says that this is not known, and so it does when an item may be in something not
read here: a listed project that is not available, a file that a sparse checkout leaves out. Without a commit, with one that tyr cannot read, on the
last commit, or when the commit lacks the id too, it says `deleted, or mistyped`.

### Results kept in the repository

A run cannot name the commit that its own results are committed in. So a commit that **only adds
the results read here** is no other version: the run counts as one on the last commit, without
`events-other-commit`, and a `note:` names both commits. Several such commits after each other
are fine, one for each machine's file. It holds the other way round too: a run on a commit that
only adds results to the version tagged and judged counts as one on that version. A file that
such a commit added is known by its text, so results kept in a release's tag can also be judged
from a copy of them elsewhere.

Any other change in one of them makes it another version, and the warning stands: one more file
anywhere in the repository, a file you did not give the command or that holds no event, a file of
a type tyr can read items from (`.md`, `.yaml`, `.py`; use `.log`, `.xml` or `.txt`), a result
renamed or removed, a merge, a commit without a file. The warning names the first three files that
differ, such as a report committed beside the results. So commit the results by themselves, on
the commit they were made on, and give the command all of them.

### Judging a version that was released

`--head REV` (a tag or a commit) judges the run by the project as that version has it: its
requirements, tests, links and model, whatever the working tree holds. The run's files are read as
they are now, so results archived with a release give the same answer a year later:

```text
$ tyr events releases/v0.9/* --head v0.9 --strict
judged at v0.9 (2ab7576c0d1e): its requirements, tests and model
Test results (testrun, 53 events)
  …
ok: 53 events in 4 files; 0 errors, 0 warnings; judged at v0.9
```

A requirement added since is not looked at, and one reworded since does not make a pass outdated.
A run on another commit than that version's is still of another version
(`events-other-commit`); without `--head`, that warning ends with the command that judges the run
at its own, if the project had a model with event types there. Where no run at all was made on the version
judged, the last line says so, and else how many of them were not:

```text
ok: 50 events in 7 files; 0 errors, 4 warnings; judged at lift-1.0.1, on which no run was made
ok: 50 events in 7 files; 0 errors, 1 warning; judged at lift-1.0.1, 3 of 7 sources made on another commit
```

They are words only: such a pass counts. `tyr report --events` says the same of the commit it is of.
Where a source names no commit, or one this repository doesn't have, nothing is said of it.

**Another project** is read at the version that stood for it then: the commit of the
same repository or of the submodule, or the [`version`](several-projects.md#which-version-of-it)
your model named then. So each variant of a product is judged with the product at its own
version, from one copy of the product, and the first line names it:
`…; demo/lib at 0427f7fd3b1c (version v2.0)`. One in the same repository is read
where your model placed it then, even if that folder is gone. Where the version is not known, or this copy does
not have it, the project is taken as it is now, and left out if it is gone or the version judged did not have it; a warning
(`external-version-unnamed`) says why. That warning comes only for a project the judgement rests on: never for one that only the
product lists. A submodule recorded at another version than the one your model names is a warning
too (`external-version-differs`). `--strict` then fails, since the same evidence could be judged
otherwise tomorrow.

tyr refuses a version it cannot read whole, with exit status 2: without `vcs: git`, a commit that
is not in the history (in a shallow clone, first `git fetch --depth 1 origin tag v0.9`), a model
that does not load there, a file that Git LFS keeps elsewhere, a submodule without the commit
recorded then. Then check that version out in a directory of its own.
`tyr report --head v0.9 --events …` makes the [baseline report](#in-a-baseline-report) of it.

### Exit status and gates

`tyr events` exits 1 on an error in the events. With `--strict`, a gate for CI, also on a
warning, an outcome or status that is not `pass` (or `out of scope`, `no link needed`), or
no events at all; 0 otherwise. The last line then starts with `ok:`, or, where `--strict`
would fail, with `not all pass:` or, for files without any event, `no events:`. A requirement in a
file that cannot be read would be missing from the result without a trace, so one warning
(`items-not-read`) says how many places `tyr check` could not read, here or in another project the run is
judged by, and `--strict` fails. An error, such as a query it refuses or
a file that is not there, exits 2.

### What a run leaves open, first

**`--summary`** answers what a reader asks first: what does not pass, by which test, in which
run and on which line. The rest is counted, and the last line and the exit status stay the
same, so it suits a gate over thousands of tests and an assistant that pays for each line:

<!-- sample: brake -->

```text
$ tyr events 'test-results/*' --summary
open, and why:
  fail (1):
    SW-BRK-2  Brake light output
      4a31d54d fail  The brake light output follows the actuator command.  (1 of 2 results failed, 1 not concluded)
        linux-x86_64, simulated pedal  fail (failed)  2026-12-15T10:02Z, note light off 30 ms …  test-results/run.log:11
        hil-rig-2  not concluded (skipped)  2026-12-15T11:40Z, note rig without a light output  test-results/hil.xml:5
Test results (testrun, 5 events)
  2 sources: ci-run; 2 to 3 events each, the fewest: test-results/hil.xml:3; 2 of another commit
  3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass
…
not all pass: 5 events in 2 files; 0 errors, 1 warning; --strict fails on it
```

- **The groups**, those that hold nothing left out: files with an error (`cannot be relied on`,
  such as a log cut short), then the items of each status `--strict` does not accept, the worst
  first, then targets that do not pass and are at no item above. Everything that does not pass
  is in one of them.
- **Below a test with a result that failed or is not concluded** stand its results that do not
  pass, once: at its next item it reads `results above`. The results that pass are counted. A
  test whose result is missing or outdated stands on its item's line: `← T-11 partly (missing
  in bench-2 pro)`.
- **A test that also passed in the same run** still fails, and says so: `1 of 7 results
  failed; on bench-1 pro another one passed`. The same run is the same `expect_each` values
  and the same commit; without `expect_each` or a commit tyr can't tell, and gives the count.
  Which came first it doesn't know.
- **A run is named** by its `expect_each` fields ([A result in each run](#a-result-in-each-run)),
  else by the values that tell the runs apart, such as the environment here: of fields with
  `with_results: true`, then integers and booleans. Where these don't, by its file and line.
- **`passed in a file with an error`** is a result that may well be right, in a file that can't
  be relied on. Mend the file first.
- **What the model excuses** follows, a line for each rule or exception that did something, with
  its reason. Rules that put nothing out of scope are counted.
- **The sources are counted**, with those that hold the fewest events, since a run cut short has
  fewer than the others, and files without any event are named.

JSON holds the same fields as without it, with the rows that pass or are excused counted as
`left_out`. For the evidence, use the whole output, or `tyr report --events`.

## The model

Two sections of `tyr-model.yaml` say what events there are. An **event source** is a run:
where the events came from, with fields of its own (the commit, the environment, the
tool). An **event type** says which sources it comes from, which item types it annotates,
its fields and, optionally, how its events judge their targets:

```yaml
field_types:
  - name: verdict
    type: enum
    values: [passed, failed, error, skipped, blocked]

event_sources:
  - name: ci-run
    default_event: testrun          # the type of an event that names none
    # expect_each: [environment]    # optional: a result is expected in each (below)
    fields:
      - {name: commit, type: string, required: true, role: commit}
      - {name: environment, type: string, required: true, with_results: true}
      - {name: date, type: string, with_results: true}   # stands beside each result
      - {name: tool, type: string}                       # only in the file and in JSON

events:
  - name: testrun
    label: Test results             # every heading and message; default: the name
    sources: [ci-run]               # the source types it may come from (default: any)
    targets: [test]                 # item types, as a link's `to` (`project:type` too)
    fields:
      - {name: status, type: verdict, required: true}
      - {name: note, type: string, with_results: true}
    outcome:                        # optional
      field: status
      pass: [passed]
      fail: [failed, error]         # every other value: not concluded
      through: [verifies]           # optional: the links the judgement follows (`project:link` too)
    out_of_scope: [ … ]             # optional: what a run is not meant to judge (below)
```

- `fields` are typed as an item's are (`string`, `enum`, a `field_types` name, …), checked
  the same way; an event or source cannot have a long (`text`), derived or unique field,
  and `type` (and an event's `target`) are its own attributes.
- `role: commit` on a source's field marks the version the events were made on. With
  `vcs: git`, a commit other than the project's last one is a warning
  (`events-other-commit`, once for each commit); seven characters or more of its hash name
  it. With it tyr finds the [passes that are outdated](#outdated-passes). Without version
  control it is only shown. An event type that judges
  another project's items compares it with that project's commit, or that of the version named ([Another project's
  items](#another-projects-items)).
- `with_results: true` on a field of either puts its value beside each result. tyr can't know which
  field says who tested: **don't set it on a field that says who tested**, unless your reports are
  meant to show that beside what failed. It doesn't warn of it.
- `role: commit` and `with_results: true` are the only meanings tyr gives a field.
- Without `outcome`, the events are listed and counted per target (audit records,
  findings). Several event types can share one source type, and a model can hold, say,
  `testrun` (through `verifies`), `review` (on the requirements themselves) and `finding`
  (no outcome) side by side.

`tyr model` lists the event sources and event types.

## A result in each run

One pass is enough by default: a test that passed on one machine passes, also when the other
machine's file is empty, stopped halfway or never came. To need a result from each, name the
fields that make your runs different (here two machines and two variants):

```yaml
field_types:
  - {name: machine, type: enum, values: [build-1, bench-1]}
  - {name: variant, type: enum, values: [basic, pro]}

event_sources:
  - name: ci-run
    default_event: testrun
    expect_each: [machine, variant]       # 4 runs: each machine with each variant
    fields:
      - {name: machine, type: machine, required: true}
      - {name: variant, type: variant, required: true}
```

tyr then shows each run, also one that no file came from (`no source`), and names at each test
the runs it has no result of:

```text
  runs by machine, variant:
    machine  variant             none  pass  in all
    build-1  basic                  -     3       3
    build-1  pro                    -     3       3
    bench-1  basic                  1     2       3
    bench-1  pro      no source     3     -       3
  targets:
    partly  T-3 0d1c7a52 test  Warns in the cold.  (missing in bench-1 basic, bench-1 pro)
```

- **Within a run** everything is as above: one pass is enough, so a rerun after a skip passes.
- **A failure counts wherever it happened**, beside a pass in the same run or another.
- **A test skipped on one machine** is `not concluded`, though it passed on the others.
- **A test without any result** fails `--strict`, also when it has no link of `through`.
- The fields must be of an `enum` type or `bool`: tyr cannot miss a machine that it has never
  heard of. A new machine is a new value. At most 100 runs.
- A source without a value for such a field is of no run: its failures count, its passes do not,
  and a `note:` says so. Make the fields `required` to have it an error.
- Event types that the source type is not listed in are judged as before, and so is every
  model without `expect_each`. With several source types that have it, a result is expected in
  the runs of each.
- In JSON: `runs` of the event type, and `missing_in` at a target.

**One machine's file alone never passes `--strict`**: the results of the others are missing. Judge
all files together in one job after the machines' jobs, and let each machine's own job end with
the exit status of its test runner.

**Not every run needs every test.** `out_of_scope` rules ([below](#out-of-scope-of-a-run)) excuse a
test, or the requirements it verifies, from the runs their `sources` hold for:

```yaml
    out_of_scope:
      - items: 'type == "test" || type == "sw_req"'
        sources: 'machine == "build-1" && variant == "pro"'
        reason: The build machine only has the basic variant.    # a combination that does not exist
      - items: 'type == "sw_req" && edition == "pro"'
        sources: 'variant == "basic"'
        reason: Only the pro edition has it.
```

A test needs a result in a run when neither it nor every item it links to is excused there. A
test that verifies a requirement of the pro edition and one of every edition needs the basic
runs for the second. For a run that no file came from, only the fields `expect_each` names are
known: a rule that reads another one (`lane != "web"`) excuses nothing there. No
result is both needed and warned of as [out of scope](#out-of-scope-of-a-run).

**Judging another project's results.** A project that takes the event source from a product says
itself what it needs, without a change in the product's model:

```yaml
event_sources:
  - name: ci-run
    from: acme/product
    expect_each: [variant]       # in place of the product's own; [] expects none
```

([Definitions from another project](several-projects.md#definitions-from-another-project)). The
design is in [ADR 0055](../adr/0055-runs-a-result-is-expected-in.md).

## Out of scope of a run

A run often covers part of the project by design: one system, one variant, one rig.
Judged alone, it shows every requirement whose tests run elsewhere as `partly` or `none`.
An event type with an `outcome` may list **`out_of_scope` rules**: which items a run is
not meant to judge, in which runs, and why. They are project content, reviewed and
versioned with the model, and every result shows them with their reasons; there is no
command-line argument for them ([ADR 0046](../adr/0046-out-of-scope-of-a-run.md));
`--query` ([Looking at part of a run](#looking-at-part-of-a-run)) only chooses what to show.

```yaml
events:
  - name: testrun
    …
    outcome: {field: status, pass: [passed], fail: [failed, error], through: [verifies]}
    out_of_scope:
      - items: 'type == "test" && "light" in needs'   # a query, as `tyr list --query`
        sources: 'environment == "hil-rig-2"'          # over a source's fields; default: every run
        reason: The rig has no light output.
      - items: 'type == "sw_req" && market == "us"'
        sources: 'variant == "eu"'
        reason: US-only requirements; the EU variant does not have them.
```

- `items` is a query over items, as `tyr list --query` takes it, run over the items of
  every project the event type judges (its targets' and those its `through` links
  reach). A link counts when it is written here or in a project your model lists, so
  `!linked_from("allocates")` doesn't depend on
  [other customers](several-projects.md#other-customers-of-a-product) of a product. A link from an
  obsolete item doesn't count: once an order is obsolete, `!linked_from("allocates")` also puts
  out of scope what only that order allocated, and the run judges less. An item
  without a value for a field that decides the query does not match and
  stays in scope. Here a field of several values that is not set has no value, where
  `tyr list --query` reads an empty list: `!("windows" in runs_on)` puts no test out of
  scope that does not say where it runs. `has` means the same in both. To name those too, ask for them:
  `!has(fields.runs_on) || !("windows" in runs_on)`. Read two such fields with `||`
  (`"rain" in needs || "rain" in doc.needs`): `needs + doc.needs` has no value when one of
  them has none.
- A mistake in `items` never excuses anything unseen:
  - A name that is no field, a value compared (`==`, `!=`, `in`, `<`, `>=`) with an enum field that does
    not have it, or an unknown item type (`type != "tets"`) is refused when the model is read.
  - Where the event type judges another project's items, `tyr check` and `tyr events` report
    it instead, once that project is loaded (`invalid-query`, an error; a warning while a
    project is not available), and the rule excuses nothing.
  - A link type that no project here has (`!linked_from("verifes")`), and a value of a kind the
    field never holds (`key != 3`), and a yes or no used as a list
    (`linked_from("verifies").size() > 0`), are the same error, also for this project's own items. The
    model still opens, so that an old version with the slip can be judged. A link type is a
    warning while a project the model lists is not available.
  - A key that no item has (`key != "SW-5"`, once SW-5 is SW-12) is a warning (`unknown-key`),
    and the rule holds as it is written.
  - A misspelt text of a free text field, a part of a value (`startsWith`) or the type of a link
    in `links` is not found: look at the number of items `tyr events` shows for the rule.
- `sources` is a CEL expression over one source: its fields by name and `type` (the
  source type). A field the source does not have is `null`, so `lane != "web"` holds for
  a source without a lane. A name that is no field of a source type the event type
  accepts is refused when the model is read. A value the field's enum lacks (`rig != "hill"`)
  or that is of another kind, a list compared as one value, and a source type the event type
  does not take (`type != "runn"`) are errors of `tyr check` and `tyr events` (`invalid-query`),
  and the rule excuses nothing. A misspelt value of a free text field, such as a lane, is not
  found.
- In both, `<`, `<=`, `>` and `>=` compare an enum's values by their order in the model's list:
  with `stage: [computer, bench, vehicle]`, `items: 'needs > "bench"'` and
  `sources: 'stage <= "bench"'` excuse what needs the vehicle from the runs before it. A value that
  the list lacks is before or after none, so the rule doesn't hold for it.
- `reason` is required, one line.

**An item is out of scope in a run** when at least one source of a type the event type
accepts was read and, for **every** such source, some rule matches the item and holds
for the source. A source no rule excuses puts it back in scope: judged over the files of
every system, a test meant to run on Linux is expected again. Where the model names the [runs a result is
expected in](#a-result-in-each-run), a rule must excuse the item in every one of them, also in
those that no file came from.

**A rule removes an expectation, never a result.** A target out of scope that has an
event is judged as any other: a failure stands, and a pass counts. A target out of scope
without an event is left out of the status of the items it links to and listed under
them with its rule (`← 4a31d54d out of scope (a)`). An item's status becomes `out of
scope` only where it would have been `partly`, `none`, `no link` or `outdated pass`: when the
item itself is out of scope, or when every target linking to it is out of scope without an
event. An item that a rule matches and that has a result says both: `pass  SYS-MOV-7 … ← T-18
pass; out of scope (a), judged by its result` (`matched_by` in JSON), and the rule counts it (`0 items out of
scope, 1 more has a result and is judged`).

**A result where none was expected is a warning.** A passed or failed event of a target that a
rule with `sources` puts out of scope of the event's own run, or whose every item is out of
scope with one of them by such a rule, counts as above, and `event-out-of-scope` names the
target and the rule, once for each source and rule:

```text
run.log:1:1: warning[event-out-of-scope]: this run has a result of T-2, but rule (a) of
'testrun' puts it out of scope (The rig has no light output); it counts all the same:
check the source's fields, or the rule
```

Either the source says something wrong of the run (the name of another rig), or the rule
excuses too much. `--strict` fails on it. A test that also verifies something in scope
belongs in the run and is not named.

A rule without `sources` gives no warning: it leaves items out for the whole project, such as
the requirements of a product that a project [does not select](product-lines.md), and says
nothing of a run. The product's results can be judged whole. A target that both kinds of
rules excuse is named, by the rule with `sources`.

**A rule that matches tests also excuses the requirements only those tests verify.** In
the first rule above, a requirement whose only tests need the light output is out of
scope on that rig, although no rule names it. That is what a rule about an environment
means. A rule meant for requirements names their type (`type == "sw_req" && …`): it
excuses those requirements and no test, so a test that verifies such a requirement and
another one still leaves the other one without a result.

**A run that no test of a requirement was needed in is named.** A rule can't say whether a test needs
another rig, so that the requirement is rightly passed by it, or was only ever written for one variant.
Where the model names the [runs a result is expected in](#a-result-in-each-run), a requirement passes in
both cases, and a line below the counts says in which run nobody tested it:

```text
  no test in mini: SW-PWR-5 (T-26 is out of scope there by rule (a)); if it holds for mini, it is not verified there by these results
  no test in rig-2: 28 items, SW-1, SW-2, SW-3 and 25 more, as their tests are out of scope there
```

Each event type speaks of its own tests: another type's may cover that run. It is no finding: the status, the counts and `--strict` stay as they are. In JSON it is `untested` of the
event type and `untested_in` of each item, for a gate of your own. What a rule about the
requirement itself excuses is not named: say so where a requirement doesn't hold for a variant, or where a
run doesn't exist (a rule that matches the requirements as well as the tests). In a product line let
each project [judge its own results](product-lines.md#judging-the-products-results) too: there such a
requirement is `out of scope` and no longer `pass`.

`tyr events`, `tyr report --events` and `tyr model` show each rule lettered with its
reason; `events` and the report add the sources it held for and the items it put out of
scope:

```text
  out of scope:
    (a) items `type == "test" && "light" in needs` in runs where `environment == "hil-rig-2"`
        The rig has no light output.
        holds for sources [1]; 1 item out of scope
  …
  through verifies:
    not concluded  SW-BRK-2 53f01fb8 sw_req  Brake light output  ← 4a31d54d not concluded
    out of scope  SYS-BRK-2 90d90628 sys_req  Brake light  ← a40ea637 out of scope (a)
```

Here the light test on the rig wrote a `skipped` event, so it is judged (not concluded)
although the rule names it: a runner that knows a test does not apply writes no event
for it. Coverage is not affected: an item out of scope with no link is still a coverage
gap.

**`out_of_scope` or `except`?** `out_of_scope` says what this run is not meant to judge:
another run, rig or variant does, and the link is still required. An [exception of the link
rule](model.md#coverage) says that the item needs no such link in any run, such as a
requirement verified by a review; `check` and `coverage` read it too. Both excuse only what
is missing: a failing test linked to the item is still a `fail`. Where both apply,
`no link needed` is shown. The exceptions are those of the project the link is of, also for
an event type taken from another project, and where several rules ask for the same link, all
of them must except the item. A [known gap](model.md#a-rule-that-starts-softly) changes nothing
here: the requirement reads `no link`.

## Looking at part of a run

`-q`/`--query` shows the part of a run you ask about, such as the requirements of one
safety level or one option of a product, and every target that links to them (here in
`examples/wiper-platform`):

<!-- sample: wiper-platform -->

```text
$ tyr events test-results/rig-base.log -q '"heated_nozzle" in needs'
filtered: only items matching `"heated_nozzle" in needs` and the targets linking to them
Test results (testrun, 7 events)
  …
  targets:
    pass  fa38fcaf test  The heater switches on below 3 °C.
      [1] pass (passed)  rig bench-1  test-results/rig-base.log:16
  through verifies:
    pass  PRD-WASH-4 8324b3b7 prd_req  Nozzle heater  ← fa38fcaf pass
  matching: 1 target: 1 pass; 1 item through verifies: 1 pass
  not shown: 6 targets: 6 pass; 9 items through verifies: 3 out of scope, 6 pass
  in the whole run: targets: 3 without a result
…
ok: 7 events in 1 file; 0 errors, 0 warnings; filtered, judged as a whole
```

- The query runs over the items the run judges, whichever project they are in: no
  `--project`, and no need to repeat the project's selection. A requirement is listed when
  it matches itself, not when its test does. An event type without an `outcome` follows no
  links: there a target is listed only when it matches itself.
- Two projects may give a field of the same name another shape (one value in one, several in
  the other). When the query fails over one of them, a second line `filtered: …` names it:
  its items were not found because they could not be asked.
- **Nothing is judged differently.** Each status comes from all the targets linking to the
  item, and the exit status, `--strict` too, is the whole run's. `not shown` counts the
  failures outside what you asked for.
- Matching items that are out of scope are counted, not listed. With `--summary`, only what
  matches and does not pass is listed.
- A query that can never match, such as a misspelt level, is refused.
- In JSON, `query` says that the result is filtered, `matching` counts what matches, and
  `counts` and `ok` stay the whole run's.

Use it to find what to fix, or beside the full report in a review. Don't archive it as
evidence on its own: nobody has reviewed its query, and a requirement whose level was never
set is missing without a word. `tyr report --events` takes no query; it holds the whole run,
with a [table per level](#counts-per-value-of-a-field) if you ask for one
([ADR 0050](../adr/0050-looking-at-part-of-a-run.md)).

**A gate for one level** is a rule of the model, with its reason, for the runs meant for it
(here in a model whose requirements have a field `safety` and whose runs name a `purpose`):

```yaml
    out_of_scope:
      - items: 'type == "prd_req" && !("asil_b" in safety)'
        sources: 'purpose == "asil_b"'      # a field of the event source
        reason: This run is judged for ASIL B only.
```

Such a run holds the results of that level's tests only: a result of another level is a
warning (`event-out-of-scope`), which fails the gate.
A failure of another level still fails that gate: a rule excuses a missing result, never a
failed one.

## Counts per value of a field

`--group-by` takes the fields of items; the counts per machine or variant of the runs are the
table of [the runs](#a-result-in-each-run). It answers for every safety level (or component, or `type`) at once, with a table
in place of the lists:

<!-- sample: wiper-platform -->

```text
$ tyr events test-results/rig-base.log --group-by needs
Test results (testrun, 7 events)
  …
  through verifies:
    all items by needs:
      needs          out of scope  pass  in all
      rain                      1     -       1
      heated_nozzle             -     1       1
      no value                  2     6       8
      in all                    3     7      10
  7 targets: 7 pass; 3 without a result; 10 items through verifies: 3 out of scope, 7 pass
…
ok: 7 events in 1 file; 0 errors, 0 warnings
```

- **The rows need not add up to the last one**: an item with two values counts in both, and
  a line below the table says so. The last row counts each item once. Which safety level
  governs such an item is for the project to say; tyr does not take the highest.
- **`no value` counts the items without one.** To rule them out, make the field `required`.
- The rows are in the model's order of an enum's values, written as a query takes them:
  copy one into `-q '"rain" in needs'` to see its items. With both, the table counts what
  the query matches (`the matching items by needs`).
- Several fields, separated by commas, give a row per combination. An event type without
  `through` gives its targets per outcome.
- `tyr report --events FILE --group-by needs` puts the table before the lists of each event
  type, which stay whole: the form to archive and cite.

## In a baseline report

`tyr report --events PATH` adds the events to a baseline report: their verdict with each
type's counts beside the check's and the coverage's, a section per event type headed by
its label (the targets and each item's status), and each file with its SHA-256 in the
manifest, so the archived baseline names the files it judged; the event type's
`out_of_scope` rules head its section, with their reasons:

```sh
tyr report --events 'build/test-results/*.log' --out baseline.md
```

The report's first line counts per event type also the tests without a result, and those of them
without a link of `through`, which no item's status shows: `1 pass, 6 without a result (1 with no
verifies link)`.

Quote a pattern: tyr expands it itself, and `--events` takes one value. Of the files that a
shell makes of an unquoted one, the others would be paths to limit the report to; as they hold
no item, the report is refused (exit status 2) with the command that reads them all.
`--events` can be repeated, and a directory or files of requirements after it limit the
report as always, a document without items among them too.

The last line starts with the worst of the check's verdict and the run's, in this order:
`failed`, `no events`, `not all pass`, `ok`. Then it names both:

```text
not all pass: check ok (0 errors, 0 warnings); events not all pass (0 errors, 0 warnings)
```

With `--strict` a run that does not pass reads `failed`, as `tyr events --strict` exits. The
report itself exits 0: `tyr events --strict` is the gate.

## Another project's items

**A run of another project**, such as the results a supplier sends with a library, is judged by
that project's model: `tyr events run.log --project demo/lib`. Without `--project` its tests are
targets of a wrong type here, and tyr says whose they are, with the command.

A project that uses a product can judge its runs on the product's tests and requirements.
[Product lines](product-lines.md) shows it on an example.

**The links.** The event type's `through` may name a link type of an external project as
`project:link` when a target type is of that project (`targets: [tyr/wiper-platform:test]`,
`through: [tyr/wiper-platform:verifies]`): tyr follows that project's links of that type,
and lists the items none reaches by that project's link rules, so the opened model needs no
link rule of its own for them. A link type that project lacks is an `unknown-link-type`
error in `tyr check`. A plain name is a link type of this model.

**The commit.** When every target type of the event types that accept the source is of one
external project (a product's tests, judged in a project that uses it), the commit is
compared with that project's commit: that of the [`version`](several-projects.md#which-version-of-it)
your model names of it, else the last commit of the copy here. The warning names it. So with
`version: v1.0`:

- A run on v1.0 counts, also when the copy here has had later commits that changed no item.
- A run on a later commit is of another version (`events-other-commit`), also when only code
  differs: run the tests on v1.0, or name the version they were made on. The warning says whether
  items or the model differ, and how many other files, without their names: a file name of the
  other project may tell who else uses it.
- When the items of the copy are not those of v1.0, or tyr can't tell, they are what is judged, and
  the copy's own commit counts. `external-version-differs` says so, as in `tyr check`, and
  `--strict` fails. `tyr events … --head HEAD` judges by v1.0 from the same copy.

Whether an item changed since the run is known for the items of that project only.

**Tests in a project that uses this one.** When only a test in [a project that uses this
one](several-projects.md#coverage-in-the-project-that-others-use) links to the item, its
status is `none`, with that test named: this run has no result of it. Beside this
project's own tests it is not listed.

**A project's part of a product.** `selected("TYPE")` reads a selection of the opened
project (see [Selections](items.md#selections)):
`items: 'type == "prd_req" && !selected("platform_scope")'` puts every product requirement
the project does not select out of scope. When the selection's written rows are not what its
queries find now, `tyr events` warns `stale-selection` and judges by what it selects now
([Product lines](product-lines.md)). While a query of the selection can't be answered, the
rule excuses nothing: every requirement counts, and the run fails with the reason at the
query (`invalid-query`), also without `--strict`.

## Problems in the events

Each is reported as `check` reports, with the file and line (codes in
[diagnostics.md](../diagnostics.md)):

| Code | When |
|---|---|
| `event-no-source` | An event before any source |
| `event-unknown-source` | A source's type is not under `event_sources` |
| `event-unknown-type` | An event's type is not under `events` |
| `event-no-type` | An event names no type and its source type has no `default_event` |
| `event-wrong-source` | The event type does not list the source's type |
| `event-source-nested` | A source inside a wrapping source |
| `event-source-unclosed` | A wrapping source without its closing tag |
| `event-target-missing` | The target is no item's full id. When the run's commit has it, the message names it ([A test deleted since the run](#a-test-deleted-since-the-run)) |
| `event-target-type` | The target's type is not in the event type's `targets` |
| `event-target-obsolete` | The target is obsolete (a warning; it judges no item) |
| `event-out-of-scope` | A run has a result that a rule with `sources` puts out of scope of it; it counts (a warning; [Out of scope of a run](#out-of-scope-of-a-run)) |
| `events-other-commit` | The source's commit is not the project's last one, or with `--head` not the one judged, or not that of the version named of [another project](#another-projects-items): once for each commit, at the first source that names it (a warning). Not where only [results](#results-kept-in-the-repository) were committed between the two |
| `external-unavailable` | A project that holds targets, or items that the `through` links of the event type go into, is not there, or its model does not load: its items are in no list, tested or not (a warning; no other listed project that is missing is named) |
| `duplicate-id` | Two items that the run judges have one id: a result may be of either, so no pass counts for it, a failure stands, and the later one is in no list (a warning for items of another project). `tyr check` says how to part them |
| `external-version-differs` | The copy of another project that the run is judged by is not the `version` the model names, or tyr can't tell (a warning; [Another project's items](#another-projects-items)) |
| `external-version-unnamed` | With `--head`: another project that the run is judged by is taken as it is now, since its version then is not known (a warning; [Judging a version](#judging-a-version-that-was-released)) |
| `invalid-query` | An `out_of_scope` rule's `items` names something another project's items do not have, or its `items` or `sources` takes too many steps ([queries](commands.md#queries)), or a query of a selection that a rule reads can't be answered, or its item isn't read, told at that place; the rule excuses nothing |
| `malformed-tag` | A tag that is cut short or badly quoted, or an XML comment never closed; no event of its file passes |
| `unknown-tag` | A tag that was meant to be an event or a source: its name is misspelt, or its `<` is written `&#60;` or `\u003c` (write `&lt;` or `<`); told once for each name, and no event of its file passes |
| `not-utf8` | The file is not UTF-8, or holds a NUL byte as UTF-16 does: none of its events is read |
| `unknown-key`, `dangling-ref` | A selection a rule reads names a key or a file that no item of its project has or is in (a warning), or refers to an item that is not there (an error): the run is judged by what the selection finds |
| `no-selection` | A rule reads `selected("TYPE")` and no item of that type is in force, so the rule may leave everything out (a warning) |
| `stale-selection` | A selection a rule reads with `selected("TYPE")` is not written as its queries find it now: the items added and removed are named, also those that no project has any more (a warning; [Product lines](product-lines.md#when-the-product-changes)) |

Fields of sources and events give `unknown-field`, `invalid-field-value` and
`missing-field`, as items do.

`tyr info --events PATH` counts the same run in one line, beside how many requirements are decided
and linked ([`tyr info`](commands.md#tyr-info)).

## In the terminal UI

```sh
tyr events 'build/logs/*.log' --tui          # start on the results
tyr tui --events 'build/logs/*.log'          # z e in Check (4) shows them
```

Or name them in the running UI: `z f` in Check asks for them in one line, patterns and quotes as in a
shell.

Results is a view of [Check](terminal-ui.md#check): what the run leaves open, the worst first, and
why, down to the failing test, its run and the line in the log. Beside or below it is the item of
the selected row. `e` opens the log at the line, `Enter` goes to the item's links. Further down
are the problems in the events, the notes, the files read and what is not open, so every
requirement and test judged is there with its verdict.

- The words, the counts and the order are those of `tyr events --strict`. The view says when the
  run was judged and by what, and **it is not the evidence**: the command that gives that stands
  above the rows. Where all is well it says `nothing open`.
- While files are named, they are looked at every 2 s and judged again when they change,
  come or go, and so they are when the project changes. Until then what is shown says `may be out of date` and why;
  so it does while the project cannot be read, such as with an error in the model. A run
  still being written is judged once its files stay as they are for 2 s, at the latest after 15 s.
- When no file matches any more, the view says that and shows nothing else, never the last results.
- **Beside the item you read**, below its problems, the item pane says what the run says of it, in every
  perspective but Review: a requirement's status, its tests with their outcome and each result with its
  line in the log; for a test its own results and the requirements it counts for, with their status,
  since a test can pass while its requirement is only partly tested. In a pane too small for all of it
  the last line says how many rows are left out.
- The files are named for this start only, on the command line or with `z f`, which begins with those
  shown and says in the line why files are refused; those shown before then stay. An empty line shows
  those of the start again. No count and no mark on an item changes with them, and neither does the
  check. The whole run is judged, also with `tyr tui PATH…`.
- `--head REV` with `tyr events … --tui` judges [at a version](#judging-a-version-that-was-released); the
  items beside the rows are those of now, and one that is gone since is said to be so. Where the text
  of the item read was another at that version, its pane says that the verdict is for that one, with the
  `tyr diff` that shows what changed.

## In the web UI

```sh
tyr webui --events 'build/logs/*.log'
```

[Results](web-ui.md#results-of-a-test-run) in Check shows the same rows in the browser, by the same
rules: they are followed as their files change and are not the evidence. `--head REV` beside `--events`,
or **At version** there, judges them [at a version](#judging-a-version-that-was-released).
