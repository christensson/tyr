# Web UI

The web UI shows a project in the browser: its items with their links, its documents, what
`tyr check` finds, the history and the model, and it edits them. It has the perspectives,
words and checks of the [terminal UI](terminal-ui.md).

## Start it

```sh
tyr webui                # in the project's directory: serve it and open the browser
tyr webui SW-BRK-1       # open on an item
tyr webui --readonly     # change no file, neither you nor an assistant
tyr webui --mcp          # serve an assistant too, over MCP
```

`tyr webui` serves the project on `127.0.0.1` and opens your browser on it, logged in by a
one-time address it prints (`--no-open` only prints it; opened again in a browser still
logged in, it goes straight to the page). A second `tyr webui` for the same project opens
the running server, unless it asks for [something else](#serving-it). `?` shows every key; the [Keys](#keys) and [Serving it](#serving-it)
(port, host, read-only projects) are below.

Changes made by an assistant, the command line or an editor appear as they happen, marked
with who made them. While the page reads or writes for more than a moment, tyr's mark and
name in the top bar turn, and the place that waits says what it reads. With `--mcp` an
assistant works in the same server ([MCP server](mcp-server.md)).

When `tyr-model.yaml` is left invalid, a banner says so with the error: what you see is then
from before, until the model is repaired. **Open the model** goes to the file as it is, where
**Edit** repairs it. When you stop `tyr webui` and start it again, open the address it prints
in the same browser: a page still open says **Signed out** until then, and goes on with what
you typed in it.

When the project's folder goes while it is shown, by a delete, a move or a `git switch` to a
branch that hasn't got it, the banner says **The folder is gone.** and where it was: you see the
project as it was last read, nothing is written, neither there nor in a project in a folder above, and
what you typed is kept. It goes on by itself once the folder is back.

Items that nobody has committed may then be in tyr's memory alone, so a line under the banner says
how many it still has, and **Save the items as a file…** lets your browser save them. When the folder
comes back without some of them, as a new clone does, or with some changed, a notice names them:
*The project is back without 1 item and with 1 changed: S-9, S-22.* It stays until these items are back
as they were or you choose **Let them go**; **Save them as a file…** saves those alone. The file has the
items only, each whole with its id, fields and links under the file it stood in, not the text between
them, code or pictures. Put it into the project and tyr reads the items there again; for an item
that is there already, `tyr check` says `duplicate-id`. Stopping `tyr webui` forgets them. An item
deleted more than half a minute before tyr saw the folder gone, or written and deleted between two
looks, is not among them, and a branch switched in a folder that stays is an edit: nothing is held.

## Find your way

The top bar has the project, the eight perspectives (`1` to `8`) and **Go to…** (`Ctrl+K`),
and at its right end what the check found, the agents' requests, the activity, the theme and
the help. In Go to an item comes first when its key or short id is typed whole. In a window too
narrow for all of it the words go first, then the bar takes a second line. Choosing another project in the top bar keeps the perspective and, where the target
supports it, its view (Model's Source, Check's Coverage, and Check's Results when the model
has events); it clears the old project's item, document file, search query and sort and
Impact base, and falls back to Browse when the target is unavailable or lacks that
perspective. The brand always returns to the current project's first page. The tree is at
the left, the focused item with its fields and links in the item pane at the right.

A click anywhere on a row or card of an item selects it: in the tree, the document, the item
pane's links, the check and the activity.

Items are marked with an icon:

- an error, or a missing link the model requires;
- a warning, or a missing link the model only wants;
- a change by an agent or on disk since you looked.

The item pane always shows the focused item: choosing a row in Review, Impact or Check
focuses its item, and Review and Impact open on the focused item's row, else on their first
row (Impact says so when an agent pointed at an item that did not change since that base);
after **Mark reviewed** Review goes on to the next link, as the terminal UI does.

A click on a section's heading in the item pane (**Problems**, **Fields**, **Upstream** and so on), or
Enter on it, folds the section, and unfolds it again. The choice holds for every item and is kept in the
browser: Problems stays folded also when the next item has an error, with the number of errors in red in
its heading. Folded, the links say how many are to be reviewed or missing, and
Results the item's outcome. **Edit** and **Add link** stand in the headings and work folded too; while a
form is open its section is.

**Text**, the first section, is the item's text as it is saved, so that a problem in Check, or a change
in Impact or Log, is read without leaving the view. It starts open where the text is nowhere else on the
page, as there and for an item of another project, and folded where it stands beside the pane, as in
Browse; each of the two keeps your choice. A long text shows its first lines and **Show all**. When the
copy of another project may not be the version your model names, a line below the title says so.

An item of another project reads as it does there: its fields, their names and values, and its document's
fields go by that project's model, also when your model has a type or a field of the same name. Should
that model be unreadable, they are shown as written.

Every view has its own address, so the browser's back and forward, bookmarks and shared
links work, and a link to an item shows where it goes. A link to an item of an external
project opens it in that project (served beside this one), from Browse and from the item
pane; one whose project is not available says so.

[Autolinks](model.md#autolinks) are links where text is read, opening in a new tab; the
editors show the text as written. Field names, and enum and bool values where the model
asks, read [in plain words](model.md#names-in-plain-words), the text as written as their
tooltip; forms, the query builder and diffs keep them as written.

### The tree

The tree starts folded: a group opens when you unfold it, when the focused item is in it (by
the tree, a link, a search or a document; it folds again when the focus moves on from
outside the tree, unless you unfolded it) or when the filter matches in it, and switching
between by trace and by files keeps the focused item in view.

By trace every item is in the tree, as in the terminal UI: the items without upstream links
are its roots, and of items that link in a circle (two that refine each other) the first is
one, since none of them is at the top; the tooltip of its key says so. While obsolete items
are hidden, an item whose upstream items are all obsolete is a root too.

By trace the tree unfolds 13 levels. Where there is more, a row **More below: show its trace**
shows the trace of the item above it in [Current](#current), which goes on to the end.

The buttons beside **Show obsolete** unfold the whole tree, or fold it around the focused
item: only the rows leading to it stay, each group's others behind a row **N more** that shows
them again; by files the documents sit in their directories, as in the terminal UI, and every
directory and document stays listed, folded.

The filter box (`f`) takes text, found in keys and titles as you type it (`Brake (front)`,
`v1.2`), or a query as in `tyr list` (`risk > 3`, `!obsolete`), told apart as in
[Search](#search), except that `risk>3`, without spaces, is a query here.

**Problems** (⚠) and **New since you looked** (●) at the right end of the filter box filter the
tree to the items with a problem, or those an agent or a change on disk touched since you
looked, each with how many it keeps; the box shows the one chosen as a chip (× or **Esc**
removes it, typing replaces it). The items changed since a version are in [Impact](#impact);
the terminal UI's filter **Changed since …** keeps those.

The tree by files lists every document, also one without items.

### Current

**Current**, between your pinned items and the tree, is the trace of the focused item, as
`tyr trace` gives it: its upstream items with the roots at the top and each chain down to
the item, as the tree shows them, then the item, then what is below it, two levels unfolded
(deeper groups are read when you unfold them; a group of more than 20 shows its first 20 and
**N more**, upstream too, and a first level of more than 20 leaves the second folded).

An item with more than 20 items directly upstream shows those instead, nearest it, each
folded over its own upstream. Each row names the link to the row it hangs under, and its
tooltip says the link in words ("SW-1 refines SYS-1"); another project's item is
PROJECT:KEY, PROJECT the last part of the project's id as in the terminal UI, and opens in
that project.

Current follows the focus wherever it moves, except to a row chosen in Current itself: the
rows stay where they are, so you can walk the trace, and the crosshair in its header, `.` or
**Trace from here** in the palette traces from the item you are on. Its header folds it;
unfolded it takes a share of the tree's height, set by dragging its lower edge (as the
pinned items'), so the tree below does not move as the focus does.

### Panes and scrolling

Drag the edge of the tree, the item pane or the Document outline to resize it (or focus the
edge and press ← →; a double-click resets it), and close or open it with its button, `t`,
`i` or `o`; a closed pane is a narrow rail that opens it again. The browser keeps the widths
and what you closed.

Review, Search, Impact and Log start with the tree closed, each keeping its own choice;
Model starts with both the tree and the item pane closed, keeping its own choice of each. A
window too narrow for the panes closes the item pane, then the tree, then the outline, on
its own until it is wider again; opened from its rail, such a pane slides over the view
(**Esc** or a click outside closes it). Review and Impact need more room for what they
compare: there the item pane closes below about 1090 pixels. Below 760 pixels the panes are
shown one above the other, the tree closed to its bar until you open it. `f` shows a closed
tree for its filter, and **Esc** closes it again.

In the Log, Impact and Review, drag the border between the list and what is beside it (or
focus it and press ← →) to share the width between them; each keeps its own. The list and
the diff beside it scroll on their own; another row chosen shows its diff from the top.
Click in either (or Tab to it) and **Page Up**, **Page Down**, **Home** and **End** scroll
it. The switches above a diff stay in view as it scrolls.

### Find in what you read

**Ctrl+F** in Browse or Document finds text in what the view shows: the item's fields,
title and text, or the document's items and the text between them (not what **Items
only** hides). Every match is marked, **Enter** and **Shift+Enter** step through them, and
**Esc** closes the bar; Ctrl+F again in the bar is the browser's own find.

## The first page

Without an item chosen the web UI shows the project: first how far it is, in the lines and numbers of
[`tyr info`](commands.md#tyr-info), then what it holds.

```text
Decided     sw_req: 41, 25 review, 12 approved, 4 without a status
Linked      38 of 41 sw_req have a test
Tested      41 sw_req: 35 pass, 4 fail, 2 not run
            commit 3f9a1c2
            judged 5 min ago; this view is not the evidence
To review   3 links changed since their review, 2 with no review recorded
To repair   2 errors, 3 warnings
```

- A number is a link to what it counts: the requirements in Search, Check's Problems, Coverage or
  Results, Review. A number of Tested opens Results at the rows it counts; where the run has
  another number of them by then, a notice says both.
- **To repair** counts apart, muted, what fails only `tyr check --strict` (`1 only with --strict`).
- **Not read** stands above them all when a file or a tag could not be read: the numbers may then lack items.
- **Decided** needs a type that says [which values mean done](model.md#which-values-mean-done), and
  **To review** `review: true` in the model.
- **Tested** is there once this browser tab has [a run's files](#results-of-a-test-run), and says when
  tyr judged them. It says `judging…` until that is done, the rest of the page doesn't wait; and
  `may be out of date` with why once a file or the project has changed. A link is no test result: only this line
  says that something passed.

**Report…** below them [saves a report](#save-a-report) of the project as a file.

**Projects that use this one** follow below, one row each with its links, reviews and errors in short, such as
the variants of a [product](product-lines.md). They are projects this one's model lists which link to its
items or take definitions from it. The numbers are each project's own; a click on its name opens it. One
that is not available stands there with why, and without numbers. Ten rows show at first, **Show all** lists the rest.

## Perspectives

### Browse

The focused item, with its fields and text, between its upstream and its downstream items; a
click on one of them walks to it. **Edit text** is at the item's top right.

### Document

The Document perspective shows each item as the terminal UI does, by its document's
[layout](model.md#layouts): its heading at its level among the document's other headings,
the layout's values in the margin, at the right edge and on lines before and after the text;
the key's tooltip names the item's type.

Its outline lists the document's headings (underlined ones too); a click scrolls the
document to the heading, just below the document bar, whether or not an item is selected,
and changes neither the selected item nor the address. A link to a heading opened in a new
tab or copied opens the document there.

A change read while you read (on disk, by an agent, in another window) leaves the view where
it is. While the selected item is out of view, the document bar shows its key and ↑ or ↓ at
its right end; a click on it, or `L`, scrolls it back into view, a third down. Below 760 px
the document bar stays at the top of the window.

`2` opens the selected item's document, or with no item selected the document you had open
last.

A document's id, layout and fields show below its bar in the Document perspective; when the
model declares fields for documents, **Edit** there sets them (`tyr set FILE`). The item
pane names the item's document with the document's fields.

Go to (`Ctrl+K`) also finds every other Markdown file of the project. In a document's text,
a relative link to another Markdown file of the project opens it in Document at the heading
its `#anchor` names (the browser's Back comes back), and front matter shows as written.

An image of the project (`![Block diagram](img/diagram.svg)`: PNG, JPEG, GIF, WebP or SVG, up to
20 MB, its address relative to the file it is written in) shows where it stands, in Browse,
Document, the items read in Search and the item pane's **Text**. A click opens it in full size in a new tab, an SVG with the
pictures and fonts its file holds: no script in it runs, and nothing else is loaded. One that is
missing or can't be shown says so in its place, such as `image not found: img/diagram.svg`. In
headings, tables and lists, in the item pane's fields, in Review, in diffs and in the text editor it is a
label with its description. An image of another website is always such a label, with a link to it:
tyr never loads one, so no other site learns who reads what. **A changed picture is not noticed:**
Review compares an item's text, which names the same file as before, so no link becomes suspect.

An alert (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`, with a title after it
if you like) shows its kind by its label, an icon and a colour: blue, green, violet, yellow and red.

Bare web addresses (`https://…`, `www.…`) are links, a code block has its language and title above
it, a backslash at a line's end breaks the line (two spaces do so only in a document's text between
items: tyr reads an item's text without the spaces at its lines' ends), and footnotes (`[^1]`) are numbered
and listed at the end of the text; a number leads to its note, and `↩` back. In a document that
you can edit the notes stay where they are written. A note belongs to one item's text, or to the
text between two items: a reference to a note elsewhere in the document shows as written.

Formulas are drawn: `$v^2$` in a line (also in GitLab's form, with a backtick inside each dollar),
and on lines of their own `$$ … $$` and a code block of the language `math`.
Copying one gives its source, and the search in the page (`Ctrl+F`) finds what is drawn. The text
editor and diffs show the source. tyr knows this part of LaTeX:

- `^`, `_` and `'`; `\frac`, `\dfrac`, `\tfrac`, `\sqrt` and `\sqrt[3]{…}`; `\left` … `\right`
- the Greek letters; `\le`, `\ge`, `\ne`, `\approx`, `\times`, `\cdot`, `\pm`, `\in`, `\to`,
  `\Rightarrow`, `\infty`, `\sum`, `\prod`, `\int` and others alike, `\%`, `\degree`
- `\sin`, `\log`, `\max`, `\lim` and others, `\operatorname{…}`
- `\text{…}`, `\mathrm{…}`, `\mathbf{…}`; `\hat`, `\bar`, `\overline`, `\dot`, `\ddot`, `\vec`, `\tilde`
- the spaces `\,` `\:` `\;` `\quad` `\qquad`
- `\begin{…}` with `cases`, `aligned`, `align`, `split`, `matrix`, `pmatrix`, `bmatrix` or `vmatrix`

A formula with anything else is never drawn in part: its source stands in its place, underlined
with dashes, and its tip says what tyr doesn't draw. So does one that may mean something else than
LaTeX reads: `10^-3` is 10⁻ and then 3, so write `10^{-3}`, and `t_{max}` for `t_max`.

### Search

Search finds items by words from their titles, keys, text or text fields such as acceptance
criteria (the text's matches after those in titles and keys, and last those in fields, whose
rows say where: `in Acceptance`; the count and the form that changes the chosen items say how
many they are), matched as you type, or by a query as in `tyr list -q`, run with Enter; a chip says
which it took and switches it. `Esc` empties the box, and again leaves it. Opened
with nothing searched, Search starts in the box; with words or a query there, the matches have
the keys.

The matches are listed with the columns you add; choose several (a click one alone, Ctrl or
Space adds, Shift a range, Ctrl+A all) and read them below as their documents show them. A
click on one shows it in the item pane, and the other perspectives open on it. A new search
keeps chosen the items it still finds.

A click on a heading (Key, Title or an added column but Links and Linked from) sorts the
matches by it, as `tyr list --sort` does, again the other way, a third time back to the
list's order; the chosen items are then read in that order.

Drag a heading by its name to move its column, or use the arrows beside each shown column in
the columns menu; drag the edge of Key or a column (or press ← → on it) to resize it,
double-click it to fit the cells, `Home` for the first width. Order and widths are kept per
project in the browser.

The address keeps the search and its sort, so it can be bookmarked or shared.

**Build** puts a query together from conditions, and `?` beside it explains the query
language with examples from your model. The builder's fields come in sections (this item,
counts, its document, other items by links); each row is joined to the one before by and or
or (and binds tighter, as in CEL, shown by a bracket), takes a `not`, and moves by its ⋯
menu or by dragging its handle, into and out of groups whose quantifier is All of, Any of,
None of or Not all of, four levels deep at most. It shows the query in plain words and as
CEL, and opens on a query typed by hand when it is made of its conditions, `&&`, `||`,
`!( )` and parentheses, saying when applying would write it otherwise.

#### Change many items at once

With two or more items chosen, **Change 32 items…** (also in Go to) opens a form above the
matches for all of them. **Set a field**: choose the field, what to do (set it, remove the value;
add to or take from a field of several values) and the value. Before you write, it shows how
many items change, from which value to which, how many have the value already, how many
reviewed links turn suspect, and the command. If one item can't take the change, nothing is
written and the form says which and why. An item somebody changes meanwhile stops the write
too: the form shows the change anew.

**Links** adds, points or removes. **Add a link** links every chosen item to one target; those that
have the link already are counted, not refused, and each new link of a reviewed type needs a review. **Point at another item** and **Remove** first ask
which links, by type and item, each with how many of the items have it (`3 of 5 items  verifies →
SW-1 …`); what would change is shown before you write, and the items without such a link are
counted. A link pointed at another item needs a review there. **Move** asks for the place as [for one item](#move-an-item) and keeps
the items in the order of the matches.

There is no undo: after setting a field the form lists the old values. It is about the items you
opened it for, also when you search or choose others then (it says so, and can take those
instead), and stays open for a next field. Fields that not every chosen item's type has are
not offered; **Leave these out** goes on without the items that lack one.

A list or table in an item's text whose query fails says why in its place, as Document does.
Above a table with queries stands [what they ask and find](items.md#tables), a long condition cut
with `…` and whole when you point at it. An item's text shows the rows as they are written: the
line says so when those are not the rows of now.

### Check

Check has two views, and a third, [Results](#results-of-a-test-run), where the model has events.
**Problems** lists what `tyr check` finds in the terminal UI's groups:
errors, gaps (a link a rule requires or wants and an item lacks, see
[Coverage](model.md#coverage)), [broken links](items.md#ordinary-links-that-lead-nowhere) where the
model asks for them, and warnings; the top bar counts a broken link as a warning and the rest the same way. `tyr check` and the
first page count a gap as the error or warning it is, which its heading says (`1 error, 2 warnings`). A click
on a problem focuses its item, or opens its document at the line, and a `suspect-link` or `unreviewed-link` warning has a
**Review** button that opens Review at its item. **Fix what tyr can** writes the text tyr
keeps up to date (`tyr check --fix`).

Then, muted, come the **Known gaps**: links and required fields that are missing and that the project
[accepts for now](model.md#a-rule-that-starts-softly), by what is missing and why. `tyr check` does
not fail on them, so they mark no item and are not counted among the problems, but they are still
gaps: the top bar says how many there are, without the ✓ it has otherwise, and so does Check when
there is no problem. The item pane names those of its item, with the reason. Here they are only
read: `tyr known-gaps --add` accepts one, `tyr check --fix` (**Fix what tyr can**) takes out those
that are closed. Of more than 200 the first are listed, and **Show all** lists the rest. Without the
list there is no such group.

Last, muted, comes **Only with --strict**: what the gate `tyr check --strict` reports beyond that,
items without a title and texts that break their type's [wording
rules](commands.md#tyr-check). They are no problems, so they mark no item and are not counted
among them; the top bar says beside its counts how many there are (`2 only with --strict`, in the
tooltip where room is short). `--strict` also fails on every warning. Of more than 200 the first are
listed, and **Show all** lists the rest. Without such findings the group is not there.

After a write that was cut off (tyr killed between two files), Check says [what it
left](configuration.md#editing-behaviour) above both views, until the files are whole again.
After a git merge it says there which items lack [what a branch
changed](review-and-history.md#after-a-merge), until they have it back or the next commit, and
which are agreed with a text that no branch had agreed, or reviewed on one branch and changed on
another.

**Coverage** shows for each rule how many items have the link, the rule as a sentence, and the items
without it, as `tyr coverage` does; known gaps are counted beside the number and listed under their
reason. The address says which view is open, so a reload stays on it.

#### Results of a test run

```sh
tyr webui --events 'build/logs/*.log'       # opens on the results
tyr webui --events 'v0.9/*.log' --head v0.9  # judged at that version
```

**Results** shows what the run leaves open, the worst first, and why, down to the failing test, its
run and the line in the log, in the words and order of `tyr events --strict` and of the
[terminal UI](events.md#in-the-terminal-ui). Further down are the problems in the events, the
notes, the files read and what is not open. A click on a row, ↑ ↓, or Enter on the selected one,
focuses its item, which the item pane shows, also when it is of a project that yours uses: your
project stays open, and the item is edited in its own. The selected row stands whole below the list,
with **Copy the place** for the file and line, to open it in your editor.

**Beside the item you read**, in any perspective, the item pane then has a part Results below the
problems: a requirement's status, its tests with their outcome and each result with its run and line in
the log (a click copies the place); for a test its own results and the requirements it counts for, with
their status, since a test can pass while its requirement is only partly tested.

**Change**, beside the files at the top of Results, names others in one line, with patterns and quotes as
in a shell: `'logs/night run/*.log' logs/hil.xml`. They are for this browser tab, also after a reload;
other tabs and windows keep theirs. An empty line shows those `tyr webui` was started with. Files that
are refused, such as a name that no file has, are told so beside the line, and those shown before stay. **Report…** beside it
[saves a report](#save-a-report) with these results.

**At version**, in the same form, judges them at a tag or commit instead, with the requirements, tests
and model it had, as [`tyr events --head`](events.md#judging-a-version-that-was-released) does (only for a
project with version control). Empty, they are judged by the project as it is now. The version stands
beside the verdicts wherever they show: at the top of Results, in the item pane, also at its folded
heading (`pass at v0.9`), and in Tested on the first page. Where all of the run was made on one other commit of
the project, **Judge at 3f9a1c2e0b7d** does it with a click; **Change** and an empty version lead back. A
version there is not is refused beside the line. The items you read are those of now. Where one
read otherwise at that version, in its text or a field a review is about, the item pane says so
under the verdict's version and leads to the change (**Show the change**), and its folded heading
says `pass at v0.9, another text`.

- It is **not the evidence**: the command whose output is stands above the rows, with a button that
  copies it. Besides this view, the item pane and [the first page](#the-first-page)'s Tested nothing shows them:
  no count, mark or verdict of the check changes with the results.
- When a file, the project or its history changes, the view says `may be out of date` and why, and
  follows by itself, as the terminal UI does. It says so too when the server stops answering.
- The files belong to the project you started the server in, and names count from the directory you started
  it in. With another project chosen in the top bar no results are shown. Choosing the project the files
  belong to in the top bar keeps Results open when that project's model has event types; a project with no
  events opens Check's Problems.
- The server reads any file you name that you can read, as `tyr events` does, and shows what stands in tyr's
  event tags in it. Only signed-in browsers can ask for it; think of that before you open the server to
  other computers with `--allowed-host`.
- It follows the files of a tab while that is open, of at most four different lists besides those of the
  start. A fifth is refused: close a tab that shows others, or empty its line.
- `tyr webui --events` for a project whose web UI runs already opens it when it shows the same
  files at the same version, also when you name them from another directory. With others it says so: name them in
  Results, or stop the running one (Ctrl+C) and start again.

### Review

Review lists the links to review under the item that changed (**R-1 changed (suspect)**), the
unreviewed ones last, each by its item and title; the list's lower edge says where you are, such
as `412 of 1000`. Beside the list stands what you judge, as in the terminal UI, in two cards:

- the item the link is written in, as Browse shows it; for a test in a source file with the code
  below its comment, at most 20 lines, and a link to the whole file;
- the linked item: what changed since the link was reviewed, word by word, then the fields and the
  text that did not change, and the other links to it with their state, a reviewed one
  with the day and the [commit that recorded it](review-and-history.md#when-a-link-was-reviewed).
  A field with
  `suspect: false` says that it is `not part of the review`; a derived field stands apart, since
  it may have changed.

The list and each card scroll on their own; drag the border between the cards (or focus it and
press ↑ ↓) to give either more room.

**Mark reviewed** counts for the text you were shown. If someone else changed the linked item or
the item itself meanwhile, nothing is marked, a message says so, and the card shows the new text,
or does already: look again, then `R`.

**Take back** (`U`), below the list, takes the last review made in this window back, as
`tyr review ITEM --undo` does: the link [waits again](review-and-history.md#taking-a-review-back)
and is chosen. Pressed again, it takes back the one before it; the links of a group marked at once
come back together. Where a link has another mark by now, because somebody reviewed it since,
nothing is written and the notice gives the command that takes that one back.

**No…** (`x`) is the other answer, for a link that does not hold: change the item's title or text,
change the linked item, point the link at another item, remove it, or leave it suspect and go on.
Click one or press its letter; `Esc` closes the menu. A link you point at another item leaves the list
and comes back under that one, to be reviewed there. Leaving it writes nothing: the link stays suspect, and `tyr check`
goes on saying so.

A linked item with no change since the review is shown as it is now, saying so. When what changed cannot be shown (no review recorded, no
version control, the version reviewed not found in the history), it is shown as it is now under
the reason, as in the terminal UI; a linked item of another project that is in no repository
has no version control (`history` false in `tyr review --list --format json`).

When nothing waits, **Show reviewed links** lists the links that are reviewed, each with the day and
the [commit that recorded it](review-and-history.md#when-a-link-was-reviewed). For one item, open
**Reviewed links** in the item pane: its links and those to it. The history is read when you open
the box, and nobody is named: the commit doesn't say who judged. A row also says when the item the
link is written in [changed since](review-and-history.md#what-a-review-doesnt-notice), and in what.

#### Many links after one small change

When a value was renamed or keys changed, many links are suspect for the same reason. Review
puts [links with the same small change](review-and-history.md#many-links-at-once)
in one row at the top of the list, such as `priority: high → essential` with the number 300, and
shows the change, every item it was made to and the links to each in one card.

- **Mark 300 reviewed** (`R`) asks first: `Mark 300 links to 100 items reviewed?` Only the button
  in that question marks them; `Enter` alone doesn't, and `Esc` closes it. If a link or an item of
  the group changed while you read, nothing is marked, a message says so, and the group is shown
  anew.
- `→` (or `Enter`, or the arrow in the row) shows the group's links as rows of their own; on one of
  them `R` and `x` answer for that link alone. `←` hides them.
- **No…** (`x`) opens the group at its first link, or leaves it suspect and goes on.

Reading the history can take a moment in a large project: until then the list's lower edge says
`looking for equal changes…`, and every link stands by itself.

**Show only…** (`f`) shortens a long list to the links written in items of a type, in a folder or
in a document, or in what a [query](commands.md#queries) finds; the heading says
`42 of 1287 links to review, in tests/pump/`, and **Show all** (`F`) brings the others back. A group
then holds only the links shown. The lower edge counts the links marked since you opened the page.

If somebody else marks the link or the group you are looking at, another one is selected, and the
first answer only says so: look, then answer.

Links another project writes to items here are reviewed there: under the list's intro a line
says "1 link from PROJECT waits for review there." with **Review there →**, which opens that
project's Review on the link. In the item pane a link's `suspect` or `unreviewed` goes to
its row in Review, in the project it is written in.

### Impact

The items changed since a version, those **Now obsolete** and **In force again** first, a modified one with what changed in it (`(text)`), how many items the change reaches in each project that
uses this one, then the items affected downstream, theirs included (`PROJECT:KEY`), each
marked **suspect**, **unreviewed** or **reviewed since** where its link is reviewed, with how
many more changed themselves, and upstream items with a link of their own to a change in another project, and what refers to a
modified item in its text, as `tyr impact` lists them, and below which files with items or events changed outside of items (not code without any: `git status` and `git diff` show that). **Changes since** takes a branch, tag or commit, and **Compare** applies it;
empty, it is the last commit. The address keeps it (`?base=main`), to bookmark or share. **Report…** beside it [saves the change](#save-a-report) since that
version as a file. The chosen item's change shows beside the list. Only with
`vcs:` in the model.

A document whose [own fields](model.md#documents) changed is a row with the new values. Its name,
here and in the Log, opens it in Document; choosing the row leaves the item pane as it is.

### Log

The Log reads the history a page at a time, as the terminal UI does: **Show older history**
under the list adds the next page, and the note beside it says how far back the history was
read, or that it reached the beginning, and how many commits changed no item and are not listed. A commit that changed the model, or a definition it
takes from another project, says `model`, and its diff starts with what changed there. A
commit of another project's own repository is compared in that project. A commit that changed
only other projects has their names before its subject. Only with `vcs:` in
the model.

### Reading a diff

A diff's text (Log, Impact, Review) reads as **Rich text** at first, as the terminal UI's
rendered diff: each heading, paragraph, list item, table row and line of code compared as it
reads, the changed words marked inside it, a block added or removed shown whole, a list's
numbers no change. **Markdown** shows the text as written, line by line. The switch sits
above the diff, left of **Inline | Side by side**; `v` and `s` switch them, and each choice
is kept.

A changed field with a long value (a line break, or more than 40 characters) stands below the
text under its own name, whole, and follows both switches as the text does, so that a point
added to an acceptance list is one added point; a field that isn't Markdown is always shown as
written. Another project's field is Markdown when that project's model says so. The other fields follow in a table, old → new, then the links.

A block whose Markdown alone changed (emphasis written otherwise, a link's address) is
marked `≈` (the terminal UI notes such a change only when nothing else changed); when only
the Markdown changed, not what it shows, the diff says so and offers **Markdown**.

### Model

Model shows what `tyr-model.yaml` allows in two views, **Summary | Source** (`v` switches
them; the Source has an address of its own, `?view=source`).

The **Summary** starts with a row of contents and the **traceability**: which item types may
link to which, the most upstream first, each link marked `required` or `wanted` when a
coverage rule asks for it and `reviewed` when its links are reviewed, as a **Diagram**
(boxes in layers with their items, each leading to its type's card; a line lit under the
pointer, a tap or with its box focused, the rest fainter; at first in a window of 760 px or
more) or a **Matrix** (a table, the diagram's text alternative), the choice kept in the
browser.

Where the model has [event types](events.md), such as test results, the diagram shows each as
a rounded box at the bottom, with dotted lines to the types it judges and, under its name, the
links its results follow (`through verifies`), or `annotates` where it judges nothing. Point at
the box to light the whole way, from the tests to the requirements their results count for; a
click leads to its card. Under the Matrix a table says the same. Both show the rule, never a
result: those are in Check, under **Results**, and beside each item.

Under **Coverage and review** each coverage rule reads as a sentence, such as "Every sw_req
and every sys_req needs a verifies link from test", with how many items meet it ("none
written yet" when there are none) and **N not linked**, which opens Search with a query
that lists them. The query takes a link from an obsolete item, or one from another project
that coverage doesn't count, as given, so it may list fewer.

Below a rule stand the [projects that use this
one](several-projects.md#coverage-in-the-project-that-others-use) and cover its items, those
not available in which a missing link may be, and what its exceptions excuse, with their
counts and reasons, as in Check's coverage table; so do its [known
gaps](model.md#a-rule-that-starts-softly), which stay among those not linked. Then come the reviewed link types and the
fields whose changes do not count.

A card per item type follows: its items (**N items** opens Search with them), where they are
written, the key pattern, the links it makes and receives, its template and wording rules,
and its fields with their values and marks as the terminal UI words them (`required`,
`unique`, `shown`, `several`, `not in review fingerprints`, `beside results`, `derived` with its
template).
Then the link types with their direction, coverage, review and number of links, the event types
(what they judge, which values pass and fail, where a result counts, and what is out of scope of
a run and why), the event sources (their fields, the one with the commit, and the runs a result
is expected in), the external
projects with their items and the links from here, the documents' fields, autolinks and
layouts.

What the model takes [from another project](several-projects.md) says so: the card (**Taken
from**; a field `added here`, a key's `type set here`), the link type (`taken`) and, with
what was left out of a link type, the external project.

**Source** on an item type, link type, event type or event source written in this file opens
the Source at its line, marked, and **Edit** then starts there.

The **Source** is the file as written, its lines numbered as in an editor. **Edit** changes it as text: **Check** validates it
without writing, and **Save** writes only a valid model; after what is wrong stands the line of
the file it is about (**line 14**), which takes you there. When somebody else changes the file
meanwhile, changes to other lines are merged into your text, with a notice; where you both
changed the same lines, choose with **Compare**, **Keep mine** and **Use theirs**, as [for an
item](#when-someone-else-changed-it). **Compare** shows the lines each of you changed, also
after a merge, and after **Keep mine** the editor says what saving undoes. A save refused
because the file changed does the same: you save again. An edit not
saved stays, wherever you go and after a reload: a dot on **Model** says so, and `8` goes on
with it. `Escape` and **Cancel** ask once more before they drop what you typed. A model left broken on disk
can be repaired there; the Summary shows the error with its lines and a link to it.

## Everyday tasks

`Ctrl+Enter` saves the form you are in, whichever it is, and `Escape` leaves it, asking first when
you [typed something](#what-you-typed-and-did-not-save).

The web UI edits as the command line does, unless it was started with `--readonly`. A notice
names what each write did, as a warning when the check now finds something about the item; one that
[stays decided with another text](review-and-history.md#when-a-decided-item-changes) is named last.
Notices stand at the top right, in a narrow window at its top, three at most; the oldest gives
way, but a warning or an error waits until you had time to read it. One you point at stays, and
**Close** takes it away. A text saved with new references or lists gets their words written after
it, and one notice tells what is left. **Fix what tyr can** in Check writes the text tyr keeps up to date (`tyr check --fix`).

Many forms show the `tyr` command that does the same, with **Copy** beside it. Where the project is
on Linux or macOS it is whole: a text with all its lines and every one of many items, so that it does what
the form does when it is pasted into a shell there; a long one scrolls in its box. On Windows a sentence stands
in its place where its shells can't take the text, such as one of several lines, and the command for items made of
several chosen paragraphs names a file that you would write first.

### Add an item

A new item goes under a heading of the document with **New item** beside the heading's
words: always there where the heading holds no item yet, else under the pointer or the
keyboard (Tab reaches it; so does `V` to the heading, then `c`). **New item** in the
document's bar puts one at the document's end, also in a document without headings or with
nothing in it.

**New after** in the item pane puts one after the item, and **New downstream** one linked to
it, at the end of a file you may change, or name anew. In a source file each starts above the
next test function that has no item yet, as [the terminal UI does](terminal-ui.md): **Place**
names the function and offers the others, after each item and the file's end. **New downstream** offers the likeliest
type first: one whose link the item lacks, then the one that most such items have below them.
Its file starts as the one that holds the item's last item of the type, or its neighbour's;
the list of files has those with items of the type first and source files without items last.

Where no document is shown, **New item** makes one: in Browse without an item, on Document's
page without a document, in the empty tree of a new project ("No documents yet."), and in Go
to (`Ctrl+K`, "new item in a document"). It asks for the **File**, one that is there or a new
one, and says at once when the item may not go there.

A new Markdown file, there or with **New downstream**, also asks for its **Document title**.
The document is written together with its first item, or not at all.

**New like this…** (Go to: "new item like the focused one") makes an item as
[`tyr create --like`](items.md#an-item-like-another-one) does; **Fill in as SW-12** in the form of
**New after** does the same and keeps what you gave. The form says what it is filled in with, what
not and why, and how many items link to SW-12, of which none will link to the new one. What is
still SW-12's is marked `as SW-12`, a link `to review`; the mark goes when you choose something
else. The text starts empty: **Start from the text of SW-12** puts it there, and while the words are
the same that is said beside **Create**. When SW-12 changes meanwhile, what is still its own follows
it, and what you gave stays.

All open the same form, where the item will be: in the document shown (on Document's page for
a document you name), else in Browse below
the item. The cursor is in its title. **Place** says where in the words `tyr create --under`
answers with (`under Limits, after SW-PED-1`) and offers the other places there, such as
first under the heading, above its text, and before its first item; then the type, title,
text, key (filled in with the [next free one](model.md#keys); one the type leaves
optional may be emptied) and the fields and links the type requires, nothing chosen for you:
what the nearest item of that type in the document links to stands first in the list and says
so (`N-1 Show the time (as R-2)`). Only **New downstream** starts on a link, to the item you
asked for it from, and **New like this…** on what the other item has. **More fields** unfolds the
type's other fields, which you may leave empty; the form remembers whether you had them open.

`Enter` or `Tab` in the title goes on to the text, which is written in the same editor as an
item's text, as **Rich text** or **Markdown**;
leave it empty for the template's. **Create** (`Ctrl+Enter`) runs the command shown and
selects the item.

What you type stays when the file changes meanwhile (the document waits, the places follow;
were the heading or the item to go, the form asks for the place again and offers every
heading), when the model does (the form then asks what it asks now, and you type on at the
same letter), when the write is refused, and on the first `Escape` or **Cancel**, which asks
once more. A value you chose that the model has no longer, since it changed meanwhile, stays
shown as `ccc: no longer in the model`, and **Create** waits until you choose another. When
you leave the form for another item, document or perspective, or reload the
page, a line over Browse and Document says "New item under Vents: not finished, what you
typed is kept.": **Continue** goes on with it, **Drop it** drops it. **New item** at the
same place goes on with it too.

### Split a requirement in two

**Split…** in the item pane (Go to: "split the focused item") opens one form on the item's page, for a
requirement that says two things. Reading in Document, select the part you want apart: a bar says
"Part of SW-12 selected" and offers **Split…** with that part on its way to the new one.

1. **Its text.** Each sentence, list entry or table has three answers: **Stays**, **New one** or
   **Both**, the last for a limit or a unit that holds for the two.
2. **The two texts** they give. The new one's is in the editor, with its title and key; **Edit**
   opens the other. Where one sentence says both things, put it on **Both** and shorten each text.
   A text you changed is not written over by a later answer, until you press **Write it again from
   the pieces**. Words that are in neither text any more are named.
3. **Its own links**, only where it has two or more upstream, such as two items it refines: say
   which part keeps each. They start on **Both**, which loses nothing, since Review asks about each
   later; where links of that type are not reviewed nothing is chosen, and **Split** waits. With a
   single one there is nothing to ask, and a line says that both have it. A line also says when a
   part would have no such link.
4. **What links to it**, its tests first: say of each which part it is about. Links the item has
   itself downstream, in models where requirements link to their tests, stand here too. A row opens
   to the test's text and code. Nothing is chosen for you. A link you don't answer stays where it is
   and Review asks about it later; where links of that type are not reviewed nothing would, so
   **Split** waits for your answer.

**One per piece**, at the top, makes an item of each piece on New one: for a list of conditions that
are to be requirements of their own. A piece on Both goes into each, and so does the line that leads
the list. Each new one has a row with its title and, unfolded, its text; the first gets the key
shown, the others the next free ones. A link then has a box for the item and one for every new one,
by the numbers of the rows; what the item refines goes to all of them, each to be reviewed. Take a
piece back, and the links that were about its item are asked for again.

Beside **Split** (`Ctrl+Enter`) stands what it still waits for and how many links will need a review:
no link counts as reviewed because of a split, and "Stays" is not a review either. The links that the
item has itself, such as to what it refines, lose their review too when its text changes. All files
are written, or none. When one of them changed on disk meanwhile the form follows, asks again for what
is another now, and says so. What you answered and typed is kept as in the other forms ([What you
typed and did not save](#what-you-typed-and-did-not-save)).

Then a line says what became of the text and the links, and **Review 6 links** opens the first of
those to judge. **Undo the split** there puts every file back as it was, the reviews of the links
included. It is offered until one of those files changes, also by a review of such a link, something
new leads to the new item, or tyr is closed; from then on the line says why it can't be undone, such
as "docs/req.md was changed since". Put the files back yourself, as with `git checkout`, and the
line goes. [Splitting a requirement](items.md#splitting-a-requirement) has the rules, and the
command that does a part of it.

### Move an item

**Move…** moves an item. It stands beside **Edit** at the item in Document (↕ where the key
stands beside the text), in the item pane, and in Go to (`Ctrl+K`, "move"). It opens in the
item pane, with three lists: the **File**, the **Chapter** (its headings) and the **Place**
under it, in the document's order, starting where the item is now. A source file has no chapters: its places are after each
item, above each test function without one, and its end. **a new file…**, last in
the first list, asks for the path of one to make (`Enter` there moves; where that file is there
by then, tyr says so, and `Enter` once more writes at its end). A document of the list that was
deleted meanwhile isn't made again: nothing is moved. **Move** (`Ctrl+Enter`)
runs the `tyr move` shown; the item stays selected, in Document where it is now.

### Move a chapter

**⋯** beside a heading, after its **New item**, has **Move…**: it moves the chapter, which is
the heading with everything below it up to the next heading of its level or a higher one. So do `m` on a heading
chosen with `V`, and Go to (`Ctrl+K`, "move a chapter"), which also asks for the
**Chapter**. The document's title stays where it is.

The form asks for the **File**, one that the model lets the chapter's items be in or **a new
file…**, and for the **Place**: before or after another chapter, or under one. The chapter
and its subheadings take the level of the place; the items stay as they are. A place
that would put items under another heading or make a heading too deep is not offered, and a
line below the list says why.

Before you move it, the form says what goes along, what stays behind, the new level, which
fields taken from the document change, and the links to its headings that would break. Those
are listed, not changed. **Move** (`Ctrl+Enter`) runs the `tyr doc --move` shown, and the
page goes to the chapter in its new place. The line on top says where it was, and lists the
links to change, each a way to its place. A link goes from the list once you mended it. Your next
change takes the line away, but not the links that are left; **Close** does.

In a new file the chapter's heading becomes the title. A chapter that somebody changed since
the form looked at it is not moved: the form looks again and says so. What you chose
stays, as in the form of a new item, also after a reload: "Move the chapter Limits: not
finished, what you chose is kept."

### Add and rename a chapter, write its text

**New chapter…** is in the same menu, in the **⋯** of the document's bar and in Go to; an empty
document has the button **New chapter**. Choose the **Place**, which starts after the heading
you opened it at, and type the **Heading** without `#`: it takes the level of the place. In a
document without headings it becomes the title. `Enter` or **Create** writes it with the
`tyr doc --add` shown.

**Rename…** in the menu of a heading, of the title too, makes the heading a box: `Enter` writes
the new name, `Esc` leaves it as it was (asking once when you changed the words). Links to the heading, such as `other.md#limits`, are
listed below while you type and after the change, each a way to its place; tyr changes none of
them.

**Write text…** in the same menus opens the [text editor](#the-text-editor) for text where there
is none, for example under a new chapter: choose the **Place**, under a heading, beside an item or
at the document's end, and **Write** (`Ctrl+Enter`). A heading in the text needs more `#` than the
one it goes under. Text that is there already is changed with its own **Edit**.

What you typed stays when the write is refused and over a reload; `Esc` or **Cancel** drops it
when pressed twice.

### Change a key

The key is the first field of **Edit** beside Fields. **Next free** fills in the next free
number: with the prefix you typed (`SYS-PAN-`), else with that of the item's key. While the
key differs from the item's, the form says what it affects:

- links stay, since they name the item's id. The references, lists and tables that show the
  key are counted, with their files: **Save** writes the new key there too, everywhere or not
  at all;
- plain words, queries and the model keep the old key. They are listed, for you to change,
  and stay below the item's fields after **Save** until you press **Done**. Lists that lose
  the item, since their query names it by the old key, are named apart;
- another project that shows the key is named with the command that writes the new one there.

A key that is taken, or that the model does not allow, is refused there with the reason, as
is any other field's value. The address then has the new key; going back in the browser
finds the item by its old one until the page is loaded again. When to keep a key:
[Changing a key](items.md#changing-a-key).

### Change fields, text and links

In the item pane, or in Browse:

- **Edit** beside Fields changes the fields, the title and the key ([Change a
  key](#change-a-key));
- **Edit text** (`e`) changes the text as written. It is at the top right of the item in
  Browse, above its title and fields, and in the item pane beside **Key** and **Id** in
  every perspective, where it opens the editor where the item is shown, else in Browse;
- **Add link** beside Upstream adds a link: choose its type, then the item, by its key or words of it, among
  those the type may reach, in this project or in another one the model lists (its id stands
  after the title). The list says when more items match than it shows, which projects are
  not available, and why the item whose key you typed is not offered (`N-2 is obsolete`). × beside a link removes it, which asks first;
- the pencil beside a link (**Point at another item…**) has it lead to another item instead, as `tyr
  link … --instead-of` does: the form says where it leads now, offers what the type may reach, and
  shows what **Point** will do. The link needs a review after that, whatever it had before;
- **New after**, **New like this…** and **New downstream** make an item ([Add an item](#add-an-item)),
  **Move…** moves one ([Move an item](#move-an-item)), and **Split…** makes two of it ([Split a
  requirement in two](#split-a-requirement-in-two));
- **Mark obsolete** asks first when active items still link to the item, and names them;
- **Delete…** deletes it: the confirm says what goes, a requirement left without a test, the
  references, lists and tables that name the item, which then dangle, and the release (tag) that
  holds it: mark such a one obsolete instead. Of a test only the comment
  goes, and the function that stays is named. An item that cannot be deleted says why at once;
- a changed link is reviewed ([Review changed links](#review-changed-links)).

In the Document perspective, **Edit** in an item's margin edits its text in place, as **Edit
text** does in Browse (its fields and links in the item pane beside it), and **Edit** on the
text between items changes it in place (`tyr doc FILE --replace`), in [the same
editor](#the-text-editor) as an item's text, whose toolbar then offers headings of levels 1
to 4; while you edit, the document waits with changes made meanwhile, and a save based on
text an agent changed is refused and offers **Keep mine** or **Use theirs**. Text you left
unsaved there is behind **Edit (unsaved)**.

Search's **Edit** in the margin of an item read below the matches edits its text in place
too, and its fields of several lines are edited there as well.

In the item pane a [derived field](model.md#derived-fields) carries a Σ, its template as the
tooltip; it is not in the field form, and without a value it says which field it needs
(`— needs sequence`).

A field of [several lines](model.md#several-lines) is shown below its name, Markdown as the
text is drawn, cut to 8 lines with **Show all**; the field form gives it a box of several
lines, and a Markdown field's **Edit** opens [the text editor](#the-text-editor) for it (in
place in Document, else in Browse), with the same drafts, **Compare**, **Keep mine** and
**Use theirs**, but no references. A change to the item that leaves the field as it was asks
nothing. Browse shows such fields below the item's text, and Document and Search those the
layout places before or after the text, each under its name.

### The text editor

**Edit text** opens the text as rich text or as Markdown (**Rich text** / **Markdown**; the
browser remembers your choice). As rich text, paragraphs, headings, lists and quotes are
edited as they look; type `# ` to `#### `, `- `, `1. ` or `> ` at the start of a line to
make that block, three backticks alone in a paragraph and then Enter or a space for a code
block (what you type after them is its language), `/` on an empty line for a block menu, and
Ctrl+K or `@` to insert a reference to an item, of this project or of another one the model
lists (written with its text when you save; Ctrl+K on selected text, such as a key,
searches for it). Ctrl+B and Ctrl+I mark bold and italic, and `**x**` and `` `x` `` become
bold and code when you type the closing mark; Ctrl+Z gives back what you typed. A tyr tag
typed as text, such as `<tyr-item>`, stays text (written `&lt;tyr-item>`).

The toolbar's **Code block** turns the paragraphs or headings at the caret, or the selected
ones, into one code block of their text as shown (a link or reference becomes its label); in
a list or quote it adds an empty code block after it. In a list, Tab nests an item and
Shift+Tab moves it out; Enter on an empty item or Backspace at an item's start moves it out
too, and at the top level ends the list with a paragraph. In a quote, Enter starts another
paragraph and Enter on an empty one leaves the quote; **Quote** pressed again takes the text
out of it. Shift+Enter breaks the line within a paragraph, written as a backslash at the
line's end. A triple click selects a paragraph: what you type, paste or press then changes that
paragraph alone, never the block after it. Ctrl+Z takes back what was typed or changed since the editor opened, a pause's
typing at once, Ctrl+Shift+Z or Ctrl+Y brings it back.

What you paste, from a web page, a word processor or a spreadsheet, becomes what Markdown
can hold, shown as it will be saved: headings, lists, quotes, code, links, bold and italic,
and a table as a Markdown table with its first row as the heading. Markdown pasted as text
becomes its blocks, and what you drop from another window is taken as pasted. In a list, pasted lines become items; a table goes after the list. An
image is left out, and the web UI says so, as it does of struck-out text, which becomes
plain, and of other text it could not take.

What it cannot show as written (tables, code blocks, HTML, footnotes, a list
with an item of several paragraphs) stays as it is, as a
block whose Markdown you edit with **Edit source**, a block you leave alone keeps its bytes,
and a paragraph or list you edit keeps its line breaks, the backslashes in it and two spaces
after a full stop. A list keeps its markers as you wrote them, such as `1. 1. 1.` or `*   `; an item
you add is numbered and written like those beside it.

A formula, such as `$S = \{1, 2\}$`, and a dollar written `\$` are kept as written. Each is one
piece in the text: Backspace or Delete takes it out whole, and **Markdown** changes it. A
formula you type is saved as you type it. A `$$` block has **Edit source**.

A text that rich text would damage opens as Markdown, with the reason and the line above
it. Your choice of editor stays for other texts, and once the text there is changed,
**Rich text** tries again. Should a change in rich text ever not be written as shown, the
editor turns to Markdown at once and names the place: check the text there before you save.

### Write references, lists and tables

**Insert reference…** (on an item, or on a document's bar) writes a reference, a list or a
table with `tyr ref`: pick items by key or words, of this project or another one the model lists, or give a query, whose items show while you type
(**Items of** says of which project; it starts with this one, or with the one that every query
there asks already),
and the form shows the command it runs; in a document it also asks where a new list or table
goes (at the end, or at the end of a heading's section).

In the text editor, `/` and **List of items…** or **Table of items…** open the same form,
whose **Insert** puts the list or table where the caret is, also in text not saved yet: it
shows the Markdown it inserts, the editor shows the block saying that `tyr check --fix`
fills it when you save, and saving runs it on the file (no rows with
`write_results: false`). A table's columns are fields of
[the projects it asks](items.md#tables), as `check` has it: of another project alone, its fields.

In Document, **Remove** on a table or a list a query fills removes it (after a second click,
which names the written references that go with it), and **Unlist** on an item a list names,
or on a table's row a reference names, takes it out alone (`tyr ref FILE --remove`).

### Make items of existing text

Items are made of a document's text where they stand (see [Items of an existing
document](items.md#items-of-an-existing-document)): in Document, the handle beside a block
of the text between items (a paragraph, a heading, a list), `V` or a text selection chooses
it; Shift+click, Shift+↑ ↓ or a longer selection chooses more.

**Make items…** (or `c`) opens a form right after the chosen text: one item, one per
section, one per paragraph, one per list entry or every paragraph (each with its count), the type, the key
once (the [numbers in the text](items.md#items-of-an-existing-document) where they can be the
keys, or `REG-#`, which counts up; emptied, no key, where it is optional), each required choice with
nothing chosen (**Make** waits until every one is), the required links likewise, what the
nearest item of the type in the document links to first in the list, and a preview with a
row for every chosen paragraph: an item with its key, its title and the values it needs, or that the
paragraph is joined to the item above or left out, and why; a link chosen for several items needs a review
of each. **Make** runs one `tyr create`, the command
shown, and selects the first item made.

**Turn back into text** (on the bar after making, while the document still has the items, or
in the item pane) takes an item's tags off again with `tyr delete --keep-text`, the text
left byte for byte. When more than its key goes, and it is not as it was just made, it first names
what goes (`Owner and Status go, and 1 link.`), with the keyboard on **Keep**. Only what the question
named goes: an item changed after it is asked about again, or left as it is with a message.

### Review changed links

`5` opens [Review](#review): read what changed in the linked item, then **Mark reviewed**
(`R`) and go on with the next link below, **Take back** (`U`) for the last one marked, or **No…** (`x`) for what to do when it does not hold.
Many links after one small change are [one row](#many-links-after-one-small-change), marked
together after a question.

### Save a report

**Report…** on [the first page](#the-first-page), beside the files in [Results](#results-of-a-test-run)
and beside **Compare** in [Impact](#impact), or `Report` in Go to (`Ctrl+K`), makes the
[report of `tyr report`](review-and-history.md#evidence-reports) as a file to hand on, without a command line:

- **Baseline** is the project at one version: as its files are now, or **Of version** a branch, tag or commit.
  **With the test results of** is there when this browser tab shows a run; the report is then of the
  version the run is judged at.
- **Change** is what changed **Since version**, the last commit when it is empty. From Impact it is the
  version compared with. A change has no test results, as on the command line.
- **Judge strictly** gives the verdict of `tyr check --strict`.

**Save as HTML** makes [one page](review-and-history.md#as-a-page) for any browser, **Save as Markdown** the text to
post on a code host. The browser puts the file with its downloads; **Save it again** is there if it held
it back, as some do when a report took long. Below stand the report's verdict, whether changes that no commit has are
in it, and the command that writes the same file, byte for byte, in the folder where `tyr webui` was started;
sections, paths and the other options of `tyr report` are added there.

The report is made of the files as they are on disk, so what you typed and did not save isn't in it. When
they change while it is made, it is made once more; when they change again, no report comes and the dialog
says so. It works with `--readonly` too: nothing in the project is written. Of several projects it is the one
shown, which the dialog names. Without `vcs:` in the model there is only the baseline of the files as they are.

### When someone else changed it

A link you add, alone or with a new item, counts as reviewed for the linked item as it was
when you chose it. If that changed before you saved, the link is written all the same and
waits for a review: the notice says so, and [Review](#review) shows the new text.

Each write sends the item's hash as read, so a change an agent made meanwhile is never
overwritten. A change to other lines than yours (their new title while you edit the body) is
merged into your text, with a notice saying so (you choose where lines repeat so that it isn't
sure which of them was changed); a change that left the text as it was is
taken in silently.

Where both changed the same lines the editor shows who changed the item, with **Compare**,
**Keep mine** (saying how many of their lines it drops) and **Use theirs**. When an agent
changed the item while you edited, **Compare** shows word by word what it changed and what
you changed from the text you both started from.

The form of the fields stays open and follows the item: a field you did not type in shows
the new value, and below one you both changed stands what it is now, with **Keep mine** and
**Use theirs**; **Save** waits until you chose. An item deleted while you type leaves its
form open, to copy from.

### What you typed and did not save

It is kept in the browser until you save or cancel it, and cancelling asks once more: the first
`Escape` or **Cancel** says that another one drops what you typed; with nothing typed the form
closes at once. **Add link**, **Point at another item…** and **Move…**, where you only choose, ask nothing. Kept are an item's text
and fields, a link
you were adding, a change of many items, the text between items, a [new item](#add-an-item), a
[split](#split-a-requirement-in-two) and the model. A
reload, another document or another perspective takes nothing away; it is there when you
open the same form again, whose button says so (**Edit text (unsaved draft)**, **Edit
(unsaved)** also in an item's margin in Document, **Add link (unfinished)**). In Browse and Document a line names
each text and the fields not saved elsewhere, "Text of SW-7: not saved.", with **Continue** and
**Drop it** (after a second click); more than three are one line, "5 texts not saved", which
opens to the list. Of an item that is gone, **Copy it** gives you the text. With the same form
open in two windows each keeps what you type in it, also over a reload, and says once that the other has it open; what waits from
another window is a line of its own, "Another text of SW-7: not saved.". A form that you open while
such a text waits starts with it, and the other window keeps its own. What you don't go on with for 30 days is dropped. The browser keeps it per
address, so after a new start of `tyr webui` it is found only on the same port: set one
with `--port` or [`webui.port`](configuration.md).

## Changes by others and an agent's requests

A change by an agent, on disk or in another window shows as it happens, and so does a commit, a
fetch or a moved tag in Impact, the Log and Review; **Activity** (`A`)
lists the last 100, with who made each and which items it changed, or how many when there are more
than three (point at the row to see which), a changed model first; one in
[another project](several-projects.md#how-many-projects) names that project and its files, and
a notice says when it made the check here worse. When the item you look at
gets another key, a notice says both (R-2 is now R-20) and the page stays on it. A save that
has to wait for another tyr writing to the project says so until it is done.

An assistant can point you at what it did with `tyr_point` (or `tyr point` on the command
line): every open window shows a card with its message and the places, in order (an item,
a document, a link to review, an item's changes, the problems in a file). **Start** and
**Next** take you to each place in turn and tick it, in every window, an item of another
project in that project; **Later** keeps the
request behind the flag and count in the header, **Dismiss** drops it and **Done** closes
it. A place that changed since, or a link someone already reviewed, says so; such a link opens
its item in Browse. Nothing moves
without your click, and the assistant does not wait for you: it can ask later what you
did. A terminal UI started with `tyr tui --mcp` gets the same requests beside the web UI,
and an answer in either counts in both.

## Keys

When a form, a question or the find bar closes, the keyboard is back on the button that
opened it, or on the item it was about, so that `j`, `e` and the other keys go on from there.
**Go to…** leaves it on the item or document you chose; closed without a choice, it is where it
was.

While a form is open and was the last thing you used, what you type goes there, also after a
click on its heading. A click outside it makes letters commands again. A word typed on the page
by mistake runs no commands: a letter right after another (200 ms) is dropped, and `e` and `R`
wait a moment (150 ms) for a next one. `j`, `k`, digits and arrows never wait.

| Key | Does |
|---|---|
| Ctrl+K, `/` | Go to an item, a document (by path) or a command (**Go to…** in the top bar) |
| Ctrl+F | Find in the item (Browse) or the document (Document); `Enter` next, `Shift+Enter` previous, `Esc` closes |
| `1` – `8` | Browse, Document, Search (in its box when nothing is searched), Check, Review, Impact, Log, Model |
| ↑ ↓, `j` `k` | The previous or next item in the tree; in Search, the next match alone (`Shift`: more); in Log, Impact, Review and Check's Results, the previous or next row of the list, as a click on it |
| `f` | Filter the tree: text, or a query as in `tyr list`; in Search, the search box; in Review, show only some links (`F` all) |
| Space or `m`, Ctrl+A or `*`, Esc, `b` | In Search: add or take away the row, choose every match (`*` again: none), let every chosen row go (**Clear selection**), build a query; rows a narrower search let go come back when its words are deleted again |
| `s` | A diff inline or side by side (Log, Impact, Review); wide panels start side by side |
| `v` | A diff's text as rich text, as it reads with the changed words marked inside it, or as Markdown, as written (Log, Impact, Review); rich text at first. In Model, the summary or the source |
| `t`, `i`, `o` | Open or close the tree, the item pane, the outline (Document) |
| `L` | Show the selected item again in Document: scrolled back into view, a third down, when you read elsewhere |
| `V` | Choose a block of a document's text to make items of (Document; or its handle in the margin, or select text): ↑ ↓ or j k the next block alone, Shift+↑ ↓ more, `c` or Enter make items (on a heading alone: a new item under it, as its New item button), `m` moves a heading's chapter (as its ⋯ menu), Esc let go |
| `y`, `Y` | Copy the item's key, its id |
| `p` | Pin the focused item (in Document without one, the document), or unpin it: your [pinned items](configuration.md#pinned-items), at the top of the tree |
| `'` | Go to a pinned item (the palette with your pins alone) |
| `.` | Trace from the focused item: **Current**, above the tree, shows its trace |
| Tree: ↑ ↓ or `j` `k`, Home, End, PgUp PgDn, ← →, Enter, Space | On the tree (one Tab stop): the next or previous row (an item row focuses its item), the first or last, a page on, fold or unfold (or go to the first row below, the row above), focus the item or open the file or show the rows of **N more**, fold or unfold |
| Current: ↑ ↓ or `j` `k`, Home, End, ← →, Enter, `.` | On **Current**: the next or previous row, the first or last, fold or unfold (or go to the row above), focus its item, trace from it |
| Pinned: ↑ ↓ or `j` `k`, Home, End, Enter, Delete or `p`, `J` `K` | On a pinned row: the next or previous row, the first or last, go to it, unpin it, move it down or up |
| `A` (or `a`) | Activity: the last 100 changes by you, agents and on disk since the page opened, newest first, with how long ago; those by an agent or on disk in bold until opened, their items looked at, or marked seen; Clear empties it and keeps the marks |
| `e` | Edit the focused item's text as written, in every perspective: in place in Browse, Document and Search, else in Browse; Ctrl+Enter saves; not within a typed word |
| `R` | Mark the link reviewed (Review), a group of links after a question; not within a typed word |
| `U` | Take the last review made in this window back (Review), a group's whole; again: the one before it; not within a typed word |
| → ←, Enter | In Review, show or hide the links of the group |
| `x` | What to do when the link does not hold (Review): `T` `e` change its item's title or text, `C` change the linked item, `i` point the link at another item, `x` remove the link, `g` leave it and go on, `Esc` close; of a group: `o` judge its links one by one, `g` leave them and go on |
| `r` | Read the project again |
| Alt+← →, Esc | Back and forward (the browser's); close what is open (find, the palette, help, activity, a drawer) |
| `?` | Keys and help |

Most keys are the terminal UI's. These differ: `a` opens the activity (there it adds a
link), `e` edits in place (there in your editor), Space chooses a row or folds it (there it
opens the actions), `i` and `o` open and close panes (there they do nothing), and new items,
links and Move… are buttons here (there `n`, `c`, `a` and `space` `m`).

## Serving it

- The server looks at the files with tags every 2 s and walks the whole tree every 15 s
  (`watch.walk_every` in [your
  configuration](configuration.md#your-configuration-tyr-configyml)): a file without tags
  that gains its first one in place shows at that walk, unless the file watcher reports it
  at once (it does on local disks).
- The browser reads only what its tree and lists show, an item's text when it is shown, and
  after a change only the files it touched, so a large project opens at once; `?perf` in the
  address logs timings to the browser console.
- What a page was still waiting for stops when you close or reload it, so that a slow search
  doesn't hold up the next one; a change you made is always finished.
- One document of more than about 1,000 items takes a second or more to open and to save in
  the browser; split it into several. How large the project is matters much less.
- The browser app is built into tyr. A tyr built from source without it serves a page
  saying how to build it: `cargo xtask web` (needs the `wasm32-unknown-unknown` target and
  `wasm-bindgen-cli` of the version in `crates/tyr-web/Cargo.lock`), then build tyr again.
- It listens on loopback only, unless `--host ADDR` and `--allowed-host HOST` say otherwise:
  `tyr webui --host 192.0.2.7 --allowed-host 192.0.2.7`. That is for one person reaching
  their own server from another computer, not for serving a team: whoever logs in is you, and
  the connection is not encrypted. The address printed is the one it listens on, or the first
  `--allowed-host` besides `localhost` when that names another; with `--host 0.0.0.0` (or `::`) it is
  loopback's, which works on that computer, and elsewhere you put the allowed host in its
  place. An address logs in once: `tyr webui` run again there prints a new one.
- Pages of other sites cannot use it, and every write goes through tyr's operations, with
  the [write lock and hashes](configuration.md#editing-behaviour) that keep writers from
  overwriting each other.
- `--port N`, or `webui.port` in
  [tyr-config.yml](configuration.md#your-configuration-tyr-configyml), fixes the port;
  `webui.browser` names the browser.
- `--readonly` changes no file: the browser only reads, and so does an assistant served with
  `--mcp`, whatever the other flags. Pins and requests to look at something (`tyr point`) work.
  `--mcp-readonly` keeps only the assistant to reading.
- A web UI that runs already for the project is opened by a second `tyr webui`, which says
  `(read-only)` where it is. It is refused when it asks for what the running one is not
  (`--readonly`, `--mcp` and its flags, another port or host), and names the difference and the
  flags, those of the running one among them: `… runs already at http://127.0.0.1:7878/, and it changes files: stop it (Ctrl+C) and
  start again with --readonly`.
- The web UI changes whichever project you choose in the top
  bar, an external one (↗) included, through that project's model, as `tyr --project ID`
  does; such a write's notice names the project, and also this project's links it made
  suspect or left pointing to an obsolete or deleted item. An external this project's
  model marks `readonly: true` is read-only (" · read-only" in the selector). An item of
  another project shown here is edited in its project, its fields too: "edit it there"
  goes to it.
  A project added to the model's `externals` while `tyr webui` runs is offered in the
  selector at once, and one that was not available as soon as it is. A changed `readonly`,
  `path` or `name` counts at once too, in every open window, and the notice of the save
  says what can be edited now ("Model saved · Wiper platform can be edited here now"). A
  form that is open keeps its text. A project taken out of the model stays in the selector,
  read-only, until `tyr webui` ends. A changed `id` of this project (it is in every address)
  and a changed `tyr-projects.yml` take a new start.
  `--write-externals` (with `--mcp`) lets the agent change the external projects too.
  Where a project is read-only, the web UI says why in place of what would write
  (Read-only; on Review's card, for a marked external, the `tyr -C DIR review ITEM --to
  TARGET` command that marks the link in its own directory), and `e` and `R` say it too.
- The app ships its fonts, IBM Plex Sans and Mono and Source Serif 4 (SIL Open Font
  License), and Lucide's icons (ISC licence): their licences are in `crates/tyr-web/static/`.
