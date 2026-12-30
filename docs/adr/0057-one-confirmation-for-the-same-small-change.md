# ADR 0057: One confirmation for the same small change

Status: accepted (2026-12). Adds to ADR 0006 (suspect links), which stands.

## Context

A value renamed in the model, a new prefix of the keys or a chapter moved a level down makes
dozens of links suspect at once. Each target's change is the same and means nothing new, but
tyr asks for a look at each. People then confirm all of them unread (`tyr review .`), and a real
change passes with them.

## Decision

Such links stay suspect: tyr cannot know that only the word changed. But links whose targets
have only the same small change since their review are listed as a group, and one person's look
at the change confirms the group (`tyr review --group ID`).

- **Small is a closed list:** a name of the model (a value, a field, an item type) replaced by one
  that is new in it, the key, the level of all headings, the line breaks and first indentation of
  paragraphs. The same new value given to many items, where both values were there to choose from
  (`should` to `must`), is a decision about each and never a group, also when the model had both
  for only one commit between. A rename made in steps (the new value added, items changed, the
  old one removed) is therefore judged one by one. So is one name split in two, two made one, or
  two renamed at once: which item got which is a choice. Where the history cannot tell (a shallow
  clone, a model that does not load and holds both words), nothing counts as renamed.
- **Each member is proven, both ways.** With the changes taken back the target must have the
  fingerprint the link records, by the model that gives it; with the changes made to the reviewed
  version it must have today's, by today's model. The first catches what the comparison
  overlooked, the second a field that counts only since. A target whose reviewed version is not
  found is in no group.
- **A break is only a break where Markdown says so.** Breaks are compared by joining lines of
  plain paragraphs. A line that could be read as the start of a list, table, quote, code, tag or
  heading, or that ends in a hard break, is not joined, nor any line of a text with HTML, though that leaves some harmless
  rewrapping to be judged alone.
- **A group is named by a hash of all it holds:** its links, their recorded fingerprints, the
  targets' fingerprints now, and the change. Nothing is stored. Confirming works the groups out
  again under the write lock; when none has the id, nothing is marked. So a confirmation counts
  only for what was shown, as `--expected` does for one link (ADR 0006).
- **A group holds links written in one project.** Their targets can be in several, each judged by
  its own models. Links that other projects write are grouped, listed and confirmed there, where
  the review is recorded.
- **Over MCP nothing confirms a path.** `tyr_review` marks the links of one item, those of several
  to one target, or a group. A path, a query, or several items without a target is refused, with
  the way that works: one call would confirm every suspect link of a project, and tyr's own skill
  told assistants to make it. It is a guard rail, not a lock: an assistant with a shell can run
  `tyr review .`, which stays, for a person (added 2026-12).
- **Groups are listed whole** whatever `--limit` says: a person confirms what is listed.

## Alternatives

- A new form of fingerprint without the key, the heading levels and white space: every stored
  mark would change, and a renamed value would still make each link suspect.
- `tyr set --keep-reviews`: it confirms links before anybody looked.
- Grouping equal words changed in texts: "5 s → 6 s" means something else in each requirement.
- Grouping by the field that changed, whatever its values.
- A mark in the file that a link was confirmed in a group: the commit shows it.
- Keeping the group's list in a file between the look and the confirmation.

## Consequences

- Groups need version control, and the reviewed version in the history. Without either, links
  are judged one by one, as before.
- `tyr review .` still confirms everything named, unread; ADR 0052's rejected "keep reviewed links
  current" stays rejected.
- Listing reads every model of the history once when a value, field or type was renamed. A front
  end that keeps running remembers, in memory, what it found for a link's target, fingerprint, last
  commit and model, so that marking one link does not read it all again; what is confirmed is still
  compared with the files under the write lock.
