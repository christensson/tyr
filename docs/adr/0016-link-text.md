# ADR 0016: Link text, and links written by key

Status: accepted (2026-12).

## Context

A `<tyr-link>` names its target by id (ADR 0010): `target="a48d8e2f-2e01-4be6-a6cb-4f7718a71e4b"`.
The id is what keeps a link working when the target's key changes, when the key is
reused, and in a project that cannot rewrite the links into it (ADR 0009). But a person
reading the raw Markdown, a merge request diff or a source comment cannot tell what the
link points to, and a person editing by hand has to copy the id from `tyr show`. In the
December 2026 agent trial, the session that edited files by hand wrote
`target="STK-OPR-2"`, got `dangling-link`, and found no command that fixed it.

`<tyr-ref>` (ADR 0015) already answers the same need for mentions in text: the target is
an id, and the content between the tags, the target's key, is tyr's to write and keep
current.

## Decision

- **A target written by key is fixed, not kept.** A link whose `target` is not an id but
  names exactly one item by key, unique field value or short id is an error,
  `link-by-key`: the link counts for nothing until fixed. The message names the id, and
  `tyr check --fix` writes it (and `project="…"` for an item of an external project). The
  stored link always holds the id. A target that names nothing stays `dangling-link`. An id
  that two items have, or that is no UUID, is not written: the key says which item is meant
  and the id would not, so the message says what to settle first.
- **Link text, opt-in.** With `link_text: true` in the model, a link carries its
  target's key (else short id) between its tags:
  `<tyr-link type="satisfies" target="a48d8e2f-…">STK-OPR-2</tyr-link>`. It is text tyr
  owns (as a reference's content):
  - `tyr check` warns `stale-link-text` when it is missing or differs from the target's
    key, and `tyr check --fix` rewrites only that text;
  - `tyr link`, `tyr create --link` and `tyr check --fix` (for a target written by key)
    write it;
  - the id alone decides what the link points to; the text is a label, so a renamed key
    makes it stale, never wrong;
  - it is not part of any fingerprint (ADR 0006): neither the target's nor the item's;
  - in documentation comments the tag is paired already; the text goes between.
- **Without `link_text`**, text a person wrote between a link's tags is left alone and
  not checked.

## Alternatives considered

- **Keys as link targets** (`target="STK-OPR-2"` kept as written). Rejected: a renamed key
  breaks every link to it; a reused key silently retargets them, with `check` clean; a
  project cannot rewrite the links other projects hold into it; history (`diff`, `log`,
  `review --list`) would compare links whose meaning shifts with the key. ADR 0010's
  reasons stand.
- **A `key="…"` attribute** beside `target`. Equivalent in content, but longer opening tags
  (more wrapping, ADR 0008), and text between tags is what code hosts show and what
  `<tyr-ref>` already uses.
- **Link text on by default.** Rejected for now: the first `check` after an upgrade would
  warn about every link in every project, and the first `--fix` would touch them all.
  Features are opt-in per project (ADR 0006). It may become the default of new projects
  (`tyr init`) later.

## Consequences

- People who edit files can write a link by key and run `tyr check --fix`.
- With `link_text: true`, raw files and diffs show what each link points to; a key change
  makes the texts stale in the files that link to the item, and one `--fix` rewrites them
  (`set` does it with the key; ADR 0015, amended 2026-12).
- Tag blocks grow by the key per link; opening tags are not affected.
