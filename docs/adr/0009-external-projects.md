# ADR 0009: External projects

Status: accepted (2026-12). Amended by ADR 0013 (one server writes externals: "read-only from
here" below no longer holds with `tyr --project ID`) and by ADR 0048 (a model may take
definitions from an external project) and by ADR 0058 (the version of one may be named).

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
- The model may say where to **get** a project (`url:`), such as the address of its
  repository. An address is the same for everybody, unlike a path. It is text for people:
  shown when the project is missing (`tyr projects`, the error of ADR 0048), never opened,
  cloned or compared.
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

## Addendum: links into external projects

- A link into another project carries that project's id: `<tyr-link … project="…"/>`.
  Without the attribute a missing repository could not be told from a broken link.
  Older versions keep the attribute (unknown attributes are preserved) and report the
  link as dangling.
- Links are written only in the depending project. Link rules name external types as
  `<project id>:<type>` or `<project id>:*`, only as targets, only of listed externals.
  A rule without targets means any type of this project, never another project's.
- Each project keeps its own `Graph` over its own items. Links between projects are a
  separate layer (`graph::Cross`), and `graph::World` joins them for `show`, `trace` and
  coverage. A link's direction is judged by the model of the project it is written in, so
  two models never need to agree on link names.
- `check` validates the opened project only. Of an external project it reads what links
  need: whether the target exists, its type, whether it is obsolete. Coverage counts
  external items only where a `require_incoming` rule names their type. Links from an
  external into this project's items count too, where it takes this model's types (ADR 0048,
  amended 2026-12); while it is not available, an item without the link here is missing it.
- Nor does it report what is wrong inside an external: its own project governs it. But an item
  there that could not be read would be missing here without a word, so one warning says how many
  places there are (`items-not-read`, ADR 0038; 2026-12).
- An unavailable project gives one `external-unavailable` warning with the number of
  unchecked links; `--require-externals` makes it an error. A `require_outgoing` link
  into an unavailable project counts as given: the warning already says it was not checked.
  `coverage` and `info` do not count it as covered, though: such an item, and a
  `require_incoming` rule's items in that project, are left out and reported as not
  checked, so that a report made without the project never reads complete (2026-12).
  `events` gives the same warning, for a project that holds items the run is judged by, also
  where no test links into it: those of its items that nothing tests are in no list then, and
  the run read `ok` (2026-12-31). Not for every listed project, as `check` does: a run of one
  product would fail for want of another that it does not concern.
- A project that lists the projects that use it sees what its changes reach there:
  `impact` and the change reports walk the links of every listed project (2026-12). They
  walk no further: a project that only an external lists is loaded with it, but its items
  are not named, so that a customer's impact holds nothing of another customer. While a
  listed project is not available, a note says that affected items may be there.
- `obsolete` names the links from those projects too, and `delete` refuses an item they
  link to. While one is not available both still write, and a finding names it: with only
  the product cloned one must be able to work, version control has the item, and the
  project's own `check` reports the broken link. Refusing without `--force` would ask for
  `--force` at every delete there.
- Suspect links (ADR 0006, built 2026-12) tell that an external target changed.
