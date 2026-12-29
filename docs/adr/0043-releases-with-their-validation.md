# ADR 0043: Releases with their validation

Status: accepted (2026-12). Builds on ADR 0040 (the self-test, the known issues) and ADR
0038 (the cases); keeps ADR 0007 (the build commit comes from the workflow, not from git at
build time). Amended by ADR 0045: a release also publishes the test events of its commit and
the report on them, which this record turned down.

## Context

tyr had only a rolling development build (`dev`), replaced after every green CI run on
main, and no changelog. A team that qualifies tyr (docs/validation.md) needs a version it
can name and keep: binaries tied to a commit, the self-test's verdict and digest for each
target as tyr's own CI saw them, what changed in each classified use since the version it
used before, and the known issues of the version. A changed decision is a changed
`expected.json` of a case (ADR 0038): it must not reach a release unnoticed.

## Decision

- **A release is a signed tag `vX.Y.Z` on main**, pushed after CI passed on its commit.
  `.github/workflows/release.yml` checks it: the tag is signed by a key of
  `.github/allowed_signers` (read from main, not from the tag, so that a tag cannot bring
  its own key), its commit is on main and CI passed on it.
- **The changelog gates it.** `CHANGELOG.md` has a section per version and `[Unreleased]`;
  each starts with "Classified uses": for each use what changed in a decision, the cases
  whose expected report changed and why, the known issues found and fixed, or that nothing
  changed. `cargo xtask release-check` refuses a tag that is not the version of
  `Cargo.toml`, a version without its section or with two, a section with an empty
  "Classified uses", a heading twice or more than 120,000 characters (its text becomes the
  release's), and one that does not name, in backticks, every case whose `expected.json` changed or
  went since the previous release tag. A unit test requires the current version's section
  or `[Unreleased]` on every change.
- **One build for development and releases.** `.github/workflows/build.yml`, a reusable
  workflow, builds the four archives from one commit with `TYR_BUILD_COMMIT` set (so
  `tyr --version` and `--stamp` name it); `dev-release.yml` and `release.yml` call it.
- **Each target self-tests on its own system** before anything is published: Linux x86_64
  and aarch64, Windows, and both slices of the macOS universal binary (each on a
  machine of its kind). A failure stops the release.
- **What is published:** the archives, `SHA256SUMS`, every target's self-test report
  (Markdown and JSON), `RESULTS` (each target's `results_sha256`, which a team compares
  with its own run), the validation bundle (cases, their descriptions and index,
  requirements, model, docs/validation.md, docs/development-process.md, the known issues as
  Markdown, the changelog, the licence), `known-issues.json` (the index's known issues)
  and a build provenance attestation; the notes are the changelog's section.
- **The repository's settings are part of it:** a tag runs the `release.yml` it carries,
  so a tag pushed on another commit could bring a workflow without these checks. Who may
  create `v*` tags is limited by a tag ruleset, and publishing runs in the protected
  environment `release`, which only the maintainer approves. A tag that is no `vX.Y.Z`
  (a pre-release) is refused.
- **Run by hand, a dry run:** every job but publishing, the version of `Cargo.toml`
  checked against its section or `[Unreleased]`, the tag, main and CI checks warning only.
- **Dependencies audited:** `cargo deny` in CI checks licences, sources and bans of both
  workspaces (the browser app is embedded) and reports advisories without blocking.

Rejected: code signing (Apple notarization, Windows Authenticode): an account and a cost
each, and the checksums, the signed tag and the attestation already tie a file to its
commit. Release notes written apart from the changelog: two texts that drift. A release
from any branch: main is what CI and the review guard. Archiving every test's verdict per
release: stable Rust gives no machine-readable test report; the cases carry the
validation and the self-test reports are kept with the release.

## Consequences

- Every re-blessed case costs a changelog line; that is the point: the tool owner reads
  what changed in a decision before moving to a new version.
- The first release needs the maintainer's public key in `.github/allowed_signers`, a
  tag ruleset for `v*` and the environment `release` with its protection; until the key
  is there every release is refused.
- A new advisory against a dependency shows in CI at once but blocks nothing; the release
  is not checked for advisories separately.
- The macOS x86_64 slice is validated on an Intel machine (under Rosetta until 2026-12);
  when GitHub drops its Intel machines, Rosetta or no x86_64 slice are the choices. The
  report names the target it ran.
