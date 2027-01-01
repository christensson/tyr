# ADR 0018: Keys written as plain text

Status: accepted (2026-12). Amended by ADR 0006: `check --fix` also writes a fingerprint of
an older form that still matches in the current form.

## Context

A `<tyr-ref>` (ADR 0015) keeps a mention of another item current: its target is an id,
its text is the target's key and a link to it, and `check` reports it when the target
changes or disappears. But people and assistants write keys as plain text ("see
SW-BRK-1"), and nothing finds them: in the December 2026 trials both sessions wrote
plain keys in item texts and documents, and a renamed or retired key left those mentions
wrong with the check clean (finding 12). Turning a mention into a reference by hand takes
`tyr ref FROM KEY` per mention.

## Decision

- **Opt-in, per project: `plain_keys: warn | fix`** at the top of the model. Absent, keys
  in text are not looked for (features are opt-in, ADR 0006): a project that writes keys
  in prose on purpose sees no new warnings after an upgrade.
- **What counts as a plain key:** a word (letters, digits, `_` and `-`, as `tyr ref`
  reads a mention) that is exactly the key of an item of this project, in an item's text
  or, in Markdown, in a document's prose between items: where `tyr ref` could write a
  reference and nothing else reads the word. Not in tags, code, links, URLs, paths, HTML,
  front matter, headings (an anchor would change) or existing references, and not an
  item's own key in its own text. What is code, a link, a heading or HTML is what Markdown
  reads as such, over several lines, in lists and quotes too. Obsolete items are left alone on both sides: their key
  in a text is history, and their text is released. Keys of external projects are
  not looked for: the same key may name items in several projects, and their text is
  theirs.
- **`warn`:** `check` warns `plain-key` at the mention, naming the item and the `tyr ref`
  command that writes the reference.
- **`fix`:** the same warning, and `check --fix` writes each mention as a reference by key
  (`<tyr-ref target="KEY"/>`), which the reference fix that follows turns into the id and
  the key as text (ADR 0016). Every mention becomes a reference, not only the first.
- **Reviewed links stay as they were.** A reference counts in an item's fingerprint by
  its target (ADR 0006, 0015), so the fix would make the reviewed links to an item whose
  text it changed suspect, though a reviewer reads the same text. `check --fix` records
  again the fingerprint of each such link that was current before the fix; a link that
  was already suspect stays so. This is the one place tyr writes a fingerprint without a
  `tyr review`, and only for a change that is its own. Links from other projects are not
  this project's to write: they turn suspect.
- **On request, without the setting** (2027-01): `tyr ref FROM --all` does the same for one item, or a
  file and its items, and keeps reviewed links the same way, since a person who converts twenty keys
  would else review twenty links again for a text that means the same. It writes all or nothing, and
  refuses when a mark that was current cannot be written again. It leaves and names a key that an item of
  a listed project has too: the person is there to say which is meant. A `tyr ref` of a single mention
  still makes those links suspect: its `--mention` and `--show` can change what is read.
- **Fields are left out for now:** a field value is data the model types; a key there is
  a link in disguise and a later change.

## Alternatives considered

- **On by default.** Rejected: every project with keys in prose would get warnings at
  once, and with `fix` every document would be rewritten by the first `--fix`.
- **Only the first mention per text.** Rejected for now: which mention is "first" changes
  as text is edited, and a reader expects each mention to link; a dense text can turn
  the rule off.
- **A separate command.** Rejected: `check --fix` already settles what tyr writes, and an
  assistant in file mode (ADR 0017) runs it after every edit.

## Consequences

- With `plain_keys: fix`, an assistant or person writes keys in prose and one `--fix`
  makes them references, kept current from then on.
- Check reads the documents again to find mentions when the setting is on, once per file
  with what is not prose found in one pass over it.
