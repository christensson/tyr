# ADR 0067: Links that lead nowhere are told where a project asks

Status: accepted (2026-12). Extends ADR 0053; keeps ADR 0006 and 0065.

## Context

A write that renames a heading names the ordinary links it breaks, once. A heading renamed in an
editor breaks them without a word, and no check finds them later. In 20 public repositories with
55,900 links between their files, 683 lead nowhere, in 16 of the 20. The rule by which tyr follows a
link would have called 3,474 more broken that work on GitHub or GitLab.

## Decision

`broken_links: warn` in the model has `tyr check` warn (`broken-link`) of each ordinary link and
picture whose file or heading is not there. Without the key nothing is read or said of links;
`tyr init` writes it.

- **Only documents that hold items are looked at.** The check is about the project's items and the
  documents around them. A README without items is not looked at, and every place that names the
  check says so: a silent check is not "all links work". The target may be any file.
- **In doubt a link is not called broken.** An anchor counts when any host gives it or the
  document writes it itself (`markdown/anchors.rs`, which both UIs follow links by too). Where a
  template completes a document its anchors are not judged; an address without a file's ending is no
  file.
- **The report is the same everywhere.** Capitals count on every system, by the names a folder
  lists. What another copy may lack or have (an ignored file, a nested repository, what a sparse
  checkout leaves out, which only a project with `vcs: git` can know) is not judged, there or not. A
  version (`--head`, `--base`) is judged by its own files; ignore files above the project's folder
  count as they are now, as for the scan of a version.
- **The message gives a command that changes this link alone**, or the line where none can.
  `check --fix` changes none.
- It is read with the scan (`scan/broken_links.rs`): the check itself reads no file. A target without
  tags is read once and then known, so that a running UI sees its headings change.

## Turned down

- *On for everybody*: right findings at the wrong moment. `--strict` would turn red in most projects
  with an update of tyr.
- *Every Markdown file*: finds more, but of files that tyr reads for nothing else, and looks at
  each every two seconds.
- *Only with `--strict`*: found first in CI. *An error*: no trace is wrong.
- *Mending with `--fix`*: that a heading was renamed is known only from the history, which a project
  may not have. "The only new heading" is a guess, and the wrong link would then pass every check.
- *One host's rule, set in the model*: a wrong setting would call working links broken. What is
  lost is a link that works on one host only.
- *Asking web addresses*: needs a network, and answers differ by the day.
- *Links in source comments*: each documentation tool reads them its own way.

## Consequences

A broken link in a document without items stays unseen. With the key the files that documents link to
for a heading are looked at every two seconds, as those with items are. A project whose site has rules
of its own (pages merged, anchors made by a plugin) may get findings that are fine there: it leaves
the key out. Who wants links that follow writes a `<tyr-ref>`.
