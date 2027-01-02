# Validating tyr for a safety-related project

This document is for a team that relies on tyr's reports in a project developed under a
functional-safety standard, and that has to show why it trusts the tool. It says which uses
of tyr can be classified, what tyr provides to validate those uses in the team's own
environment, how to run it, and what is left to the team. How tyr itself is developed is in
[development-process.md](development-process.md); its known malfunctions and limits are in
[known-issues.md](known-issues.md); what changed in each version is in
[CHANGELOG.md](../CHANGELOG.md). How to set up a project around tyr is in
[Using tyr in a safety- or security-relevant project](compliance-guide.md).

The wording follows ISO 26262-8:2018 clause 11 (confidence in the use of software tools):
a team classifies each use of a tool by its tool impact and the detection of its errors into
a tool confidence level (TCL), and qualifies a tool used at TCL2 or TCL3 by one or more
methods, among them the evaluation of the tool development process and the validation of the
software tool. tyr offers material for both; it was not developed to ISO 26262 and makes no
claim of compliance. Check the text of the standard, and of any other standard you work to,
before citing it: this document does not replace it.

## The uses of tyr

| Use | What a team relies on | Commands | Marked |
|---|---|---|---|
| U1 writes | items, links and fields written as asked | every command that writes (`create`, `set`, `link`, `move`, `delete`, `review`, `edit`, `check --fix`, …), the UIs | no |
| U2 structure and fields | every item read, its type, fields and links checked against the model | `check` | yes |
| U3 coverage | every item that lacks a link it needs is found | `coverage`, `check`'s missing-link diagnostics | yes |
| U4 suspect links | a reviewed link whose target changed reported as suspect | `check`, `review --list` | yes |
| U5 reports | the JSON reports, complete and the same for the same files | `check`, `coverage`, `info`, `review --list`, `report` | yes |
| U6 reading | navigation, the terminal UI, the web UI, MCP | `show`, `trace`, `tui` (also of a test run: `events --tui`), `webui` (also of a test run: `--events`), `mcp` | no |
| U7 outcomes from events | each target's outcome and each item's status from a run's events: no pass where an event failed, was not concluded or is missing | `events`, `report --events`, `info --events` | yes |

U5 is the JSON. The Markdown and the HTML page of `tyr report` are written from the same result, and no
case or self-test reads them: archive the JSON as the evidence, and hand on the page. The same holds for
the self-test's own report.

U3 in detail:

- The items a model rule excepts are counted apart, with its reason.
- A gap the project lists as known (`tyr-known-gaps.yaml`) passes the gate, stays in the total
  and is told with its reason. Gate a release with `tyr known-gaps --strict`, and review each
  change of the file.
- A link written in another project counts only when that project is listed and loaded, and
  the link type and the item type are this model's own.
- A project that only another one lists, such as another customer of a product, changes no
  result and is named in none
  ([other customers](guide/several-projects.md#other-customers-of-a-product)).
- A project's copy at hand is what is judged. Name the `version` of it in the model, and gate with
  `--require-externals`, to be told when the copy is another one
  ([which version of it](guide/several-projects.md#which-version-of-it)).
- While such a project is not available, an item without a link here is missing it.

U7 in detail:

- A missing result is excused only by a model rule that puts the item out of scope, and it
  is shown with the rule's reason (such as what a project's selection of a product leaves
  out).
- A missing link is excused only by an exception of the link's own rule, and it is shown
  with its reason.
- Where the model names what makes runs different (`expect_each`), a pass needs a result in each
  run, also in one that no file came from. Without it one pass is enough (KI-13).
- Results committed after the run they are of are judged as of the last commit only when
  nothing else was committed since.
- Results of another project count for the version of it that the model names only when they
  were made on that version's commit.
- Filtered output (`--query`) never passes for the whole run.
- Every problem in the events is reported.

U1 is not marked: what tyr writes is a change to text files that the team's change review
reads as a diff, so an error is detected where it is made. U6 produces no work product that
a safety argument relies on. Evidence comes from the command line in CI, never from a
long-running front end; the terminal UI and the web UI are left out for that reason too.

Each software requirement that a marked use relies on names it in its field `uses`
(`reqs/sw/*.md`), for example:

```sh
tyr list -t sw-req -f uses=U3        # the requirements of U3
tyr trace SW-CHECK-3 --down          # the tests and cases that verify one
```

`validation/index.json` lists the same: each use with its requirements, each requirement with
its cases, and the known issues, each requirement, case and known issue by its key (a case
by its name), id, title and hash, the hash `tyr list --select hash` gives; only the known
issues keep their texts. It is written from the items by
`TYR_BLESS=1 cargo test -p tyr-core -p tyr --lib cases`, and a test fails when it is stale
or when a classified requirement has no case.

To check the index against the items, in the release's validation bundle or a clone at its
tag, with that release's tyr (it prints nothing when they match):

```sh
export LC_ALL=C
comm -13 \
  <(tyr list -t sw-req -t case -t known-issue --select key,case,hash --format json \
      | jq -r '.rows[] | "\(.[0] // .[1]) \(.[2])"' | sort) \
  <(jq -r '(.requirements[], .known_issues[] | "\(.key) \(.hash)"),
           (.cases[] | "\(.case) \(.hash)")' validation/index.json | sort)
```

Deliberately not classified, with the reason:

- `impact`, `diff`, `log` (SW-VCS-* but -22 and -23, SW-MODEL-23 and -26): they read the
  version history and serve the change review as an independent way to see what changed; an
  error there lowers the review's detection, it does not hide an error on its own. Their
  cases would need git histories built at run time.
- Writes (SW-EDIT-*, SW-CREATE-*): U1, detected by the reviewed diff.
- How items are written: ids assigned, tag style and long tags, template placeholders, link
  text (SW-CHECK-2, -4, -8, -14, -17): `check --fix` rewrites, or text for people, not
  whether the items and links are right. The cases pin their diagnostics all the same.
- What a report says in short, or first (`--summary`: SW-CHECK-10, SW-EVT-8, -18): its counts
  and its exit status are those of the full report, which is classified.
- Where a definition taken from another project comes from (SW-MODEL-24, -30): `tyr model`
  and a refusal say it for people; that the definitions taken are the right ones is
  SW-MODEL-20 to -22 and -27 to -29 (U2, U3, U7).
- The setting that asks for broken links (SW-MODEL-34): what is then found is SW-CHECK-42
  (U2).
- The terminal UI, the web UI and MCP (SW-TUI-*, SW-WEB-*, SW-MCP-*): U6.

## What tyr provides

| Part | Where | What it is |
|---|---|---|
| Classified requirements | `reqs/sw/*.md`, field `uses` | the behaviour each use relies on, in plain words |
| Cases | `validation/cases/` | one small project per decision: a fault beside a near miss, and the reports expected of it (`expected.json`, compared whole) |
| Case descriptions | `validation/cases.md` | one `case` item per case: its fault, near miss, expected report and the malfunction it would reveal, linked to the requirements it verifies |
| Index | `validation/index.json` | uses → requirements → cases by key and hash, and the known issues |
| Control | `validation/control/` | a case whose expected report is wrong in one line on purpose |
| Self-test | `tyr self-test` | the binary run on every case it carries, in your environment |
| Stamp and report | `--stamp`, `tyr report` | reports that name the tyr, model and commit that made them |
| Known issues | [known-issues.md](known-issues.md) | malfunctions and limits per use, with the versions they affect; from the first release on also those fixed since, with the version that fixed them |
| Changelog | [CHANGELOG.md](../CHANGELOG.md) | per version, what changed in each classified use first |
| Process | [development-process.md](development-process.md) | how tyr is developed and checked, with what is missing |

### The cases

Each case is a project of its own (`tyr-model.yaml` and a few files) holding one fault, and
usually a near miss beside it that must not be reported. Its `expected.json` holds the
arguments (`args`, written by hand), the diagnostic codes its check must give (`codes`, by
hand) and the whole JSON of `check`, `coverage`, `info` and the baseline `report`, of
`review --list` where its model reviews links, and of `events` where it names a run's files
(`--events PATH`, also given to `report` and `info`; `--query QUERY`, to `events` alone;
`--group-by FIELD` and `--head REV`, to both; `--field FIELD`, to `report` alone). The reports are compared whole (but for the
time and place of the run, tyr's own version and build, and `info`'s coverage, which
`coverage` gives in full): a diagnostic added, lost, moved or reworded, a count changed, a
field of the JSON renamed, each fails the case. A changed expected report is a changed
decision: it is reviewed as a diff, and named in the changelog (below).

Some cases cannot be kept in git and are built when they run: 1,000 files in a tree 40
directories deep, symbolic links (not on Windows), paths that cannot be read (not on
Windows, not as root), a review of a text that changed after it was read, a group of links
confirmed after one of its targets changed, a change that git was told not to look at,
merges that did not keep a change and a report of two versions made again after later changes (these
need git), and the git history of the change cases (`report-change-*`: the base
committed in a new git repository, the head laid over it, then `report --base HEAD` and
`--since HEAD`; `events-change-*`: the head committed too, then `events` and `report` on a
run that names the base's commit, some with `--head` at it; `review-*`: the head laid over
the base, then `review --list`). Each is a `case` item named `run-time/NAME` or by its
directory. A case a system cannot build (without git, the change cases and those above) is
listed as not run, with the reason, never as passed.

Every classified requirement has at least one committed case. A case that cannot run on a
system (symbolic links on Windows, unreadable paths as root) leaves no requirement without
one, but the change cases do where git cannot be run. Without git none is tested of
SW-CHECK-57, SW-CLI-26, SW-CLI-27, SW-CLI-29, SW-EVT-17, SW-EVT-19, SW-EVT-22, SW-EVT-26, SW-REP-3,
SW-REP-4, SW-REP-5, SW-REP-6, SW-REP-9, SW-REP-11, SW-REP-12, SW-REP-14, SW-REP-15, SW-REP-16,
SW-REP-18, SW-REP-19, SW-REP-20, SW-VCS-22 and SW-VCS-23. The self-test still passes then, since tyr
needs no git, and says so first and last: "passed, but … requirements not tested", with the reason
and their keys. Run it where git is, if you use what they are about.

## Running the self-test

`tyr self-test` needs nothing but the binary (and git for the change cases): no project and
no source. Run it with the binary you install, in the environment you use it in: your CI
image, your workstation. It works in a directory of its own, outside any project.

```sh
tyr self-test --out reports
# reports/tyr-self-test-VERSION-TARGET.md and .json;
# exit status 0 when it passed, 1 when it did not

tyr self-test --out self-test.html   # one page for a reader without tyr
```

It runs every case it carries through the binary it is, as separate processes: `check`,
`coverage`, `info` and `report`, `review --list` where the case reviews links, and `events`
where it names a run's files, each with `--format json`. A case's `--strict` goes to the
gates `check`, `coverage`, `review --list` and `events`, and to `report` for its verdict.
tyr's and git's environment variables are cleared, and the run has a configuration, runtime
and state directory of its own, so that your settings cannot change a report. It compares
each report (whole, as above) and exit status with the expected ones, runs every case twice
and requires the same reports both times, and fixes a copy of each case whose findings
`check --fix` fixes, which must change nothing else. A case fails by what either of its two
runs finds wrong, and also when a check before or after the fix, or a fix, gives an error
instead of a result. Before all of that, the control case
must be found to differ in its one wrong line and nothing else, or the run proves nothing
and fails.

The report names tyr's version and build commit, the target, the binary and its SHA-256,
the system, the date, the SHA-256 of the cases and of the index, the control's difference,
each classified use (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports,
U7 outcomes from events) with its requirements, their cases and a verdict, the known issues
of the version as known when it was built ([known-issues.md](known-issues.md) holds the
current list), and every case with its title, the requirements it verifies and its verdict;
the cases' descriptions are their items in `validation/cases.md`. Where no case of a
requirement could run, the report starts with how many and which those are, and why, and the
output ends with it (`not_tested` in the JSON; `partly_tested` names those of which only some
cases ran). The verdict says nothing of them.
Its `results_sha256` is taken over the results only (no date, duration, path or system): two
runs of one binary where the same cases run give the same value, so you can compare one value
with the one published for the release (below) instead of reading the report. A case not
run is part of the results, so the value matches the release's only where the same cases
run: run the self-test as an ordinary user, as the release's results were made. As root,
permissions deny nothing, so the case of paths it cannot read is not run (the report says
why) and the value differs.

`--events FILE` also writes the results as events ([events](guide/events.md)): a
`self-test` source naming the version, the build commit, the target, the binary's SHA-256,
the system and the date, then a `test-result` event per case of tyr's (`passed`, `failed`,
or `skipped` with the reason it was not run; none for the control and your own cases),
whatever the verdict. In the unpacked validation bundle, which holds tyr's model,
`tyr events FILE` then gives each requirement's status from the run; requirements that only
tyr's unit tests verify show `no link` there, as the bundle has no source code.

```sh
tyr self-test --out reports --events reports/self-test-events.log
tyr -C tyr-validation-VERSION events reports/self-test-events.log
```

Archive the report with the baseline it supports, and run it again whenever tyr, the system
image or the way you call tyr changes.

### Your own cases

tyr's cases pin tyr's decisions on small models. Your model and the way your pipeline calls
tyr are yours to validate: write cases of the same shape for them and run them with the
same runner.

```sh
tyr self-test --cases acceptance --bless   # write the expected reports of new cases
tyr self-test --cases acceptance --out reports
```

Each directory of `acceptance` is a case: your model, a few files with the faults you care
about, and an `expected.json` with at least `args` (`{"args": ["--strict"]}`), written by
hand:

- `--strict`, for every gate and for `report`;
- `--unscanned` and `--require-externals`, for `check`;
- `--type T` and `--rule R`, for `coverage`;
- `--events PATH`, for `events`, `info` and `report`; `--query QUERY`, for `events`;
  `--group-by FIELD` and `--head REV`, for `events` and `report`; `--field FIELD`, for `report`;
- paths.

An `args` entry no command of the case takes fails the case. It may name `codes`, the
diagnostic codes its `check` or `events` must give. `--bless` writes the reports of a case
that has none, from the run, and never changes one that has them; that run does not pass.
When a command gives only an error, such as for a mistyped path in `args`, it writes
nothing and the case fails with that error; if the case is about the error, add
`"expects": "error"` to its `expected.json`. The verdict names the cases that expect one.
Read what it wrote before committing it: it is what the case will hold tyr to; then run
without `--bless`. Your cases are reported apart, as team cases, and one that fails fails
the run.

## Evidence of a baseline and of a change

`--stamp` on `check`, `coverage`, `info` and `review --list` adds which tyr (version and
build commit), which model (its file and SHA-256) and which commit (and whether the files
differ from it) made a report, for the project and each external project. `tyr report` gives
the evidence of a baseline in one report: its manifest (the same stamp), a verdict per gate,
every item with its content hash, a trace matrix per coverage rule both ways with the gaps
first, every open finding, and with `--since REV` what changed since an earlier baseline.
With `--base REV` it gives what a change does instead: the changed items as word diffs, the
items affected, links made suspect, findings and coverage gaps introduced and closed, reviews
done, and the model's changes with the rules made weaker, for the tool owner. Both are U5;
their cases are among those the self-test runs. See
[Reports that name their source](guide/review-and-history.md#reports-that-name-their-source)
and the `tyr report` row of [Commands](guide/commands.md).

## Releases

Releases are prepared but none is published yet: until the first, use a development build or
build from source, and run `tyr self-test` on it like on any other. A release is made from a
signed tag `vX.Y.Z` on the main branch, after CI passed on its commit, by
`.github/workflows/release.yml`, which:

1. refuses the release unless the tag equals the version in `Cargo.toml`, `CHANGELOG.md` has
   one section for it that starts with "Classified uses", has no heading twice and is no longer than a release's text
   may be, and every case whose expected report changed since the previous release is named in that section (`cargo xtask
   release-check`);
2. runs every test of every crate without the optional front ends (CI runs the program's,
   which alone has them; before a merge those that end the same are not run twice); a failure
   stops the release;
3. builds the binaries for Linux (static, x86_64 and aarch64), Windows (x86_64) and macOS
   (universal), with the commit built into `tyr --version`; those for Linux hold C code, the
   allocator mimalloc, compiled in the same step ([ADR
   0072](adr/0072-the-linux-program-brings-its-allocator.md));
4. runs `tyr self-test` on each target on a system of that kind (both slices of the macOS
   binary), writing its events too; a failure stops the release;
5. takes the results of tyr's own tests that CI kept for the commit (the default lane on
   Linux, macOS and Windows, the others on Linux;
   [ADR 0045](adr/0045-own-tests-as-events.md)) with the self-tests' events, and stops unless
   `tyr events --strict` passes on them. CI keeps them 90 days: a tag pushed later needs CI
   run on its commit again;
6. publishes the archives, `SHA256SUMS`, the self-test reports and events of every target,
   `tyr-test-events-VERSION.tar.gz` (the events judged), `tyr-evidence-VERSION.md` and
   `.json` (`tyr report --events` on them: each requirement's status from the tests and
   cases that verify it), `RESULTS` (each target's `results_sha256`),
   `tyr-validation-VERSION.tar.gz` (the cases, their descriptions and index, `reqs/`,
   `tyr-model.yaml`, `.tyrignore`, this document, the process, the known issues, the
   changelog and the licence; the documents' links to other files, such as the guide, lead
   nowhere in it: the release's archives hold the guide), `known-issues.json` (the known
   issues as the index lists them) and a build provenance attestation; the release notes are
   the changelog's section.

To check a download: `sha256sum -c SHA256SUMS --ignore-missing`; `gh attestation verify FILE
--repo christensson/tyr` for its provenance; in a clone of the repository,
`git -c gpg.ssh.allowedSignersFile=.github/allowed_signers verify-tag vX.Y.Z` for the
tag. Then run `tyr self-test` and compare its
`results_sha256` with the target's line in `RESULTS`. The binaries are not code-signed
(no Apple notarization, no Windows Authenticode): see
[Development builds](../README.md#development-builds) in README for opening them on macOS
and Windows.

### What a version promises

Before 1.0, a minor version (0.3 → 0.4) may change behaviour; a patch version fixes without
changing a decision a case pins, except to fix a known issue. Within a minor version the file
format is kept (items written by one patch version are read the same by the next), the
fingerprint's version is kept, and JSON reports only gain fields. Every case whose expected
report changed is named in the changelog's "Classified uses", with the reason: read that
section before you move to a new version, and rerun your own cases.

## What remains the team's

- **Classifying the uses:** which of U1–U7 you use, with what impact and detection, and so
  which tool confidence level and which qualification methods apply. This document does not
  decide that for you.
- **Running the self-test** with the binary and in the environment you use, and archiving the
  report with each baseline; comparing its digest with the release's.
- **Your model and your use of it:** model-specific cases (`--cases`), the review of model
  changes (the model decides what `check` and `coverage` report; `tyr report --base` names
  the rules made weaker), and the arguments your pipeline passes (`--strict`, `--unscanned`).
- **Watching the known issues:** the report lists those known when the binary was built;
  issues found later are added to [known-issues.md](known-issues.md) on the main branch.
  Read it, and each new version's "Classified uses", before relying on a version.
- **Reporting problems** you find in the [issue tracker](https://github.com/christensson/tyr/issues),
  saying which use it affects. There is no promised response time (see the process).
- **What the self-test does not show:** the uses not classified (U1, U6), the commands not
  classified (above), the behaviour on models or inputs unlike any case, and tyr's tests
  other than the cases, which run in tyr's CI (their results are kept for 90
  days there, and published with a release).
