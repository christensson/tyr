# Terminal UI

The terminal UI shows a project's items with their links and what `tyr check` finds, and
changes them, without leaving the terminal. It has the perspectives, words and checks of the
[web UI](web-ui.md).

## Start it

```sh
tyr tui                  # in the project's directory
tyr tui SW-BRK-1         # start on an item; `tyr show SW-BRK-1 --tui` does the same
tyr tui --readonly       # change no file
```

`?` shows every key, starting with those of the current view, and the last line of the
screen the most useful ones; `q` quits. The [Keys](#keys) are below.

Other commands open their own view with `--tui` and the same arguments:

- `tyr doc --tui --containing ITEM` starts on the item in the Document perspective;
- `tyr list -t sw_req --tui` opens the tree filtered;
- `tyr trace ITEM --down --tui` starts on the item, its downstream list selected;
- `tyr check requirements/software --tui` and `tyr coverage --tui` open Check;
- `tyr review --tui` opens Review, `tyr impact --base main --tui` Impact;
- `tyr log --tui` and `tyr diff --tui` open the Log, and `tyr model --tui` the Model.

The terminal UI needs a terminal: when standard input or output is not one (a script, an
agent, a pipe) it refuses to start, and an agent shows the user places with `tyr point`
instead. It stops when its terminal goes away (the window closed, the tmux session killed),
also where SIGHUP is ignored. `kill PID` (SIGTERM) on Linux and macOS ends it as `q` does, with
your terminal as it was; a second one ends it at once.

## The screen

The screen shows the focused item between its upstream and downstream items, with its text
in a pane below (or beside it: press `s`).

Upstream and downstream follow each link type's `direction`. Every row shows the item's key
and title, with its status at the right edge. In the two link lists a row reads from the
focused item, as in `tyr show`: it starts with the link type and an arrow telling which item
the link is written in, so `refines → SYS-BRK-1` means the focused item refines SYS-BRK-1,
and `verifies ← Measures the time …` that the test verifies the focused item. A link the
focused item writes to an obsolete item is listed too, faint and `(obsolete)`; one that an
obsolete item writes to it only with `z o`.

The left pane shows one of eight **perspectives**; the focused item, its links and every key
stay the same in each, except in the Review, the Log and the Model, which have panes and
keys of their own.

| Key | Perspective | For |
|---|---|---|
| `1` | [Browse](#browse) | walking from item to item along the links |
| `2` | [Document](#document) | reading a file as a document |
| `3` | [Search](#search) | finding items, and reading several together |
| `4` | [Check](#check) | the problems, the coverage of each rule, and the results of a test run |
| `5` | [Review](#review) | links whose target changed |
| `6` | [Impact](#impact) | what a change reaches |
| `7` | [Log](#log) | the history, and what changed |
| `8` | [Model](#model) | what the model allows and requires |

The numbers are the same in every project; a perspective the project cannot use leaves its
number unused. `3` to `6` (Search, Check, Review, Impact) select the focused item's row when
it has one; else the row selected there last stays, and its item is focused.

### Rows and marks

The header counts errors, gaps and warnings (a gap is a [missing link](model.md#coverage)), and apart from them [known gaps](#check) (`10 known` where there is little room).
A count that has no room is left out whole, the errors last, and the header ends in `…` (only the
number of items, at the end, may go without it): a wider terminal shows it, and Check (`4`), whose tab keeps the number of all problems.

Wherever items are listed, a mark says what an item has:

- `✗`: an error, or no link where the model requires one;
- `!`: a warning, or no link where the model only wants one;
- `~`: a change since Impact's base;
- `●`: a change by an agent or on disk that you have not looked at.

A link an item lacks is named in the pane where it would be. What an action did, or why it
did nothing, stands in place of the keys at the bottom until the next key; a message longer
than the line takes up to three rows there.

Linked items of [external projects](several-projects.md) appear marked `↗` and with their
project id. You can walk to them, find them in the search, link to them where the model
allows, and open them in your editor; they are not changed from here. With external
projects, the tree's top rows are the projects: this one unfolded, each other one marked
`↗` with its number of items, or why it is not available; beside the row of another project
stands the command for [its own page](#how-far-the-project-is). The tree follows the focused item
into its project, and the header names that project. A query filter runs in each project,
as `tyr list --project ID -q` does, with a note where it cannot; the quick filters and the
paths given to `tyr tui` are this project's, so other projects then show whole, or not at
all under a quick filter. In Document, the outline of another project's document lists that
project's files. `P` selects the row of the focused item's project.

The item pane shows a derived value as `ref = BRK-CHS-007` and a value of several lines by
its first 4 lines, then how many more there are; Document shows one the layout places before
or after the text as a block under its name.

### Narrow the tree

`f` filters the tree: by type, by status, items with a problem, items changed since the
version [Impact](#impact) compares with (**Changed since the last commit**), links to
review, or a CEL query you write (the query language of `tyr list`). `F` removes the filter.
The web UI can also show only the items marked `●` (**New since you looked**); the terminal UI
has no such filter.

### Small terminals and the mouse

On a terminal under 120 columns the tree starts hidden (`t` shows it); under 80 the panes
stack. Under 90 columns the lists of Check, Review and Impact stand above the panes, as wide
as the terminal; `t` hides them. Under 20 rows those of Check and Impact stay beside the panes.
The footer shows the keys of the current view, and `?` all of them.

The mouse works too: click a row to select it (a selected link-list row: to walk there), a
tab to switch the perspective, a link to open it; the wheel scrolls the pane under the
pointer. While the terminal UI has the mouse, hold Shift (Option on macOS) to select text,
or press `M` to give the mouse back to the terminal. `tyr tui --no-mouse`, or
`tui: {mouse: false}` in [your
configuration](configuration.md#your-configuration-tyr-configyml), starts without it.

### Text and Markdown

The text pane shows an item's text as Markdown, as `tyr show` does: CommonMark (headings,
emphasis, code, lists, quotes, links, rules) and the extensions GitHub and GitLab both
support: tables, task lists, strikethrough, alerts (`> [!NOTE]`, `[!TIP]`,
`[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`, in any case and with an optional title) and
footnotes (`[^1]`, listed at the end of the text) and bare web addresses
(`https://…`, `www.…`) as links. A formula within a line (`$v^2$`) shows its source without the
dollars; blocks of math (`$$`, ```` ```math ````), Mermaid and PlantUML show theirs under a
label. The web UI draws the formulas; GitHub and GitLab draw the diagrams too. A picture shows as
`[image: Block diagram]`, its description; the web UI shows the picture.
What has no terminal form is shown as written, and `v` shows the text exactly as written.
`examples/markdown` shows each feature.

## Perspectives

### Browse

The tree of every item in the left pane, by trace (items without upstream links at the top,
their downstream items below; of items that link in a circle the first is at the top too) or by files, or as current: the focused item's trace (`z m`
goes round the three, `.` shows current). The rest of the screen follows the tree's
selection.

The tree starts folded, unfolded to the focused item (what only the focus unfolded folds
again when the focus moves on from elsewhere, a search or a link; what you unfold stays);
`z R` unfolds all of it, `z M` folds it but the rows leading to the focused item, the others
of each group behind a row "N more" that `Enter`, `→` or a click shows (by files only in the
focused item's file: no directory or file is put behind "N more").

By files, every document shows, also one without items; on a file row the item pane shows
the document (its id, layout and fields), `Space` `s` sets one of its fields and `2` reads
it. An item's pane names its document, with the document's fields.

#### How far the project is

The first row of the tree is the project itself (not in the layout current, while a filter is on,
or before there is an item). `g` in the tree selects it, as `P` does from anywhere while an item of
this project is in focus, and beside it stands how far the project is, in the lines and numbers of [`tyr info`](commands.md#tyr-info):

```text
Decided    sys_req: 2, 1 review, 1 approved
           sw_req: 2, 1 draft, 1 approved
Linked     3 of 3 tyr/brake-customer-reqs:customer_req have a sys_req
           2 of 2 sw_req have a refines link to sys_req
           4 of 4 sw_req and sys_req have a test
To review  0 links changed since their review, 0 with no review recorded
To repair  0 errors, 0 warnings
```

`Enter` goes to the numbers, `↑` `↓` choose one, and `Enter` opens the list of what it counts: the
items in Search, the problems, the coverage or the results in Check, the links in Review. `Esc`
comes back to the page, and from there to the tree; a click on a number chooses it, a second one
opens its list. With paths given to `tyr tui`, the page counts what they hold, and says so.

**To repair** counts apart, dimmed, what fails only `tyr check --strict` (`1 only with --strict`).
**Not read** stands above the numbers when a file or a tag could not be read: they may then lack items.
**Tested** stands there when the files of a test run are named, with `tyr events FILE… --tui` or
with `z f` in Check: how many requirements pass and fail, for which commit, and how long ago tyr
judged it. When the project or a file changed since, it first says that it may be out of date.

Keys that act on an item (`e`, `a`, `c`, `n`, `p`, `d`, space and so on) do nothing on a project's
row but say so: choose an item first. The row of another project shows how many items it has and
the command that opens its own page.

### Document

The focused item's file read as a document: its headings and text, and each item marked with
a bar in the margin, the fields of the document's [layout](model.md#layouts) beside it, and
no tyr tag; the document's own fields are in its title. The left pane outlines the files and
the open one's headings and items; a pane beside the document (below it under 100 columns;
`s` switches) shows the selected item's fields and its upstream and downstream items. `↑`
`↓` go from item to item, `PgUp` `PgDn` scroll a page and `Ctrl+E` `Ctrl+Y` a line, `←` `→`
walk to a linked item, opening its document, and `z i` hides the text outside items.

The items a `<tyr-list>` names or its `<tyr-query>` finds stand where the list is, with a
dashed bar `╎` and the place each is held (a query that finds nothing says so), and a
`<tyr-table>` is drawn as a table whose rows `↑` `↓` reach like items, below a line that says
[what its queries ask and find](items.md#tables); a file with only
references is in the outline with their count, and opens on the first item it lists.

References in text show as links to their targets. `u` goes from a listed item to the
document that holds it, and from any item to what it refers to, what refers to it and the
lists whose query finds it. It lists the links of the document's text too, under "In the text":
a Markdown file of the project opens in Document at the heading its `#anchor` names (`Esc`
comes back), and a link leaving the project says why.

The item selected in the document is the focused item when you switch back.

### Search

Items found by words or a query, several chosen and read together. The search box on top
reads words (each must occur in the title, key, text or a text field, matched as you type; the text's
matches after those in titles and keys, and last those in fields, which end with `in Acceptance`; the
box counts them, and so does the menu that changes the chosen items) or a CEL query (run with `Enter`); its chip says Words or CEL and
`Ctrl+T` switches it, `↑` recalls earlier queries.

Below are the matches, Key and Title and the columns `z c` adds, in the order ticked; `z S`
sorts them by Key, Title or a field as `tyr list --sort` does (the heading marked ↑ or ↓;
again: the other way): `↑` `↓` move and focus the row's item, `m` chooses a row, `Shift+↑`
`↓` (`J` `K`) choose the rows on the way, `*` every match, `Enter` that row alone; a click
chooses one, with `Ctrl` one more, with `Shift` a range.

Below a line that `+` `-` or a drag move, the chosen items are laid out as Document lays
them out, in the order of the matches. `b` builds a query from the model's fields, in groups
as in the web UI, by keys; `f` and `Tab` move between the box, the matches and the items
read, and `Esc` leaves the box (keys typed there go into it). A new search keeps chosen what
it still finds; the tree is hidden in Search (`t` shows it).

With two or more items chosen, `space` [changes them together](#change-many-items).

### Check

What `tyr check` finds, grouped: errors, gaps (a link a rule requires or wants and an item
lacks, see [Coverage](model.md#coverage)), [broken links](items.md#ordinary-links-that-lead-nowhere)
where the model asks for them, warnings. `↑` `↓` go from problem to problem with the item beside
it (beside a broken link outside items, all that is said of it), and `Enter` goes on to its links to
fix it, or to a broken link in its document.

**Known gaps**, dim, are the links and required fields that are missing and that the project
[accepts for now](model.md#a-rule-that-starts-softly), by what is missing and why. `tyr check` does
not fail on them, so they mark no item and are not in the counts, but they are still gaps: the
header says how many there are, without the ✓ it has otherwise, and so does Check when there is no
problem. An item's pane names its own, with the reason. Here they are only read: `tyr known-gaps
--add` accepts one, `tyr check --fix` takes out those that are closed. Without the list there is no
such group.

**Only with --strict**, the last group, dim, is what the gate `tyr check --strict` reports beyond
that: items without a title, and texts that break their type's [wording
rules](commands.md#tyr-check). They are no problems: they mark no item and are not in the counts
of the tab and the header, which says beside them how many there are (`2 only with --strict`).
With no problem at all, Check says how many findings fail only `tyr check --strict`, so that a red
CI is no surprise. `--strict` also fails on every warning. Without such findings the group is not
there. `tyr check --strict --tui` shows them as the errors they are there.

After a write that was cut off (tyr killed between two files), Check says [what it
left](configuration.md#editing-behaviour) above the rows, until the files are whole again.
After a git merge it says there which items lack [what a branch
changed](review-and-history.md#after-a-merge), until they have it back or the next commit, and
which are agreed with a text that no branch had agreed, or reviewed on one branch and changed on
another.

`z c` shows the coverage of each rule instead, as `tyr coverage` does: the rule as a
sentence and linked/total, how many of its items have the link. `z c` again shows the problems.
In place of a count it can say:

- `none written yet`: there are no items to cover;
- `not checked`: the link lies in an external project that is not available;
- `no item needs it`: the rule's exceptions excuse them all.

Below the rule stand the [projects that use this
one](several-projects.md#coverage-in-the-project-that-others-use) and cover its items, those
not available in which a missing link may be, what the rule's exceptions excuse, with the
reasons, and the items without the link, the known gaps last under their reason and counted beside
the rule (`38/41, 2 known gaps`).

Last, `to review: 2 of the links counted (5 Review)` tells how many of those links are
suspect or have no review recorded, as `tyr coverage` does.

Where the model has [events](events.md), `z e` shows Results, what the files of a test run leave open and why, when tyr was started with
them (`tyr events PATH… --tui`, `tyr tui --events PATH`) or they were named with `z f`: `↑` `↓` go from row to row, `e` opens
the log at the row's line, `Enter` goes to the item's links, `z e` again shows the problems. What the
run says of the focused item stands in its item pane too, in the other perspectives as well. See
[Events](events.md#in-the-terminal-ui).

With paths, Check and Review show only what the paths hold.

### Review

The links to review, one decision at a time; only with `review: true` on a link type (see
[Reviewed links](review-and-history.md#reviewed-links)). The list has the [groups with the same small
change](#groups-in-review) first, then the other suspect links
under the target that changed, the unreviewed ones last, each by its item and title. Where not
all fit, its lower edge says where you are: `412 of 1000  ▼ 580 more`. Beside it stands what
you judge:

- the item the selected link is written in; for a test in a source file with the code below its
  comment, at most 20 lines (`2` opens the whole file);
- below it the target: what changed since the link was reviewed (with `vcs:`; else the target as
  it is now, with a note saying why), then the fields and the text that did not change, and the
  other links to it with their state, a reviewed one with the day and the
  [commit that recorded it](review-and-history.md#when-a-link-was-reviewed) where the pane is wide
  enough. A field with `suspect: false` says that it is
  `not part of the review`; a derived field stands apart, since it may have changed.

What does not fit is counted at the pane's lower edge; `PgDn` scrolls the target from any pane.

`R` marks the selected link reviewed, as `tyr review ITEM --to TARGET --link TYPE` does, and
moves to the next one below. It marks only what you were shown: if somebody else changed the target or
the item meanwhile, nothing is written, the status line says so and the new text is shown, or is
already; look again, then `R`.
When the change cannot be compared, the target is shown as it is now under the reason.

`U` takes the last review made in this window back, as `tyr review ITEM --undo` does, and selects
the link, which [waits again](review-and-history.md#taking-a-review-back); pressed again, it takes
back the one before it. The links of a group marked at once come back together. Where a link has
another mark by now, because somebody reviewed it since, nothing is written and the status gives the
command that takes that one back.

`x` is the other answer, for a link that does not hold: change the item's title or text, change
the target (its actions open in Browse, `Esc` twice comes back), point the link at another item,
remove it, or leave it suspect and go on. Pointing it asks where to and shows what it does first; the
link then waits for its review at the new item, and the next one is selected. Leaving it writes nothing: the link stays suspect, and `tyr check` goes on
saying so.

`Enter` goes to the item, `d` opens the target's log with the
reviewed version marked (for an item of another project, says where its log is, or that it
has none), and the diff takes the Log's keys. `Space` opens the actions for the item, as
everywhere.

`f` shows only the links written in items of a type, in a folder or in a document, or in what a
query finds; the title then says `42 of 1287 links to review, in tests/pump/`. `F` shows all
again. The list's lower edge counts what you marked since the terminal UI started.

When nothing waits, `Enter` lists the links that are reviewed, each with the day and the
[commit that recorded it](review-and-history.md#when-a-link-was-reviewed); `Enter` on one goes to its
item. For one item, `space` `W` lists its links and those to it, from any perspective. The history is
read when you ask, and nobody is named: the commit doesn't say who judged. A row also says when the item the
link is written in [changed since](review-and-history.md#what-a-review-doesnt-notice), and in what.

Links an external project writes to items here are reviewed there: a line below the list (or
below "Nothing to review.") counts them, with `tyr --project ID review --list --tui`.

#### Groups in Review

Links whose targets have only [the same small
change](review-and-history.md#many-links-at-once), such as a value renamed in the model, are one
row with their number:

```
 Only a small change, the same in each
▶ ▸ priority: high → essential        300
  ▸ key                               150
 To judge one by one
 SYS-12 changed (suspect): text         1
 SW-7 Closes the valve            refines
```

Beside it stand the change in words and every item it was made to, with the links to each;
`PgDn` reads on. Then:

- `R` asks `Mark 300 links to 100 items reviewed?`, and `Enter` marks them. If one of them
  changed since you read it, nothing is marked and the group is shown anew.
- `→` (or `Enter`) shows the group's links as rows of their own; on one of them `R` and `x`
  answer for that link alone. `←` hides them.
- `x` opens the group at its first link, or leaves it suspect and goes on.

Reading the history can take a moment in a large project: until then the lower edge says
`looking for equal changes…`, and every link stands by itself. With `f`, a group holds only the links
shown.

### Impact

The items now obsolete, in force again, modified (each with what changed: `(text)`, `(fields)`), added and removed since a
version (by default the last commit), then those only reviewed, then the items affected downstream of them, also in the projects that use this one, as `tyr impact` lists
them: `(suspect)` waits for a review, `(reviewed since)` had one (`!` and `✓` in a narrow pane), and a line counts those that
changed themselves. An item only reviewed can stand in both groups. Then come upstream items with a link of their own to a change in another project, what refers to a modified item in its text ("Refer to a change"), and below
them which files with items or events changed outside of items (not code without any: `git status` and `git diff` show that), and any external project the comparison leaves out, and why. An item of another project is
named with it, and can be read beside the list. Only with `vcs:` in the model.

`b` picks the version to compare with: the last commit, a commit that changed items of this
project or its model, a tag or a branch. Type to find one: a name typed in full comes first, so
`v1.2` and `Enter` takes that tag and not a commit that mentions it. The last row compares with
what you typed as it stands, such as `HEAD~3`. The status line names what was taken:
`3 items changed since v1.2 (tag, bfd50c4e)`.

`d` shows what changed in the selected item, in the Log.

A document whose [own fields](model.md#documents) changed is a row too, with the new values
(`status: draft → approved`). The item pane then shows the document, `Enter` opens it in Document
and `d` shows its change in the Log. In the Log, a document in a commit's list takes the same keys.

### Log

The history and what changed, in three panes; only with `vcs:` in the model:

```
╭ Log of SYS-BRK-1 · z a: all items╮╭ Commit ─────────────────────────────────╮
│    Uncommitted changes           ││Sooner braking                           │
│▶   2026-12-01  a1b2c3d4  Sooner… ││a1b2c3d4  ana  2026-12-01 10:15          │
│    2026-11-28  4d5e6f70  First   ││1 item changed:                          │
│                                  ││  modified   SYS-BRK-1  Brake on pedal…  │
│                                  │╰─────────────────────────────────────────╯
│                                  │╭ Diff: commit a1b2c3d4  side by side (s) ╮
│                                  ││modified  SYS-BRK-1  …                   │
╰──────────────────────────────────╯╰─────────────────────────────────────────╯
```

The log on the left lists the commits that changed the focused item (`z a`: all items, each
with how many it changed, and `[PROJECT]` before the subject of one that changed only other
projects); `not kept` marks a merge that did not keep a change of the item, `joined` one that
has it agreed or reviewed with a text that had neither on any branch,
which the diff then names. It reads the history a page at a time: moving past the last row,
"↓ older history (read back to DATE)", reads the next page, also when the page before found
no commit. Below it stands how many commits changed no item and are not listed. Top right, the
selected commit; below it, what that commit changed.

`m` marks a version (`●`): the diff then compares the marked and the selected versions, the
older as the old one, as you move either (`↑` `↓` the selection, `J` `K` or `Shift+↑`
`Shift+↓` the mark). `<` `>` step to an older or newer version from any pane, `Tab` moves
between the panes, and `t` hides the log for a wider diff.

The commit pane lists the items compared: `↑` `↓` there scroll the diff to one, `Enter` goes
to it, and in the log of all items `d` opens that item's own log. `Esc` removes a mark you
set, else goes back to where you opened the Log.

`d` elsewhere opens the Log on the focused item's uncommitted changes, else on its last commit.

The diff compares the text as the item pane shows it: rendered, so a heading or a list item
looks as it does there and a changed word is marked however the paragraph wraps. `v`
switches the item pane and the diff between rendered and plain text. `z W` compares by words
instead of lines, side by side or inline: in plain text a paragraph only re-wrapped is
unchanged, and inline shows one running text with the removed words struck through.

A changed field with a long value (a line break, or more than 40 characters) stands below the
text under its own name, compared as the text is, so that a point added to an acceptance list
is one added line; a field that isn't Markdown is always shown as written. The other fields
and the links follow, a line each, wrapped. `n` and `N` stop at each of them, and again at a
changed word far down a long paragraph. Impact and Review show a diff the same way.

### Model

The model, read-only, in the words of `tyr model` and `tyr coverage`: the trace of the item
types, the most upstream first, each with the links into it (required or wanted, reviewed)
and the types no rule traces; each coverage rule as its sentence with how many items have
the link, a gauge, `none written yet` or `not checked`, and how many are not linked, with
the [known gaps](#check) among them and what its exceptions excuse, and why; each item type with its number of items, where it is
written, its links and its fields in columns (marks such as `several` after the values,
under them when the row does not fit); then the link types, [event types and
sources](events.md), external projects, documents, layouts and autolinks.

A type that events are about says so in the trace, such as `judged by Test results`: the
rule, no result. Each event type stands with its targets, sources and outcome, the types its
results count for, its fields, and what is out of scope of a run with the reasons; each event
source with its fields and the runs a result is expected in.

What the model takes [from another project](several-projects.md) says so, with the fields
added here and what was left out of a taken link type.

`↑` `↓` move from rule to type, and `Enter` opens Search with a rule's items that lack the
link (`Esc` comes back) or with a type's items. `v` shows `tyr-model.yaml` as written, with
its lines numbered, at the rule or type the cursor went to, or the section chosen in the
outline, and that line marked; `v` again comes back. An outline of the sections sits at the
left from 120 columns (`t` shows or hides it, `Tab` goes to it, `Enter` shows a section).
The model is changed with `tyr model --replace` or in the web UI.

## Everyday tasks

`space` opens the actions for the focused item, in every perspective, each with its key.
What cannot be done says why. `tyr tui --readonly` changes no file: `e`
opens no editor, and an assistant served with `--mcp` only reads. `e` opens none either on an
external the model marks `readonly: true`.

### Add an item

`n` puts a new item where the cursor is. On an item it goes right after it. In Document,
select a heading in the outline (`Shift+Tab` from the document, then `↓` to it: the outline
may stand on another file), or choose one with `V`, and it goes under that heading, also in
a chapter with nothing in it yet; on a document's row, there or in the tree by files, and in
a document without items (`/` opens it), it goes at the end. In the document itself `↑` `↓`
stop at items only, so use the outline or `V` for an empty chapter. Each question says where
the item will stand:

```text
╭ New sw_req: title ─────────────────────╮
│under Limits, after SW-PED-1            │
│Pedal travel█                           │
│enter: ok  ctrl+t: first  esc: cancel   │
╰────────────────────────────────────────╯
```

`Ctrl+T` changes to right below the heading, above its text and items, and back; the
chapter's introduction then follows the item, and in a plain Markdown viewer it reads as
part of it ([Where a new item goes](items.md#where-a-new-item-goes)). A choice has
nothing chosen until you choose, and so has a required link when no item of the same type
stands in the document; `no link yet` leaves it for later. The new item is then the one
selected: `n` again makes the next one after it, and `e` writes its text.

In a source file the place is asked for first, by `n` on an item or on the file and by `c`. The
list opens above the next test function that has no item yet, so that `Enter` puts the item
of a new test where it belongs:

```text
╭ New test: place in test_probe.c (5/5) ╮
│› █                                    │
│  after T-1  Reads the probe           │
│  after T-2  Reports a broken wire     │
│▶ above void test_short                │
│  above void test_range                │
│  at the end of test_probe.c           │
│enter: ok  esc: cancel                 │
╰───────────────────────────────────────╯
```

"Next" is below the item you pressed `n` on; by `c`, below the last test of the same
requirement in that file; else the first in the file. After an item that stands at no test
function, the list opens right after that item. The list follows the file while it is open.
If the function you chose is gone, or got an item, before the new one is written, the place is asked for again
and nothing is written.

The questions for a new item (`n`, `c`, and `c` on chosen text) always ask for its key,
filled in with the [next free one](model.md#keys); where it says "empty: no key", you
may clear it. They keep your answers when something is refused: a key that is taken, or a
value the model does not allow, at its own question (a taken key with the next free one
filled in, and `Enter` goes on with the answers you gave after it), and any other error of
the write at the last one, where `Enter` tries again. An empty title is written as
`TODO: title`, for you to fill in. `Backspace`, where nothing is typed, goes back to the
question before. `Esc` cancels everything: nothing is written.

`c` lists the types with the likeliest first: one whose link the item lacks (`! missing:`),
then the one that most such items have below them. It asks for the file too: first the one
that holds the item's last item of the type, or its neighbour's, then those with most items of
the type, then the others it may be in, last the source files without items; the first is chosen where a file holds the type, and
last stands **another file…**, whose path you type; a path the model does not allow is refused with
the ones it does. When the item that `n` was pressed on is deleted while you answer, the
question says so and where the new item goes instead: the end of that item's chapter.

Where a question asks for an item, type its key, or words of its title or text. A word with
a digit is found only as you typed it, and the key of an item that is not offered says why
(`N-7 is obsolete`) instead of choosing another. When what you type is in the title of
obsolete items that are not shown, the last line says how many. Setting a field opens on the value it has.

### Add an item like another

`space` `N` makes an item like the focused one, right after it. It asks for the title, the key and
what the type requires and that item has none of, in a source file first for the place, and then
shows what it takes and what not:

```text
╭ New item like SW-BRK-1 ─────────────────────────────────────────────────────╮
│ SW-BRK-3  Release latency                                                   │
│   after SW-BRK-1, requirements/software/brake-sw.md                         │
│   as SW-BRK-1: Asil D, Latency ms 10.0, refines → SYS-BRK-1 (to review)     │
│   not taken: Status (says it is decided), Key (unique)                      │
│   text: the template's. e: write it now, starting from that of SW-BRK-1     │
│ 2 items link to SW-BRK-1, none will link to SW-BRK-3.                       │
╰─────────────────────── enter: create  e: text  backspace: back  esc: cancel ╯
```

`Enter` writes it. `e` opens your editor on the text of SW-BRK-1; what you save there is written
with the item, and `e` again goes on with it. When SW-BRK-1 changes on disk meanwhile, nothing is
written: the page is shown anew, with your answers and your text. `Esc` writes nothing, and names
the file your text is kept in. To give another value or link than SW-BRK-1's, change it on the new
item, or use [`tyr create --like`](items.md#an-item-like-another-one).

### Split a requirement in two

`space` `S` splits the focused item when it says two things. First its sentences and list entries:
`s` stays, `n` goes to the new one, `b` both, such as a limit that holds for the two; `space` goes
round them. Below stands what each will read. `e` opens your editor on the new text, `E` on what the
item keeps: where one sentence says both things, give it to both and shorten each. Words that are
in neither text any more are named.

Then come the title and the key, and which part each link is about, with the text and code of its
item beside it:

```text
╭ Split SW-12 (4/5): which part is each about? ──────────────────────────────╮
│   stays  “Lamp goes on above 600 °C”        verifies  tests/test_alarm.py  │
│   NEW    “One log entry per second”         verifies  tests/test_alarm.py  │
│ ▶ ?      “Lamp and log on a long descent”   verifies  tests/test_alarm.py  │
│ 1 of 3 still to say                                                        │
╰─── s stays  n new one  b both  enter: ok  backspace: back  esc: cancel ────╯
```

Nothing is chosen for you. A link you leave at `?` stays where it is and Review asks about it later;
where links of its type are not reviewed nothing would, so you have to say. The last page shows both
items and how many links will need a review; `Enter` there writes every file, or none. No link
counts as reviewed because of a split, and "stays" is not a review either. The links the item has
itself, such as to what it refines, lose their review too when its text changes.

**Where the item has two links upstream or more**, such as two items it refines, these come first,
as `refines → SYS-3 Warn the driver`: say which part keeps each. They start on `both`, which loses
nothing, since Review asks about each later; where links of that type are not reviewed they start on
`?`, and you have to say. So do links the item has downstream, to its tests, in models where
requirements link to tests. The form says when a part would have no such link at all. With a single
one there is nothing to ask: both have it.

`o` in the first question makes **one item per piece** instead: each piece on `n` gets an item, for
a list of conditions that are to be requirements of their own. A piece on both goes into each, and
so does the line that leads the list. Each is asked a title, `e` on a piece opens your editor on its
item's text, and the first gets the key you give, the others the next free ones. A link then has a
box for the item and one for every new one: `←` `→` go to one and `space` ticks it, or its number
does, and `a` ticks all. What the item refines goes to all of them, each to be reviewed, without a
question.

`space` `U` on either item undoes the split: every file is as it was, the reviews of the links
included. The menu has it until one of those files changes, also by a review of such a link, or
something new leads to the new item; then the row is greyed and says which file, or what leads
there. Closing tyr ends it, and so does putting the files back yourself, as with `git checkout`.

`Shift+Tab` goes back a question and keeps every answer. `Esc` asks once before it drops them, and
names the file a text you wrote is kept in. When the item or one of the tests changes on disk
meanwhile, the form says what changed, asks again for that and keeps the rest. [Splitting a
requirement](items.md#splitting-a-requirement) has the rules, and the command that does a part of it.

### Move an item

`space` `m` moves the item as `tyr move` does. It lists the places of the item's own
document in their order, under its headings, and opens on the one the item has:

```text
╭ Move SW-PED-3 to: reqs/pedal.md (14/14) ──────╮
│› █                                            │
│  ──   Limits                                  │
│  first under Limits, above its text           │
│  before SW-PED-1  Pedal travel                │
│  after SW-PED-1  Pedal travel                 │
│▶ after SW-PED-2  Pedal force  (here now)      │
│  after SW-PED-4  Return spring                │
│  under Limits, after SW-PED-5  Dead band      │
│enter: move  end: another document  esc: cancel│
╰───────────────────────────────────────────────╯
```

(The list is shortened here.)

`↓` `↓` `Enter` moves it two places down; `Enter` at once writes nothing. Type a few words
of a heading (`limits`, or `diag tests` for one of two called Tests), a key or a title to
get there faster. The last row (`End`), **another document…**, leads to the other files the
item may be in, last **a new file…**, and then to the places of the one you choose. In a source file the places are after each item, above each test
function without one, and at the end; only the
comment that holds the item moves, not the code below it. While the list is open it follows
the files: a place another program adds shows in it. There is no undo: move the item
back, or use version control.

### Move a chapter

A chapter is a heading with everything below it: its text, items and subchapters. In
Document, select the heading in the outline (or choose it with `V`), then `space` `m`. The
list has the places of the document, stepped in by the level the chapter gets there, and
opens on the one it has:

```text
╭ Move the chapter Limits to: reqs/kettle.md (15/15) ─────╮
│› █                                                      │
│  after Safety                                           │
│▶   before Tests (in Heating)  (here now)                │
│      under Tests (in Heating)                           │
│    after Tests (in Heating)                             │
│  after Heating                                          │
│    under Empty                                          │
│  another document…                                      │
│         enter: ok  end: another document  esc: cancel   │
╰─────────────────────────────────────────────────────────╯
```

(The list is shortened here.)

The chapter and its subheadings take the level of the place; no item changes. A place where
an item would then stand under another heading is not in the list, and the last lines say how
many are left out and why. **another document…** leads to the documents all its items may be
in, and to **a new file…**, whose title the chapter's heading becomes.

`Enter` on a place shows what the move does before it is made: what goes along, the level,
fields read from the document that change, a file it removes, and the ordinary links that
lose the heading (tyr names them and rewrites none). `Enter` moves, `Backspace` goes back to
the places, `Esc` cancels. If a document changed meanwhile, nothing is moved and what the
move does now is shown. After it the chapter's heading is selected in its new place, and the
status line says where it was; in another document, `Esc` goes back to the one you left.
There is no undo: move the chapter back, or use version control. The document's title does
not move.

### Add and rename a chapter, write text

On a heading of the outline (or one chosen with `V`), and on a document's row in the outline or
in Browse's tree by files:

- `space` `h` makes a new chapter. Choose its place from the list, which opens on the one after
  the chapter selected, for a document on its end, then type the heading without `#`: it gets
  the level of the place. A place that would take an item from its heading is left out. In a
  document without headings the new one is its title.
- `space` `T` renames the heading; on a document's row its title, the only heading of level 1.
  When ordinary links would lose the heading, they are shown first and `Enter` renames it. tyr
  rewrites none of them.
- `space` `i` opens your editor on an empty file. What you save there is written as Markdown
  under the heading, after the text and items it has and before its subchapters, or at the end
  of the document; a text that starts with a heading goes after the subchapters. An empty file
  writes nothing. A tyr tag such as `<tyr-item>` stays text (written `&lt;tyr-item>`), while a
  reference such as `<tyr-ref>` is one. A text that cannot be written, or that you saved in an
  editor that then failed, stays in its file, which the status line names: `space` `i` at the
  same heading opens it again, or, when that heading was renamed or removed meanwhile, at any
  other of the document. Refused is a text with a heading of the chapter's own level or a
  higher one, which would end the chapter, or with a comment or code fence it leaves open.

Text that is there already is changed in your editor: `e` on the heading opens its line.

### Change fields, text and links

After each change, also one in your editor, the status line says what it did, and last when an item
[stays decided with another text](review-and-history.md#when-a-decided-item-changes).

The actions under `space`:

- set a field: from its allowed values, ticked in a checklist for a multiple field. A field
  of [several lines](model.md#several-lines) opens in your editor, in a file of its own,
  `.md` for Markdown, which an emptied file removes. One not saved as UTF-8 is refused and
  kept, and the status line names it. A [derived
  field](model.md#derived-fields) is not set, and choosing one says what to set instead;
- change its title (`space` `T`), as `tyr set --title` does;
- read its fields of several lines whole (`space` `v`);
- say when its links were reviewed (`space` `W`), with `review: true` in the model
  ([Review](#review));
- add or remove a link: the list opens with nothing chosen, so that `Enter` alone writes nothing;
- point a link at another item (`space` `i`), as `tyr link … --instead-of` does: which link, when
  the item has several, then where to, among what the model allows; what changes is shown before
  `Enter` writes it. The link needs a review after that, whatever it had before;
- a new child or sibling;
- a new item like this one (`space` `N`), as [`tyr create --like`](items.md#an-item-like-another-one) does:
  see [Add an item like another](#add-an-item-like-another);
- split it in two (`space` `S`): see [Split a requirement in two](#split-a-requirement-in-two);
- mark the item obsolete, or bring it back;
- delete the item from its file (`space` `D`), as `tyr delete` does, after showing what goes, a
  requirement left without a test, where the item is named, since those references then dangle, and
  the release (tag) that holds it: mark such a one obsolete instead.
  Of a test only the comment goes, and the function that stays is named. An item that others link to
  is not deleted, nor one whose comment shares its lines with code or other text: the menu says why;
- move it in its document or to another ([Move an item](#move-an-item));
- refer to an item its text mentions, list one in it, list the items a query finds or add a
  table of them, of this project or another one the model lists, whose fields are the table's
  columns then, in file order or by key and with a limit if you like, as `tyr ref` does;
- in Document, take an item out of the list or table that names it, or, after asking, remove
  the list or table whose query finds it (`space` `d`, as `tyr ref --remove` does);
- review its links ([Review changed links](#review-changed-links));
- open it in your editor, or copy its key or id.

`e` opens the item in your editor at its line: that is how its text is changed. When you close
the editor, the status line says what changed and what `tyr check` says now that it did not
before: `changed SW-3 · warning[suspect-link]: the link from T-7 to SW-3 is suspect now …`.

An answer that is refused, such as a value or a query, stays in its question, with the
reason. `Backspace`, where nothing is typed, goes back to the question before.

What somebody else changes while a question is open is never overwritten unseen. If the
field or title you are setting has another value by then, nothing is written: the question
says so (`its Status was changed meanwhile, to draft: nothing written`), shows the new value
and keeps what you chose or typed, and `Enter` again writes yours. A change of another field
does not stop you, and stays. An item somebody else marked obsolete, or brought back, before you
answered is left so, and a list that changed is not removed before you have seen it again.

### Change many items

In [Search](#search), choose the items (`*` takes every match) and press `space`: `s` sets a
field of all of them, `a` adds a link (to be reviewed, where its type is), `p` points links at another item, `x` removes a link, `m` moves them, and `i` opens the actions of the
focused item alone. The questions are those for one item. Before anything is written you see
what would change:

```text
╭ Set Status of 30 items ─────────────────────────────────────────╮
│ 28 items change in 14 files.                                    │
│   draft → review  26: SW-PED-1, SW-PED-2, SW-PED-3 and 23 more  │
│   no value → review  2: SW-PED-7, SW-PED-9                      │
│ 2 have it already.                                              │
│ 9 reviewed links turn suspect.                                  │
╰────────────── enter: set 28 items  backspace: back  esc: cancel ╯
```

`Enter` writes all of it, `Backspace` goes back to the question before (there too, where
nothing is typed), and `Esc` writes nothing. The rows stay chosen, also after the write when
the search no longer finds them, so that you can set the next field; a new search lets those
go.

It is all or nothing: when an item cannot take the change, tyr names it with the reason and
nothing is written. Go back to the value, or let that row go with `m`. The same holds when
someone changed one of the items while you looked: you see what would change now.

- A field shows the values the items have now, each with how many. One that only some of
  their types have is set for those, and the others are counted as left out. A key, a field
  of several lines and other fields each item has its own value of are set one item at a time.
- A field of several values is set, added to or taken from.
- A link goes to one item that each of them may link to.
- Links to point elsewhere or to remove are listed by type and item, each with how many of the
  items have it (`3 of 5 items  verifies → SW-1 …`). Only these change, and the others are counted. If
  one of the items got or lost a link meanwhile, nothing is written and you see the new number.
- Moved items go to their new place in the order of the matches.

There is no undo: look first, or use version control. On the command line these are [`tyr set
-q`, `tyr link -q`, `tyr unlink -q` and `tyr move -q`](commands.md).

### Make items of existing text

In Document, `V` chooses a block of the text and `J` `K` more; `c` makes [items of
it](items.md#items-of-an-existing-document), asking for their type, key and what else the
type requires. `space` `b` turns an item back into text: at once right after making it, or when it
has only its key; else it first names what goes (`Owner and Status go, and 1 link.`), on No.

### Review changed links

`5` opens [Review](#review): read what changed in the target, then `R` marks the link
reviewed and goes to the next one below, `U` takes the last review made in this window back, and `x` offers what to do when it does not hold. Links with the same small change are [marked
together](#groups-in-review). `space` `r` opens Review on the focused
item's first link that waits, from any perspective.

## Changes by others and an agent's requests

When the project's folder or its model file goes while it is shown, by a delete, a move or a
`git switch` to a branch that hasn't got it, the status line says so: what you see is the
project as it was last read, and nothing is written, neither there nor in a project in a folder
above. It goes on by itself once the folder is back.

The terminal UI notices files changed on disk (by your editor, a pull, an agent) and rescans
within a few seconds: the model, a file with items changed, and any file a scan would read
added, removed or renamed, in this project and in the external projects it links into. A
file without items that gains its first one in place is found at the next walk through the
whole tree, every 15 s (`watch.walk_every` in [your
configuration](configuration.md#your-configuration-tyr-configyml)), at once on `r`, and
before every write, so that a key written there is not given again. With version control it
notices a commit, checkout, fetch or pull and a tag or branch that was moved too, and reads the
Log, Impact and Review again.

When the focused item is gone (a branch switched for a moment, a file half saved), the next
item of its document is focused and the status line says so; when the item comes back, it
is focused again, unless you went on to another meanwhile. The Log of an item that is gone
stays as it was read.

When the project's folder goes, the status line says so, and you see the project as it was last read:
`y` copies an item meanwhile. Once the folder is back without some items, or with some changed, it
says which: `the project is back without 1 item and with 1 changed: S-9, S-22`. The terminal UI saves
no file of them; a `tyr webui` that ran on the project meanwhile offers one ([web UI](web-ui.md)).

**Activity** (`A`) lists the last 100 changes since `tyr tui` started, newest first, as the
web UI's activity does and by the same rules: who made each (you, an agent, or on disk), how
long ago, and which items it added, changed or removed, or how many when there are more than
three, a changed model first. A change by an agent or on disk is
said in the status line, marks its added and changed items `●` in the tree and the link lists
until you move to them, and is counted in the header (`● 2`); its row stays new (bold, `●`)
until you open it (`Enter` focuses its first item), look at its items, or mark all seen
(`s`). `Delete` empties the list and keeps the marks. A change in a project that this one uses is
not listed; when it made the check here worse, the status line says so ("A change in Pump: check
finds 2 more warnings"). With `tyr tui --mcp` the terminal UI
also serves an assistant over MCP ([MCP server](mcp-server.md)). Without it, it cannot tell
an agent's write from any other: everything not done in it counts as on disk. `q` waits for a
write the assistant asked for until it is made and answered (30 s at most), and after a second
says so.

An agent can point you at places with [`tyr point`](mcp-server.md): the header counts the
requests, and `!` shows them. A link that was reviewed meanwhile opens its item in Browse, the
link selected, and the status line says that it no longer waits.

## Keys

One key does the same thing in every perspective, and every key reaches tyr in the usual
terminals on Linux, macOS and Windows: arrows, `Enter`, `Esc`, `Home` `End` and the page
keys are enough, the vim letters work too, and the few `Ctrl` keys are ones no terminal or
window manager takes for itself.

| Key | Action |
|---|---|
| `1` … `8` | perspective: Browse, Document, Search, Check, Review (needs `review: true`), Impact and Log (these two need `vcs:`), Model |
| `space` | actions for the focused item, in every perspective; in Search with several rows chosen, for all of them: `s` set a field, `a` add a link, `p` point links at another item, `x` remove a link, `m` move, `i` the focused item alone |
| `z` | view: the settings of the perspective, each with its key and `[x]` when on (below) |
| `Esc` | back: closes a menu, removes a mark you set in the Log, returns to the document a link of its text left (Document), else to the perspective you came from |
| `q` / `Ctrl+C` | quit |
| `?` | help, starting with the keys of the current view; `↑` `↓` `j` `k` `g` `G` scroll it, `/` (or `Ctrl+F`) finds in it as `Ctrl+F` does elsewhere, `Esc` `q` `?` close it |
| `↑` `↓` / `k` `j` | select in the active pane |
| `Home` `End` / `g` `G` | first / last row, in every list, outline, document and diff |
| `Ctrl+D` `Ctrl+U` | page down / up in the active pane |
| `PgDn` `PgUp` | scroll the text (item text, document, diff) from any pane; `Ctrl+E` `Ctrl+Y` (or `Ctrl+↓` `Ctrl+↑`) a line |
| `V` / `c` | in Document: choose blocks of a Markdown document's text, `↑` `↓` or `k` `j` the previous or next alone, `Shift+↑` `↓` or `J` `K` the range (never past an item), `g` `G` the first or last, `Esc` lets go / with text chosen (or `Enter`), make [items of it](items.md#items-of-an-existing-document) |
| `space` `T` / `space` `D` | change the focused item's title, or rename the heading selected ([Add and rename a chapter](#add-and-rename-a-chapter-write-text)) / delete it from its file (a test: only its comment), after showing what goes and where it is named (`tyr delete`) |
| `space` `m` | move the focused item, or the chapter of the heading selected ([Move an item](#move-an-item), [Move a chapter](#move-a-chapter)) |
| `space` `h` / `space` `i` | on a heading or a document: a new chapter / text written in your editor ([Add and rename a chapter](#add-and-rename-a-chapter-write-text)) |
| `space` `W` | when the focused item's links were reviewed: each with the commit that recorded it ([Review](#review)) |
| `space` `b` | turn the focused item back into text (`tyr delete --keep-text`) |
| `L` | in Document: the selected item back into view, from any pane; while it is out of view the footer names it (`L back to SW-12 ↑`) |
| `Tab` / `Shift+Tab` | next / previous pane: left pane, upstream list, downstream list |
| `←` `→` / `h` `l` | walk to the selected upstream / downstream item (the footer names them; the inactive list marks its selection with `›`); in the tree: fold / unfold |
| `Enter` | walk to the selected item of the active list; in the left pane (tree, Check, Impact): go to the item's links, of a broken link in Check to where it is written; on the project's row to its numbers, and on a number to the list of what it counts |
| `Backspace` / `Ctrl+O` / `Alt+←` | back to the previous item; `Alt+→` forward again |
| `/` | go to an item or a document by a few letters of its key, title, text or path (a document opens in Document; also every other Markdown file of the project). Your pinned items come first while nothing is typed; from the Log or Review the item found opens in Browse |
| `Ctrl+F` | find in what is shown: the item's text (Browse) or the document (Document), its items, titles and the text between them, but not what `z i` hides; `Enter` or `↓` next match, `↑` previous, `Esc` closes |
| `a` `c` `n` | add a link; new item downstream; new sibling right after the item (in a source file: at the place you choose), asking for its upstream links (nothing chosen, what the item links to first: `as SW-BRK-1`), or on a heading a new item under it and on a document's row one at its end; the questions for a new item say where it goes |
| `Ctrl+T` | in the questions for a new item under a heading: right below the heading, above its text and items, or last again (in Search: words or query) |
| `e` | open the item, or the heading or document selected, in your editor at its line (see [Your configuration](configuration.md#your-configuration-tyr-configyml)) |
| `u` | open a web link of the focused item in your browser (a url field, or an [autolink](model.md#autolinks) in its text), or go to a [reference](items.md#references-in-text): an item it refers to, one that refers to it, the document a reference to it stands in, or a list whose query finds it; in Document, also the document that holds a listed item, and [the links of the document's text](#document); several: pick one; a click on a link or a `ref` line does the same |
| `y` / `Y` | copy the focused item's key / its id |
| `t` / `s` / `v` | show or hide the left pane / the layout: split horizontal or vertical, in Document the item beside or below, in a diff side by side or inline / text rendered or plain (rendered, also [field names and values](model.md#names-in-plain-words) as the model shows them) |
| `f` `F` | filter the tree (quick filters or a query) / remove the filter |
| `.` | in Browse and Search (in the Log: a newer version), the tree as current: the focused item's trace, its upstream items with the roots at the top, the item (`◉`), its downstream items, each row naming its link and another project's item as `PROJECT:KEY`; a row chosen in it keeps the trace, an item focused elsewhere (a search, a link) is traced, `.` traces from the focused one; `z R` unfolds a level, `z M` folds it as first shown, `z m` goes on to by trace |
| `d` | the Log perspective on the focused item's uncommitted changes, else its last commit (needs `vcs:`); in Impact the selected item, in Review the target |
| `z o` / `z m` / `z R` `z M` / `z c` / `z e` / `z f` / `z i` / `z t` `z s` `z v` | show obsolete items / tree by trace, by files or current / unfold the whole tree, fold it around the focused item / in Check: coverage of each rule or the problems / in Check: the results of a test run or the problems / in Check: name the files of a test run / in Document: items only / the left pane, the layout, rendered text, as `t` `s` `v` |
| in the Log | `m` mark a version, `J` `K` move the mark, `<` `>` (or `,` `.`) older and newer, `z a` this item or all items, `Tab` next pane, `Enter` from the log to the diff, `t` hide the log, `Esc` remove your mark, else back; in the diff `n` `N` next and previous change, `s` inline or side by side, `v` text rendered or plain, `z f` `z l` `z x` hide fields, links, text, `z w` ignore whitespace, `z W` compare by words |
| `space` `N` | new item like the focused one, with its short fields and links upstream ([Add an item like another](#add-an-item-like-another)) |
| `space` `S` | split the focused item in two: `s` stays, `n` new one, `b` both, `space` the next of them, `e` `E` your editor on the new text and on what the item keeps, `PgUp` `PgDn` scroll the texts, `Shift+Tab` the question before, `o` one item for each piece ([Split a requirement in two](#split-a-requirement-in-two)) |
| `space` `U` | undo that split, on either of the items, until a file it wrote is changed or tyr is closed |
| `space` `v` | read the focused item's fields of several lines whole: `j` `k`, `PgUp` `PgDn` scroll, `Esc` closes |
| `space` `r` | open Review on the focused item's first suspect or unreviewed link; `R` there marks it (with `review: true` in the model); `f` offers the items with links to review |
| in Search | typing in the box (`Esc` leaves it), `Enter` runs a query, `Ctrl+T` words or query, `↑` earlier queries; in the matches `m` choose, `Shift+↑` `↓` or `J` `K` choose more, `*` all or none, `Enter` only this row, `Esc` let every chosen row go (again: back), `f` the box, `b` build a query (in it: `Enter` change a cell, `+` a condition, `g` a group, `Tab` the group's All of / Any of / None of / Not all of, `n` not, `J` `K` move a row, `>` into the group above, `v` into the group below, `<` out of its group, `w` into a new group, `d` delete), `Tab` the box, matches and items read in turn, `+` `-` resize, `z c` columns (in the order ticked), `z S` sort the matches by Key, Title or a field (again: the other way), `z a` read every chosen item |
| in Review | `↑` `↓` the link or group, `→` `←` show and hide a group's links, `R` mark the link reviewed and go to the next, or after asking the group, `U` take the last review made in this window back (a group's whole; again: the one before), `f` show only some links, `F` all, `x` what to do when it does not hold (change an item, point the link at another item, remove it, leave it and go on), `Enter` go to the item, `d` the target's log (of another project's item: where it is), `Tab` next pane, `t` hide the list, `Esc` back; in the diff the Log's keys |
| `r` / `P` / `M` | rescan / the project's row in the tree (the focused item's project); with `--mcp`, also the MCP address and token / mouse on or off |
| `A` | activity: the last 100 changes since `tyr tui` started, by you, an agent (with `--mcp`) or on disk, newest first; those by an agent or on disk new (bold, `●`) and their items marked `●` until you move to them; `Enter` opens a change (its first item), `s` marks all seen, `Delete` empties the list (the marks stay), `Esc` closes |
| `p` | pin the focused item (on a file row of the tree, its document, of any project), or unpin it: your [pinned items](configuration.md#pinned-items); the item pane says `(pinned)` |
| `'` | your pinned items, in your order: `Enter` goes to one, `p` or `Delete` unpins, `J` `K` move it down or up, `Esc` closes; a pin made in another UI or with `tyr pin` shows within 2 s |
| `!` | with `--mcp`: what agents point you at (the header counts them), or back to the one you are going through: its message and places; `Enter` goes to a place, `n` to the next not seen, `p` pins it, `d` done, `l` later, `Delete` dismisses, `Esc` closes; a web UI open beside it gets them too, and an answer in either counts in both |

In a list of choices (search, pickers, the base of Impact) type to filter; `↑` `↓` or
`Ctrl+P` `Ctrl+N` select, `Enter` takes it, `Esc` cancels, `Ctrl+W` deletes a word and
`Ctrl+U` the whole input; in a question of several, `Backspace` where nothing is typed goes
back to the one before.
