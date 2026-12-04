# ADR 0006: Suspect links (proposed, not built)

Status: proposed (2026-12). Nothing of this is built yet. New features must keep it possible.

## Context

In safety standards (ISO 26262, IEC 62304, DO-178C) a trace link is only as good as the
review behind it. When an upstream item's text changes, every link to it must be reviewed
again: the downstream item may no longer satisfy the changed requirement. Tools mark such
links as *suspect* until someone confirms them.

## Decision (intended design)

- A link records what its author reviewed: a fingerprint of the target's text,
  `<tyr-link type="refines" target="…" reviewed="sha256:…"/>`. The fingerprint is a hash of
  the target's cleaned text (`formats::clean_block` output, which ignores comment markers,
  indentation and line endings) and its field values, so that reformatting does not make
  links suspect.
- `tyr check` reports a link whose target's fingerprint differs as `suspect-link` (a
  warning; projects can make it an error in CI). Links without a fingerprint are not
  suspect, so existing projects are unaffected until they opt in.
- `tyr link --review FROM [LINKTYPE] TO` (and a TUI action) refreshes the fingerprint after
  a review. `tyr create` and `tyr link` write a fingerprint when the model asks for it
  (a per-link-type `review: true`).
- `tyr impact` (git) already lists what a change touches and what lies downstream. It is the
  reporting half of this design and works without fingerprints.

## Constraints on other features, kept now

- Edits keep attributes tyr does not know, on every tag, byte for byte (SW-EDIT-2, tested
  in `edit.rs`). A fingerprint added by a later version or another tool survives.
- Link attributes are free for this use: the parser accepts unknown attributes on
  `<tyr-link>` without a diagnostic.
- Text normalization lives in one place (`clean_block`), which a fingerprint would use.
- Diagnostic codes are an enum with a reference page; a `suspect-link` code fits in.
- Marking an item obsolete (`tyr obsolete`) only adds or removes the `obsolete` attribute
  on its open tag and leaves its links, with any attributes on them, untouched. A link to
  an obsolete item is already reported (`link-to-obsolete`); a fingerprint would not need to
  change for it.

- Links into external projects (ADR 0009) carry a `project` attribute beside `target`. A
  fingerprint fits beside both, and matters most there: the other project changes on its
  own schedule.

## Consequences

- When built, suspect links need no change to the file format beyond one attribute, and no
  storage outside the files.
- Until then, `tyr impact` covers "what does this change affect" for projects in git.
