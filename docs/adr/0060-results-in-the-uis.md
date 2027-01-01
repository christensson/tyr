# ADR 0060: Results in the UIs

Status: accepted (2026-12), amended the same month: what a run says of an item also stands beside that
item, and the files can be named in the UI. Extends ADR 0044 (events), whose rule stands: events are read only
from files a person names. Uses the rows of `tyr events --summary` and the version of ADR 0059.
ADR 0063 amends it: a named run's counts may also stand where a UI says how far the project is.

## Context

`tyr events` says what a run leaves open and why. Whoever has to act on it then looks up the
requirement, its test and the line in the log, each by hand, while the terminal and web UIs show
the first two and know nothing of the run. The danger of showing it there is that a UI stays open:
a result file, a test, a requirement or the model changes under it, and a pass that is out of date
looks like one of now.

## Decision

- **A view of Check, Results, beside the problems and the coverage** (`z e`), **and a part of the item
  pane for the one item read there.** Nothing of a run stands anywhere else: no mark on an item in a list
  or tree, no count in the header. The check is the same whatever files are named.
- **The item pane judges nothing by itself** (`results/by_item.rs`): it looks the item up in the run judged
  last. It has no pass without its doubts: how old the judgement is, that it is not the evidence, that it may be
  out of date, that the run has problems. A test shows the requirements it counts for, with their
  status: its own pass is not theirs. An item the run does not name is said to be so. Judged at a
  version, it stands beside the item of now: where that read otherwise then, the pane says that the
  verdict is for another text and how to see the change, and never shows the old text, which could be
  taken for the one that is edited there (2027-01-01).
- **The files are named by a person**, for one start (`tyr events PATH… --tui`, `tyr tui --events PATH`) or
  in Check's Results, in one line read as a shell reads it (`results/naming.rs`), never found or
  configured. The scan and `tyr check` never read them. A line that is refused changes nothing.
- **The view is not the evidence and says so, always**, with the command that gives it. It says
  "nothing open", never `ok` or ✓. A UI stays U6, reading, which is not classified.
- **One source, in the core** (`api/events/results.rs`): the verdict, the lines above the rows, the
  rows and their order, with every item and target judged in a row. A UI draws them, and maps a row
  to the item of now by its id.
- **When an answer is out of date is the core's to say too** (`Files`, `Watch`): a file changed,
  came, is gone or is back, or the tag or branch of `--head` moved. The UI looks every 2 s while files are named. What it shows says that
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
  browser reads through the core), and only for the project it was started in. The server looks at the files
  while a window is open and judges when one asks; an answer to an earlier question than the present one
  says that it may be out of date.
- A browser tab names files for itself: it keeps the line (`sessionStorage`) and sends it with each question,
  and an answer about another line or item is not shown. The server numbers the windows (`Hello::window`),
  looks at a list of files while a window that named it is open, tells only those windows of its changes, and
  takes four lists besides that of the start. A signed-in browser can thereby have any file read that the user can,
  as it already could with the operation `events`.
- A tab names the version with the files (`--head` of `tyr webui` for the start), and sends both with each
  question; the server knows a run by the two together, so windows that name both share one judgement, and
  each pair is one of the four lists. The answer says at which version it was judged, and every place that
  shows a verdict of it shows that too, a folded heading included. The core says which commit the run was made
  on where it can be judged there (`Results::made_on`, the same finding as the advice of
  `events-other-commit`): the view offers that and works out nothing.
- One item's results are asked for by themselves (`item`), from the run the server judged and keeps: the whole
  answer is 1 MB for 5,000 rows. Going on to another item does not end a judgement, which would begin anew
  each time.
