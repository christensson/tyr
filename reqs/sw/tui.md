# Software requirements: terminal UI

```xml tyr
<tyr-item id="9d6c778d-ad2c-447c-84e1-6ee65f1aa507" type="sw-req" status="implemented">
```

### Browse traces

`tyr tui` shall show the focused item between its upstream and downstream items, as given by each link type's direction, and let the user walk to them with the arrow keys and back: left to the selected upstream item, right to the selected downstream one, with the item walked from then selected on the other side. The keys that walk shall be shown in the two lists' titles in both layouts, the list that is not active shall keep its selection visible, and the footer shall name the items left and right would walk to. A walk shall move the keys to the link lists, also when it starts in the Check or Impact pane. The user shall be able to go back through the items walked and forward again; walking somewhere new shall end the way forward. When the active list is empty, up and down shall move to the other list, and say so when both are empty; Home and End shall go to the first and last entry.

```xml tyr
<tyr-field name="key">SW-TUI-1</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d36be524-9bd4-49d4-9c3e-49ffad76c1a6" type="sw-req" status="implemented">
```

### Layout and search

The TUI shall show the item's data in a pane that can be split horizontally or vertically, and find items by fuzzy search over keys, titles and data (a word found as typed ranks above a scattered match, and where any row holds what is typed those that only have its letters are left out, a word with a digit is found only as typed, and a key typed in full puts its item first, in Go to and every picker, also before an item whose title or text holds that key, as does a value or name typed in full its option in the other lists; the key or short id of an item that is not offered, because it is obsolete, of a type the link may not go to or the item itself, shall offer nothing and say why, and where the answer is written, a key that no item offered has shall leave nothing chosen; where what is typed is in the key or title of obsolete items that are not shown, the last line shall say how many and the keys that show them), and documents (the files that hold items) by their path, opening the one chosen in the Document perspective.

```xml tyr
<tyr-field name="key">SW-TUI-2</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fd63be0d-3a64-4d5c-a51d-06bae7abbf89" type="sw-req" status="implemented">
```

### Create and link

The TUI shall add links from the focused item and create child and sibling items from templates, asking for the key, filled in with the next free one (SW-CREATE-4) and saying that empty means no key where it is optional, and for the values the model requires. No value shall be written that the user did not choose: a question for a value of a list opens with nothing chosen, or on the value the field has. No link shall be written, removed or referred to by a choice nobody made either: the questions for a link to add or to remove and for an item to refer to or to list shall open with nothing chosen, but which link to remove on the link judged when Review asks it; a new sibling shall be asked for each link its type must have, and for each other upstream link type the focused item has, with nothing chosen, the target the focused item has offered first and marked so (`as SW-BRK-1`), and a last row that leaves the link out; only a new child has its link to the focused item without a question. A new child's choices of type and link type shall be offered in the core's order (SW-CREATE-14); its file shall be chosen from those the type may be in, in that order, each with its number of items, the first chosen, or where none holds the type yet, the focused item's own if the type may be in it, else none; last a path that is typed, whose refusal names the ones the model allows. In a source file with more than one place, the place shall be asked for before the title (`New test: place in test_probe.c`), as Move lists the places there, opened on the one the core says (SW-CREATE-15), also by `n` on the file: the list follows the file while it is open, and a place that is gone or, above a test function, has an item by the time it is used, shall be asked for again, never replaced by another. Elsewhere a new sibling shall go right after the focused item; when that item is gone as it is written, the question shall say so and that the new item goes to the end of its chapter instead, or of the document when the chapter is gone too, and Enter then writes it there. The question for a title shall say what an empty one is written as. Once the place of a new item is known, every further question shall say it on a line of its own in the core's words (`after SW-BRK-1`, with its file when the open document only lists the item, `at the end of brakes.md, under Lamp`, or `in tests/lamp.py, a new file` for a path that is not there). An error shall keep the answers: a value the model refuses, or a unique one that is taken (also one taken since it was suggested, found by the write), shall be refused at its own question, and any other error of the write shall reopen the last question, each with what was answered (for a taken key the next free one) and the reason, so that Enter tries again; the answers after a question asked again shall be given again; Backspace, where nothing is typed, shall go back to the question before, with its answer; Esc shall cancel everything and say that nothing was written. Where the row selected is no item (a heading or a file in Document's outline; a file, folder or project in Browse's tree), no item shall be changed or linked: the status shall say to choose an item and, for a new one downstream, that `n` makes one there; the same for a new sibling on a folder or project, while text other than one heading is chosen, or while the document shown does not show the focused item.

```xml tyr
<tyr-field name="key">SW-TUI-3</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ad6cdab1-3459-410e-bba5-a0258e586809" type="sw-req" status="implemented">
```

### A new item under the heading selected

`n` shall put a new item where the cursor is. On a heading of Document's outline, or one heading chosen with `V`, the item goes under it (SW-CREATE-11); on a document's row of the outline or of Browse's tree by files, and in an open document that shows no items, at the document's end; else after the focused item (SW-TUI-3). Each question shall say the place in the core's words on a line of its own, a long heading cut in its middle where the line has no room for it, and Ctrl+T shall change to the other place under the same heading (right below it, or last in its text) where the two differ, the keys then naming it. The questions shall be the item type when several may be in the file (the nearest item's first), a title, the key and the required fields as SW-TUI-3 asks them, a required choice with nothing chosen until the user chooses, and each required link: nothing shall be chosen, the target the document's nearest item of the same type has offered first and marked so (SW-TUI-3), and the link may be left for later. An error keeps the answers (SW-TUI-3); the heading is found again when the document changed meanwhile, and the item refused when it is gone, also when another heading of the same words is left. The status shall say where the item stands, as `tyr create` does. The footer shall name `n` first on such a row, `space` on a heading shall offer the new item, the move of its chapter (SW-TUI-53), a new chapter, another name and text (SW-TUI-54, SW-TUI-55) and your editor at its line, and `e` shall open that line, on a document's row that document. Where no item may go (no item type for the file, another project's document, a read-only session) the reason shall be said and nothing written. A project without items shall say that `/` opens a document and `n` makes the item, when it has a Markdown document one may be in.

```xml tyr
<tyr-field name="key">SW-TUI-51</tyr-field>
<tyr-link type="refines" target="f8ac86ad-12ff-40f8-8fbc-9f64e40f40b5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="399335c9-c1a1-47aa-8e05-4c498f2b6ef1" type="sw-req" status="implemented">
```

### Set a multi-valued field in the TUI

Setting a multiple enum field in the TUI, and giving one when an item is created, shall open a checklist of its values with the current ones ticked: space ticks or clears the selected value, typing filters, enter sets the ticked values and esc cancels. A multiple pattern or string field shall open the text prompt filled with its values separated by commas. The diff pane of the Log perspective shall show a multiple field's change as the values gained and lost.

```xml tyr
<tyr-field name="key">SW-TUI-30</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d72195a8-d16e-4ef7-bab2-9fb273c2708c" type="sw-req" status="implemented">
```

### Tree pane

`tyr tui` shall show a tree pane of all items, by trace (items without upstream links at the top, then the first item of each circle of links that none of these reaches, so that every item is in the tree; their downstream items below), by files (directories, files, items in file order), or current, the trace of the focused item as the web UI's Current shows it (its upstream items with the roots at the top, the item, its downstream items, each row naming its link (not in a tree pane under 40 columns, where the key and title keep the room) and another project's item as PROJECT:KEY, PROJECT named as the web UI names it; a group of more than 20 rows cut to its first 20 and "N more", a wide first level downstream leaving the second folded, and an item with more than 20 items directly upstream showing those, folded, instead of its chains), switched in turn in the view menu (`z m`); `.` shall show current traced from the focused item, a row chosen in current shall leave its trace as it is and an item focused elsewhere shall be traced. Rows shall fold and unfold; the view menu shall unfold the whole tree (`z R`) and fold it around the focused item (`z M`): only the rows leading to it shown, the others of each group behind a row "N more" that shows them (by files no project, directory or file is put behind "N more": only the focused item's file shows just its row and "N more"); the rest of the screen shall follow the tree's selection, an item focused elsewhere shall be revealed in the tree (a third down when it was out of view, the view otherwise scrolling only at its edges), the rows unfolded only for it folding again when the focus moves on from outside the tree, unless the user unfolded them, and `t` shall show and hide the pane; `Tab` moves between the tree and the lists.

```xml tyr
<tyr-field name="key">SW-TUI-4</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8" type="sw-req" status="implemented">
```

### Text visualizations

The text pane of `tyr tui` shall show an item's text either as plain text, exactly as read, or rendered by the first visualization that applies to the item, toggled with `v` and named in the pane title. Visualizations shall be pluggable (one interface, one list); the first one shall render Markdown (headings, emphasis, code, links, lists, quotes, alerts, footnotes, tables, rules, math and diagrams as source) as styled text wrapped to the pane's width.

```xml tyr
<tyr-field name="key">SW-TUI-5</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="46d39a04-0afa-4b29-892f-1c798b9dee6c" type="sw-req" status="implemented">
```

### Filter the tree with a query

The TUI shall filter the tree pane by a CEL query, the query language of `tyr list`, entered in a prompt (`f`) that offers the queries used earlier in the session. The tree shall then show the matching items, in trace mode together with the items upstream of them as dimmed context and unfolded down to the matches, in file mode in their files; its title shall show the query and the number of matches. A query that does not compile or evaluate, or that can never match in any loaded project, shall keep the prompt open with the error. An empty query or `F` shall remove the filter, and a rescan shall run the filter again.

```xml tyr
<tyr-field name="key">SW-TUI-6</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e0b748a7-d4e0-430e-982a-3eda14725ac9" type="sw-req" status="implemented">
```

### Tree limited to paths

`tyr tui PATH…` shall limit the tree to the items in those paths, and `tyr tui -q QUERY` shall start with that filter; scope and filter combine, the tree shall show the scope above its rows, and removing the filter shall keep the scope.

```xml tyr
<tyr-field name="key">SW-TUI-7</tyr-field>
<tyr-link type="refines" target="1c844f94-13c8-4104-8dc8-6e7737e0a6d1"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="62617420-e9b0-4808-8770-831024989675" type="sw-req" status="implemented">
```

### Items of external projects in the TUI

The TUI shall list linked items of external projects in the upstream and downstream panes marked with their project id, shall walk to them, find them in the search and offer them as link targets where the rules allow, shall show such an item's text with a note that it is read-only here, and shall refuse to link from it or create items after it, naming the command that changes it there (`tyr --project ID tui`, or `tyr -C DIR tui` for an external this model marks `readonly: true`); opened in an external so marked (`tyr --project ID tui`), it shall be read-only and say why with that command, following a change of that mark while it runs. With external projects, the tree's top rows shall be the projects, this one first and unfolded, each other one marked as external with its number of items, or why it is not available; the tree shall follow the focused item into its project and select it there, the header shall name the focused item's project when it is another, and a query filter shall run in each project as `tyr list --project ID -q` does, noting a project where it cannot, while the quick filters and the paths given to the TUI apply to this project only. In the Document perspective, the outline of another project's document shall list that project's files. A key shall select the row of the focused item's project, also without external projects (SW-TUI-64).

```xml tyr
<tyr-field name="key">SW-TUI-8</tyr-field>
<tyr-link type="refines" target="39a4b92e-575e-4e48-af35-3b20a51f83aa"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0edd2537-b09a-4ef1-a304-ecf0f67f3f43" type="sw-req" status="implemented">
```

### Log perspective

When the model names a version control system, the TUI shall offer a perspective `7 Log` of three panes. The left pane shall list the commits that changed the focused item, newest first, with a first row for uncommitted changes. Top right, a commit pane shall show the selected commit's summary, id, author and date (or, for two versions compared, both and how many commits lie between them), then the items compared, as high as it needs within a third of the height. Below it, a diff pane shall show what changed between the versions chosen in the log. A key shall switch the log between the focused item and all items within the tree's scope, and say why when no item of this project is focused; for all items, each row shall count the items the commit changed. Tab shall move between the panes, a key shall hide and show the log pane, which starts hidden on a terminal under 120 columns, and in the commit pane the arrows shall scroll the diff to the selected item, and Enter shall go to it in the Browse perspective. The log shall read the history a page at a time, each looking at a limited number of commits, and add the next page when the user moves past the last row, which says how far back the history was read; a page that found no commit shall say so and move that date back, so that the same key reads on. The log shall say that it is reading before it does, and after a rescan keep the pages read, and the selection and mark on their commits, while the history starts with the same commits; the diff shall be read once the keys stop, not for every row passed. Leaving the perspective and entering it again shall show the log as it was left, unless the focus moved to another item. Esc shall return to the perspective the Log was entered from. Without version control the key shall say why there is no history; for an item of an external project the Log shall show all items of this project and say why.

```xml tyr
<tyr-field name="key">SW-TUI-9</tyr-field>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47ef61f4-655a-4953-9a68-5259639568ca" type="sw-req" status="implemented">
```

### Key help in the TUI

A key in the TUI shall show the keys of every view, those of the view it was opened from first. The help shall scroll when it does not fit the terminal, with the keys that move in a list (↑↓, `k` `j`, `g` `G`, the page keys); `/` (and Ctrl+F) shall find in it what is typed, marked and counted, Enter and ↓ going to the next match, ↑ to the one before and Esc ending it, the help staying where it is; Esc, `q` and `?` shall close it and return to the view it was opened from, and other keys shall do nothing.

```xml tyr
<tyr-field name="key">SW-TUI-10</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="e92bda7f-9c13-4714-8460-6db775b52847"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3572b5d0-e9e7-4f7f-b226-98bb95250f08" type="sw-req" status="implemented">
```

### The diff in the Log perspective

When the model names a version control system, a key in the TUI shall open the Log perspective on the focused item with its uncommitted changes, or, when there are none, what the last commit that changed it did, with a note saying so. The diff pane shall name the two versions and show, for each item compared under a heading of its own with a rule between items, the text with the old version left and the new right, rows aligned, long lines wrapped and changed words marked; each long field (SW-VCS-7) under its name, compared as the text is, as rendered only where the model says it is Markdown; the other changed fields and the added and removed links, wrapped so that nothing is cut at the pane's edge: one item's whole text and long fields, or for all items each change with a few lines around it. A table's cell longer than its column is aligned to shall not change the table's other rows. A key shall switch to an inline layout with old lines over new ones, which shall also be the start layout when the pane is narrow. Keys shall scroll, jump to the next and previous change, a changed word far down a long paragraph being one of its own, step to the next older and newer version in the log from any pane, ignore whitespace, and hide or show fields, links and text; the layout, parts and whitespace setting shall stay for the next diff. The text shall be compared as the item pane shows it: rendered by default, with its rendered styles kept under the colours of the diff, and changes found before lines are wrapped, so that a changed word marks that word and not the rest of its paragraph; the key that switches the item pane between rendered and plain text shall switch the diff with it, the diff's title shall say which, and, while rendered, a change only to the way the text is written shall be reported as such, with the key that shows the plain text. A key shall switch, in either layout, between comparing the text by lines and by words: by words, paragraphs that differ only in line breaks or spacing shall be unchanged, side by side shall show each version's paragraph with the removed or added words marked, and inline shall show one running text with the removed words struck through and the added ones coloured; the title shall say which, the choice shall stay for the next diff, and a change only to line breaks or spacing shall be reported with the key to compare by lines, and, while rendered, with the key that shows the plain text too. Without version control, or for an item of an external project, the key shall say why nothing is compared.

```xml tyr
<tyr-field name="key">SW-TUI-11</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="495db402-f27f-4187-9e2b-09ca68984f35" type="sw-req" status="implemented">
```

### Choosing versions in the Log

In the Log perspective the diff shall show what the selected commit changed, or the uncommitted changes, and follow the selection as it moves. A key shall mark the selected version, shown as marked; while a version is marked the diff shall compare it with the selected one, the older as the old version, and both the selection and the mark shall move with their own keys. Marking the marked version again, or Esc, shall remove the mark; a version given when the Log was opened (Impact's base, `tyr diff --base`) shall be marked, or kept as the old version when the log does not list it, and Esc shall then leave at once. This shall work in the log of one item and in that of all items; switching between them shall remove the mark.

```xml tyr
<tyr-field name="key">SW-TUI-12</tyr-field>
<tyr-link type="refines" target="722dc084-5082-40dd-b33b-673c7996a751"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2679cf3d-2f60-48ac-a023-964983bb1a24" type="sw-req" status="implemented">
```

### Readable panes and keys that can be found

The TUI shall show in every row an item's key and title first (in the link lists after the link type, see below), cut with an ellipsis where the pane is too narrow, and at the right edge its status (its field called status). In the upstream and downstream lists a row shall read from the focused item, as in `tyr show`: it shall start with the link type, padded so that the items line up, and an arrow telling which item the link is written in (→ the focused item, ← the other), and the item's key and title shall follow; the link's review state and the item's mark shall stand at the right edge after the status. A link the focused item writes shall be listed also when it goes to an obsolete item that is not shown, faint and called obsolete, as every picker calls such an item. The status shall give way first, and the right edge entirely before an item's key would be cut. An item's short id shall be shown in a row only when it has neither key nor title. The item pane shall show key, type and status on one line, then the title once and the other fields; the file, line and short id shall head the text pane, which shall tell which lines it shows when the text does not fit. The header shall name the project by its id, else its name, else its directory. The footer shall show only the keys of the current view that fit the width, the most used first, and always end with the key for help; history keys shall be hinted only when the model names a version control system. A message there shall be shown whole: one longer than the width shall take up to three rows, which the panes give while it is shown, and end in an ellipsis only beyond them. Enter in the left pane (tree, Check or Impact) shall go to the item's links; in the tree, left and right fold, and Enter on a folder row folds it. The active pane shall be marked by a bold title as well as by colour. On a terminal under 120 columns the tree shall start hidden, and under 80 columns the panes shall start stacked; the user's own choices shall not be overridden later. Under 90 columns the lists of Check (its coverage too), Review and Impact shall stand above the item, as wide as the terminal, at any time and whatever the user chose for the panes below; those of Check and Impact only where the terminal is high enough that the links below keep a row; hiding the left pane hides them. In an Impact row too narrow for the words of its mark, a sign shall stand for them before what changed in the item is left out.

```xml tyr
<tyr-field name="key">SW-TUI-13</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="784e5b2c-87d1-4ba7-a040-c5989f594105" type="sw-req" status="implemented">
```

### Actions for the focused item

A key in the TUI shall open a menu of what can be done to the focused item, each action with its own key: set a field, change its title, add a link, remove one of its own links, point one at another item (SW-TUI-66), create an item downstream, after it or like it (SW-TUI-67), mark it obsolete or bring it back, delete it, open it in the editor, and copy its key or id to the terminal's clipboard. Setting a field shall offer the item type's fields with their current values, then the allowed values for a field with a list of values, else an input holding the current value; a field that is not required can be removed. The title shall be changed in an input that holds it, one changed by another program meanwhile being shown before it is written over; one that is a field's value shall be changed as that field. Before an item is deleted, its title, what goes (for one in a source file the lines of its comment), the test function that stays without a test item, each target that no other item links so to, the places of the references, lists and tables that name it and then dangle, of the lists by a query that then leave it out, and the release that holds it (SW-EDIT-33) shall be shown; an item changed or named elsewhere meanwhile shall be shown anew; an item that others link to, or that its comment does not let go (SW-EDIT-28), shall not be deleted, as in `tyr delete`, the menu saying why, and the next item of the document shall be in focus after it. An answer that is refused (a value, a link, a query, a version) shall stay in its question, with the reason, and the dialog shall close on an error only when nothing typed mends it, such as the item being gone, saying that nothing was written. Every change shall go through the same operation as the command line, with the model enforced, and shall say what changed. An action that cannot be used shall be shown dimmed with the reason: in a read-only session (`tyr tui --readonly`, `tyr show --tui --readonly`), for an item of an external project, or when there is nothing to act on. A read-only session shall be marked in the header and shall refuse every change. `e` shall open no editor there, on an item, a heading, a document or a row of Results, nor on anything of an external the model marks `readonly: true` in any session, and say why.

```xml tyr
<tyr-field name="key">SW-TUI-14</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4f43a673-49b9-42bd-ae9c-c48a445f5465" type="sw-req" status="implemented">
```

### Perspectives

The TUI shall offer perspectives that change only what its left pane shows, keeping the item, its links, its text and the keys the same (SW-TUI-33): Browse, the tree of all items, Document (SW-TUI-25), Search (SW-TUI-38), Check, what the project's check finds, and Impact (SW-TUI-17); the Review (SW-TUI-31), the Log (SW-TUI-9) and the Model (SW-TUI-46) have panes of their own and a few keys more. A number key shall switch to each, in the order 1 Browse, 2 Document, 3 Search (SW-TUI-38), 4 Check, 5 Review (with a reviewed link type), 6 Impact, 7 Log (these two with version control) and 8 Model, and the header shall show them as tabs in that order with the current one marked, the number of problems beside Check, of links to review beside Review and of changed items beside Impact. The header shall never cut a count or the word that says what it counts: where there is no room for all of it, the tabs but the current one shall keep only their number and count, then the known gaps and what only the strict check finds shall be said shorter, then the project's name be cut with `…`, then whole parts be left out, the errors last, with one `…` for them at the end; the number of items, which stands last, may be missing without it. Where even the tabs' numbers have no room, the current tab shall lose its name too, then the last tabs be left out for `…`. Switching to Search, Check, Review or Impact shall select the focused item's row when it has one: the row already selected when it is the item's, else the item's first (in Review a link written in it, else one to it). When the item has none, the row selected there last shall stay selected and its item be focused, so that the row selected and the item shown never differ.

```xml tyr
<tyr-field name="key">SW-TUI-15</tyr-field>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6ff5e026-7d12-4328-9048-2c4f23fbe234" type="sw-req" status="implemented">
```

### Check and problem marks

The Check perspective shall list what `tyr check` finds in groups, each with a heading and its count: errors, then the gaps by rule (a link a rule requires or wants that an item lacks; a link of the item that does not count is said beside it), then the links that lead nowhere (SW-CHECK-42) as **Broken links**, then warnings by kind. Moving through it shall pass over the headings and focus each problem's item, and a key shall go on to that item's links, of a link that leads nowhere to its line in its document; what is said of such a link outside items shall be shown whole. With nothing found it shall say so. The known gaps (SW-CHECK-41) and what only the strict check finds (SW-CHECK-34) shall follow, each as a group of its own, and what a write cut off left shall stand above it all (SW-PLAT-10). Wherever items are listed, an item with an error or a missing link the model requires shall be marked ✗ and one with a warning or a missing link it only wants !; the focused item's problems shall be listed under its fields, and a link it lacks shall be named in the pane of the side it belongs on, each with the mark its item has. The header shall count errors, gaps and warnings, or say that there are none, and beside them the known gaps. All of it shall be computed again after every rescan.

```xml tyr
<tyr-field name="key">SW-TUI-16</tyr-field>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="8d59ef29-62aa-4ba2-ae87-16014d1ab4d1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dc67c49e-2d0c-435c-a4af-e4bf91b135c5" type="sw-req" status="implemented">
```

### Impact perspective

When the model names a version control system, the TUI shall offer a perspective `6 Impact` listing the items modified (each with what changed in it), added and removed since a base version, and those reviewed (whose links' review fingerprints alone changed) in a group of their own after them, (by default the last commit), then the items affected downstream of them, with the link they were reached by, marked as suspect, unreviewed or reviewed since the change, and how many more changed themselves (SW-VCS-2), and the upstream ones of SW-VCS-2, those of other projects by `PROJECT:KEY` and focused as the others, and below them the other projects reached and what the comparison leaves out and why (an external project not available, or in another repository). Moving through it shall pass over the headings and focus each item the project still has; a key shall show what changed in the selected item since the base, and another shall choose the base from a list of the last commit, the commits that changed items of this project (SW-VCS-29), the tags and the branches (SW-VCS-19), each newest first under a heading of its own, with the current base marked and selected, or let the user type a revision. As the user types, a tag, branch or commit id typed in full shall come first, then those that start with what is typed, then the others that contain it as typed, a commit by its subject too; the last row shall always offer to compare with what is typed as it stands. Above 200 tags, or branches, the older ones shall be listed only when typed, and the heading say so. The status line shall name what was taken, a tag or branch with its kind and commit; a revision that is refused shall leave the list open. When the tags and branches cannot be read, the commits shall be listed all the same, and the reason said. Its tab, and what is said when a base is chosen, shall count the items changed since the base, not those only reviewed, and those shall be marked ~ where items are listed, unless a problem mark says more. Without version control the Impact and Log tabs, their keys' hints and the history keys' hints shall not be shown, and the key shall say why there is no Impact perspective; with version control but no commit yet, the Impact perspective shall say so, and with no item changed it shall name the command that shows what a change of an item would reach.

```xml tyr
<tyr-field name="key">SW-TUI-17</tyr-field>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
<tyr-link type="refines" target="e7cc73b7-6fb0-4eee-b8bf-de1466866a31"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fe1a4069-a220-495a-91fa-aefa0cf84f19" type="sw-req" status="implemented">
```

### Quick filters and files changed on disk

The filter key shall offer ready-made filters of the tree, each with the number of items it keeps: by type, by status, items with a problem, and with version control items changed since Impact's base (**Changed since …**, naming it); beside them a way to write a query and, when a filter is set, to remove it. The tree pane shall say what it is filtered by. While no dialog is open (the Activity list may be, the form that splits an item, SW-TUI-68, and the places or files Move lists, which then follow the change with what was typed and the place chosen, or nothing chosen when that is gone), the TUI shall notice within a few seconds that something a scan reads changed on disk, rescan, reading again only the files that changed (SW-SCAN-2), and say so, naming the items changed and who changed them (SW-TUI-40): the model, a file with tags changed, and a file of a scanned type added, removed or renamed anywhere the scan looks, in this project and in each external project loaded with it, looking every 2 s at the model, the directories and the files known to hold tags (SW-SCAN-2); a file without tags changed in place at the next walk through the whole tree, every 15 s (or as often as `watch.walk_every` in tyr-config.yml says), at once on `r` and before every write, after which it reads again only the files the write wrote, without walking and before it lets the write lock go (SW-PLAT-5); with `--mcp`, at the server's events, after a walk. With version control it shall notice a commit, checkout or pull the same way, also one that changes no item file, and read again what depends on the history: the Log and its diff, Impact and the links to review; the status line shall say so. When the item in focus is gone, the next item of its document (else the one before it, else the first of the project) shall be in focus, the status saying so, and the lost item again once it comes back, unless the user moved the focus meanwhile; an open Log of an item that is gone shall stay as it was read.

```xml tyr
<tyr-field name="key">SW-TUI-18</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="480bbc5b-23ee-4337-b1c5-e227cfdec7ed" type="sw-req" status="implemented">
```

### Open links

The TUI shall show an item's link fields as the title alone, underlined in the link colour, and the address only for a link without a title. A key, an entry of the actions menu and a mouse click on the link shall open it in the user's browser; with several links the key shall let the user pick one. The browser shall be `$TYR_BROWSER` or `$BROWSER` when set, else the system's own: `xdg-open` on Linux and the BSDs, `open` on macOS, and the URL handler of `rundll32` on Windows. It shall run directly, never through a shell, detached from the terminal, and only http and https addresses shall be opened. A link that cannot be opened shall be reported on the status line.

```xml tyr
<tyr-field name="key">SW-TUI-19</tyr-field>
<tyr-link type="refines" target="7becbba7-43b7-4dc4-84ec-7e9ce5177b02"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e7316939-68fb-43d0-a114-6c54b86d6ad5" type="sw-req" status="implemented">
```

### The mouse in the TUI

The TUI shall take the mouse while it runs: a click on a row of the left pane or of a link list shall select it (a click on the selected link-list row walks to it), a click on a header tab shall switch the perspective, a click on a link shall open it, and the wheel shall scroll the pane under the pointer. A key shall turn the mouse off and on while the TUI runs, saying how text is selected in each state, and the header shall show when it is off. The mouse shall be on at start unless `tui: mouse: false` in the user's configuration or `--no-mouse` says otherwise, and the terminal shall get the mouse back when the TUI ends, opens the editor, or fails.

```xml tyr
<tyr-field name="key">SW-TUI-20</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="6aa6b00d-7adb-4937-ba28-cf19c78fad6d" type="sw-req" status="implemented">
```

### Alerts

The Markdown view shall show a quote that starts with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` as an alert, as GitHub and GitLab do: the type in any case, optionally followed by a title (GitLab), shown as a bold label in the type's colour, with a bar of that colour beside the body, which is rendered as ordinary Markdown, not as a quotation. Any other quote stays a quote.

```xml tyr
<tyr-field name="key">SW-TUI-21</tyr-field>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="18136c26-7321-408c-929d-56444739123f" type="sw-req" status="implemented">
```

### Footnotes

The Markdown view shall show footnotes as GitHub and GitLab do: a reference `[^label]` that has a definition as `[n]`, numbered in the order of first reference, and the definitions (`[^label]: text`, with indented continuation lines) taken out of the text and listed at its end under a short rule, numbered, with their Markdown rendered; a note that only another note refers to is numbered after it. The rule is the core's, one for both UIs. A reference without a definition shall be shown as written, and a definition without a reference shall still be listed.

```xml tyr
<tyr-field name="key">SW-TUI-22</tyr-field>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="bbd3e950-da7a-4ddb-b17c-029215dbca32" type="sw-req" status="implemented">
```

### Bare web addresses

The Markdown view shall show a web address written without brackets, starting with `https://`, `http://` or `www.` where no letter, digit, `/`, `.`, `-` or `@` stands before, as a link to that address, as GitHub and GitLab do: underlined and clickable like a bracketed address, ending at a space, `<`, `>`, `"` or a backtick, without the punctuation that ends a sentence or a closing bracket without its opening one; `www.` addresses, which have another dot, open with `http://`. A mail address in angle brackets (`<me@example.org>`) shall be a link that writes to it, a bare one text. Addresses in code and in a formula stay as they are, and a link's label holds no second link. The rule is the core's, one for both UIs and for what the model's autolinks leave alone.

```xml tyr
<tyr-field name="key">SW-TUI-23</tyr-field>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
<tyr-link type="refines" target="7becbba7-43b7-4dc4-84ec-7e9ce5177b02"/>
</tyr-item>
```

```xml tyr
<tyr-item id="888cb8d6-80bd-45eb-ac2d-1073be2d751d" type="sw-req" status="implemented">
```

### Math and diagrams

The Markdown view shall show math and diagrams, which GitHub and GitLab draw and a terminal cannot, as their source, marked: inline math (`$…$` with no space inside either `$` and no letter, digit or `$` outside, GitLab's ``$`…`$``, or `$$…$$` in a line) without its delimiters, in the code colour and italic, so that prices such as $5 and $10 and a shell's `$HOME/bin:$PATH` stay text; `$$` blocks, up to the `$$` that ends a line with no blank line before it, and ```` ```math ```` blocks as code labelled `math (source)`; ```` ```mermaid ```` and ```` ```plantuml ```` blocks as code labelled as a diagram whose source is shown, naming which forge draws it. What a formula is shall be one rule of the core for both UIs, and many dollars or backticks without an end shall cost no more each in a long text than in a short one.

```xml tyr
<tyr-field name="key">SW-TUI-24</tyr-field>
<tyr-link type="refines" target="fc8860fa-29bc-4b25-a43d-0899e019d18e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="4d106c83-307a-4953-b54e-bcde1ed145cc" type="sw-req" status="implemented">
```

### Document perspective

The TUI shall have a perspective `2 Document` that shows one file as a document: the text outside items, rendered as Markdown (or, in a source file, as dim code), and each item with a coloured bar in its margin, the selected one bright with its left margin reversed, and never a tyr tag or a block holding only tags; front matter shall be shown as written and dimmed, and an image as `[image: ALT]`. The file shown shall be looked at with the known files (ADR 0030), also when no walk visits it, so that a change to it shows within a look. The fields of the layout chosen for the document shall be shown where the layout puts them: bare in the left margin and at the right edge of the first line, as `name value` on a line before or after the item. The left pane shall be an outline of the documents (files with items, and those with only references or lists), the open one unfolded into its headings and items in document order. The focused item shall be one state across the perspectives: switching to Document opens the file holding the focused item (or keeps open the document that lists it) and scrolls that item into view, selected; switching away keeps the item selected in the document as the focused item, selected in the destination perspective.

```xml tyr
<tyr-field name="key">SW-TUI-25</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5d2507d1-1747-4821-b09d-16751d92d72d" type="sw-req" status="implemented">
```

### Document navigation

In the Document perspective ↑↓ (`k` `j`) shall select the previous or next item and scroll it into view, Home and End (`g` `G`) the first and last; PgUp and PgDn shall scroll a page and Ctrl+E Ctrl+Y (Ctrl+↓ Ctrl+↑) a line; ← → (`h` `l`) shall walk to the selected upstream or downstream item, opening its document if it is in another file, and Backspace shall come back; Enter shall go to the item's links; `v` shall switch between rendered and plain text; Tab shall cycle outline, document, upstream and downstream; `L` shall scroll the selected item into view from any pane without moving the selection, the footer naming it, with ↑ or ↓, while it is out of view. In the outline ↑↓ shall select a row, scrolling the document to that heading or item, and Enter on a file shall open it. `/` (Go to) shall show the item it goes to, scrolled into view and selected in the outline, also when that item was in focus already, so that no heading or text chosen before stays what the keys act on. A click on an item shall select it, a second click go to its links, and the wheel shall scroll. `u` shall also offer the links of the document's prose, under "In the text": a relative link to a Markdown file of the project shall open it in Document at the heading its `#anchor` names (as code hosts make anchors), and `Esc` shall then go back to the document left, where it was read; a web address shall open in the browser; a link that leads out of the project or to a file tyr does not open shall be listed dimmed, saying why. A click on such a link in the prose shall do the same. The footer and the help shall name these keys, the help showing its Document section first in this perspective.

```xml tyr
<tyr-field name="key">SW-TUI-26</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a4f6201f-9509-47e6-8c39-f57cf253d2c9" type="sw-req" status="implemented">
```

### Items only and the Item pane

In the Document perspective the view menu (`z i`) shall hide or show the text outside items. Hidden obsolete items shall leave a dim line naming how many are hidden and the keys `z o` that show them, and items an active filter does not match shall be dimmed. A pane beside the document shall show the selected item with all its fields, and its upstream and downstream links; under 100 columns beside the outline it shall go below the document, and `s` shall switch between beside and below.

```xml tyr
<tyr-field name="key">SW-TUI-27</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b3c6a763-2f37-44e9-bd63-4ae73231c97f" type="sw-req" status="implemented">
```

### Open a document from the command line

`tyr doc --tui` shall open the TUI in its Document perspective: at the document holding ITEM with ITEM focused, selected and scrolled into view (`--containing ITEM`), at a FILE with its first item focused, or at the first document of a directory or of the project. It shall be refused for more than one `--containing`, for a scope without items (but a Markdown file, or a file with a `<tyr-doc>` tag, opens without any, SW-TUI-37), and with `--format`, `--tree`, `--plain` or `--rendered`; `--readonly` and `--no-mouse` shall work as for `tyr tui`.

```xml tyr
<tyr-field name="key">SW-TUI-28</tyr-field>
<tyr-link type="refines" target="30f11145-e2fa-4429-bb94-6d23fd815359"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1178dbd6-7103-4b9f-b4cb-70efbe54703e" type="sw-req" status="implemented">
```

### Links to review in the TUI

When the model has a link type with `review: true`, the TUI shall mark a link in the upstream and downstream lists `(suspect)` in the warning colour or `(unreviewed)` dimmed, at the right edge of the row, in the words `tyr show` and `tyr trace` use. The actions menu (space) shall offer to review the focused item's links, naming how many are suspect and unreviewed, and open the Review perspective on the first of them, marking none itself: a link is marked where its change is shown. It shall say why it cannot when there is nothing to review and for an item of another project. The quick filters (f) shall offer the items with links to review, and the Review perspective (SW-TUI-31) shall go through them link by link. Without a reviewed link type, none of these shall appear.

```xml tyr
<tyr-field name="key">SW-TUI-29</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ca1100c3-fefb-489c-86b8-abb2cfbe543e" type="sw-req" status="implemented">
```

### Review perspective

When the model has a link type with `review: true`, the TUI shall offer a perspective `5 Review` for confirming links one at a time, with everything one decision needs on one screen; its tab shall count the links to review. The left pane shall list the links `tyr review --list` lists, the links with the same small change first (SW-TUI-58), the others grouped under a heading `TARGET changed (suspect)`, with what changed once that is known (`: text, grade`), and its count for each target with suspect links, in the order of the targets in the project so that a group stays where it is while its links are reviewed, and the unreviewed links last under a heading of their own; each row shall name the item the link is written in by its key, else its short id, and its title, an unreviewed one its target too, and at the right edge the link's type where the title leaves room for it. Where not every row fits, its lower edge shall say which of the links is selected and how many more there are below, or above at the end (`412 of 1000  ▼ 580 more`), and a row beside the selected one shall stay in sight on each side. Moving through it shall pass over the headings and focus the item the selected link is written in. Entering it shall select the focused item's link as SW-TUI-15 says. Beside the list a pane shall show that item, as the item and text panes show it, with its file, a text that only repeats the title left out, and the code below its comment (SW-CHECK-32); it shall be as high as it needs, at most 40 % of the height or what the target leaves. Below it a pane shall show the target in the parts and order of SW-CHECK-32, scrolled as one: with version control what changed since the version the link was reviewed against as the diff of the Log perspective, with the Log's diff keys and that version in its title, then what did not change and the other links. Without that version the pane shall show the whole target as it is now, under a note saying why: without version control (when `review --list` says the target's history cannot be read, also for a target of another project that is in no repository), when the reviewed version is not found in the history, or for a link never reviewed; a target in another project shall be compared through its history as `tyr diff` compares it. A key shall mark the selected link reviewed, as `tyr review ITEM --to TARGET --link TYPE` does, say so with how many links are left, and select the next link below, the first row only after the last one: none shall be passed over when the heading or the group of the marked one leaves the list with it, or when other links leave it at the same time; it shall say why it cannot in a read-only session. It shall mark the link only for the target as it was read before its change was shown: when the target changed since, nothing shall be written, the status line say so (`K-1 changed while you read it: look again, then R`), and the same link stay selected with what changed read again; so shall it when the text or a field that counts of the item the link is written in changed since it was shown, naming that item, while another of its links or its place changed shall ask nothing. When another writer changes one of the two while the link is shown and the new text is drawn, the first such key after it shall write nothing and say the same, naming the target before the item, and the next one shall mark the link; a write made in the TUI itself shall ask nothing, but for another's change that it finds. Enter shall go to the item in the Browse perspective, a key shall open the target's log with the reviewed version marked (for a target of another project, say where its log is, or that it has none when `review --list` says its history cannot be read, whatever this project's version control), Tab shall move between the panes, a pane that does not show all its lines shall say how many more there are and which key brings them, a key shall hide and show the list, which is shown at first at every width, and Esc shall return to the perspective Review was entered from. Under 90 columns the list shall stand above the panes in full width, five rows high at most with its edges. The footer shall ask what is to be judged, `Does it still hold?` (`Does it hold?` of a link never reviewed), before the keys that answer: the one that marks the link, and `x` for the second answer (SW-CHECK-33). With nothing to review it shall say so. Links other projects write to this project's items that wait for review there shall be counted below the list (below the panes while the list is hidden or stands above them), or below "Nothing to review." beside it, one line per project as `tyr review --list` says it, with the command that opens them there (`tyr --project ID review --list --tui`, SW-PROJ-9). Without a reviewed link type there shall be no tab, and the key shall say how to turn review on.

```xml tyr
<tyr-field name="key">SW-TUI-31</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="e84c12c0-8775-453a-b0e5-d5e5a953dae2" type="sw-req" status="implemented">
```

### Taking a review back in the TUI

In the Review perspective `U` shall take back the last review made in this window (SW-CHECK-57), and again the one made before it; the reviews of a group marked at once shall be taken back in one step, all of them or none. What the files hold shall decide, never what the window remembers: where a link has another mark than the one made here, none or is gone, nothing shall be written, the status shall say so with the command that takes the other mark back, and the mark made here be forgotten, so that the next `U` is about the review before it, which the status says while there is one. After a refusal that may pass (a project locked by another writer or not available for now, an unresolved merge conflict) the mark shall be kept. Once taken back, the link shall be selected, or the group when it was one, the status naming the link and how it stands, and that it is not among the links shown where the list leaves it out. What `R` says shall end with `U takes it back`, the footer name the key while there is a review to take back, and the list's count of links marked go down. With no review made here left it shall say so, and why it cannot in a read-only session. An `R` that marked nothing shall not count.

```xml tyr
<tyr-field name="key">SW-TUI-86</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
<tyr-link type="refines" target="a5aae8ef-8761-47d6-8e41-152bf9fc5f9d"/>
</tyr-item>
```

```xml tyr
<tyr-item id="a83a9c4c-fe7d-4504-b564-0512f58c5bb7" type="sw-req" status="implemented">
```

### Links with the same small change in Review

Review shall show each group of links with the same small change (SW-CLI-26) as one row, with its change in words and the number of its links, above the links to judge one by one, each part under the heading `tyr review --list` gives it; without a group there shall be no such headings. The list shall appear without waiting for the groups, which shall be looked for while keys go on working, the list saying so (`looking for equal changes…`); until they are found, or when they cannot be, every link shall stand by itself, and what cannot be read be said. Beside a selected group a pane shall show the change in words, then every item it was made to, with the key it had, and under each the links to it, a row each, scrolled as one and saying how many more lines there are. A key shall open the group, its links standing below it as rows that name item and target, to be judged one by one as any link, and another close it from any of them. A link that a key selected shall stay selected when its group is found, the group opened, so that a key pressed for the link never answers for the group; opening Review on one link, from the actions or a request, shall open its group. An open group shall stay open while its links are marked. The keys that act on one item shall say that a group is selected, and do nothing. Where not every row fits, the links of a closed group shall count among those out of sight.

```xml tyr
<tyr-field name="key">SW-TUI-58</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="7d01b5d0-4365-4961-b7b2-ae4a56ca4d06" type="sw-req" status="implemented">
```

### Mark a group in Review

On a selected group the key that marks a link reviewed shall ask first, naming the number of links and items, the change and that nothing else changed; only Enter shall mark them, as `tyr review --group ID` does with what narrows the list (SW-CLI-27), and the status line say what was marked and how many links are left. It shall mark the group that was shown: when one of its links or targets changed since, nothing shall be written, the status line say so, and the list be read again; when a rescan changes the selected group, the status line shall say to look again. When what was selected is gone from the list, by another's write, the first key that answers shall answer nothing for the link selected in its place, and say so. While the groups are looked for, a group shall answer nothing and say why. On a link the key shall mark that link alone, also in an open group. `x` on a group shall offer to judge its links one by one, which opens it on the first, and to leave them suspect and go on, which writes nothing; an answer shall act only on the group it was asked of. In a read-only session groups shall be listed, and marking say why it cannot be done. The list shall say how many links were marked since the UI started.

```xml tyr
<tyr-field name="key">SW-TUI-59</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="44870a72-f64a-4d6e-820b-4160811d6777" type="sw-req" status="implemented">
```

### Narrow the links to review

A key in Review shall narrow its list to the links written in items of a type, in a folder or in a document, each offered with the number of its links where it leaves some out, or in the items a CEL query finds (as `tyr review --list --query`), and another shall show all links again. The title shall say how many of all links to review are shown and which (`42 of 1287 links to review, in tests/pump/`). The groups shall be those of the links shown, so that marking one marks no link left out. An empty narrowed list shall say how to show all. A query with a mistake shall stay open with what is wrong; one that a later model refuses shall be dropped, saying so. Opening Review on a link that is left out shall show all links.

```xml tyr
<tyr-field name="key">SW-TUI-60</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="15b6aa03-1506-4e65-9a83-e549bce65a3e" type="sw-req" status="implemented">
```

### Coverage in the Check perspective

The view menu in the Check perspective (`z c`) shall switch between the problems check finds and the coverage of each rule, as `tyr coverage` gives it: each rule with linked/total (how many of its items have the link) at the right, and below it what its exceptions excuse, with the reasons (SW-CHECK-28), and the items without it, the known gaps last under their reason (SW-CHECK-41), which `↑` `↓` select and focus as problems are; switched to coverage, the status line shall say what the last line of `tyr coverage` says (started in coverage mode, the footer shows the keys). The footer and the help shall name the keys. The Check and the Review perspectives shall show what the paths the tree is limited to hold, as `tyr check PATH`, `tyr coverage PATH` and `tyr review --list PATH` do; problems of the model are always shown. Started in Check or Impact from the command line on a terminal under 120 columns, the left pane shall stay shown.

```xml tyr
<tyr-field name="key">SW-TUI-32</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="fad5c3e2-5b7c-483a-afe3-fbc73886fbd7" type="sw-req" status="implemented">
```

### One key map in every view

The TUI shall give a key the same meaning in every perspective and pane where it applies, and use only keys that reach a terminal program on Linux, macOS and Windows without the terminal or the system taking them: no Ctrl chord a terminal or window manager commonly binds (Ctrl+Tab, Ctrl+PgUp/PgDn, Ctrl+Shift) and no Ctrl+arrow without another key for the same action, and keys that work with the arrows, Enter, Esc, Home, End and the page keys alone besides the vim letters. Space shall open the actions for the focused item in every perspective, the Log and the Review included, and the keys that act on the item without the menu (`a` `c` `e` `u`, and `y` `Y` to copy its key and id) shall work there too. `q` shall quit from any perspective; Esc shall go back one level: close a menu or dialog, remove a mark set in the Log, else return to the perspective left last, through every perspective left in turn. `z` shall open a view menu of the settings of the current perspective, each with its key and a mark when it is on: the left pane, the layout and rendered text (also `t` `s` `v`), obsolete items (`z o`), the tree by trace, by files or current (`z m`), the actions unfolding the whole tree and folding it around the focused item (`z R` `z M`), Check's coverage (`z c`), Document's items only (`z i`), the Log of this item or of all items (`z a`), and a diff's parts, words and whitespace (`z f` `z l` `z x` `z W` `z w`); one that cannot apply now shall say why. `g` and `G` shall go to the first and last row wherever Home and End do; Ctrl+D and Ctrl+U shall page the active pane; PgUp and PgDn shall scroll the reading pane (the item text, the document, the diff) from any pane, and Ctrl+E and Ctrl+Y a line; Ctrl+O shall go back to the previous item as Backspace does. In a diff `n` and `N` shall go to the next and previous change, and in the Log `m` shall mark a version. A list of choices shall move with Ctrl+N and Ctrl+P as with ↓ and ↑, its input losing a word with Ctrl+W. Searching from the Log or the Review shall show the item found in Browse.

```xml tyr
<tyr-field name="key">SW-TUI-33</tyr-field>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8505a3cf-c8ec-472c-8021-d6df8886b505" type="sw-req" status="implemented">
```

### Move an item from the TUI

The actions menu's `m` shall move the focused item through the same operation as `tyr move`. It shall list the places of the item's own document only, in the document's order and the core's words (SW-CREATE-13), under the document's headings: first under a heading above its text, before and after the items with their titles, each place once, and last under the heading; in a source file after each item, above each test function without one, named by its code, and at its end, saying that only the comment moves; an item alone above its code is there, not after the item of the code before, which stays a place of its own. An obsolete item that is not shown gives no place of its own, but the place above the first item shown stays. The list shall open on the place the item has, marked; Enter there writes nothing and says so. A place chosen shall move the item at once, found again when the document changed meanwhile. A last row, there whatever is typed and reached with End, shall lead to the files the item's type may be in but the one listed, documents before source files, each with its number of items, and then to the same list for the one chosen, with nothing chosen; the last of the files shall be a new one, whose path is asked for, a path the type may not be in refused at that question with what was typed kept. What is typed shall find a place, by words as typed, by its heading, two equal ones by the headings around them, and by the item beside it, its key or title; of equal finds the last place under a heading comes first. In a narrow list the title shall give way first, then the middle of a heading, never the mark. The status line shall say where the item is now, as `tyr move` does.

```xml tyr
<tyr-field name="key">SW-TUI-34</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc" type="sw-req" status="implemented">
```

### Move a chapter from the TUI

On a heading of Document's outline, or one heading chosen with `V`, the actions menu's `m` shall move the chapter of that heading with everything in it, through the operation of `tyr doc --move`. It shall list the places the core offers for it (SW-EDIT-29) in the document it is in, stepped in by the level the chapter gets there, opened on the place it has, marked, and below them how many places are left out and why. A last row shall lead to the other documents all its items may be in, each with its number of items, and to a new file, whose path is asked for and refused at that question with what was typed kept; the list of another document opens with nothing chosen. Before anything is written, what the move does shall be shown in the core's words (SW-EDIT-30): the place, the documents, what goes along and what stays, the levels, the fields that change, a file made or removed, and each link that loses the heading; at the place it has, that it stands there already. Backspace, where nothing is typed, shall go back a question, Enter shall move, and Esc at any question shall write nothing. The heading and the place are found again by their words when a document changed meanwhile, of equal headings the same one in their order, and where another program made that unclear the move shall say so. An open list follows the files, going back to the documents when the one listed is gone, and a move that would not do what was shown, or whose chapter changed, shall be refused and what it does now shown with the reason. After the move the keys shall be on the chapter's heading in its new place, in the outline or as `V` chose it, and its document shown, Esc leading back to the one it left; the status line shall say where the chapter is and was, a file removed and the links lost. On the document's title, a heading in a comment, in another project's document and in a read-only session the menu shall say why it does not move.

```xml tyr
<tyr-field name="key">SW-TUI-53</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1d551e17-7eb6-459b-b716-acd3dc599b17" type="sw-req" status="implemented">
```

### Add and rename a chapter in the TUI

In the actions menu of a heading of Document's outline, of one heading chosen with `V`, and of a document's row in the outline or in Browse's tree by files, `h` shall make a new chapter: first the places the core offers for one (SW-EDIT-29), stepped in by level, opened on the one after the heading, on a document's row on the last, with those left out counted and the reason; then its heading, without `#`, which gets the level of the place. The list shall follow the files, and a place gone when the heading is written shall be asked for again. `T` shall rename the heading, on a document's row its title, the question holding the old text; when ordinary links would lose the heading, they shall be listed before it is written, once more with the reason when they changed meanwhile, and named in the status line after it, and none shall be changed. A heading that is empty, has several lines or would not read as itself, such as one with a tyr tag, shall be refused at its question with what was typed kept. Of equal headings, and beside one that reads like an item's key, the one chosen is meant. Esc shall write nothing. Afterwards the keys shall be on the heading in the outline of its document. An entry that cannot be used (read-only, another project's document, a source file, a document without a title) shall stay in the menu and say why.

```xml tyr
<tyr-field name="key">SW-TUI-54</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1ff38e6d-96c3-4b8e-a040-31fbbed9ab39" type="sw-req" status="implemented">
```

### Write text under a heading in the TUI

`i` in the actions menu of a heading or a document's row (SW-TUI-54) shall open the user's editor on an empty Markdown file of its own and write what was saved, if anything, last in the heading's own text, or at the end of the document, with the document's line ends. A tyr tag in it that would make an item, a field or a link shall be written as text. Blank lines and indentation within the text shall stay. A text with a heading that would end the chapter shall be refused. A text that is refused, or was saved in an editor that then failed, shall stay in its file, which no other text is written over and the status line names; the same action at the same heading, or at another of the document when that one is gone, shall open that file again. Afterwards the document shall be shown at the text and the status line say where it stands.

```xml tyr
<tyr-field name="key">SW-TUI-55</tyr-field>
<tyr-link type="refines" target="8de2721d-aa41-4816-8442-b7c0489df180"/>
</tyr-item>
```

```xml tyr
<tyr-item id="02f90230-7a31-4594-8b0a-5e6da7cee4ac" type="sw-req" status="implemented">
```

### Serve MCP beside the terminal UI

`tyr tui --mcp` (with `--mcp-readonly`, `--mcp-files` and `--port` as `tyr webui` takes them) shall serve MCP over HTTP at `/mcp` with its own token while the terminal UI runs, without the browser app. It shall always register itself (SW-WEB-32), also beside a web UI open for the project, and remove its registration when it quits, so that `tyr point` and `tyr_point` reach it and say they asked the terminal UI; `P` shall show the MCP address and token first, then the projects; `!` without requests shows the address only. A write through MCP or on disk, and a commit, shall show at once, named in the Activity as the agent's or on disk (SW-TUI-40), without the 2 s wait, or when a dialog open at the time closes (the Activity list shows it at once). Quitting (`q`) shall give the terminal back at once and then wait until no write an agent asked for is under way and its answer is sent, at most 30 s, saying on standard error after 1 s `waiting for an agent's write to finish`; reads and open event streams shall not be waited for. `--readonly` shall make the MCP endpoint read-only too. A request to point the user at places shall be shown once in the status line (⚑, who asks, what, the message's first line) and counted in the header while it waits; `!` lists the requests, newest first, each with who asks and how long ago in the Activity's words (SW-TUI-40), or opens the only one waiting, or the one being gone through. Its dialog shows the message as Markdown and the places with those seen ticked and what changed since: enter goes to the selected place (an item, a file as a document at its line, a perspective, a link selected in Review, an item's changes in Impact, its row selected, the problems of a file in Check, the model in Model; a link or change the project cannot show, or an item Impact does not list since that base, is named in the status line, the first row then selected; a link that waits for review no more, or is not among the links Review shows, opens its item in Browse with the link selected, the status line saying `no longer waits for review` or `is no longer there`, never another link in Review), `n` to the next place not seen, `d` answers done, `l` later and delete dismissed. Each place seen and each answer is sent to the server, so that the other windows, a web UI open beside it and `tyr point --status` see it.

```xml tyr
<tyr-field name="key">SW-TUI-35</tyr-field>
<tyr-link type="refines" target="df1875e7-2c9c-4833-bf15-49a1c3ba35a0"/>
</tyr-item>
```

```xml tyr
<tyr-item id="57c208d8-73cb-4d2d-9c67-94cb5a944e88" type="sw-req" status="implemented">
```

### Find in an item or a document

Ctrl+F shall open a find bar in the status line, in Browse for the focused item's text and in Document for the open document; in other perspectives it says where find works. Typing shall mark every match of the text, ignoring case, in what the view shows as it shows it: in Document the items, their titles and fields and the text between them, but not what `z i` (items only) hides; in Browse the item's text as the Text pane shows it (rendered or plain). The bar shall name what is searched and say "k of n" or "no matches"; the view scrolls to the first match from where the reader is, enter or ↓ goes to the next match and ↑ to the previous (wrapping around), the current match standing out, PgUp and PgDn still scroll, and Esc closes the bar and its marks. Ctrl+F shall offer the text last looked for.

```xml tyr
<tyr-field name="key">SW-TUI-36</tyr-field>
<tyr-link type="refines" target="0d77b594-c5ba-4935-8d0d-80121334d26e"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b7dd6690-6cb0-4d85-a9fc-a7c239a776a4" type="sw-req" status="implemented">
```

### A document in the tree

The tree by files shall list every document of the project, also one without items, unless a filter limits the project; a file whose items are all obsolete shows with none while they are hidden. In Browse, with the tree's selection on a file row, the item pane shall show the document instead of the focused item: its path and the type `tyr-doc`, its title, how many items it holds, its id and `tyr-layout` when its `<tyr-doc>` writes them, its fields, and the fields the model declares that it leaves unset; the link lists shall say that documents have no links. Space shall then open the document's actions, where `s` sets one of its fields as for an item (refused with the reason in another project, in a read-only session or when the model gives documents no fields), and `2` shall open it in Document, which keeps a document without items open (also across a rescan) until the focus moves; `tyr doc FILE --tui` opens one too. On a changed document's row (SW-VCS-21) the item pane of Impact shall show the document in the same way, `Enter` in Impact and Log shall open it in Document, or say that it is not in the project any more, and `d` shall show in the project's Log what changed in it. The Document perspective shall show the document's fields in its title, cut to a third of its width. The item pane of an item shall name its document, with the document's id, layout and fields.

```xml tyr
<tyr-field name="key">SW-TUI-37</tyr-field>
<tyr-link type="refines" target="d73255a0-15e6-45f2-8813-152b32c31796"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae2767f0-b08a-4549-a492-ddad24e75d5e" type="sw-req" status="implemented">
```

### The Search perspective

The TUI shall have a Search perspective, third after Browse and Document (key 3), with the tree hidden while it is shown and as it was again after. At the top a search box, taking the keys when nothing is searched yet: words matched as typed against titles, keys, text and text fields, the title and key matches first and those found by a field alone last, each saying in which, their number in the box and in the title of the menu that changes the chosen items, and, where none matches, the listed projects that have the words (`list` with `search`), or a CEL query, told apart as `tyr_core::query::classify` does, checked as it is typed and run with Enter, one that can never match refused as `tyr list` does, with why in the box and in place of an empty grid; the box's chip says Words or CEL and Ctrl+T switches it; ↑ ↓ recall earlier queries. Below, the matches with Key and Title and the columns chosen in the view menu (`z c`): ↑ ↓ (j k) move and focus the row's item, m chooses a row or lets it go, Shift+↑ ↓ (J K) choose the rows on the way, * every match and again none, Enter that row alone, a click one alone, with Ctrl added or taken away, with Shift a range. Below a line that + and - or a drag move (15 % to 85 %), the chosen items in the order of the matches, each laid out as Document lays it out by its own document's layout, the first 50 unless `z a` asks for every one; ↑ ↓ there or a click focus one, and the item pane at the right, where there is room, shows the focused item. Tab goes from the box to the matches to the items read. A new search keeps chosen the items it still finds and no others, when it is run or the box is left, so that typing a query does not lose them; when the box returns to a search that had items chosen (the same text, or words each part of its words, as when words typed after it are deleted again; a query only as the same text), those of them it finds are chosen again, until a row is chosen alone or the selection is cleared. With several chosen, the actions menu changes them together (SW-TUI-52). Esc in the matches lets every chosen item go, and again goes back. A rescan searches again and keeps every chosen item, also one that no longer matches. `b` opens a builder of conditions from the model, the same tree as the web UI's: a group a header with its quantifier (Tab: All of, Any of, None of, Not all of) and its rows indented under guides, rows of one and-run among ors marked by a bracket, each row its joiner (and, or), not, field (a picker with the sections as headers that cannot be chosen), comparison and value; + adds a condition, g a group, n negates, J and K move a row within its group, > into the group above (as its last row), v into the group below (as its first), < out of its group, w into a new group, d removes (a group with rows only when pressed twice), four levels at most; it shows the query in plain words and as CEL, says when applying would write the box's query otherwise, and writes the query into the box, and the help in Search explains words and queries with the model's own fields and examples.

```xml tyr
<tyr-field name="key">SW-TUI-38</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="0641110e-67e8-445d-8bdd-86e1efeea3d7" type="sw-req" status="implemented">
```

### Change the chosen items

In Search, with two or more items chosen, the actions menu (space) shall be for them: set a field, add a link, point links at another item (SW-TUI-66), remove links and move, and last the menu of the focused item alone; with one or none chosen it stays the focused item's. The questions shall be those for one item, about all of them. A field shall be offered with the values the items have now and how many have each; one that only some of their types have, with how many, and then set for those; a key, a unique, derived or multi-line field, and one the types define differently, shall not be offered, and typing its name shall say why. A field of several values shall be set, added to or taken from. A link shall go only to an item each of them may link to, with a link type each may use. Links to remove shall be chosen by their type and the item they lead to, each with how many of the items have it; the others are counted. A move shall list the places left without them, in the order of the matches. Before anything is written, what would change shall be shown: how many items in how many files, each old and new value or link with its number and the first items, the items that have it already, those left out and why, the files a move empties and removes, and how many reviewed links turn suspect, and that new links need a review (SW-EDIT-6); or, when an item cannot take the change, which and why, at the question whose answer is refused. Backspace, where nothing is typed, shall go back a question with its answer kept, and Escape shall write nothing and keep the items chosen. Enter shall write everything or nothing through the operations of the command line, with the items' hashes, so that an item changed or deleted meanwhile, or the target of a link, refuses it; what would change is then shown anew with the reason. After the write the status line shall say what was done, and the items shall stay chosen, also those the search no longer finds, until a search is run.

```xml tyr
<tyr-field name="key">SW-TUI-52</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47923dcd-7f82-45e5-b68b-d35cce2d14ac" type="sw-req" status="implemented">
```

### Sorting Search's matches

In Search, `z S` shall sort the matches by Key, Title or a field (`list`'s `sort`), the sorted one marked in the picker; choosing it again shall sort the other way, and "the list's order" shall end the sort. The sorted heading shall show ↑ or ↓, the status line the sort, and the focused item's row stay selected. `z c` shall list the columns shown first, in their order, and keep the columns in the order they were ticked.

```xml tyr
<tyr-field name="key">SW-TUI-50</tyr-field>
<tyr-link type="refines" target="674845e2-4c38-4bb7-931f-958517e1ea45"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="d06dae5f-4f77-4eb9-ae8a-f84a76a2dbe9" type="sw-req" status="implemented">
```

### Derived and multi-line fields in the terminal UI

The terminal UI shall show a derived field in the item pane as `name = value`, list it in the set-field picker as derived, and refuse to set it with the message naming the fields to set instead. It shall show a field of several lines in the item pane below its name, its first 4 lines and then how many more lines there are with the key that reads them; a line too long for the pane shall continue under its indent. Space v shall open the focused item's fields of several lines whole, Markdown drawn as Document draws text, scrolled with j, k, PgUp and PgDn and closed with Esc. Setting a field of several lines shall open your editor on a file of its own holding the value (`.md` for Markdown), write the edited value with the item's hash from when the edit started, so that a change made meanwhile is refused, leave the field as it was when the file is unchanged and remove it when the file is emptied. A file that cannot be read after it was saved (not UTF-8) shall stay, and the status line name it. Document shall show a field of several lines that the layout places before or after the text as a block under its name, Markdown rendered at the text's width.

```xml tyr
<tyr-field name="key">SW-TUI-39</tyr-field>
<tyr-link type="refines" target="324e8fac-eb01-4a84-8867-5f94dacf38a1"/>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="74af3048-35ac-47f1-acf6-09aae90c5228" type="sw-req" status="implemented">
```

### Activity in the terminal UI

The terminal UI shall compare the project before and after every rescan and keep the last 100 changes since it started. Each change shall say who made it (you: the TUI's own writes and the edits in your editor it opened; an agent: with `--mcp`, what its MCP endpoint wrote; on disk: the rest, the command line included), how long ago in the web UI's words (now, N s, N min, N h, N d), and what it did: "added …; changed …; removed …" by key, or how many where there are more than three of one or an added one has no key ("added 7 items"), else the files, counted likewise; a change of the model is said first, also when items changed with it. A change by an agent or on disk shall be said in the status line (who, what, and `A`), mark its added and changed items ● in the tree and the link lists until the focus moves to them by a key or a click (a rescan keeping the focus is no look), and be counted in the header (● N, the items marked); a removed item loses its mark. A write of the TUI shall read back what it wrote before it lets the project's write lock go, so that a write by another landing just after it is not taken for yours; the changes made outside that a write finds as it takes the lock shall stay in the status line, after the write's own message. `A` shall list the changes newest first, a change by an agent or on disk new (bold, ●) until its row is opened, its items are looked at, or all are marked seen; the footer offers `A` while a change is new. In the list, ↑ ↓ (j k, g G, Ctrl+D Ctrl+U) move, Enter opens the change (it is seen, and its first item focused), `s` marks all seen, Delete empties the list and keeps the marks, saying how many items stay marked, and Esc or `A` closes; the list shall update while it is open. Changes in external projects are not listed; when one made the check worse and no file changed here, the status line shall say how many more (and then how many fewer) errors, gaps and warnings check finds and which project changed. With `--mcp`, what the server reports of another project shall not be taken for a write to a file of the same name here. The rules shall be those of the web UI's activity (SW-WEB-3), kept in `tyr_core::api::activity`.

```xml tyr
<tyr-field name="key">SW-TUI-40</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="10b15aa2-0e18-495c-9585-f5551b8971ec" type="sw-req" status="implemented">
```

### Only on a terminal

`tyr tui`, `tyr tui --mcp` and the `--tui` of every command shall refuse to start when standard input or standard output is not a terminal (a script, an agent, a pipe), after refusing what their arguments ask wrongly, with an error saying which of the two is not one and pointing to `tyr show ITEM` and `tyr point`; `tyr tui --mcp` shall refuse before it serves. When its terminal goes away while it runs (the window closed, the tmux session killed, the connection lost) and SIGHUP is ignored, the TUI shall stop within a few seconds, once a write under way has ended (waiting for it at most 30 s, whatever `TYR_LOCK_WAIT` says), with exit status 2, instead of reading its ended input again and again.

```xml tyr
<tyr-field name="key">SW-TUI-41</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cfc525ad-4883-449c-91a3-991c91e3f31b" type="sw-req" status="implemented">
```

### A write waiting for the lock in the terminal UI

A write of the terminal UI shall wait for the project's write lock at most 3 s (less when `TYR_LOCK_WAIT` says so), since it waits on the thread that draws and reads keys: when it still waits after 1.5 s it shall say whom it waits for in the status line at once, and at the limit refuse with the error naming the holder, in the question that asked for the write, which stays open (SW-TUI-14), or in the status line where none is open, keeping a value edited in the editor in its file. Stopping once its terminal went away shall wait for a write under way at most 30 s.

```xml tyr
<tyr-field name="key">SW-TUI-42</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cec5fdc0-7dff-47ef-9dac-4df4329645c0" type="sw-req" status="implemented">
```

### Leave the terminal as it was

On Linux and macOS, SIGTERM (`kill PID`) shall end the terminal UI as `q` does, within a second while it waits for a key: the terminal back in its own screen, its cursor and its colours as before, the mouse given back, an agent's write finished (SW-TUI-35), the registration removed and the exit status 0. While your editor is open for a text, it shall end once that closes. A second SIGTERM shall end it at once.

```xml tyr
<tyr-field name="key">SW-TUI-61</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="c279272f-3a3e-4d95-8de9-47e47ffba99a" type="sw-req" status="implemented">
```

### Results in the terminal UI

`z e` in Check shall show Results, what the files of a test run say (SW-EVT-20), in place of the problems, and the problems again; `tyr events PATH… --tui` shall start there, at the first row, also with `--head`, and `tyr tui --events PATH` (repeatable) shall name the files for `z e`. Without files named `z e` shall say how to name them (`z f`, SW-TUI-63), and without event types in the model the setting shall not be offered. ↑ ↓, page up and down, g and G shall go from row to row over the headings, focusing the row's item, whose text stands beside or below the rows; Enter shall go to its links; `e` shall open the file a row names at its line, else the item; the selected row shall stand whole below the rows, and an item the project does not hold now shall be said to be so. Of the fields of a run and its results only those that the model names shall stand there, in the rows, the names of the runs and the whole row (SW-EVT-30).

While files are named, they shall be looked at every 2 s, and what is shown of them shall say that it may be out of date, and why, from the moment a file, the project or its history is seen to have changed until it is judged again, which shall come by itself, the selected row kept, but not under an open dialog nor while the project cannot be read. It shall always say when it was judged and that it is not the evidence, and, where there is room above the rows, by what and the command that gives the evidence. Judging shall never keep a key waiting. The check, its marks and its counts shall be the same whatever files are named (ADR 0060).

```xml tyr
<tyr-field name="key">SW-TUI-62</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="8ba06711-5682-421e-b541-311f591d36a8" type="sw-req" status="implemented">
```

### Results beside the item in the terminal UI

With result files named, the item pane shall show below the item's problems what the run says of it (SW-EVT-21), in every perspective with that pane but Review; without them nothing of it. They shall be looked at, judged and marked as out of date there as in Results (SW-TUI-62), without a key waiting. Where the pane has no room for all of it, what makes the results less sure, also that they are for another text of the item (SW-EVT-21), and the item's status shall stay, and the last row say how many more there are and where.

`z f` in Check shall ask for the files of a run in one line, begun with those shown. Every letter shall be typed there and none be a command. The files shall be judged beside the UI, at the version given with `--head` if one was, and then be shown in place of the ones before, of which nothing stays; when `tyr events` refuses them, the line shall stay with why, and the files shown before stay as they are. An empty line shall give the files tyr was started with, or none.

```xml tyr
<tyr-field name="key">SW-TUI-63</tyr-field>
<tyr-link type="refines" target="be21375d-13a3-42ba-b8f9-e0d25c7ec6c5"/>
</tyr-item>
```

```xml tyr
<tyr-item id="47de7152-5307-4113-98d8-8eefe6731cae" type="sw-req" status="implemented">
```

### Write only over what was seen

A write of the terminal UI that answers a question about a value shall be made only while that value is what the question showed: the field of an item or of a document, chosen from a list, ticked in a checklist or typed, and an item's title. When it is another by then, nothing shall be written: the question shall come again with the value it has now, marked where it is one of a list, keep what the user chose or typed, and say what it was changed to; answered again, it writes. Marking an item obsolete, or bringing it back, shall do what was asked and never the opposite: when the item is so already, nothing shall be written and the status line say so. A list or table shall be removed whole, of several that show the item the one whose row is selected, or an item taken out of it, only while it is written as it was when that was asked, the text in it too, wherever it stands by then. Items made of a document's text shall be made only of the text their last question lists. A new link, in every dialog that adds one, shall count as reviewed only when its target is as it was when it was chosen, or for a link to the item in focus when the dialog opened; else it shall be written, and the status line say that it is to be reviewed and why. In the code, every write shall name what the user saw: a value, the hashes of what was read, the targets of its links, or why nothing is compared; one that names none shall not compile. For a value, it alone shall be compared: a change of another field of the item meanwhile shall neither stop the write nor be lost. When the item or the document is gone, the dialog shall close and say that nothing was written.

```xml tyr
<tyr-field name="key">SW-TUI-56</tyr-field>
<tyr-link type="refines" target="64db3fec-cf29-48ca-b5aa-6382905b7048"/>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="14604f34-d425-4d96-bcc7-a04fc99494fa" type="sw-req" status="implemented">
```

### What an edit in the editor changed

When the user's editor closes that `e` opened on an item, a heading or a document, the terminal UI shall read the project again and say in the status line what is different from before, as after a write of its own: the items added, changed and removed by name (three of each, then how many more), else the file whose text changed, else "no change"; then the first line of what `tyr check --strict` says now and did not say before, and how many more there are: errors first, then the links that are suspect now with the command that reviews them, then other warnings, and references, lists and tables out of date last. A line about another item than the one changed shall name it. A problem known before shall not be said again, also when its line moved or its item has another key now.

```xml tyr
<tyr-field name="key">SW-TUI-57</tyr-field>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
</tyr-item>
```

```xml tyr
<tyr-item id="2c32202a-4f0c-4cc0-b896-36ed45f9e9b0" type="sw-req" status="implemented">
```

### Autolinks in the terminal UI

The TUI shall draw autolinks as links (in the link style) where it renders text: the text pane, Document's items and prose, `markdown` fields in Document and in the reader (space v), and the matches in a `text` field that names rules; plain text mode shall show the text as written. `u` shall offer the focused item's autolinks (in its text, then its fields of several lines, each address once) beside its url fields and references, as `autolink → TEXT  URL`, opening one alone directly in the browser.

```xml tyr
<tyr-field name="key">SW-TUI-43</tyr-field>
<tyr-link type="refines" target="55d703e7-576b-433a-b522-3a2cb8230092"/>
</tyr-item>
```

```xml tyr
<tyr-item id="49fe7fea-1cc6-4c29-9292-10e7db96a7fa" type="sw-req" status="implemented">
```

### Pin with p, go to pinned items with '

The TUI shall pin the focused item with `p` (on a file row of the tree, its document, of any project; also "pin it" in the space actions menu, and on a request's place), or unpin it when pinned, through the core's `pin` and `unpin`, the status saying what changed and how many are pinned, and its item pane shall say `(pinned)`. `'` shall list the pins in the user's order, numbered, a pin no longer in the project muted with why: Enter goes to one as `/` does, `p` or Delete unpins, `J` `K` move it, Esc closes; with no pins it shall say how to pin. `/` shall offer the pins first while nothing is typed. With `--project`, the list shall be the opened project's, named from the project named. Enter on another project's document shall focus its first item in Document. A look at the pins file with the files (every 2 s, also with `--mcp`) shall show a pin another front end made; the footer shall offer `p` and `'` where they fit.

```xml tyr
<tyr-field name="key">SW-TUI-44</tyr-field>
<tyr-link type="refines" target="7542a996-90c6-4a43-95a8-9b379d0d7e07"/>
</tyr-item>
```

```xml tyr
<tyr-item id="802800b7-a812-49c8-9cf5-519643955393" type="sw-req" status="implemented">
```

### Review looks up the selected link's version

The Review perspective shall read its list without the reviewed versions, also after a change on disk or in the history, and look up the selected link's version when it is selected, once until the list is read again, its target pane saying `finding the version reviewed…` meanwhile. The versions of all links shall come with the groups of links with the same small change (SW-TUI-58), which are looked for beside it.

```xml tyr
<tyr-field name="key">SW-TUI-45</tyr-field>
<tyr-link type="refines" target="00d893c4-0eab-4b60-9df2-2e80f6a3dc15"/>
</tyr-item>
```

```xml tyr
<tyr-item id="94f43e06-09e3-4bf1-9748-c09884dd5e09" type="sw-req" status="implemented">
```

### The Model perspective

The TUI shall show the model in a perspective of its own (Model, key `8`, also `tyr model --tui` and `tyr point` at the model perspective), read-only and in the words of `tyr model` and `tyr coverage`: the trace of the item types, the most upstream first, each with the links into it (one line per link name, with the types that write it, required or wanted, reviewed) and the types no rule traces; each coverage rule as its sentence (SW-CHECK-23), required or wanted, with how many of its items have the link out of how many and a gauge, `none written yet` when it has none, `not checked` when it cannot be checked, `no item needs it` when all are excepted, how many are not linked, how many of these are known gaps, with the reasons (SW-CHECK-41), and its exceptions with their counts and reasons, those of a requirement that is `off` after the rules; each item type with its number of items, where it is written, its links, template, title and wording rules, and its fields in aligned columns with their values and marks (`several` for `multiple`), the marks under the value where the row does not fit; then the link types, external projects, documents, layouts and autolinks. An outline at the left (hidden under 120 columns, `t`, Tab to it) shall go to a section with Enter. The cursor shall move from rule to type with ↑ ↓; Enter on a rule with items not covered shall open Search with the query for them, Enter on one with nothing to search shall say why (`every item has its link`, or for a rule without items the words of its row), Enter on a type Search with its items, Esc coming back. `v` shall show tyr-model.yaml as written, read-only, its lines numbered, at the entry of the rule, type or section chosen, that line marked (SW-MODEL-32).

```xml tyr
<tyr-field name="key">SW-TUI-46</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="1e87b40a-60f2-4a1a-9483-8471748af07c" type="sw-req" status="implemented">
```

### The model's events in the Model perspective of the terminal

The terminal UI's Model perspective shall show the model's event types and event sources (SW-EVT-2) in sections of their own after the link types, also in the outline, in the lines of `tyr model`: targets, sources, outcome, what is out of scope with the reasons, the runs a result is expected in, and the fields; and for each event type the types its results count for. In the trace, a type that events are about shall say so under its links (`judged by Test results`, `annotated by` for an event type without an outcome), without any result. A model without events shall show nothing of it.

```xml tyr
<tyr-field name="key">SW-TUI-65</tyr-field>
<tyr-link type="refines" target="af979238-beb2-4673-84dc-cd7b065ad57a"/>
<tyr-link type="refines" target="b9d4ace7-1ea8-4352-9491-16cd1d197ffb"/>
</tyr-item>
```

```xml tyr
<tyr-item id="64a2e509-8475-4d81-a773-12dd43f33578" type="sw-req" status="implemented">
```

### Point links at another item in the terminal

The terminal UI shall point a link of an item at another item, as `tyr link --instead-of` does (SW-LINK-4): one link of the focused item (actions menu), the links of one type to one item of the items chosen in Search, and the link judged in Review (SW-CHECK-33).

- Which link shall be a question with its type and where it leads now, none chosen from the start and none asked where the item has only one, or where Review names it; for the chosen items each with how many of them have it.
- Where to shall name where the link leads now, and offer the items, also of the listed projects, that the model allows from every item that has the link, none chosen from the start, never the item the link leads to now nor the item itself; a name typed that is not offered shall say why.
- Before anything is written, what would change shall be shown in the core's words, with the review that a pointed link always needs, and how many of the chosen items have no such link. It shall be one `link` call with the hashes of all the items shown, so that a link changed, gone or added meanwhile refuses it, as does a change of the item pointed at; what would change is then shown anew with the reason.
- After it the status line shall say what was pointed where, and that it is to be reviewed.

```xml tyr
<tyr-field name="key">SW-TUI-66</tyr-field>
<tyr-link type="refines" target="19551f03-399d-4247-a5e6-be23e42b53fc"/>
</tyr-item>
```

```xml tyr
<tyr-item id="9d5a24b8-bf05-4fac-8227-4e0fe647b39f" type="sw-req" status="implemented">
```

### Plain words in the terminal UI

The terminal UI, with text rendered, shall show field names and the fixed values of enum and bool fields as the model's `display:` gives them: in the item pane, the Document perspective's margins and field lines, Search's headings and cells, the tree's status and the Model perspective's field lists, which name the written name beside one that reads otherwise and a value's label beside it. Diffs shall show them as written, being the change made to the file, as shall every view with the text as written (`v`).

```xml tyr
<tyr-field name="key">SW-TUI-47</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="b8b5d5c3-de6b-4d07-9cad-c3ec46f38880" type="sw-req" status="implemented">
```

### Choosing fields and values in plain words

With text rendered, the terminal UI's pickers shall show field names and the fixed values of enum and bool fields as the model's `display:` gives them, with the name or value as written faint beside one that reads otherwise where it fits whole: Space s (its field list, its value pickers and checklists, their titles), the create wizards' required fields, the tree's quick filter (`f`), Search's columns (`z c`) and the query builder's fields and values. Typing shall find an option by either text; what is written to the file, and the query a filter or the builder applies, shall keep the written value. With the text as written (`v`) the pickers shall show only the written text; the document pane's "not set:" list names fields as Space s does.

```xml tyr
<tyr-field name="key">SW-TUI-48</tyr-field>
<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>
</tyr-item>
```

```xml tyr
<tyr-item id="dff4a937-7aea-4ed0-a880-c7e5a8b87a33" type="sw-req" status="implemented">
```

### Make items of a document's text

`/` (Go to) shall list the documents that hold only references or lists, and the Markdown files without items yet that `doc --all` lists, as "no items yet", and open one in Document, where it stays open, also after a rescan, until an item is focused. In Document, `V` shall choose a block of a Markdown document's prose (the one after the selected item when it is in view, else the first in view): ↑ ↓ / k j the previous or next block alone, Shift+↑ ↓ / J K the range up to it within one text between items, g G the first or last, a click a block and Shift+click the range, Esc letting go; the chosen rows shall stand out and the footer say what is chosen and the keys. `c` or Enter shall ask, skipping a question with one answer: the item type (the nearest item's above first), how to split the text as SW-CREATE-10 offers (counting the items), a title for one item without a heading, each required choice (enum or bool) once for all with nothing chosen until the user chooses, the key once, required or not (the numbers of the text first where they can be the keys, else with the reason, SW-CREATE-26; the next free one, or `PREFIX-#` counting up for several; SW-CREATE-4), each other required field per item, each required link (nothing chosen, the target the document's nearest item of the same type has offered first and marked so), an error keeping the answers as SW-TUI-3 says, then a confirmation with a row for every chosen block (SW-CREATE-25), the items with their keys and marks; it shall make them in one `create` with `prose`, `line` and `expected`, a link chosen for several items to be reviewed (SW-EDIT-6), focus the first and say what it made. `space b` shall turn the focused item back into text (`delete` with `keep_text`), refused with the reason for an item another links to, one in a source file or another project.

```xml tyr
<tyr-field name="key">SW-TUI-49</tyr-field>
<tyr-link type="refines" target="4f1d8fb8-dcda-4450-aa4b-1702baf51d16"/>
<tyr-link type="refines" target="3d28c959-d035-4f38-bca1-cc1893d9ed6b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="ae14707d-291a-4299-90d3-6377edb140f1" type="sw-req" status="implemented">
```

### How far the project is, in Browse

The tree in Browse shall start with a row for this project in every layout but current, named by the model and with its number of items: with external projects the row there is (SW-TUI-8), without them one above the items, which a filter leaves out, as does a tree without items. The terminal UI shall start on an item, also without one named; `g` and `P` shall select the row. While it is selected, a page beside the tree shall show the lines of SW-CHECK-37 for the project as read last, counted once for each state of the project and for the paths given to `tyr tui`, with the run whose files are named (SW-EVT-20): when it was judged, and first why it may be out of date. Enter on the row shall go to the page's numbers, ↑ ↓ choose one, Enter open the list of what it counts, which shall hold as many: Search with its query (within the paths), Check's problems, coverage or results, or Review with all links; Check takes the options it was started with again when it is left; Esc shall come back from there to the page, and from the page to the tree. A click shall do the same. A row shall be broken only between two parts, on a narrow page with the line's name above it. What acts on an item (`e` `a` `c` `n` `p` `d` `u` `y` `.`, the actions menu, find) shall do nothing on a project's row but say what to choose first; in a project without items `c` and `n` make the first one. The row of another project shall show its number of items, or why it is not available, and the command for its own page.

```xml tyr
<tyr-field name="key">SW-TUI-64</tyr-field>
<tyr-link type="refines" target="2a564361-2767-49ec-ad96-3b76362ddd1b"/>
</tyr-item>
```

```xml tyr
<tyr-item id="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f00" type="sw-req" status="implemented">
```

### An item like the focused one

`N` in the actions menu shall make an item like the focused one, with what SW-CREATE-17 takes of it, right after it, in a source file at the place asked for first (SW-CREATE-15). It shall ask for the title, for the key and other fields the type requires, and for a required link, each only where the item has none to take, and then show what is written before it is: the new item's key, title and place, the values and links taken, marked as that item's, a link that is reviewed as one to review, what is not taken and why, that its text is the template's, and how many items link to that item and that none will link to the new one. `e` there shall open the editor on that item's text and keep what is saved for the same write; the page shall say when it still has that item's words. Backspace shall go back a question. Enter shall write item and text in one, without a review of a link taken; when the item changed on disk meanwhile nothing shall be written, and the page shall be shown anew with the reason, the answers and the text. The status line shall say which links to review and that nothing links to the new item yet. A text saved that is not in an item, since the editor failed, the user left with Escape or the item it is like is gone, shall stay in its file, which is named.

```xml tyr
<tyr-field name="key">SW-TUI-67</tyr-field>
<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>
</tyr-item>
```

```xml tyr
<tyr-item id="91d4e71c-a62d-468f-b613-86aa58052630" type="sw-req" status="implemented">
```

### Split the focused item in two

`space` `S`, in the menu of actions below the item like this one, shall split the focused item in the form of SW-CREATE-20, asking in this order: what goes to the new one, its title, its key and what its type requires and it doesn't take, which part each link is about, and last a page with both texts, what is taken and not, how the links are dealt out and how many will need a review. It shall be off for an item that is obsolete or has no text, saying so.

- A piece and a link shall be a row with its answer in words (`stays`, `NEW`, `both`, and `?` for a link not answered): `s`, `n` and `b` give one, space goes round them. The item's own links (SW-CREATE-24) shall come first, as `LINKTYPE → ITEM`, those upstream with `both` until a key says otherwise where a review asks later; at 80 columns the file of such a link shall give way to its type and target. The selected piece shall be shown whole, the selected link with its item's text and code, and both texts with every answer; beside the list from 110 columns, else below it.
- `e` and `E` shall open the user's editor on the new text and on what the item keeps, in the first question and on the last page.
- `o`, in the first question, shall go between one new item and one for each piece (SW-CREATE-22). A title shall then be asked for each, `e` on such a piece shall open the editor on the text of its item, and a link shall have a box for the item and for each new one by its number: the arrows and space, the number and `a` for all shall tick it.
- Shift+Tab shall go back a question with every answer kept, and so shall Backspace where nothing is typed. Escape shall say that the next one drops what was answered; any other key goes on. A text written in the editor shall stay in its file, which is named.
- Nothing shall be written before the last page was shown. A refused write, and a change on disk that is read while the form is open, shall leave the answers and texts, name what changed and have it read first.
- The status line shall say after it, in the core's words, what became of the text and the links and how many wait in Review; the new item shall be in focus.
- `space` `U`, on either of the items, shall undo the split; the status line shall name it after a split. While SW-CREATE-21 refuses it and an item the split made is there, its row in the menu shall be greyed with the reason, whole at 80 columns, as every row that cannot be used; else the menu shall not have it. The item that was split shall then be in focus.

```xml tyr
<tyr-field name="key">SW-TUI-68</tyr-field>
<tyr-link type="refines" target="5537e432-a9ec-4d20-9f5c-101cb1e53266"/>
</tyr-item>
```

```xml tyr
<tyr-item id="cbaa4231-c517-4365-84c4-499cccd8a92a" type="sw-req" status="implemented">
```

### When links were reviewed

In a model with a reviewed link type, the action `space` `W` shall list the focused item's links and those to it whose review stands, those other projects write to it included, each with the day and the commit that recorded it (`recorded 2026-12-20 in 9aef1fec, one of 30 links`), or why that is not known, and what of the item the link is written in changed since (SW-CLI-29); the heading shall count the links of such items (`186 reviewed links, 94 of items changed since`), of the links named where not all are. Where none stands, the action shall say so. In Review with no link waiting, `Enter` shall list those of the project. `Enter` on a row shall go to the item at its other end, in the list of the project to the item the link is written in.

The list shall say that the commit does not tell who judged, name nobody, and name at most 200 links, with the count of the others and the command that lists them. The history shall be read only when asked, after the status line says so.

```xml tyr
<tyr-field name="key">SW-TUI-81</tyr-field>
<tyr-link type="refines" target="08570bb3-5254-4e0c-87c4-9f7e79aaa403"/>
</tyr-item>
```

```xml tyr
<tyr-item id="69f2ad4c-6d08-4e66-a348-fcf98356d29f" type="sw-req" status="implemented">
```

### Items not back with the folder

When a project whose folder went (SW-ARCH-13) is back without some of its items, or with some changed, the TUI's status line shall say how many of each and name the first five, by the rules of SW-SRV-10, and again as more of them come. It saves no file.

```xml tyr
<tyr-field name="key">SW-TUI-85</tyr-field>
<tyr-link type="refines" target="98752fb9-17eb-42cb-908c-897b84769f30"/>
</tyr-item>
```
