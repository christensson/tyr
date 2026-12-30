# ADR 0052: Many items in one change

Status: accepted (2026-12). Extends ADR 0002 (hints), ADR 0003 (one operation, every front
end) and ADR 0006 (review). Extended by ADR 0064 (links pointed at another item).

## Context

Every write changed one item: approving the 300 requirements of a release, or renaming a
status, took 300 commands, each scanning the project, or a search and replace in an editor
past the model's checks. `create`, `delete` and `move` took several items; `set`, `link` and
`unlink` did not, and nothing took a query.

## Decision

- **The same operations, with more items.** `set` takes `items` or a `query`, `link` and
  `unlink` several items on both sides (`link` also a `query` for the sources), `move` a `query`. No
  operation `bulk` beside them. One item named answers as before (`SetResult`,
  `LinkResult`); several items or a query, also one that finds one item, answer with the
  counts and the changes grouped by value. The arguments decide, not the number found.
- **A query finds what `tyr list -q` finds**, in the project of the call only. Obsolete
  items are left out and counted, unless the query uses `obsolete`. Finding nothing is an
  error: a change was asked for, and a misspelled query must not read as done.
- **All or nothing.** Every item is checked before a file is written, and the refusal names
  those in the way. A file that cannot be written, or read back as asked, puts back every
  file written before it. Half a change is the worst answer: nobody knows which half.
- **`check` looks first**, an argument of `set`, so that every front end has it: the
  same answer without a write, with the number of reviewed links that would turn suspect.
  It says nothing about `tyr check`'s other findings, which are known after the write.
  `link` and `move` have none: a new link turns no other suspect and `unlink` takes it back,
  and a move leaves every link as it is.
- **No undo.** Version control has one, and a project without it has the preview. An undo of
  tyr's own would need a journal beside the files, wrong once somebody edits them.
- **Links turn suspect as with one item** (ADR 0006): a renamed value of a field that counts
  is a change of what the reviewer saw. The preview says how many. `suspect: false` is the
  model's way to say a field does not count.
- **Several links are written without a fingerprint** (added 2026-12): one item to several targets,
  several items to one, and all that a query finds. Nobody read each pair, which is what ADR 0064
  says of pointing many. One item named for one target stays reviewed when written, and so do the
  links of `create`, where each item brings its own. Where a UI's form asks once for the link of
  several new items, they wait too.
- **Links that are there already are counted, not refused**, when linking many: "all of
  these shall refine X" is then true whichever had the link.
- **A link to remove that is not there refuses the call**, naming the pair (it was counted at
  first). `tyr unlink T-1 T-2 R-1` reads as one source and two targets; meant as two sources
  it removed one link, counted the other pair and ended with 0, so T-2 kept its link unseen.
  The refusal gives the commands for that. A link whose target is gone, obsolete or in a project
  that is not available is there, and is removed. (Added 2026-12: with a `query` for the
  sources, the items without such a link are counted, and a target that none of them links to
  is refused; pointing links at another item follows the same rule,
  [ADR 0064](0064-links-pointed-at-another-item.md).)
- **One pass per file** (`edit/many.rs`): a file is parsed once however many of its items
  change, and written once, with the bytes the changes one by one would write. When keys
  change, the references that show them are in the same write (ADR 0015).

## Alternatives considered

- **Go on with the items that can take the change.** Rejected: the caller would have to
  compare lists to learn what is left; leaving the refused ones out of the query says it.
- **An operation of its own (`tyr bulk set …`).** Rejected: a second set of words for the
  same change, and another tool in every MCP session.
- **A confirmation question on the command line.** Rejected: a script and an assistant cannot
  answer it. The UIs show the preview before their button.
- **Keep reviewed links current through a renamed value.** Rejected: tyr cannot know that
  only the word changed.

## Consequences

- Between the look and the write the files may change; the write checks everything anew and
  its answer says what it did.
- The changes are listed for at most 50 pairs of values: giving 300 items a new key each
  shows 50 and the number of the others.
