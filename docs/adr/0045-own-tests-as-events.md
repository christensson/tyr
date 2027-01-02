# ADR 0045: tyr's own tests as events

Status: accepted (2026-12). Applies ADR 0044 (events) to tyr itself; builds on ADR 0040
(the self-test) and ADR 0043 (releases).

## Context

tyr's tests and validation cases are items that `verify` software requirements, so
coverage is 100 %, but no record said that each of them passed on a commit: CI's logs
expire after 90 days, and a release kept only the self-test's reports. ADR 0044 gives tyr
the means to say it per requirement, from a run's files.

## Decision

- **No test changes.** The results come from libtest's lines (`test NAME ... ok`). A
  test item maps to the first `fn` after it; its name is its crate's test binary and
  its module path from the file (inline `mod` blocks and `#[path]` followed). The mapping
  lives in xtask (`cargo xtask test-events`): development tooling, no cargo knowledge
  in tyr.
- **A lane is a source.** Each `cargo test` command on each system (default features,
  `--no-default-features`, xtask, the web app; Linux, macOS, Windows) writes a file with
  one `test-run` source; the self-test writes a `self-test` source with its cases
  (`tyr self-test --events FILE`). A test a lane does not compile has no event there,
  never `skipped`: worst wins over the events that exist, and the union over lanes and
  systems is judged once. The same goes for a test that needs what only its own lane has: it
  is ignored with the reason `lane NAME: …`, and only that lane runs it. So the browser
  tests (`crates/tyr/tests/browser`), which need Chrome and tyr built with the web app: the
  lane `browser`, in CI's job "web UI" on Linux, not on macOS and Windows.
- **Missing is a failure where all lanes meet.** A test without an item, an item whose
  test never reported, a test under two items and a binary that stopped early fail
  `--check` (a test under `#[cfg(…)]` is missing only where every system ran); `tyr events
  --strict` over every lane fails on any failed, skipped (ignored) or missing result per
  requirement. This gate runs once, on Linux, after every test job. `cargo xtask verify`
  runs the same steps on the lanes it ran, strictly only with `--web`, whose lanes (`web`,
  and `browser` where there is a Chrome) the plain run leaves out. There the default lane is two files, since its tests run in two calls
  at the same time, the libraries' and the program's.
- **The evidence goes with the release**: the commit's CI events and each target's
  self-test events, judged with `--strict`, reported with `tyr report --events`.

## Alternatives turned down

- **Tests writing their own events**: a panicking test writes nothing.
- **A gate per system**: 31 requirements have no test on Windows (30 on macOS): their
  web app tests run on Linux only.
- **Running the tests again in the release**: an hour of runners for what CI ran on the
  same commit. Since 2027-01 a release runs one lane of its own, every crate's tests without
  the optional front ends, in one job on Linux: neither CI nor, since then, a merge runs the
  libraries' so. It only has to pass; its results are no events.
- **The code's own mapping table (test name → id)**: a second truth beside the item.

## Consequences

- `--no-fail-fast` in CI. An `#[ignore]`d test fails the gate (not concluded).
- Since ADR 0046 the gate also runs per system: the model's `out_of_scope` rules (the web
  app's, the browser's and xtask's tests outside their lanes, the cases outside the self-test, `runs_on`)
  say what each system is not meant to judge, which the gate per system turned down above
  lacked.
- The model does not use `expect_each` (ADR 0055): the gate per system and `verify` judge one
  system's files alone, which it never lets pass, and xtask counts the lanes that must be there.
- The version under test judges its own results (U7): a failed test fails CI through
  cargo's exit status regardless, and xtask's counts are made without tyr's code, so a
  fault in U7 could only hide a missing result. docs/development-process.md says so.
- The macOS lane runs on Intel (`macos-26-intel`, since 2026-12): GitHub's arm64 machines
  were often not available, and a missing lane rightly fails the gate. The events name
  `macos-x86_64`, and the model's rules match the system only. No test lane runs on arm64
  macOS: a release's self-test there is the evidence for that slice.
