# How tyr is developed

This document describes how tyr is developed, checked and released, for an assessor who
evaluates the tool development process as one way to gain confidence in tyr
([validation.md](validation.md) describes the other, the validation of the binary). Every
claim names the file, workflow or command that shows it. The last section says what is
missing.

## Scope and roles

tyr is an open-source project (MIT licence) with one maintainer, who decides what is built,
approves every change and merges it into the main branch. There is no second person in the
process. Every change follows the written procedure in [AGENTS.md](../AGENTS.md) ("Every
change", "Pitfalls"; the pitfalls of a crate, and of `xtask`, stand in an `AGENTS.md` beside
it): requirement first, tests with their trace, one verification command, a review pass against a
checklist before merging, and rules for commit messages. The procedure describes what a change must
contain and how it is checked, whoever writes it.

## Requirements

- **Two levels, as tyr items in the repository**, managed with tyr itself: stakeholder
  requirements in `reqs/stakeholder/` (`STK-n`, the need and why) and software requirements
  in `reqs/sw/` (`SW-AREA-n`, what tyr shall do), each refining a stakeholder requirement.
  The model is [tyr-model.yaml](../tyr-model.yaml).
- **A stakeholder requirement before its feature:** a change that adds a feature adds or
  extends a stakeholder requirement in the same change, then the software requirements that
  refine it.
- **Every test is an item:** each unit and integration test of tyr's crates and of its
  build tasks (`xtask`), carries a
  `<tyr-item type="unittest|integrationtest">` comment that `verifies` a software
  requirement, and each validation case a `case` item in `validation/cases.md`. A test
  whose assertions change has its sentence changed with it.
- **Gates:** `tyr check --strict --unscanned` (no error, no warning, the wording rules of
  each type, no tag in a file the scan skips) and
  `tyr coverage` at 100 % on all three rules (every stakeholder requirement refined, every
  software requirement verified, every test and case verifying one) fail CI otherwise
  (`.github/workflows/ci.yml`, step "Own requirements"). 100 % means at least one test
  for each requirement, not that everything the requirement says is tested.
- **Classified uses:** the requirements a team's classified use relies on carry the field
  `uses` (U2–U5, U7), and a test fails when one has no validation case
  (`classified_requirements_have_cases` in `crates/tyr-core/src/api/cases.rs`).
- **Documentation in step:** README and the user guide, `--help`, the MCP descriptions, the
  terminal UI's help and `reqs/sw/*.md` change together; tests hold the guide to the help
  (every flag of a command in its row of `docs/guide/commands.md`, the key tables of
  `docs/guide/terminal-ui.md` and `web-ui.md` to the UIs' help), and every relative link
  of README and `docs/` to a file and heading.

## Design

- [docs/architecture.md](architecture.md) describes the crates, the operations and how to
  add an operation, a front end or a file format.
- Architecture decision records in [docs/adr/](adr/), each with its context, decision,
  rejected alternatives and consequences; a principle is changed only through its ADR.
- One core library without user-interface dependencies (`crates/tyr-core`, a rule CI checks
  with `cargo tree`), and one registry of operations that every front end uses ([ADR
  0003](adr/0003-operations-registry.md)), so that a decision is made in one place.
- Few, widely used dependencies (own Markdown renderer, the `git` program, no git library),
  pinned in `Cargo.lock` and built with `--locked`.

## Verification

- **On every push to main and every pull request** (`.github/workflows/ci.yml`), on Linux,
  macOS (on Intel) and Windows: clippy with warnings as errors and every test of the
  workspace, with `--locked`, on Rust 1.93.1 (pinned: the oldest supported); on Linux also
  `cargo fmt --check`, the tests without the optional front ends, the feature matrix, the
  core built for wasm32, the core's dependency rule and the repository's own requirements. A
  job builds the web app, checks its lints and its size budget; a non-blocking job runs
  clippy and the tests on the latest stable Rust, to warn early.
- **Dependencies audited:** `cargo deny` in CI (`deny.toml`) checks the licences, sources
  and bans of every dependency of tyr and of the browser app it embeds, and reports known
  vulnerabilities and yanked versions (without blocking: a new advisory appears without a
  change to tyr).
- **Before every merge:** `cargo xtask verify` (`xtask/src/verify.rs`) runs most of CI's
  checks for the machine it is on in one command: `--web` adds the browser app, `--full` the
  feature matrix, the core for wasm32 and clippy on the pinned Rust, also for Windows and
  macOS (`cargo deny` runs in CI alone). While a change is made, `cargo xtask verify` without
  `--full` leaves out the compiling steps that no file changed since `main` is built into.
  Before a merge too, it runs no test a second time without the optional front ends that ends
  the same as with them, and holds to the size budget a build of the browser app that is made
  faster and is about 1 % larger than the one that ships; it says so. `--all` leaves out
  nothing and makes the app's release build: `cargo xtask verify --web --full --all` is run
  before a release. CI makes the release build and runs all of the program's tests without the
  front ends; the libraries', which have no optional parts, a release's workflow runs so. Its step "test events" judges the
  results of the tests it ran as CI's gate does (below), strictly with `--web`.
- **tyr's own results** ([ADR 0045](adr/0045-own-tests-as-events.md)): each lane of tests in
  CI (default features on Linux, macOS and Windows; without the optional front ends, the
  build tasks, the web app and, in a headless Chrome, its writes on Linux) runs through `cargo xtask test-events run`, which
  keeps its output after a `test-run` source (the commit, uncommitted changes, the lane, the
  system and Rust). A job after all of them, the gate, writes an event per test item from
  those outputs (the `fn` below the item, by its test binary and module path) and per case
  from `tyr self-test --events`, fails on a test without an item, an item whose test
  reported in no lane or a binary that stopped early (`cargo xtask test-events --check`),
  and runs `tyr events --strict` over all of them, so that every software requirement passes
  only when every test and case verifying it passed; then per system over its own files,
  with the model's `out_of_scope` rules saying what a system's lanes are not meant to judge
  ([ADR 0046](adr/0046-out-of-scope-of-a-run.md)), so that a test cut out on one system by
  mistake fails the gate. The macOS lane runs on an Intel machine; the arm64 half of the
  macOS binary is checked by `tyr self-test`, on an arm64 machine, before a release. The
  files and the judgement are kept 90 days (the artifact `tyr-events` of the CI run); a
  release publishes those of its commit (`tyr-test-events-VERSION.tar.gz`) with its targets'
  self-test events, judged (`tyr-evidence-VERSION.md` and `.json`, `tyr report --events`).
- **Decision tables:** `validation/cases/` holds a small project per diagnostic code and
  coverage rule shape, with a near miss
  beside the fault, and the whole expected JSON of `check`, `coverage`, `info`, `report`,
  the review list and, for a run's files, `events`. tyr's tests run every case in-process
  (`crates/tyr-core/src/api/cases.rs`), some through the binary
  (`validation_cases_through_the_binary`), and `tyr self-test` runs them all through the
  binary, twice, after a control case it must find wrong ([ADR
  0040](adr/0040-a-self-test-in-the-binary.md)).
- **Determinism:** the same files give the same reports on every run and system (SW-SCAN-4),
  shown by the cases running on three systems against one `expected.json` and by the
  self-test's two runs.
- **Mutation sample:** during development (recorded in the maintainer's notes, not in the
  repository), 31 single decisions of the check, coverage, scan
  and review code were broken one at a time and the tests run for each: 24 were noticed by
  at least one test, 7 were not. For each of the 7, tests and cases were added for the
  decision (in a prototype each failed on its fault; not run again on the final code), and
  the requirement behind it was made more precise. The sample is not repeated periodically
  yet (see below).
- **Review pass:** before a branch merges, it is reviewed against a checklist (drift between
  the help, the README and the user guide, the MCP descriptions and the requirements; edge
  cases; the risky parts named for the branch), and the findings are fixed in a commit of
  their own, "Fix findings of the branch review", visible in the history.

## Configuration and release

- **Version control:** git, hosted at github.com/christensson/tyr. Changes are made on
  branches and land on main by fast-forward (one merge commit in the whole history, from
  before the rule). Commit messages say what changed and why (AGENTS.md, "Commit messages").
- **Dependencies:** `Cargo.lock` is committed and every build uses `--locked`. All are Rust but
  one: the Linux program has mimalloc, an allocator in C, compiled with it from the source that
  `Cargo.lock` pins ([ADR 0072](adr/0072-the-linux-program-brings-its-allocator.md)).
- **Releases** are prepared and not yet made: a signed tag `vX.Y.Z` on main, after CI passed
  on its commit, runs `.github/workflows/release.yml` (publishing in the protected environment
  `release`), which refuses a version without its
  changelog section, with a heading twice in it or with a changed case it does not name,
  runs every test without the optional front ends, builds the binaries,
  runs `tyr self-test` on each target on its own system, and publishes the binaries,
  checksums, self-test reports and their digests, the validation bundle, tyr's own test
  results on the commit and a build provenance attestation ([validation.md](validation.md),
  "Releases").
- **Development builds:** after CI passes on main, `.github/workflows/dev-release.yml`
  builds the same binaries and replaces the `dev` pre-release; they are not releases.
- **Changelog:** [CHANGELOG.md](../CHANGELOG.md), one section per version starting with what
  changed in each classified use (decisions, cases whose expected report changed and why,
  known issues found and fixed); a test requires the section of the current version or
  `[Unreleased]` (`changelog_has_this_version`). Until the first release, changes add no
  entries: `[Unreleased]` holds one, on the first release, and git has the rest.
- **Known issues:** [known-issues.md](known-issues.md), `known-issue` items with the uses
  they affect and the versions they affect; from the first release on a fixed one stays listed,
  with the version that fixed it. The self-test lists those of its version.

## Problem reports

Problems are reported in the [issue tracker](https://github.com/christensson/tyr/issues).
One that is confirmed to affect a classified use is labelled `malfunction` and with the use
(`use: U2` … `use: U5`, `use: U7`), and becomes a `known-issue` item in the commit that
confirms it, with its `issue`; the commit that fixes it sets `fixed_in` and names it in the
changelog's "Classified uses". An issue that no released version had (the `dev` pre-release is none) is
taken out instead when it is fixed. Before the first release 17 were found and fixed: they stand in the git history of
[known-issues.md](known-issues.md). Problems are handled on a best-effort basis: no response time
is promised.

## What is missing

- **No independent review:** one person approves every change; the review pass is not made
  by a second person.
- **One maintainer:** no deputy; the project's continuity depends on one person.
- **No assessed process:** the process has not been assessed against a standard, and tyr was
  not developed in accordance with ISO 26262 or any other safety standard.
- **No structural coverage figure:** requirement coverage is 100 %; the share of code lines
  or branches the tests run is not measured.
- **Mutation testing is not periodic:** the sample above was run once.
- **Own results judged by the version under test:** the release's evidence is judged by
  `tyr events` of the very version it is evidence for (the use U7). Two checks do not
  rely on that code: a failed test fails CI through cargo's exit status, and
  `cargo xtask test-events --check` counts the results without tyr, so a fault in U7
  could hide at most a missing result, not a failure. The evidence supports tyr's own
  qualification argument; a team's qualification rests on its own self-test run. Judging
  it also with the previous released binary is planned once there is one.
- **No promised response time** for problem reports.

For a tool used at TCL2, this process evidence supports the qualification; the validation of
the binary in the team's own environment ([validation.md](validation.md)) is meant to carry
it.
