# Changelog

What changed in each version of tyr. A version's section starts with **Classified uses**:
for each use a team may classify (U2 structure and fields, U3 coverage, U4 suspect links, U5
reports; see [docs/validation.md](docs/validation.md)), what changed in a decision, the
validation cases whose expected report changed and why (by their directory name in
`validation/cases`, in backticks), and the [known issues](docs/known-issues.md) found and fixed, or that
nothing changed. Then Added, Changed, Fixed and Removed, as in
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[Semantic Versioning](https://semver.org/); before 1.0 a minor version may change behaviour.
A release is refused when a case's expected report changed since the previous release and
its section does not name the case (`cargo xtask release-check`).

Every version before the first release was development without releases: the `dev`
pre-release and builds from source.

## [Unreleased]

### Classified uses

- U2, U3, U4, U5: the first release; every decision is new. The cases in
  `validation/cases` pin each one, `tyr self-test` runs them, and the known issues are
  KI-1 to KI-8.

### Added

- `tyr self-test`: the validation cases built into the binary and run against it, with a
  report per use, requirement and case.
- `--stamp` on `check`, `coverage`, `info` and `review --list`: reports name the tyr, model
  and commit that made them.
- `tyr report`: the evidence of a baseline (`--since`) or of a change (`--base`) in one
  report, Markdown or JSON.
- Known issues as items (`docs/known-issues.md`), listed by the self-test for its version.
