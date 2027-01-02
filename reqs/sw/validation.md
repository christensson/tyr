# Software requirements: validation of tyr

What a team that qualifies tyr for a safety-related project needs from it: the requirements of the uses it classifies, cases to run, a report, the known issues and the changes per use (STK-47).

```xml tyr
<tyr-item id="3aaae988-b5a0-43bb-b779-30f5769cf289" type="sw-req" status="implemented">
```

### Requirements of the classified uses

Each software requirement that a team's classified use relies on shall name the use in its field `uses`: U2 structure and fields (`check`), U3 coverage (`coverage` and the missing-link diagnostics), U4 suspect links (`check` and `review --list`), U5 reports (the JSON of `check`, `coverage`, `info`, `review --list` and `report`), U7 outcomes from events (`events`, and `--events` of `report` and `info`); the model shall show the values in those words. Writing items (U1) and reading them in the terminal UI, the web UI and over MCP (U6) shall not be marked. Each such requirement shall be verified by at least one case of `validation/cases`, each case an item of type `case` in `validation/cases.md` that names its fault, its near miss, its expected report and the malfunction it reveals, one item for each case directory; `validation/index.json` shall list each use with its requirements and their cases, as the items say, naming each requirement, case and known issue by its key (a case by its name), id, title and hash (the hash `tyr list --select hash` gives), not by its text but for the known issues', and with no `<` written as such, so that no tag is read in it.

```xml tyr
<tyr-field name="key">SW-VAL-1</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2e2285ef-2b00-4062-bbc8-534952059b86" type="sw-req" status="implemented">
```

### Self-test of the installed binary

`tyr self-test` shall run every case of `validation/cases` that it carries with the binary it is, as separate processes (`check`, `coverage`, `info`, `review --list` and `report` where the case expects them, and `events` where it names a run's files, with `--format json` and the case's arguments, `--strict` to `check`, `coverage`, `review --list` and `events` alike, and to `report` for its verdict) with tyr's and git's environment variables cleared and a configuration, runtime and state directory of its own, and compare each JSON report whole, but for what differs per run or build (`timing` and `project` of `info`, tyr's version and build in the report's manifest, the case's directory, and in a change case the commits and the dates of reviews) and `info`'s `coverage`, which `coverage` gives in full, and each exit status with the expected ones; it shall run each case twice and require the same reports, and for a case whose check gives codes that `check --fix` fixes, require on a copy that the fix takes those away but for a finding that says what the user is to do first, changes nothing else and leaves nothing for a second fix, and that the check before and after it, the fix and the second fix each give the result of a check and the exit status that fits it. What either run finds wrong shall fail the case, named as the second run's where only that one found it. It shall fail unless a control case, whose expected report is wrong in one line, is found to differ in that line and nothing else. Of the cases it builds at run time (a tree of 1,000 files 40 directories deep, symbolic links, paths it cannot read, a review of a text that changed after it was read, a group of links one of whose targets changed, a change that git was told not to look at), one the system cannot build (symbolic links and unreadable paths on Windows, unreadable paths as root) shall be listed as not run with the reason, never as passed, the reason for root saying to run it as an ordinary user, as the release's results were made; so shall the last two of these and a change case (`report-change-*`, its base committed in a new git repository and the head laid over it, reported with `report --base HEAD` and `--since HEAD`; `events-change-*`, the head committed too, reported with `events` and `report --events` on a run that names the base's commit; `review-*`, the head laid over the base, reported with `review --list`) where git cannot be run, and a case or requirement not run shall not fail the verdict. A git that is not installed, or whose `git --version` fails, is such a reason; a later command of git that fails shall fail its case. It shall need no project, refuse a work directory inside a git work tree, a project or below a `tyr-projects.yml`, and exit 1 unless it passed.

```xml tyr
<tyr-field name="key">SW-VAL-2</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5823107c-48c2-4a00-a398-883acb6ff23e" type="sw-req" status="implemented">
```

### Self-test report

`tyr self-test` shall report in Markdown, or in JSON with `--format json`, tyr's version and build commit, the target it was built for, the binary's path and SHA-256, the system, the date (UTC) and duration, the SHA-256 of the cases and of their index, what the control case was found to differ in, each classified use with its requirements, their cases and a verdict, every case with its title, the requirements it verifies, its verdict and the differences of a failed one, and a verdict, the Markdown naming `validation/cases.md` for the cases' descriptions. Where no case of a requirement ran, how many requirements were not tested, why and which shall stand at the top of the Markdown and in the last lines of the text output, whatever the verdict, counted from the run, and in the JSON (`not_tested`); a team's cases that were not run shall be counted there too, and requirements of which only some cases were not run be told apart from those (`partly_tested`). With `--format html`, and `--out` with a file that ends in `.html` or `.htm`, it shall be one page as `tyr report` has it (SW-REP-21, SW-REP-22): the words of the Markdown in the same order, each case and requirement with the word of its verdict, a failed one never as passed and one not run never left out, and the exit status the same. With `--out DIR` it shall write Markdown and JSON as `tyr-self-test-VERSION-TARGET.md` and `.json` and print the report's head. A digest of the results, which leave out the date, duration, paths and system, shall be the same on every run of one binary where the same cases run.

```xml tyr
<tyr-field name="key">SW-VAL-3</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
<tyr-link type="refines" target="3b53b28a-b3f1-4e4f-89eb-08e7dacc4100"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5a329f26-be7f-4500-bfe6-656ca9917729" type="sw-req" status="implemented">
```

### Known issues per version

The known issues of tyr shall be items of type `known-issue` in `docs/known-issues.md`, each with a key (`KI-n`), its kind (`malfunction` or `limit`), the classified uses it affects, the first version it affects (`found_in`), the version that fixed it (`fixed_in`, absent while it is open), optionally its issue in the tracker, and links (`affects`) to the requirements whose behaviour it is about. An issue that a released version has shall stay listed after it is fixed; one found and fixed before any release had it shall not be listed; no key shall be used twice. Of each issue its text shall say the symptom, how to notice it and the workaround. `validation/index.json` shall list them, and `docs/compliance-guide.md` shall say of each that is open, and of no other, how the setup it describes answers it. `tyr self-test` shall report, from the list it carries, those that affect its version (`found_in` at or below it and `fixed_in`, if any, above it, compared as dotted numbers), with their texts, and name the address of the current list, where issues found after the build are added.

```xml tyr
<tyr-field name="key">SW-VAL-4</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="55cdd4c8-7a0d-4a55-81d0-b181f917783b" type="sw-req" status="implemented">
```

### Changes per use

`CHANGELOG.md` shall have a section for each released version and one, `[Unreleased]`, for the changes not released yet; each shall start with `### Classified uses`, saying for each classified use what changed in a decision, which cases of `validation/cases` had their expected report changed and why, and the known issues found and fixed, or that nothing changed. Until the first release `[Unreleased]` shall hold one entry, on that release. The section of the version in `Cargo.toml`, or `[Unreleased]`, shall exist. A release shall be refused (`cargo xtask release-check vX.Y.Z`) unless the tag names the version in `Cargo.toml`, the changelog has one section for it, whose "Classified uses" is not empty, no `###` heading stands twice in that section, it has at most 120,000 characters (the text of a release on GitHub is reported to end at 125,000), and it names every case whose `expected.json` changed since the previous release tag.

```xml tyr
<tyr-field name="key">SW-VAL-5</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d7b345ac-99cc-4215-bab1-57a0b50e973b" type="sw-req" status="implemented">
```

### A team's own cases

`tyr self-test --cases DIR` shall run each directory in DIR that is not hidden as a case of the same shape as tyr's (a project and its `expected.json` with `args`, `codes` and the reports), the same way and twice, and report them apart as team cases, outside the classified uses; a failed one shall fail the run. `--bless` shall write the `expected.json` of a team case that holds no report yet, from the run, keeping its `args` and `codes`, in the form of tyr's own cases, and never change one that holds a report, and the run that wrote one shall not pass. For a case with a command that gives only an error, be it every one or one among reports, it shall write nothing and fail the case, naming the command and the error, unless the `expected.json` says `"expects": "error"`, which it keeps; for one with a command whose output is not JSON it shall do so whatever the `expected.json` says; the verdict shall name the team cases that expect an error. An argument in `args` that no command of a case takes shall fail the case; without `--bless` a case that holds no report shall fail, naming the command that writes it.

```xml tyr
<tyr-field name="key">SW-VAL-6</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b699eaa4-62e5-4561-99c1-5bb49cb91f03" type="sw-req" status="implemented">
```

### Self-test results as events

`tyr self-test --events FILE` shall also write the run to FILE as events: a `<tyr-event-source type="self-test">` naming tyr's version, the commit it was built from when it has one, the target, the binary's SHA-256, the system and the date (UTC), and for each case of tyr's that is an item (`*` and the cases built at run time included, the control case and a team's cases not) a `<tyr-event>` targeting the case item's id, with the case's name, `passed`, `failed`, or `skipped` with the reason it was not run; it shall write it whatever the verdict. tyr's model shall define the source and event types, so that `tyr events` gives each requirement's status from it.

```xml tyr
<tyr-field name="key">SW-VAL-7</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bbccba95-b8e4-4993-a192-ccdcb36d7c40" type="sw-req" status="implemented">
```

### tyr's own test results as events

`cargo xtask test-events run LANE -- ARGS` shall run `cargo test ARGS` for every test binary also after a failure, show its output, and keep it with a `test-run` source naming the commit, whether the work tree had uncommitted changes, the lane, the system and Rust; `cargo xtask test-events` shall write for each test item (`unittest`, `integrationtest`) whose test reported a result an event with its status (`ok` passed, `FAILED` failed, `ignored` skipped; a test ignored with the reason `lane NAME: …` is left to that lane: no event, and missing where that lane is given without its result, or every system's lanes are) and the test's name, the test being the first function after the item, named by its crate's test binary and module path; it shall list the tests that ran without an item, the items whose test binary ran but whose test reported in no lane, the binaries that reported fewer tests than they announced or whose name it cannot read, the items followed by no function, the tests with more than one item and the items whose `runs_on` names other systems than their function's `#[cfg(…)]` compiles it on (unset: every system), naming the `tyr set` that fixes it, a test compiled on some systems only (`#[cfg(…)]`) counting as missing only when every system's lanes are given, and with `--check` fail on any of them. `cargo xtask verify` shall write and check the events of the lanes it ran and of the self-test (the one its tests ran, or, without its events, one run for them), and judge them with `tyr events`, strictly with `--web`.

```xml tyr
<tyr-field name="key">SW-VAL-8</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="94e04b87-a1c9-4ce0-be19-f87dd7197ab8" type="sw-req" status="implemented">
```

### tyr's own results gate CI and go with a release

CI shall run every test lane through `cargo xtask test-events run`, on Linux, macOS and Windows (the browser app's, the browser tests and the build tasks' on Linux only; without a Chrome the browser tests fail), and fail unless, over the events of every lane and system and of `tyr self-test --events`, `cargo xtask test-events --check` and `tyr events --strict` pass, and, per system, `tyr events --strict` over that system's files, keeping the files for 90 days; a release shall run the tests of every crate without default features, write the self-test's events on each target, and publish the results of its commit's CI run and its self-tests with `tyr events --strict` passed and `tyr report --events` on them.

```xml tyr
<tyr-field name="key">SW-VAL-9</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dab69713-72b4-4a78-bd39-9f162687e7ac" type="sw-req" status="implemented">
```

### tyr's own development tasks

`cargo xtask verify` shall run the checks a change passes before it is merged: the format check, clippy and the tests with default features and, at the same time, without them, each lane's tests on 8 threads or on the lane's jobs if more (`TYR_TEST_THREADS` setting the number), with the default features the libraries' and the program's at the same time, each test program in one of the two, and, with `--web`, half of the run's build jobs going to the browser app's checks, which have the most to build, and with `--full` CI's feature matrix, naming a package whose dev-dependencies turn on other features of a normal dependency, so that no second tyr is built unseen. On Linux and macOS it shall give the tests of both lanes a temporary folder with a backslash in its name, so that a test that looks for a path where backslashes stand doubled, as it would on Windows, fails before CI. Unless `--all` is given it shall not run a second time, and say so, the tests without default features that end as with them: the libraries', which have no features, and those of the command line that no word of them can make end differently. Unless `--full` or `--all` is given it shall leave out, and name, by the files changed since `main` (committed or not), clippy, the lane without default features and the browser app's clippy and build where no changed file is built into them; a changed file that no rule knows, a removed file, a changed `Cargo.toml`, `Cargo.lock`, build script, model, example, validation case or build task, and no change or no `main` to compare with shall run every step, and the format check and the tests of every other lane shall always run; with `--web --full` it shall hold the browser app to the size limits CI's workflow sets for the release build, measured on the merge build, which differs from that only in being compiled in 16 units (sooner, and about 1 % larger), or with `--all` on the release build itself, and tell which of the two it measured and by how much that grew since the version of `main` it is based on, when the size of that or an older one is known; CI and a release shall build the release build; with `--web`, on Linux, it shall run the tests of the browser app's writes in a headless Chrome (the lane `browser`), and where there is no Chrome, or on another system, leave them out and say why. The release build and the merge build of the browser app, made with wasm-opt, shall be refused when it holds a library that only the program needs (another regex engine, the query interpreter, the template engine). Its tests shall fail when CI's, the build's and the release's workflows pin different versions of Rust or of wasm-opt, or a Rust that is not the `rust-version` of the `Cargo.toml` files. The tests shall run git outside any repository the environment names, so that a test run from a git hook reads no other repository. `cargo xtask web` shall write only the browser app's files that changed and remove those the app no longer has, so that tyr-server is not built again for the same bytes, and a change to a test of tyr-server shall build no library again, with or without the browser app; its quick build's compiler flags shall not name the checkout, so that libraries built in one checkout serve another. `cargo xtask bench locks` shall run writers of several front ends at once on a generated project and read the write lock's trace (SW-PLAT-7) for its wait and hold per front end, and `cargo xtask bench linked N` shall serve a generated product and the N projects it lists from one server and report the time until it is ready, its memory, its processor time while idle, its memory after 15 writes where each project asks the product two queries, the times until a change from outside and a write are seen by every project, and until the product's first page has its numbers and the rows of the projects that use it.

```xml tyr
<tyr-field name="key">SW-VAL-10</tyr-field>
<tyr-link type="refines" target="58af8d4e-f7a3-4b22-95a6-1ad932b888ef"/>
</tyr-item>
```
