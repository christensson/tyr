# ADR 0010: Item ids are random UUIDs (version 4)

Status: accepted (2026-12). Amended by ADR 0024 for document ids.

## Context

Every item has an `id` that links point to. It must stay the same for the life of the item,
including after the item is renamed, moved to another file, rekeyed or retired. Items are
created on many machines at once: people on their branches, git worktrees, and AI agents in
parallel. Since ADR 0009, items are also linked to from other projects in other
repositories. People rarely type ids: they use a key field (`SW-BRK-1`) or the short id
tyr shows, which is the shortest unique prefix of the id, at least 8 characters
(`8b8e724f`).

## Decision

- New ids are **UUID version 4**: 122 random bits, made by `uuid::Uuid::new_v4` in
  `edit::new_id` (`crates/tyr-core/src/edit.rs`) when `tyr create` or `tyr check --fix`
  needs one.
- Ids are written in lower case with hyphens. tyr reads **any valid UUID**, of any version
  and in any case, and compares it in that form (`scan::canonical_id`). An id that is not a
  UUID is reported by `check` as an error.
- The id carries no meaning. The name people read and type is a separate unique field
  (`key`), which can be changed without breaking a link. Commands accept an id, a unique
  id prefix or a unique field value.
- Short ids are the shortest unique prefix, at least 8 characters
  (`scan::assign_short_ids`).

Why version 4:
- **No coordination.** Anyone can make an id anywhere, offline, without a counter to share
  or merge; two branches or agents creating items at once do not collide.
- **Unique across projects.** Links into other repositories (`project="…"`) need ids that
  are unique beyond one repository; 122 random bits make a collision negligible.
- **Stable because meaningless.** An id that encodes nothing never has to change when what
  it could have encoded changes.
- **Short ids stay short.** The leading characters are random, so 8 characters
  distinguish items in any realistic project.

## Alternatives considered

- **UUID version 7** (a 48-bit millisecond timestamp, then random bits). It exists to keep
  database indexes in creation order.
  - In tyr its timestamp would occupy the first 12 hex characters, so items created close
    in time share long prefixes. A requirement set written in one afternoon would have
    short ids that grow past 8 characters and look alike, which defeats prefix references.
  - Creation order brings nothing here: there is no database index, order comes from files
    and links, and history from version control (`tyr log`).
  - It would also put the creation time into every id.
- **UUID version 5** (from a name). An id derived from a key or title would have to change
  when that changes, which breaks links.
- **Shorter custom ids** (ULID, nanoid, 10-character base32). They are easier to read, but
  they lose the UUID format that other tools recognise and the safe margin for uniqueness
  across projects. Readability is already served by keys and short ids.
- **Sequential numbers.** They need a shared counter and clash when branches merge; keys
  give readable numbers where a team wants them, with `-f key=SW-ARCH-#` taking the next
  free one. A key is free again once its item is deleted, so `delete` refuses a released one
  (ADR 0062); an obsolete item keeps its key.

## Consequences

- Ids are long. Commands, completion and the TUI therefore work with keys and short ids,
  and tyr writes ids, so no one types them.
- The version can be changed later without migrating anything, since every valid UUID is
  accepted. Ids already written keep their version.
- An item whose id is another's is not counted by coverage, which says so and is not met with
  `--strict` (2027-01).
- Ids say nothing about when or by whom an item was made. That comes from version control.
