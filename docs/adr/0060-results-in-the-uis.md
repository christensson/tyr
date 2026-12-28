# ADR 0060: Results in the UIs

Status: accepted (2026-12). Extends ADR 0044 (events), whose rule stands: events are read only
from files a person names. Uses the rows of `tyr events --summary` and the version of ADR 0059.
ADR 0063 amends it: a named run's counts may also stand where a UI says how far the project is.

## Context

`tyr events` says what a run leaves open and why. Whoever has to act on it then looks up the
requirement, its test and the line in the log, each by hand, while the terminal and web UIs show
the first two and know nothing of the run. The danger of showing it there is that a UI stays open:
a result file, a test, a requirement or the model changes under it, and a pass that is out of date
looks like one of now.

## Decision

- **A view of Check, Results, beside the problems and the coverage** (`z e`). Nothing of a run
  stands anywhere else: no mark on an item, no count in the header. The check is the
  same whatever files are named.
- **The files are named for one start** (`tyr events PATH… --tui`, `tyr tui --events PATH`), never
  found, kept or configured. The scan and `tyr check` never read them.
- **The view is not the evidence and says so, always**, with the command that gives it. It says
  "nothing open", never `ok` or ✓. A UI stays U6, reading, which is not classified.
- **One source, in the core** (`api/events/results.rs`): the verdict, the lines above the rows, the
  rows and their order, with every item and target judged in a row. A UI draws them, and maps a row
  to the item of now by its id.
- **When an answer is out of date is the core's to say too** (`Files`, `Watch`): a file changed,
  came, is gone or is back, or the tag or branch of `--head` moved. The UI looks every 2 s while the view is shown. What it shows says that
  it may be out of date from the moment a change is seen until it is judged again. The same holds
  for a change of the project or its history, and for a view shown again before its files were looked at.
- **What is written still is waited for**: files whose time lies less than 2 s back are judged once
  they stay as they are, after at most 15 s. A run cut short is an error of its own.
- **Files gone show the refusal of `tyr events` and nothing else**, never the last results. So
  does one of two patterns that finds nothing: half a run would look like all of it.
- **Judged on a thread of its own**: no key waits for it. What earlier commits held is kept from one
  judgement to the next, for a few commits.
- **Nothing is judged by a project that is not the one on disk**: while that does not load, the view
  says so beside what it showed.

## Alternatives turned down

- **Files named in the model or in the user's settings, or found by the scan**: a check would
  depend on what logs lie on a disk, and old results would come up unasked.
- **A perspective of its own**: the question is Check's, what is open.
- **Marks on items everywhere**: a pass seen without its run, version and time is what this must
  avoid.
- **The rows written as an operation's JSON and read by name in each UI**: a second place where
  words and order are decided.

## Consequences

- A run on a machine whose log never arrived is not known to a UI either: the model's expected runs
  (ADR 0055) name it.
- The web UI shows the same view from the same functions (`Shown`, which the server writes and the
  browser reads through the core). Which files it shows is said on the command line that starts it and
  by no request, and only for the project it was started in. The server looks at them while a window is
  open and judges when one asks; an answer to an earlier question than the present one says that it
  may be out of date.
