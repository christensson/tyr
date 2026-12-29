# ADR 0040: A self-test in the binary

Status: accepted (2026-12). Keeps ADR 0003; builds on ADR 0038 (the cases).

## Context

A team that uses tyr's reports in a safety-related project (ISO 26262-8 clause 11, a tool
confidence level of 2) qualifies the tool, mostly by validating it in its own environment:
the binary it installed, on its systems, against expected results. The cases of
`validation/cases` (ADR 0038) already pin each decision of `check`, `coverage`, `info` and
the review list as a whole JSON report, and since `validation/classified-uses` each is an
item that verifies the requirements of the uses a team classifies (U2 to U5, field `uses`).
But they ran only in-process in tyr's own tests, and six through the binary: a team
needed the source, a Rust toolchain and a build, and then validated a binary it does not
use.

Measured with a prototype: the cases through a release binary, 474 processes, pass and
give the same reports twice; a few seconds on threads. The case files are about 150 KB.

## Decision

- **`tyr self-test`, the cases built in.** `crates/tyr/build.rs` embeds every file of
  `validation/cases` and `validation/control`, and `validation/index.json` (the uses,
  requirements and cases, as the items say, each by its key, id, title and hash, not its
  text; amended 2026-12: the texts are in `reqs/` and `validation/cases.md`, and a copy
  made every re-bless noisy and held tags), with `include_bytes!` of the files
  themselves: one download holds the tool and its cases, which cannot be mixed up with
  another version's. Rejected: a bundle beside each release run by a script (bash or
  Python in the team's image, a second artifact to pin, a bundle of one version run
  against another binary); `cargo xtask` (needs the source and a build: not the binary
  in use).
- **The binary it is, as child processes.** Each case is laid out in a directory of its
  own and given to `std::env::current_exe()` as `check`, `coverage`, `info` and, where the
  case holds one, `review --list` (and `report`, the baseline report, where it holds one;
  amended 2026-12, ADR 0041; and `events`, where a case names a run's files, for use U7;
  amended 2026-12, ADR 0044), with `--format json`: argument parsing, JSON rendering
  and exit status are part of what is validated. tyr's and git's environment variables are
  cleared, and the configuration, runtime and state directories are the run's own, so a
  team's settings cannot change a report. A work directory inside a git work tree, a project
  or below a `tyr-projects.yml` is refused.
- **Compared whole, twice, after a control.** Each report and exit status is compared with
  `expected.json` after the harness's normalisation (the directory as `<case>`, `/`,
  `info`'s timing, root and coverage left out); every case runs twice, and the two runs
  must give the same reports; a case whose check gives codes `check --fix` fixes is fixed
  on a copy, which must converge. First, a control case whose expected report is wrong in
  one line must be found to differ in that line and nothing else, or the run fails: the
  comparison is shown to work on that machine.
- **Built at run time.** What git cannot keep is built when the self-test runs: paths it
  cannot read, symbolic links, and 1,000 files 40 directories deep; and the history of a
  change case (`report-change-*`, ADR 0041; `events-change-*`, ADR 0054; `review-*`, ADR
  0006), committed in a new git repository, not run where git cannot be run (amended
  2026-12). Each is a case item `run-time/NAME`; one a system cannot build is listed as not
  run, with the reason, never as passed. Each classified requirement keeps a committed case
  (the test `classified_requirements_have_cases`), so a case not run leaves none of them
  untested. (Amended 2026-12: but where git cannot be run, none is tested of 13 requirements
  on changes, reviews and runs judged in the history; the self-test passes and says which
  first and last, `docs/validation.md` lists them.)
- **The report.** Markdown, or JSON, naming tyr's version and build (the stamp's), the
  target, the binary and its SHA-256, the system, the date, the SHA-256 of the cases and
  of the index, the control's difference, each use with its requirements, their cases and
  verdicts, and every case with its title, the requirements it verifies and its
  differences (its description is its item in `validation/cases.md`; amended 2026-12).
  `results_sha256` is
  taken over the results only (no date, duration, path or system): the same for one
  binary on every run where the same cases ran, so a release can publish it per target.
- **Known issues, as known at the build** (added 2026-12). The malfunctions and limits
  of the classified uses are `known-issue` items in `docs/known-issues.md`, each with the
  uses it affects, the first version it affects (`found_in`) and the one that fixed it
  (`fixed_in`), and `validation/index.json` lists them. (Amended 2026-12: those fixed before
  the first release were taken out, since they affected no release; from then on a fixed one
  stays, for the teams on an older version.) The report gives those whose
  range holds the binary's version, compared as dotted numbers, and the address of the
  current list: an issue found after the build is the tool owner's to watch there.
  Rejected: a table in prose (no versions to filter by, nothing the report can read).
- **A command, not an operation** (ADR 0003): it asks no project anything; it is about the
  binary and works by starting it. Over MCP it would start children of a server, and in
  the UIs it would show a process that is not the one validated. It is in every build,
  `--no-default-features` too.

## Consequences

- The tool tests itself: a broken comparison could pass. Answered by the control on every
  run, the in-process harness and the independent comparison through the binary in CI
  (`validation_cases_through_the_binary`), and a digest a team compares with tyr's.
- The binary grows by the cases' size (about 1 %); every change to a case is built in.
- A crate published on its own would lack `validation/`: `build.rs` fails without cases.
- A run that blesses a team's case does not pass: the case is checked by the next run.
- Changing a case's expected report changes the digest: a changed decision is visible.
- The report does not repeat the cases' descriptions: an assessor reads them in the
  validation bundle, whose items the index's hashes identify.
