# Review and history

How tyr keeps trace links honest when what they point to changes, what it reads from
version control (impact, log and diff), and how a report kept as evidence names its source.

## Reviewed links

Safety standards want a trace link reviewed again when the item it points to changes. This
is opt-in per link type: `review: true` turns it on, and without it nothing is checked,
shown or written. A link of a reviewed type records its target as reviewed, with a
fingerprint of the target's text and fields:

```xml
<tyr-link type="refines" target="7712bd70-…" reviewed="v2:sha256:ddcaac33df16733a"/>
```

### What the fingerprint covers

The fingerprint covers what a reader sees: the item's type, its text and its fields, except
those with `suspect: false` (a status, say), so approving an item doesn't flag everything below
it. Moving the item, other comment marks or another indentation of the whole item don't change
it. A new key, a renamed value, another heading level or other line breaks do: tyr can't know what
they mean to you. When many links are suspect only for the same such change, `tyr review --list`
puts them in [one group](#many-links-at-once). Read the change once and confirm the group.
Of an image it covers the address and the description, not the picture: another drawing under the
same name makes no link suspect.

The fingerprint starts with the version of its calculation (`v2:`): one written by an
earlier tyr (`sha256:…` alone, which did not count the item type) is still compared as it
was made. If it still matches, the link stays reviewed and `tyr check` warns
`old-fingerprint`; `tyr check --fix` writes it in the current form. If it no longer matches,
the link is suspect as any other.

### What check, show and trace say

`tyr check` warns about a link whose target changed since (`suspect-link`) and one without a
fingerprint (`unreviewed-link`); `--strict` makes CI fail on them. `tyr show`, `tyr trace`
and the terminal UI mark such links `(suspect)` and `(unreviewed)`.

A link the model does not allow, or one to an obsolete item, gets neither: `check` reports
it on its own, and `tyr review` leaves it out (`not reviewed:`), since it is to go to another
item, or if none is meant to be removed.

### Reviewing

First look at what changed: `tyr review --list --to TARGET` lists the links to one changed
item, and names the `tyr diff` that shows the change. After reading both items,
`tyr review ITEM --to TARGET` confirms one link, and `tyr review ITEM` all of ITEM's (in the UIs
`R` in Review, one link at a time), by writing the current fingerprint on them. It confirms the
links written in ITEM: after a change of R-1, `tyr review R-1` says
``nothing to review in R-1's own links; 2 links to it are suspect
(`tyr review --list --to R-1`)`` (`to_these` in JSON), since those are judged in the items they
are written in. `tyr review` alone lists what needs review: with
version control, each suspect link with the commit it was reviewed against, and the
`tyr diff TARGET --base COMMIT` that shows what changed since (in JSON, `history` says
whether the target's history can be read at all). It finds that version also when a value, a
field or an item type was renamed in the model since: each version is read by the model of
its time. When it finds none, it names no commit, and both UIs say why that can be: the
target was reviewed before it was committed, the history was rewritten, or the model of that
time is not found.

A review counts for the wording that was read. When someone changes the target, or the text or a
field of the link's own item, while you look at them, both UIs mark nothing, say `K-1 changed
while you read it: look again, then R` with the one that changed, and show the new text. They
do so once after each such change, also when the new text is already on the screen; what you
changed there yourself asks nothing. A script or an assistant is refused likewise with
`--expected` (MCP `expected`), the `hash` that `tyr show TARGET` gave:

```sh
tyr review SW-BRK-1 --to SYS-BRK-1 --expected 9f2c41d07be3a856
```

Without it, `tyr review` confirms the target as it is when the command runs. For each suspect link
of an item you name it then says what that was, so that a change you had not read is still seen:

```
$ tyr review SW-BRK-1 --to SYS-BRK-1
reviewed: SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency
  refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (was suspect: text) what changed: `tyr diff SYS-BRK-1 --base 9b0d7e2a`
reviewed 1 link
```

If the link doesn't hold, take the review off again by undoing the change of the file (`git diff`
shows the one attribute).

Review in the [terminal UI](terminal-ui.md#review) and the [web UI](web-ui.md#review) (`5`) goes
through them one link at a time: the item, for a test with its code, over that diff, the rest of the target and
the other links to it. `x` there offers what to do when a link does not hold; one left as it is
stays suspect, which is all that is recorded of a no.

`tyr link` of one item to one other and `tyr create` write the fingerprint, except to an obsolete
item. Links from several items, from those of `-q`, or to several targets wait for a review, since
nobody has read each pair (`tyr link --unreviewed` does not: for a link brought in from another tool where it needed a
review, which then shows as unreviewed). A link pointed at another item with
`tyr link … --instead-of OLD` never gets one, whatever the old link had: nobody has compared the
item with its new target yet, so it waits here as unreviewed.

In the terminal UI and the browser time passes while you choose. If the target changes on disk
between your choice and the write, the link is written, but to be reviewed: `linked refines
SYS-BRK-1, to be reviewed: it changed since you chose it`. Review then shows the text it has now.

`check --fix` never reviews a link for you: a fingerprint says that someone looked. It writes one
again only on a link whose review was current before: when it made [keys in the target's text
references](items.md#references-in-text), and to bring an older form up to date.

### Many links at once

One mechanical change can make many links suspect: a value renamed in the model, new keys, a
chapter moved a level down. With version control, `tyr review --list` puts the links whose
targets have only the same small change in a group, above those to judge one by one:

```
Only a small change, the same in each: read it once, confirm them together
  priority: high → essential  3 links to 2 items
    SYS-4, SYS-9
    `tyr review --group 5b1e09c2a7d4f310`

To judge one by one
SW-7 70124397 sw_req  Closes the valve
  refines → SYS-12 1c2d3e4f sys_req  Valve (suspect: grade, text) reviewed against 8f1a2b3c
4 links to review (4 suspect): 3 in 1 group, 1 one by one
```

Read the change, look through the items, and if it means nothing new for any of them, run the
command: it marks these links and no other. If anything in the group changed since it was
listed, nothing is marked (exit status 2): list again.

A small change is one of these, or several of them:

| Shown as | What changed |
|---|---|
| `priority: high → essential` | a value renamed in the model: the old one is gone from it, the new one wasn't in it before |
| `field note → remark`, `type need → demand` | a field or an item type renamed in the same way, the value as it was |
| `key` | the key (each item is listed as `OLD → NEW`), unless the old key now names another item |
| `heading level ### → ####` | every heading moved by the same number of levels, the words as they were |
| `only line breaks` | other line breaks in paragraphs, or another indentation of their first line |

Everything else is judged one by one: a changed word or number, a value set to one that the
model already had (`should` to `must`, also when many items got it), a value added or removed, a
list, table, quote or code laid out otherwise, and any of these beside a small change. So is a link
whose reviewed version isn't found, a value renamed in steps, where the model had both names in
some commit, one value split in two or two renamed at once, and any renamed value in a shallow
clone, whose history doesn't show what the model had.

In a long list, `--query` narrows it to the items you work on, and `--limit 20` shows 20 of the
links to judge one by one; groups are always shown whole. A narrowed list has groups of its own,
each with the command that confirms it. In Review, in the
[terminal UI](terminal-ui.md#groups-in-review) and the
[web UI](web-ui.md#many-links-after-one-small-change), a group is one row, and `R` marks it after
asking.

Groups hold the links written in this project; the items they point to can be in others (shown
as `PROJECT:KEY`). Links that other projects write to your items are confirmed there (next section).

### What a review doesn't notice

A review stands until the *target* changes. tyr asks for no new one when the item the link is
written in is reworded, or when somebody changes the link's type in the file, say from
`verifies_part` to `verifies`: most such edits change nothing for the link, and a review asked for each time is
soon confirmed unread. `tyr check` says nothing of them. They are told where you ask:

- `tyr review --list --all`, **Reviewed links** in both UIs and a report's list of reviews name what
  changed in the item since [the commit that recorded the review](#when-a-link-was-reviewed), by what
  counts in a review: its type, its text and its fields, not those with `suspect: false`, nor an
  added link.
- [The report of a change](#a-change) counts the reviews that stand though their item changed since
  the base, and says of a link with another type than at the base that its review was of the old one.

When the link may not hold any more, [take its review back](#taking-a-review-back), and it waits for
a review again. Commit that before you review it: the target is as it was, so
`tyr review` would write the very line that was there, and the list would still name the old commit.
A report from a base before both still names the link, since its review is the same in both versions.

A type or a field that only got another name in the model is not told, nor is a reference written
another way. A value renamed is, in every item that has it.

### Taking a review back

`tyr review ITEM --to TARGET --undo` takes back a review made too soon, and the link waits again:

```
$ tyr review SW-BRK-1 --to SYS-BRK-1 --undo
taken back: SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency
  refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect)
took back 1 review: the link waits for review again
```

The link gets the mark it had before, so Review shows again what changed since then: the mark in the
last commit, or where that has the review too, the one before the commit that recorded it. Where that
is not known (no version control, a history squashed or cut off), the link has no mark and is
unreviewed. It never counts as reviewed afterwards: a mark that holds for the target's text of now is
taken out. Without `--to` and `--link` all of ITEM's reviews are taken back.

### When a decided item changes

Somebody agreed to a requirement, and later its text is another one. Where the model says [which
values mean done](model.md#which-values-mean-done), each write that leaves it so says it, in one line:

```
$ tyr set R-4 --replace "2 s" --with "4 s"
changed: R-4 1c2d3e4f req  The pump stops within 4 s.
  text changed
    - The pump stops within 2 s.
    + The pump stops within 4 s.
  R-4 stays agreed, now with another text (`tyr set R-4 status=in_review` sets it back)
```

It is no warning, and nothing is set back: a typo needs no new agreement. It is said of the type, the
text and the fields that count in a review, and of a link that is gone (`now without its link refines
R-3`), by `tyr set`, `unlink`, `link --instead-of`, `ref` and a split, and by both UIs, also after
your own editor (`tyr edit`, `e` in the terminal UI). Not of a document, a link added, a move, an obsolete item, or a status set in
the same call. The command names the value that the model lists before the first decided one; where
that one is a refusal such as `rejected`, there is none.

Lists and the first pages say nothing of it: the files don't tell for which text a value was given.
Ask with the version at which it was agreed, `tyr report --base m2 --section verdict,changed`:

```
**Decided at m2:** req 20 agreed; of these 12 the same, 7 changed and still agreed, 1 obsolete · 4 newly agreed
```

A table below names each that is not the same, with what changed, those still agreed first.

### When a link was reviewed

An auditor asks when a link was reviewed. With version control, `--all` lists the reviewed links
too, each with the commit that recorded its review as it stands:

```
$ tyr review SW-7 --list --all
SW-7 70124397 sw_req  Closes the valve
  refines → SYS-12 1c2d3e4f sys_req  Valve (reviewed) recorded in commit 9aef1fec of 2026-12-20, one of 30 links
nothing to review; 1 reviewed
```

That is the commit in which the item first has this review: not one that later renamed the file,
moved the item, wrote the line otherwise or merged it, and the newest one where a review was
removed and recorded again. Read it for what it is:

- Who judged the link, and when before that commit, isn't recorded, so nobody is named. `tyr log`
  names the author of each commit.
- `one of 30 links` says how many reviews the commit recorded at once.
- `with the item` means that the commit also added the item: its review may have been copied with
  it, or imported.
- `committed 2026-12-22` follows when the commit was rebased or amended on a later day.
- `SW-7 changed since (text, rationale)` says that the item the link is written in is not any more
  as that commit left it ([what a review doesn't notice](#what-a-review-doesnt-notice)).

Where tyr doesn't know, it names no commit and says why, such as `when is not known: it is not in
the last commit yet`. It doesn't look past a rename of the project's own folder in its repository. In a shallow clone it gives the commit where the history begins as the latest
the review can be of.

`tyr review --list --all` lists them all, reading the history once however many there are; ITEM,
`--to`, `--link` and `--query` narrow it. `tyr review SW-7 --list --all` lists the links written in
SW-7, `tyr review --list --all --to SW-7` those to it. In JSON they are in `current`, each with
`reviewed_in`, whose `changed_since` names what of the item changed.
Review in both UIs shows it beside the other links to the target, and a
[report with a run](#evidence-reports) beside each test.

### Links from another project

A link an external project writes to an item here is reviewed there; the list ends with a
line per such project, ``1 link from ID waits for review there
(`tyr --project ID review --list`)`` (`elsewhere` in JSON), also in a project that reviews
no link type of its own. In such a project nothing else can wait for review: the list says
so and how to turn review on (`note` in JSON), and `--strict` passes, while marking links
reviewed, and `--link`, are refused.

### Turning it on

It is opt-in per link type:

1. add `review: true` to the link types to review (and `suspect: false` to fields that
   should not count); `tyr check` now lists every such link as unreviewed;
2. run `tyr review .` once, which confirms them all unread, and commit. This fits only here,
   when review is turned on; later, read before you confirm. An assistant can't do this for you:
   over MCP a whole path is [refused](mcp-server.md).

Turning it off settles nothing: `tyr model --replace` says how many links were waiting for a review
that nothing asks for any more, and `tyr report --base` lists them so, not as closed.

## Version control

tyr reads and writes plain files and works without version control. Set `vcs: git` in the
model (`tyr init` does when it finds a git repository) for the history commands (here in a
checkout of tyr, which keeps its own requirements in `reqs/`):

```sh
tyr impact                   # what my uncommitted changes touch, and what depends on it
tyr impact --base main       # the same for the whole branch, e.g. in a merge request
tyr impact --base main reqs/ # only changes under reqs/
tyr log SW-FMT-1             # when SW-FMT-1 changed
tyr log reqs/sw -n 5         # the last 5 commits that changed items under reqs/sw
tyr log --since "1 week ago" # what changed in the last week
tyr log SW-FMT-1 -p          # the same history with what each commit changed in it
tyr log SW-FMT-1 --field status  # only the commits that changed its status
tyr log --depth all          # look through the whole history, however long
tyr diff SW-FMT-1            # what my uncommitted changes did to SW-FMT-1
tyr diff SW-FMT-1 -c 1a2b3c4 # what that commit changed in it
tyr diff --base v1.0         # every item changed since v1.0, part by part
tyr diff reqs/ --base v1.0 --only text --style words
tyr diff --base v1.0 -q 'type == "sw-req"' # what changed for these, and what came in or went out
tyr diff SW-FMT-1 --tui      # the same in the terminal UI's Log perspective
tyr log reqs/sw --tui        # browse the commits under reqs/sw and what each changed
```

An item is modified when a changed line is inside it or it moved to another file; one whose
lines differ only in the review fingerprints `tyr review` wrote is listed as `reviewed` and
affects nothing. Where a link no longer has the review it had, the item is `modified`, with
`review removed`, and `tyr diff` shows the link as `~ verifies → SW-1 (review removed)`: that
link waits for a review again. [Splitting](items.md#splitting-a-requirement) an item does that to its
own links. An item made obsolete is `now obsolete`, one that no longer is `in force again`: these come
first, and `tyr log`, `diff`, the reports and both UIs say the same. Then items with another text, each modified one with what
changed in it (`text`, `fields`, `links`, `review removed`, `file`); one of which `only fields that need no review` or `only the
way it is written` changed affects nothing either. Affected items are everything downstream of
the changed ones (the direction `tyr trace` shows), plus items that link to a removed one. Where
links are reviewed, each says whether it still needs work:

```
Affected downstream (links away)
  1  T-1 70124397 test  Stops in time  verifies R-1 (reviewed since)
  1  T-2 cefe738f test  Stops on ice  verifies R-1 (suspect)
  1 more changed itself: listed above
```

`(suspect)` or `(unreviewed)`: the link still waits for a review; `(reviewed since)`: it was
reviewed after the change. A row without a mark waits for nothing: its link needs no review, or
fits although nobody reviewed it, as after a change that was undone. Of several ways a change
reaches an item, the row names a link that still waits, also one further away than the distance
says. An item downstream that changed itself is counted, not listed again:
its row under the changed items says `(suspect)` while its own link waits. Under "Refer to a
change" stand the items, and the lines of a document's text, that name a modified item with a
[reference](items.md#references-in-text) and are not listed above: read whether what they say
still fits. No link leads there, so nothing waits for a review; lists and tables, which only
show an item, are left out.

With `--head REV` the links, the model and the marks are those of that version: the answer is the
one that a clean checkout of REV gives, next month too. A review made after REV doesn't count. What of
the change still waits today is what the same command without `--head` says, and
`tyr review --list` lists every link that waits. Another project in the same repository is read
from REV too, in the folder that the model there names, also when that was deleted or renamed since. Of
one whose version at REV is not known, a note says that it is taken as it is now, and of one that REV
itself has not in that folder, or that is outside the repository and gone, that it is not available.

tyr runs the `git` program found
on `PATH` (`git.exe` on Windows) and never commits. Other version control systems can be
added behind the same interface (see `docs/architecture.md`).

**What git was told not to look at** tyr looks at itself, in the files it reads: a file marked
`assume-unchanged` or `skip-worktree`, a text marked as binary (`*.md -diff`), items in a file that
only your own ignore rules hide (`.git/info/exclude`). Items whose directory got a model or an
ignore file that takes them out of the project are listed as removed. In a **sparse checkout** a
file that is left out is not taken for deleted: `diff`, `impact` and the reports on a change
say in one line how many of them differ from the base, and `--head HEAD` compares the last commit
with all its files. `check` and `coverage` count only what is there. What tyr cannot
tell is a file written with another text of the same size, its time put back, on Windows
or within the same second: git keeps nothing that shows it.

A document whose [own fields](model.md#documents) changed, such as `status: draft` to
`approved`, is listed too, by its path, in `tyr log`, `diff`, `impact` and the reports on a change:

```
uncommitted changes
  modified  requirements/brake.md  tyr-doc  Brakes  requirements/brake.md:3  domain: WIP → BRK, status: draft → approved (changes key of 12 items)
```

- `(changes key of 12 items)`: these items have a [derived field](model.md#derived-fields)
  that reads a field that changed. The items are not listed for it; `tyr diff` prints the
  command that lists them. A derived field that reads the document's `name`, `key`, `dir` or
  `title` is not named, as these are no fields of its tag.
- The change affects nothing downstream and makes no link suspect.
- A renamed or moved document says `moved from`: tyr knows it by the `id` in its tag, else by more
  than half of its items, or its text when it has none. Otherwise the old one is listed as
  removed and the new one as added.
- A document without fields is never listed, nor one whose tag got only another `id` or
  `tyr-layout`.

Which files with items or events changed beside the items they say too ([below](#what-no-item-holds)).

Before a change, `tyr trace ITEM --down` shows what one of that item would reach; `tyr impact`
says so when nothing changed.

`tyr log ITEM` finds the item by its id in every version, so it lists each commit that changed
the item and none that only moved the text around it, and goes on in the file the item came
from after `tyr move`, a renamed file or a document split in two. An item moved in two commits,
copied in one and deleted in the other, begins at the second; `tyr log --depth all` of the
project shows what came before.

It also names an item that is gone:

```console
$ tyr log S-3
S-3 is not here any more: removed by 5c1f20ab Drop the horn
S-3 6d0e9b1c req  Horn  reqs.md:14
  5c1f20ab  2026-12-29  Drop the horn  Ann
  ae703312  2026-12-28  Add the horn  Ann
```

The first line says which commit removed it, which merge did not keep it, that it is removed and not
committed yet, or which key it has now. If two items had the key in turn, it is the one that had it
last; the log of the other one is found by its id. If another item had the same id (a copied item,
which `tyr check` reports as `duplicate-id`), the line ends with `its id is also that of S-1, another
item`, and the log lists the commits of S-3 alone. `tyr diff`, `tyr impact`, the project's log and the
report of a change also tell each of the two as itself, by its key, else by its file; a test that links
to the id is affected by a change of either, since nobody can tell which one it meant. tyr searches the history for the key for at most
2 s, and says so when it stopped before the beginning. A clone that lacks old files
(`git clone --filter`) is not searched, which it says too.

git starts programs that a repository's own settings name. A clone brings no settings, except
where a folder among its files is itself laid out as a repository (`HEAD`, `objects` and
`refs`, without a `.git` folder): with git 2.38 or later, tyr reads no history there, starts
nothing and says so. A folder you received with its own `.git` (an unpacked archive, a shared
drive) is trusted, as git trusts it: its settings can start a program when tyr reads the
history, so read its `.git/config` first, or clone it (`git clone FOLDER NEW`) and work there.

### What no item holds

A table between two requirements, the code of a test or a run's results change without any item
changing. `tyr impact` and `tyr diff` (also with `-c`) say in how many files with items or events that
happened and name the first three, also where no item changed:

```
No item changed from v1 to v2.
Outside of items, 2 files with items or events changed: reqs/limits.md, tests/test_light.py
```

- **tyr doesn't mention changes in files without items and events, such as code.** No line doesn't
  mean that nothing else changed: `git diff` shows those files (`git diff --stat v1 v2` lists them),
  and `git status` the new ones.
- A file counts when it holds an item (`<tyr-item>`) or an [event](events.md) (`<tyr-event>`,
  `<tyr-event-source>`, also escaped as in JUnit XML) in at least one of the two versions. So a new
  one that git does not know yet counts, one removed, one that lost its last item (a renamed one by
  both names), and one that only became executable; also where tyr doesn't scan it, such as a log. A
  tag shown in backticks, a code fence or a string is no item; the tag of an event counts wherever it
  stands, as `tyr events` reads it. A file that git ignores counts only when tyr reads items in it.
- What the items' rows say already doesn't count, nor do blank lines and line ends in a file tyr
  reads. The model holds no items and isn't counted: `tyr impact` says in a line of its own that
  it changed, and `tyr diff` and `tyr report` list how.
- A file that can't be read, such as a folder that is a git repository of its own (a submodule),
  counts: tyr can't tell that it holds none.
- Files in a folder with a tyr model of its own are counted as another project's by the same rule,
  not named. Files in a folder beside the project are not looked at, though they may be in the same git
  repository, nor does `tyr log` count the commits that change only such files.
- An open terminal or web UI may not notice a change of a file tyr doesn't read: press `r` there, or
  load the page again.
- With paths only the files under them count. A diff of one item, with a query, or with `--only` or
  `--field`, doesn't say it.
- `impact` also names the tests whose code changed though their item did not, where the model says
  [`test_function`](model.md): `The code below 1 test changed, its item did not: T-1`.

### After a merge

A merge that stopped on a conflict leaves the lines `<<<<<<<`, `=======` and `>>>>>>>` in the
file, and `|||||||` with the old text after it when git's `merge.conflictStyle` is `diff3` or
`zdiff3`. `tyr check` reports each such conflict as an error (`conflict-marker`) and says how
to resolve it by what its two sides hold. Until then tyr refuses to write to the file, so
resolve it in your editor, before any other change to the file. For a table tyr generates,
`tyr check --fix` does it: the table is written anew, and what else there is to fix in that file
by a second run. This needs no version control. To show a conflict in a document, put it in a
code fence or indent it.

A conflict that git left in a code block, or in a string of a source file, looks like such an
example. With `vcs: git` in the model `tyr check` tells the two apart by what the branches have: one
that neither has is an error while the file is unmerged (in a rebase until `git add`) or the merge
waits for its commit. Afterwards, as long as the merge is the last commit, a line beside the report
names it and the exit status stays; not in a file that one branch renamed. An example of your own that you add to a file during a merge is
taken for one until you commit. Without `vcs: git` a conflict in code is not found.

While a conflict is open, `check` reports the links it may break and names the file to resolve
in place of a command: an item inside a conflict is not read, so a link to it looks like one to
nothing, and is right again once the conflict is resolved. `tyr review` confirms no link to an
item in such a file (`tyr review .` lists it under `not reviewed:`), and a link you add to one
is written unreviewed, since what stands there is both sides at once.

**What the merge did not keep.** A side taken whole drops what the other branch wrote, and a
merge without a conflict can leave an item obsolete that the other branch had just changed. The
project is sound then, and every check passes. So `tyr check` (with `vcs: git`) compares each
item, by its id, on both branches, in the merge and where the branches went apart, and names
beside its report what is gone, before you commit the merge and as long as it is the last
commit. Check in both UIs and `tyr_check` say the same:

```text
warning: the last commit, merge 3fd898e4, does not keep what a branch changed: S-1, S-2, S-3; `tyr diff --commit 3fd898e4` shows it
warning: S-1 is obsolete by the last commit, merge e62a913d, and the other branch changed it; bring it back (`tyr obsolete S-1 --undo`) or leave it so on purpose
```

**What the merge joined.** One branch agrees to an item, the other rewords it: git joins the two
without a conflict, and the item is agreed with a text that nobody agreed to. Where the model says
[which values mean done](model.md#which-values-mean-done), tyr names an item that is decided with
another content (its type, its text or a field that counts in a review) than on any branch that has
it decided:

```text
warning: S-1 is agreed by the last commit, merge 3fd898e4, with a text that no branch had agreed: read it, then leave it so or set it back (`tyr set S-1 status=in_review`)
warning: the last commit, merge 3fd898e4, keeps reviews of items that another branch changed: S-1 → S-2, S-1 → S-3; read them again (`tyr diff --commit 3fd898e4` shows it)
```

The second line is of links: one branch reviewed them, the other changed the item they are written
in. Only reviews made since the branches went apart are named, and not one that is suspect anyway.

If all is right, leave it: the lines go with the next commit. An item is no longer named either once
the files have another status, text or review.

All this is a hint and fails no check, with `--strict` either, since a merge may be meant so
(`git merge -s ours`). Bring back what you miss with `tyr set`, `tyr link` or `tyr obsolete
--undo`: it is no longer named then, committed or not. `tyr diff --commit MERGE` lists it for any
merge, whenever it was made: by branch, with the parts that are gone and the command that shows
them.

```text
Not kept by this merge (what 762a5ce2 brought):
  changed  S-1 11111111 req  Flaps (text, limit)  `tyr diff --base 762a5ce2 --head 3fd898e4 S-1`
  added    S-3 33333333 req  Horn
Decided on a branch, with another content here:
  status agreed  S-2 22222222 req  Fan (text)  `tyr diff --base 762a5ce2 --head 3fd898e4 S-2`
Reviewed on a branch, with another content here:
  review of refines S-3  S-2 22222222 req  Fan (text)  `tyr diff --base 762a5ce2 --head 3fd898e4 S-2`
```

What it does not say:

- **A squash, a rebase, a cherry-pick, a fast-forward**: nothing in the repository tells that
  something was joined, so nothing lost there is seen, nor an agreement or a review that now stands beside
  another text. A project that only rebases never sees
  these lines. Compare with the other branch before you delete it
  (`tyr diff --base OTHER-BRANCH`), or read `tyr report --base` in the merge request.
- **Where both branches changed the same part** (a field, a link, the text) and the merge has one
  of the two, somebody chose. Nothing is said of it, nor of a value written anew in the merge, an
  agreement too: it was given to what stands there.
- **A clone without the commits joined** (`--depth`): `check` is silent, and `diff --commit` says
  that it is not known.
- **A merge below the last commit**: `check` looks at the last one. `tyr diff --commit` and
  `tyr log ITEM` tell of any.
- **The model, a document's own fields and text outside items** are not compared, nor items in
  files that only the model of the branch not kept reads.

When nothing is gone, `check` names two comparisons before you commit the merge, for what only
you can see:

```sh
tyr diff --base HEAD         # what the merge changes in this branch
tyr diff --base MERGE_HEAD   # what it changes in the other one
```

A line in a pipeline that fails when a merge dropped something, or joined an agreement or a review with
another text (it needs the whole history,
`fetch-depth: 0` or `GIT_DEPTH: 0`):

```sh
tyr diff --commit HEAD --format json | jq -e '.not_kept == null'
```

To fail only on what is gone, ask for
`jq -e '.not_kept | (.sides // .dropped // .retired // .unknown) == null'`.

It looks at the last commit alone. A merge further down, such as one that brought `main` into a
branch before the branch was merged, is seen by asking for each merge since the last run
(`$BEFORE`):

```sh
for m in $(git rev-list --merges "$BEFORE..HEAD"); do
  tyr diff --commit "$m" --format json | jq -e '.not_kept == null' || exit 1
done
```

**Two new items at one place.** Both branches added an item after the same one. Git keeps the
lines that both items have, such as the closing `</tyr-item>`, only once, below the conflict,
so deleting the marker lines alone would make one item of the two:

```text
<<<<<<< HEAD
<tyr-item id="96d2105f-…" type="sw_req" key="SW-7">
The lamp shall light.
=======
<tyr-item id="8ec3dad9-…" type="sw_req" key="SW-7">
The horn shall sound.
>>>>>>> horn
<tyr-link type="refines" target="…"/>
</tyr-item>
```

1. Copy the lines that `check` names, here the link and the closing tag, to the end of the
   first side, above the `=======` (above the `|||||||`, where there is one).
2. Delete the marker lines, and the old text after a `|||||||`.
3. Both may have taken the same new key. `check` then says which is free
   (`duplicate-unique-value`); `tyr set 8ec3dad9 -f key=SW-#` takes the next one by itself.
   Change the one that nobody has cited yet.

**A conflict in an item's text.** `check` names the item that both sides are now read as. When a
branch replaced or moved the item that the other one changed, git may have taken the new tag
without a conflict, and the change would become part of the wrong item, without a word from
`check`. Put it into the item it was written for, or leave it out if that one is gone.

**A conflict inside a tag.** Where the attributes of a tag stand on lines of their own, git parts
the tag in the middle, and each side may end it with its own `>`. Both sides joined as they
stand would end the tag after the first, and the attributes below would be text. `check` names
the tag: keep the attributes of both, each once, with one `>` after the last. Where it is too
late, `text-in-tag-block` shows what stands behind the `>` in a tag block.

```text
<tyr-item id="96d2105f-…" type="sw_req"
  key="SW-7"
<<<<<<< HEAD
  since="1.1">
=======
  owner="Ann">
>>>>>>> horn
```

**A conflict in the model** stops every command, since a model with both sides in it can't be
read. The message names the file and the lines of the conflict. Keep one side, or what both
changed, and run `tyr check` again: it names the conflicts in the other files only then. The
same goes for `tyr-index.yaml` and for the model of a project that yours takes definitions
from. For a conflict in the list of [known gaps](model.md#a-rule-that-starts-softly) `check` says whether the
lines of both sides give what both accept, or which line is of both and needs a copy.

**A requirement split on one branch and corrected on the other.** One branch moved a part of the
text to a new item, the other corrected a word in that part. Git stops on a conflict in the old
item, and the new one has the part as it was before the correction. tyr doesn't know which item
came from which. When the new item stands right below the old one, both are in the conflict:
the corrected line takes the place of the old one in the new item, and the old item stays
without it. When it stands elsewhere, one side of the conflict is short and git says nothing of
the new item, so look yourself:

1. Find where the part went: `tyr diff --base HEAD` when the other branch made the split,
   `tyr diff --base MERGE_HEAD` when yours did. It lists the old item with a shorter text, and
   beside it the new items; the part stands in one of them, which says `its text stood in OLD` when
   whole sentences went there unchanged.
2. In the conflict keep the short side, and what the other side changed in the part that stayed.
3. Write the correction into the new item, with `tyr set NEW --text "…"` or in your editor.
4. Links to the old item may be about the part that went. `tyr show OLD` lists them; point one at
   the new item with `tyr link ITEM NEW --instead-of OLD`.

**A chapter moved on one branch, its items changed on the other.** The conflict holds the
chapter at its old place, and the new place has the items as they were. Take the file from the
side with the move, then bring back what the other side changed:

1. `git checkout --theirs reqs/brakes.md` when the other branch moved the chapter,
   `git checkout --ours reqs/brakes.md` when yours did. This takes the whole file from that
   side, also the parts that had no conflict; the next step shows those too.
2. `tyr diff --base HEAD reqs/brakes.md` after `--theirs`, `tyr diff --base MERGE_HEAD
   reqs/brakes.md` after `--ours`. It lists by item what is missing: a line with `-` is what
   the merge lost.
3. Bring it back with `tyr set` and `tyr link`; one value for many items with `-q`:
   `tyr set -q 'type == "sw_req" && file == "reqs/brakes.md"' -f release=3`.
4. The same diff again shows only what the branch with the move meant to change. Then commit.

When an item was moved to another file, one side of the conflict is empty. Keep the side with
the item and `check` reports it twice, as below; the empty side would drop its changes.

**An item that stands twice.** An item that both branches moved, each to another place, can
stand twice after a merge without a conflict. `tyr check` reports the second one
(`duplicate-id`) and says in what the two differ, and which links only one of them has. Carry
over what you need to the one you keep, in your editor (a command cannot tell the two apart by
their id). That moves lines, so run `tyr check` again, then delete the other with the command it
prints now: `tyr delete reqs/brakes.md:25` keeps the one elsewhere, and the links to the item with
it. When several are reported, run `tyr check` again after each deletion too.

**Already committed.** `tyr diff --commit MERGE` lists what the merge did not keep.
`tyr diff --base MERGE^1 --head MERGE` compares it with the branch it was made on,
`--base MERGE^2` with the one it joined.

**In a rebase or a cherry-pick** `check` prints no comparison. `--ours` is there what you stand
on, in a rebase the branch you rebase *onto*, and `--theirs` the commit being applied, in a
rebase your own. `tyr diff --base HEAD` compares with the first, `tyr diff --base REBASE_HEAD` or
`--base CHERRY_PICK_HEAD` with the second.

There is less to resolve when a chapter is moved in a commit of its own that is merged soon.

`tyr log` lists a merge only for what it changed itself: the items that differ in it from
every branch it joined, such as those of a conflict resolved by hand. What a branch brought
in is listed under the branch's own commits. The log of one item names the same commits, also
those of a branch whose version of the item the merge did not keep, and then that merge too, with
what is gone, and a merge that joined an agreement or a review with another
text:

```console
$ tyr log S-1
S-1 11111111 req  Flaps  reqs.md:4
  3fd898e4  2026-12-29  Merge main into bob  Ann
      not kept: what c3918166 changed (text; `tyr diff --base c3918166 --head 3fd898e4 S-1`)
  c3918166  2026-12-29  Close the flaps at 16 m/s  Ann
```

The log of the project does not look for this; `tyr diff -c MERGE` does, for every item. It
compares the merge with the first of its branches only, so it also shows what the others brought
in, and below that what the merge did not keep.

## Evidence reports

`tyr report` writes what a reviewer or an auditor needs to read about the project, as one
Markdown text to archive, to post on a merge request or to hand to somebody without tyr:

```sh
tyr report --out baseline.md                       # a baseline: everything as it is now
tyr report --since v1.0 --out release.md           # the same, and what changed since v1.0
tyr report --base main --out change.md             # a change: what a branch does to the project
tyr report --events 'results/*.log' --out run.md   # a baseline with a run's test results
tyr report --out baseline.html                     # as one page, for a reader without tyr
```

It always exits 0, also when it lists errors: it reports, and `tyr check --strict` is the
gate. A report it cannot make, such as one with `--base` without `vcs: git`, exits 2.
Its last line is the check's verdict, or with `--events` the worst of the check's and the
run's.

The first line is `<!-- tyr-report -->`; below the heading come the verdict (where the model says
which values mean [done](model.md#which-values-mean-done), with how many items are decided; of a report limited to paths,
`Only` and the paths first), the manifest (tyr's
version and build, the model's SHA-256, the commit: the
[stamp](#reports-that-name-their-source), always there, and the options the report was made with) and each section folded
(`<details>`) with its counts. `--format json` gives the same as JSON. Without `vcs: git`
there is only the baseline, without `--since`.

### To a file

`--out FILE` writes the report to a file, the same bytes as on the output without it, and prints where it is
and the verdict:

```text
written: baseline.md
ok: 0 errors, 0 warnings
```

- **The ending says the format**: `.md` (or `.markdown`) Markdown, `.html` (or `.htm`) a page for a browser,
  `.json` JSON. For a file with another ending `--format` says it (`text`, `html`, `json`); one that
  contradicts the ending is refused.
- **An earlier report is replaced**, and so is an empty file. Any other file is refused and stays as
  it is: requirements, the model, a note that quotes a report, a Markdown or HTML report that somebody
  wrote comments into. tyr knows its own by the digest (SHA-256) in a comment near the start, which no
  reader sees; JSON by its fields.
- **Whole or not at all**: where the file can't be written the exit status is 2, and the earlier
  report is still there.
- A relative FILE goes under the directory of `-C`, else under the current one, also with
  `--project`. Its folder is made when it is missing.

In the web UI [**Report…**](web-ui.md#save-a-report) gives the same file as a download, with the command
that writes it.

A report written into the project adds nothing to it: a tag that it quotes, such as one in a changed
code block, is written so that `tyr check` and `tyr events` don't read it (in a `<pre>` block instead of a
code fence). With `>` instead of `--out`, the shell makes the file before tyr starts, and empties an earlier
one, also when no report comes.

### As a page

`tyr report --out baseline.html` writes one HTML file to hand to somebody without tyr. It opens in any
browser, and needs no network and no other file: it has no script, and nothing in it is loaded or sent.

- It says the same as the Markdown report, in the same order, with every section open: the browser's search
  finds everything, and printing (or saving as PDF) leaves nothing out.
- The title names the project (the model's `name:`, else its `id:`), then comes the verdict, a line each.
- An item's name is a link to where the page tells of it: in a baseline its row under Items, and from there to
  its first row in the trace, where its links are; in a change report its heading. `baseline.html#SW-BRK-1` opens the page there.
- Texts in a change report stand as they are written, such as `**shall**`, with the changed words marked.
- Some mail programs hold back `.html` files: send the PDF or a zip there.

Archive the JSON as the evidence, and hand on the page.

### A baseline

Without `--base`, the report holds:

- every item with its key, type, title, `status` (or the fields `--field` names), place and
  hash (what `impact` and `expected` compare);
- a trace matrix per coverage rule both ways (the items each covers and is covered by), with
  its gaps first;
- every open finding and suspect or unreviewed link with why (`none open` when there is
  none);
- where the model reviews links, every link whose review stands, with the commit that recorded it
  ([below](#every-reviewed-link)).

`--field NAME` (repeatable) also puts its column beside every missing link, every known gap and
every item of a run, so that `--field safety_class` tells how critical each gap is. The cell is
empty where the item has no such value:

```
| Item | safety_class |
|---|---|
| **R-12** Hold the brake on a slope | ASIL C |
| **R-15** Show the brake temperature |  |
```

With `--events`, a field that only another project has is right too, when the run judges items of
that project, such as the product whose requirements your tests verify.

`--since REV` adds the items now obsolete, removed, in force again, added and changed since then, in
this order (a document whose own fields changed among them), a short value of a field with the old
and the new one (`safety_class: 2 → 1`, `key: R-5 → R-20`), those affected, the files with items or events changed [outside of items](#what-no-item-holds), and the model's changes. An item whose only change is a review is counted apart, there and in
a change report (`67 items changed and 3 with only a review`).

`--events PATH` (repeatable; quote a glob) adds what a run's events say, as
[`tyr events`](events.md) gives it: their verdict with each event type's counts, a section
per event type headed by its label, and each file with its SHA-256 in the manifest.
`--group-by` adds the table of `tyr events --group-by` to each. **The run in short** stands
below the verdict: [what the run leaves open](events.md#what-a-run-leaves-open-first), a line for
each item with the tests that keep it from passing, at most 50 of them and how many more, and
what the model excuses. It is there with `--summary` too. In the sections, a test's results that
only pass are counted (`7 pass: sources 1, 3 to 8`, by the numbers of the table of sources).
Where the links from tests are reviewed, the table of the items they verify says of each link
[which commit recorded its review](#when-a-link-was-reviewed), or that it is `suspect` or
`unreviewed`.

**`--head REV`** reports on a version of the project instead of the working tree: the report is,
byte for byte, what `tyr report` gives in a clean checkout of REV. Another project is read at the
version that stood for it then, one in the same repository where the model of REV places it, even if
that folder is gone; where the version is not known, the manifest and a note say that it is taken as it
is now. Paths are of that version, and `--since` compares up to it:

```sh
tyr report --head v0.9 --since v0.8 --events 'releases/v0.9/*' --out v0.9.md
```

A version that cannot be read whole is refused ([when](events.md#judging-a-version-that-was-released)).

#### Every reviewed link

Where the model reviews links, **Reviewed links** lists every link whose review stands, those
between requirements too and with no run given, each with the commit that recorded it:

```
| Item | Link | Target | Review recorded in |
| SW-7 | refines | SYS-12 | 9aef1fec of 2026-12-20, one of 30 links |
```

It is the list to give to an auditor who asks [when a link was
reviewed](#when-a-link-was-reviewed): who judged isn't recorded, and nobody is named. The approval of
the change that holds the commit says who agreed to it. `--section reviews` gives it alone.

### A change

With `--base REV` (as in `impact`; CI passes the merge base), the report compares REV with
the working tree, or with `--head REV`, a later version. Everything is then of that version, as in a
clean checkout of it: its links, model and reviews, the commit in the manifest, the paths given. The same
report can be made again years later. What can't be read as it was, another project or a template, is
named in a note:

- the changed items, among them the documents whose own fields changed, with their field and link
  changes and their text as a word diff
  (`--diff-marks markdown` writes `~~old~~ **new**`), a long field's value (a line break, or
  more than 40 characters) as one too, below the field's name; an item whose text changed in more than
  `--diff-limit` words, 300, is named with its counts and the `tyr diff` command;
- the items affected, marked as `tyr impact` marks them (`suspect`, `reviewed since`), with
  `--head REV` as that version has them, and the links made suspect;
- the check findings and coverage gaps introduced and closed. The base is checked too, read as
  it wrote its files and model. One that is gone only because the change accepts the gap, on
  the list of [known gaps](model.md#a-rule-that-starts-softly), is told as accepted and still
  missing, never as closed. Closed means repaired: a link that nobody asks for any longer, since the
  rule is gone or asks for less, review was turned off for its type, or the item is now obsolete,
  was removed or has another type,
  is `no longer asked for`, with why, and so is a finding on a field, the
  wording, a place or a link that only the model let go. A missing link that an
  exception excuses now is counted among the gaps as `excepted now`. A finding still there in other
  words (one of two forbidden words was taken off the list) stands under both introduced and closed;
  one whose items only got other keys is unchanged, and so is a missing link whatever else the
  finding says. A fault repaired at one link, field or tag and made at another stands under both
  too, though the two findings read the same;
- the reviews done, each with why, by what differs between the two versions: `SW-4 changed (text),
  T-1 did not`, `both changed: SW-4 (text), T-1 (text)`, `the link is new`. A test that changed
  beside its requirement may have changed after the review too. The first lines count them, as in
  `3 reviews done (2 after a change of the target alone, 1 of a new link)`. A link that only got
  another type has its old review: `the link was verifies_part; its review was of that`;
- the reviews that stand though the item they are written in changed since REV, each with what
  changed in it, and in a line of the verdict how many and the first three: `2 reviews stand though
  the item they are written in changed since v1.0: SW-7 → SYS-12 (text), …`. Nothing waits for a
  review by it ([what a review doesn't notice](#what-a-review-doesnt-notice));
- what became of the items that were decided at REV: in the first lines how many are the same, and
  each other one with its value then and now ([When a decided item
  changes](#when-a-decided-item-changes)). Two items with one id are not compared where their keys
  do not tell which is which, and a note says where the model alone, by another `done:`, makes an
  item decided or not;
- in a line, the tests whose code changed though their items did not (below);
- how many files with items or events changed in what no item holds, such as a table between two
  requirements ([what counts](#what-no-item-holds)): a line of the verdict names the first three,
  `**Outside of items:** 2 files with items or events changed: …`, or says `no file with items or
  events changed in the project's folder`, which is no word on code: `git status` and `git diff` show that. The list
  has 50 of them, or `--limit N`;
- the model's changes with the rules made weaker (those tyr detects: a rule or review turned
  off, a rule set to warn, met by more link names or over fewer types, a field no longer
  required, unique or suspect, an enum or pattern field that takes any text, a wording rule that asks
  for less, a type allowed in more files, a type or file type removed, an exception added; of a run's
  events a value more that passes or one fewer that fails, a link no longer followed, a new
  `out_of_scope` rule; the `version` of another project no longer named), and each gap accepted since
  with its reason. Exceptions changed both ways, such as one whose query changed, are
  named apart with how many more and fewer items they excuse at the head, and
  `out_of_scope` rules changed both ways with what they say now;
- the external projects whose version moved, with what here must answer their changes. Of one
  whose version at REV is not known (it is in another repository, and the model at REV names no
  [version](several-projects.md#which-version-of-it) of it, or in none), the report
  says so (`not known: what changed in …`): it is taken as it is now at both versions, so a
  finding that a change there caused is not among those introduced. One that is not
  available, at REV or at the head, is named the same way: it was not compared.

A finding is the same at both versions when its code, item and message without places are,
leaving out what a missing incoming link's message says of other projects. A note names each
project not available whose links at the base are not known.

### Tests whose code changed

A link says that its requirement was as it is now when the link was reviewed. It says nothing of
the test's own code: a test can be emptied below an item that still promises everything. Where the
model says that a type's items stand at a [test function](model.md) (`test_function: true`), `--since`
and `--base` name those tests in a line:

```text
The code below 4 tests changed, their items did not: T-1, T-7, T-8, T-20
```

It is no warning, makes no link suspect and fails no gate, since most such changes are honest
upkeep. Look at the ones you don't expect. tyr compares the function with its attributes, not what
it calls. Comments, a Python docstring, blank lines, indentation and the place where the test stands
are no change; code wrapped over other lines, as a formatter does, is one. A test whose item changed too is among the changed items.

### How it was made

Two reports of one commit can differ because one was made with `--strict` or with a run. The
manifest's line **options** (`options` in JSON) names what the report was made with, `none` without
any:

```text
| options | `--since v0.9 --strict --field status --events "results/*.log"` |
```

An option that would change nothing is refused: `--field` is for a
report of a baseline, `--diff-marks markdown` and `--diff-limit` are for one of a change.

A baseline of a project whose model judges test results says in its first line when it was given none:
`Events: none given`, in JSON `events_not_given` of the verdict. Covered then means linked to a
test, whether or not that test ever ran.

Paths given are in the line `scope`. `--head` of a baseline is not named: the commit is, and the
report is that of a checkout of it. To make it again: `tyr report --head COMMIT`, with the commit in the
row above. A run's files are named from the project's root; of an
absolute path elsewhere this line gives the last name only. The lines `events` below it name each
file as `tyr events` does, so give such files relative (`../results/*.log`). Where another project was found
(`--project-path`) is not named either, but which commit and model of it were read.

### A shorter report

`--summary` gives the counts only (and the table of `--group-by`), `--limit N` at most N
rows per list, `--section` only those sections.

A report describes the state at its start: a file changed or a commit made while it runs is not in
it, in none of its parts.

### Reports that name their source

A report kept as evidence (a CI artifact, a baseline's record) should say which tyr, model
and commit made it. `tyr report` always does. `--stamp` on `check`, `coverage`, `info` and
`review --list` (`stamp` over MCP) adds this, and changes nothing else:

```text
stamp: tyr 0.2.0 (4f2c9a1e07b3), model tyr-model.yaml sha256 3c1f0a2b4c5d, commit 9b0d7e2a1c3f (clean); external acme/regs: model tyr-model.yaml sha256 77e0c1d2a3b4, commit 5a6b7c8d9e0f (clean)
```

In JSON it is `stamp`, with the hashes whole: `tyr` (the version), `build` (the commit tyr
was built from, for the binaries of this repository's workflows; a local build has none),
`model` (`file` and the `sha256` of its bytes), with `vcs: git` `vcs` (`commit`, and
`dirty`: true when the files under the project's root differ from it, nested projects included; a
file not added yet or ignored counts only when tyr reads items in it or it is one of the model's;
`(uncommitted changes)` in text; and `left_out`: how many of the project's files a sparse
checkout leaves out, `(clean, 3 files left out)` in text, absent when there are none) or the
`problem` that kept git from being read (the report is made all the same), and `externals`
(each project's `id`, `model` and `vcs` or `problem`). Without `vcs:` there is no commit,
and nothing says so. A stamp holds no date: the same binary, files and commit give the same
report, with the same options and the same copies of the other projects. `tyr --version` names the build commit too, as `tyr 0.2.0 (4f2c9a1e07b3)`.
