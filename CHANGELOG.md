# Changelog

What changed in each version of tyr. A version's section starts with **Classified uses**:
for each use a team may classify (U2 structure and fields, U3 coverage, U4 suspect links, U5
reports, U7 outcomes from events; see [docs/validation.md](docs/validation.md)), what changed in a decision, the
validation cases whose expected report changed and why (by their directory name in
`validation/cases`, in backticks), and the [known issues](docs/known-issues.md) found and fixed, or that
nothing changed. Then Added, Changed, Fixed and Removed, as in
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[Semantic Versioning](https://semver.org/); before 1.0 a minor version may change behaviour.
A release is refused when a case's expected report changed since the previous release and
its section does not name the case (`cargo xtask release-check`).

Every version before the first release was development without releases: the `dev`
pre-release and builds from source. Until the first release, changes add no entries here: the
[README](README.md) and the [user guide](docs/guide/README.md) say what tyr does, and the git
history what changed.

## [Unreleased]

### Classified uses

- U2, U3, U4, U5, U7: the first release; every decision is new. The cases in
  `validation/cases` pin each one, `tyr self-test` runs them, and what is open is in the
  [known issues](https://github.com/christensson/tyr/blob/main/docs/known-issues.md). What tyr
  does is in the [README](https://github.com/christensson/tyr#readme) and the user guide it
  leads to.
