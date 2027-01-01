# ADR 0066: A diff limited by a query

Status: accepted (2026-12). Extends ADR 0050 (a query narrows what is shown), 0041 and 0058.

## Context

Release notes for one variant, or for the project that uses part of a product, need what changed
between two versions *in the requirements that apply to it*. `tyr diff` lists every change. A
script that asks each changed item for its fields as they are now misses what left the variant, and
an item that came in or went out because its document or the project's selection changed is no
changed item at all. A customer then loses a function and isn't told.

## Decision

`tyr diff --query` lists the changed items that the query finds in the old version, in the new
one, or in both.

- **Both versions are asked, each whole.** An item is asked as it was, in the project as it was, and
  as it is: its fields and derived fields, its document, links both ways, `selected()` of that
  version, other projects at the version that stands for it then (ADR 0058). `tyr list -q` in a
  checkout of a version finds the same items; so an obsolete item goes out.
- **What came in or went out is a change**, also of an item that didn't change itself, and is told
  with what did it. A field that did it is shown even where it is not asked for.
- **What is left out is counted, always**: changed items the query does not find, by type; items it
  finds that changed only in parts `--only`, `--field` or `-w` hide, with the parts; the models'
  changes. The query is named first.
- **Unknown is `incomplete`, never "nothing changed".** A version of another project that nobody
  names, a model that does not load, a field that one version's model lacks: the answer says so
  first and last, and no item comes in or goes out by it. A project whose model has nothing the
  query asks for is only named. A query that can match in neither version is refused.
- **The exit status is that of the whole diff**, and red when the answer is incomplete: a query turns
  no gate green.
- **Release notes are a draft.** `--markdown` groups the same answer by what it means to a reader, for
  the command line only: over MCP an assistant has the data. The counts stay in it as a comment;
  that it is incomplete is said where a reader sees it, since a comment is easily sent along unread.
  They keep their own text, with the escaping and the compared texts of a report (ADR 0074).
- **Where a new item's text stood is said only when it is certain** (SW-VCS-31), and by a query only
  of items the query finds: the notes go to a customer who may not know of the others.
- **A report takes no query** (ADR 0050). Its verdict holds for the project; for one variant, that
  variant's project makes its own.

## Turned down

- *Asking the new version only*: misses what went out and what was deleted; the old one only: what is
  new.
- *Asking only the changed items*: misses those their document or a selection moved.
- *`tyr report --base --query`, or a section "for this variant"*: an archived file would hold a query
  nobody reviewed, beside a verdict it doesn't limit.
- *`log` and `impact` with a query*: a log would read two whole versions for each commit; `impact`
  says what to look at again, and hiding a changed item there hides work.
- *Hiding changed links and reviews by default*: the same command would mean two things. `--only text
  --field needs` leaves them out, and they are counted.
- *`--type`*: `type == "req"` says it.
- *A variant's name as an argument*: tyr knows no variants (ADR 0047), only what the model says.

## Consequences

Such a diff reads both versions whole and costs about twice a plain one. An answer that is
incomplete because a project's versions are not known stays so until the model names them. The
terminal and web UIs show the diff without a query, for now; the core returns all they would need.
