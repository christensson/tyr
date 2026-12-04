# ADR 0009: External projects

Status: accepted (2026-12).

## Context

Requirements are often split over projects that are governed separately: a customer's
requirements and a supplier's, a platform and its products. Each has its own model. They
may share a repository or live in different ones, cloned wherever each person keeps them,
and several checkouts of the same project exist at once (git worktrees, one per agent).

## Decision

- A model has an **`id`**, assigned by hand (`acme/brake-controller`), and lists the
  projects it may link into under **`externals`**, by id. The id, not a path, is what
  files refer to, so the same files work on every machine.
- **Where a project is** comes from the first source naming its id: an override for the
  run (`--project-path`, `TYR_PROJECTS`); a `tyr-projects.yml` in or above the project,
  nearest first; `path:` in the model; the user's `tyr-projects.yml`. Narrow scopes win
  over wide ones, so a checkout can differ from the machine's default, which is what
  worktrees and parallel agents need.
- The location files have one format and are written by `tyr projects add`. The user's
  hand-written `tyr-config.yml` is never rewritten.
- A location is accepted only if the model there has the expected id. An external that is
  missing or wrong is **unavailable**, never a load error: a person with one repository
  cloned can still work.
- The core does the resolution (`tyr_core::resolver`); the frontend supplies only what it
  alone knows: the overrides and the user file's path (`resolver::Locations`).
- Externals of externals are loaded too, each project once, so cycles are harmless.
- An external project is **read-only** from here. Its own project governs it.

Rejected alternatives:

- Paths to other repositories in the model: wrong on every machine but one.
- Only a machine-wide registry: one location per project, so two worktrees cannot differ.
- A baseline lock file listing the external items: a second source of truth with merge
  conflicts. A git submodule with `path:` pins a version where versions belong, and
  suspect links (ADR 0006) will catch changes item by item.

## Consequences

- A mono repo needs no configuration beyond `path:`.
- CI sets `TYR_PROJECTS` or checks the projects out side by side with a `tyr-projects.yml`.
- Links into external projects carry the project's id (see the addendum when built).
