# ADR 0064: Links pointed at another item

Status: accepted (2026-12). Extends ADR 0006 (review) and ADR 0052 (many items in one change).

## Context

When a requirement is replaced or split, the links to it have to lead to another one. That took two
commands, `tyr link` and `tyr unlink`, with a moment in which the check failed or both links stood
there. The new link was born reviewed (ADR 0006), since somebody who writes a link has its target in
mind. Pointing 40 tests at another requirement is no such reading, and a link that looks reviewed
and is not is the one nobody finds.

## Decision

- **An argument of `link`, not an operation:** `tyr link FROM… [LINKTYPE] TO --instead-of OLD`. The
  result is a link, and people look for it there.
- **With it every word before the link type and TO is a source.** There is one TO, since a link leads
  to one item. Plain `link` and `unlink` keep their order, in which several words after FROM are
  targets: turning it round would change what calls do today.
- **In place:** one tag for another in one write, so no link is missing for a moment, and the others
  keep their order.
- **Never reviewed**, whatever the old link had, also when both targets read the same, and without a
  flag that says otherwise. The answer asks for the review. Where the type is not reviewed, the
  check has nothing to ask with later, so the answer says to read both items.
- **All or nothing.** A source named without the link is an error, as for `unlink`; one that a query
  finds is counted, since a query describes and does not name. A target no found item links to is an
  error too.
- **A link that is there already stays byte for byte**, with its own review, and only the old one
  goes. There are never two of one type to one item.
- **Only what surely leads to OLD is moved:** a link into a project that is not available may be to
  another item of the same id. An id that is gone and written with several projects is refused, with
  each `PROJECT:ID`, and so is a word that is both a link type and an item.
- **Attributes tyr does not know belong to the old link**, such as who reviewed it: they are not taken
  over, and the answer names them.
- **The message of a link to an obsolete item gives this one step.** For a link whose target is gone
  the first advice stays to bring the item back: there it was most often lost by mistake.

## Alternatives turned down

- **`link` and `unlink`, better explained:** two writes, a moment with both or neither, and the new
  link reviewed by nobody.
- **An operation `relink`:** a new word, the same arguments again, and another tool that every MCP
  session reads.
- **`unlink … --and-link NEW`:** what results is a link.
- **A flag that marks the links reviewed:** `tyr review` does that, after the reading.
