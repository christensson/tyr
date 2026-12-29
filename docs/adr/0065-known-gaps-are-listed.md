# ADR 0065: Known gaps are listed, not dated

Status: accepted (2026-12). Extends ADR 0011 and 0049.

## Context

A new rule asks for its link from every old item at once. CI runs `--strict`, on which warnings
fail too, so `warn` gives no soft start, and a required field has none at all. Teams then leave
the rule out, or write an exception that lists the keys, which takes the items out of the total:
the rule reads 100 %.

## Decision

A project may list the gaps it knows in `tyr-known-gaps.yaml` beside its model: what is missing,
in the words of the rule, why that is accepted, and the items by their full ids. Only missing
links of a rule and missing required fields can be listed.

- **Such a gap gives no error and no warning, with `--strict` too.** It stays in the rule's total,
  is never covered, and is told with its reason in every report. The last line of `check` counts
  it, and that of `coverage` begins with `known gaps:` when no other is left. A gap that is not
  listed fails as before.
- **An entry is about one rule.** Its `missing:` holds the direction, the link names and the types
  at the other end; a rule in which one of them changed is another rule, whose gaps are reported.
  tyr names the nearest rule and matches none by guess.
- **A mistake in the file accepts nothing.** Read as empty in part, a merge or a slip of the
  hand would decide what is accepted.
- **The list only shrinks by itself.** An entry whose gap is closed is a warning, which fails
  `--strict`, and `check --fix` takes it out: a link removed a year later would else be forgiven
  unseen. Where another machine may see the gap open (a link in a project that uses this one, a
  project not available, a file not read) nothing is taken out.
- **A person accepts.** `tyr known-gaps --add` takes today's gaps of the rules it names, with a
  reason. No MCP tool does, and no UI: an assistant proposes the command.
- **`report --base` never calls an accepted gap closed**, and lists each new entry with the
  weakened rules.
- **A link from a test that isn't there closes no gap** (`no-test-function`). Else `check --fix`
  would forget an accepted gap for an item that nobody wrote a test for.
- **What leaves the list is named with its reason**, and a gap opened again before the next commit
  is told with the reason at HEAD and the command. tyr never writes it back: a person accepts.
- **The list is about the check of the project it stands in.** It is never taken with the
  definitions of another, and `tyr events` does not read it: a known gap is no evidence.

It is read with the model wherever that is (`Model::known_gaps`): at a revision as the revision
has it. `known_gaps.rs` is the only place that decides what it accepts.

## Turned down

- *A list in the model*: hundreds of ids in the file that explains the rules, conflicts with every
  model change, no place for the gaps of a rule taken from another project, and an older tyr
  refuses the key, where it only reports the gaps of a file it does not know.
- *A date or a revision (`since:`)*: needs the history, which a project may not have, and guesses
  what is new when an item is moved.
- *A mark on the item*: any author could accept, in any file, and nobody could own the whole.
- *A third severity*: new gaps would pass too.
- *`except`*: says that the link is not needed.
- *A due date*: the same files would pass today and fail tomorrow.
- *Any finding*: a wrong value or a broken link is a mistake, not a gap.

## Consequences

The file is reviewed like the model; a team can give it an owner on its code host. Two branches
that take out neighbouring lines conflict in git: take either side and run `tyr check --fix`. A
rule whose types change needs its `missing:` line edited, or its gaps come back. A release that
must have none asks `tyr known-gaps --strict`.
