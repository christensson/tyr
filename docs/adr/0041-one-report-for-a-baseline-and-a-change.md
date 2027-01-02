# ADR 0041: One report for a baseline and for a change

Status: accepted (2026-12). Keeps ADR 0003, 0005, 0006 and 0007; builds on ADR 0040 (the
stamp of `--stamp`) and ADR 0038 (the cases). Extended by ADR 0059 (the baseline of a version,
`--head` without `--base`) and ADR 0066 (narrowed by a query).

## Context

A team archiving a baseline put together five outputs by hand (`info`, `check`,
`coverage`, `review --list`, the commit), and no trace matrix existed. A reviewer of a
branch read `impact` and `diff` but could not tell which findings and coverage gaps the
branch itself introduced or closed: that needs the check of the base version too, and the
two lists compared. Both reports are U5 evidence (ADR 0040): they must name their source
and be the same for the same files.

Measured on tyr's own repository: the head's scan and check take 0.1 s; checking the base
again as a second full scan of a checkout would double that and more for a large tree,
while a branch usually changes a few files.

## Decision

- **One operation, two modes** (ADR 0003): `report`, over the CLI and MCP. Without `base`
  a baseline: the manifest, a verdict per gate, the items with their hashes (`impact`'s
  item hash, which `expected` compares), a trace matrix per coverage rule both ways with
  its gaps first, every open finding and suspect or unreviewed link with its reason, and
  every reviewed link with the commit that recorded its review (never its author);
  `since` adds what changed since then, as `impact` and `diff` find it. With `base`, as
  in `impact` (the version compared with; CI passes the merge base), a change: changed
  items as word diffs, the items affected, links made suspect, findings and gaps
  introduced and closed, reviews done, the model's changes with the rules made weaker
  (the weakenings tyr detects, listed in SW-REP-6, not every one possible: a new
  construct of the model may weaken it in a way the list does not yet name), and
  external projects whose version moved. Both modes always exit 0: `check --strict`
  is the gate, the report its evidence.
- **The manifest is the stamp** (ADR 0040's `Stamp`), always given: the tool, and the
  project as it is (its model and commit); with `head` as a clean checkout of that version has
  it, in both modes, since nothing of the working tree is in the report.
- **The base read as the base wrote it.** The head's walk, with the files that differ read
  at the base, files added since left out and files removed since read back, and the
  base's model when it differs; the same scan and check code then runs on it. When an
  ignore file differs, the walk itself may differ: the base is written out whole and
  scanned. An external project in the same repository is read at the same version, a
  nested repository at the commit the base records, another at the same commit if its
  history has it, else as it is now, with a note. One that only the base's model lists is
  loaded for it, as its links may have covered items there; for one not available a note says
  that a missing link given as unchanged may be new. A base whose model does not load is
  reported, its findings and gaps not compared.
- **Findings matched without places.** A finding is the same at base and head when its
  code, its item (else its file) and its message with `FILE:LINE` and `line N` left out
  are; equal ones are counted, so two of one kind and one closed reads as one closed. What
  the message of a missing incoming link says of other projects is left out too (ADR 0048).
  Coverage gaps are matched per rule, by its sentence, else by its link and direction.
- **Closed means repaired.** What nobody asks for any longer (the rule is gone or asks for
  less, the item is obsolete, removed or of another type, the model has no such rule on a
  field or the text) is told apart, with why. The base's rules are judged on the head's items
  for it, once, and only when a gap is gone.
- **Markdown to be posted, and JSON.** The first line `<!-- tyr-report -->` lets a
  pipeline find and replace its own comment; each section is folded (`<details>`) with
  its counts in the summary line; word diffs are marked `<del>`/`<ins>` or, for a host
  that drops HTML, `~~old~~ **new**`. An item changed in more words than `diff_limit`
  (300) is named with its counts and the `tyr diff` command instead: a review comment
  stays readable. No date and no timing: the same files and versions give the same bytes.
  Since 2027-01 it is written from one tree of blocks (ADR 0074).
- **A baseline without a run says so** (2027-01) where the model judges events by an `outcome`: its
  first line has `Events: none given`, since "covered" is read as "tested". Not a change report,
  which takes no events.
- **What changed outside of items is counted** (2027-01; of fewer files since, see the next point). A release that switched a safety function
  off by one line of C read "0 introduced, 0 affected". `impact` and `diff` say how many files
  changed in what no item holds, and name the first; `log` says how many commits it leaves out.
  Any file counts: which ones are code, or matter, tyr can't know, and a setting would hide what
  was forgotten in it. Only files inside the project's folder count, and the guide says that code
  beside it isn't seen. It is no finding, and nothing is said of what it means for the items.
  Rejected: a warning (nearly every change has such files); rows for such commits in the log;
  matching a field such as `code` against paths (a string of the team's own); the rest of the
  repository, which is others' work.
- **Of files with items or events only** (amends the one above; the user's decision, 2027-01-01): "I
  only want these reports to be about files with tyr items and tyr events. Files not having any of these
  should be don't care for tyr." A file counts and is named only when it holds an item or an event
  in one of the two versions, tracked or not. What it gives up: the release of the point above, whose
  one line of C switched a safety function off, reads "0 introduced, 0 affected" again, with no
  word on the C file, and `impact` says nothing of a changed model (`diff` and the report list its
  changes). So the words say what was looked at (`2 files with items or events changed`, or `no file
  with items or events changed in the project's folder`, never "none"), and the guide says that `git diff`
  shows the rest, `git status` the new files. What holds an item is the scan's word, an event the events reader's, so that there is no
  second parser; a file of no type of the model counts by its bare tag, as for `--unscanned`. What
  can't be read counts (a submodule, say), since a name too many costs a look and a
  silence hides a change. Each changed file is read for it, by the one `git cat-file` that runs, and
  scanned only where a tag stands in it.
- **Written to a file by tyr itself** (`--out FILE`, 2027-01; also `tyr self-test`). The ending says the
  format. What it must never do is replace somebody's file: so only an empty file or an earlier report
  is replaced, a Markdown one or a page (ADR 0074) known by the SHA-256 of its text in a comment near its start (so one
  with somebody's comments stays; its look alone could not tell), never one that holds a tag, and without a
  `--force`: deleting a file is clear and seldom needed. Written beside the file and renamed, without the
  write lock, since it is no file of the project's. Not over MCP: a server may run on another machine.
- **It quotes tags and holds none** (2027-01). The scan reads no fences in a quote (ADR 0008), so a tag in a
  changed code block of a written report was an item, or an error of `tyr check`. A quoting block is
  written as `<pre>` with `&lt;`, a code span as `<code>`, and JSON has `\u003c`. Rejected: an exception of the
  scan for files with the marker, which could hide requirements.
- **Named as they were** (2027-01). Two versions are compared, so a linked or affected item has the name
  of the version told of: the head's, a removed link's the base's (`api/history/then.rs`; `diff`, `log`
  and `impact` too). It was the working tree's, so that a key renamed later changed an old report, and
  one given to another item named, and in the page linked, that other one. In neither version: the id as
  written, for a name of today would tell of an item nobody had then. Of a project whose version is not
  known (ADR 0058) it is today's, as the note on that project says. Up to the working tree nothing else
  than its names is used.
- **Affected as it was then** (2027-01). Between two versions the items affected, their marks and the
  changed items are those of the head version: its links, its model, its other projects. What counts is the
  answer that `tyr impact --base A` gives in a clean checkout of B, and the tests compare with that.
  They were the working tree's, so that an old report said "0 items affected" once these were deleted, or
  named a review that the release did not have. Who wants to know what of an old change still waits
  today leaves `--head` out. A head version whose model does not load is refused: with today's links
  the report would mix two versions. Rejected: to name today's state beside the version's, since a report
  that changes with every commit is no evidence.
- **Another project where it was then** (2027-01). In the same repository it is looked for by the models
  of the version told of (`api/version/listed.rs`), not in the folders of today, and read from that version's
  tree. Before, one deleted or renamed later was left out of an old report, with a note. Its history is asked
  from an empty stand-in of the work tree, since git names paths from a folder that has to be there. Only a
  place given by `path:` counts: `tyr-projects.yml` and `--project-path` say where a copy is now. One that the
  version itself does not hold is not available; taking the one of today would give it items it did not have.
  The definitions a model takes from a project whose folder is gone are still looked for there (ADR 0048): the
  version is then refused.
- **Host-neutral.** tyr calls no host and reads no token; the pipeline posts the file.
- **Not a view of the TUI or the web UI**, which show each part live (Check, Impact, Review,
  the diff); a report there would be a second, stale view. The web UI makes it as a file to hand on
  (2027-01), for who has neither a shell nor the folder: the browser saves it, and nothing of it is
  shown. It is the file of `--out`, byte for byte, and the command that writes it is given beside it.
  Made by the server from the files as they are, looked at before and after: files that change meanwhile
  have it made once more, then refused, since items of one state beside the commit of another
  would be worse than none. Not in the terminal UI, whose user has the command in the same folder.

Rejected: a full second scan of a checkout of the base (slower, the same result, a
checkout to clean up); `--base` as the merge base computed by tyr (two meanings for one
argument; `impact` takes the version compared with); posting from tyr (tokens, hosts);
a byte cap on the report (it would cut a section in the middle: `summary`, `limit` and
`sections` keep it small instead).

## Consequences

- A finding whose message changes its wording between versions counts as closed and
  introduced.
- Templates are read from the working tree when the base is scanned; a template that
  changed does not change the base's findings. With `head` a note names each that did.
- The base's check costs about one more scan of the changed files; a changed ignore file
  costs a written-out version and a full scan.
- The cases pin both modes (`report` in `expected.json`; `report-change-*` built in git
  when the cases run).
