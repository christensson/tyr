# ADR 0028: Search builder: groups, and/or, not, functions

Status: accepted (2026-12).

## Context

The Search builder (ADR 0025) built one flat list of conditions joined by a single
all/any switch, wrote CEL and read back only the exact text it had written. Links were one
pseudo-field with four comparisons. A user could not mix and with or, negate a condition,
nest conditions, or count anything, and a query typed by hand with a pair of parentheses
sent the builder back to an empty start.

## Decision

- **A tree.** The builder is a root group. A group holds rows, each a condition (negated
  or not) or a group of its own, and each joined to the rows before it by and or or. The
  first row's joiner is unused; it follows the second's, so that a group of one joiner
  stays so as rows move.
- **CEL's precedence, shown.** And binds tighter than or, as in CEL: a group's rows form
  or-terms, each a run of rows joined by and. The UIs mark such a run with a bracket, and
  the plain words (`describe`) put it in parentheses.
- **A quantifier derived, not stored.** "All of" is a group whose joiners are all and,
  "Any of" all or, "None of" and "Not all of" the same negated; a group that mixes the two
  is "Match" or "Don't match". Choosing a quantifier sets every joiner and the negation.
  The quantifiers the user named were preferred to a separate not switch per group.
- **Writing.** A nested group is written in parentheses, a negated group or condition as
  `!( … )`. A group that mixes and with or is written by precedence without parentheses
  around its and-runs (`A && B || C`): CEL has one text for "a group mixing and with or"
  and for "an Any of group holding an All of group", and only the bare form lets each read
  back as what was built. Incomplete conditions and empty groups are left out.
- **Reading any query of the builder's parts.** `from_cel` parses
  `expr := and ('||' and)*`, `and := unary ('&&' unary)*`,
  `unary := '!' '(' expr ')' | '(' expr ')' | condition`. Every condition must be one the
  builder knows, written exactly as it writes it (compared token by token), so that a
  number is never read where text was written and nothing is guessed. This replaces ADR
  0025's "exactly what it wrote": a query typed by hand with `&&`, `||`, `!( )` and
  parentheses now opens as its tree. Its meaning is kept exactly; where applying would
  write it otherwise (parentheses, spaces aside), the UIs say "Applying rewrites it as: …".
  A query wholly in parentheses or wholly negated is the root group itself; a negated
  group of one condition reads back as a negated condition (the same text). Anything else
  is still "written by hand: the builder starts over".
- **Depth.** The model allows any depth (the reader gives up past 32, to keep the stack
  safe). The UIs offer four levels, the root included, and say so at the limit: deeper
  queries are seldom read correctly by people.
- **Functions in sections.** The field list is ordered and labelled in four sections:
  this item (type, key, title, text, file, obsolete, the model's fields), counts (the
  number of values of a multiple field, of links, of links of a type), its document (the
  document's key, title and fields, `doc.…`), and other items (links: has a link of a type,
  is linked from by a type, reaches or is reached by an item, is linked directly with an
  item). The web UI shows them as `<optgroup>`s, the TUI's picker as headers that cannot be
  chosen. Conditions on links read as sentences, so the field names the relation and the
  comparison is not shown when there is only one.
- **Both UIs.** The web UI draws groups as boxes with a guide line, a joiner select per
  row, a not chip, a row menu and drag and drop by a handle; the TUI draws the same tree
  with guides and moves rows by keys (no drag and drop, no menu), so that a query built in
  one never ends in a dead end in the other.

## Consequences

- The builder opens on most queries typed by hand, not only its own.
- A builder written by older tyr reads as before: its flat text is a valid tree.
- The help on searching gained a grouped example and a count; `related`'s help says it
  checks direct links, which it always did.
