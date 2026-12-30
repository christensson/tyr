# ADR 0062: Test items leave their comment, never code

Status: accepted (2026-12). Amends ADR 0019 (moving), whose rule it shares.

## Context

`delete` refused items in source files, since tyr can't parse every language. `move` took them out
all the same, and could take code along. A test that is deleted leaves its item behind, or
its item goes by hand; either way nobody is told that a requirement lost its last test.

## Decision

- **An item is taken out of a source file by whole comment lines**, by `delete` as by `move`, with
  one function (`edit/leaving.rs`).
- **What goes is decided by a rule; whether it may go by a check that doesn't depend on the rule**:
  the text outside comments must be the same before and after, byte for byte. It stands in front of
  every write.
- **Where the lines hold anything else**, or where removing them could change how the next line is
  read, tyr refuses, names the line and writes nothing. `--force` does not change that.
- **The function stays and is named**, when it reads as a test and has no other item. An emptied
  source file stays.
- **For each link that goes, the answer says how many others are left**, for Markdown items too:
  this is the moment to see that a requirement lost its last test.
- **The question a UI asks first is the core's** (`api::delete::look`): the same sentences in the
  terminal and the browser, and the same refusals before anybody confirms.

- **A test that isn't there is told in the coverage too** (`no-test-function`: deleted, never
  written, or below `#if 0`). The requirement stays covered, since the link is there and the check
  reads names, not code; `coverage` names it, and `--strict` fails. What only a build can tell
  (`#ifdef`) is never called gone.

- **A released item in a document is refused without `force`** (added 2026-12): with `vcs: git`, one
  whose id stands in a tag. By id, not by file or key, since both change; in every tag, since a
  project may tag a patch of an old version last. The answer names the tag and `tyr obsolete`. A
  test's item goes with its function, also after a release. Where it can't be known (a shallow
  clone), the delete goes on and says so: a refusal there would refuse every draft.

## Alternatives turned down

- **Deleting the function too:** it is code, and where it ends can't be known in every language.
- **Parsers per language:** many dependencies, and the check needs none.
- **Deleting the tags and keeping the words:** the text would read as a description nobody wrote
  as one.
- **Removing the emptied file:** a build may name it.
- **Released by a field's value** (`status: released`): each model names it differently, and it can
  be forgotten; a tag is what was given out.

## Consequences

- Some items can only be deleted in an editor; the message says where.
- The check is as good as tyr's reading of comments and strings.
- A comment that a tool reads, above the item, then stands above the function.
