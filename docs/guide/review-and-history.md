# Review and history

How tyr keeps trace links honest when what they point to changes, what it reads from
version control (impact, log and diff), and how a report kept as evidence names its source.

## Reviewed links

Safety standards want a trace link reviewed again when the item it
points to changes. This is opt-in per link type: `review: true` turns it on, and without
it nothing is checked, shown or written. A link of a reviewed type records its target as
reviewed, with a fingerprint of the target's text and fields:

```xml
<tyr-link type="refines" target="7712bd70-…" reviewed="v2:sha256:ddcaac33df16733a"/>
```

Reformatting does not change the fingerprint, and a field with `suspect: false` (a status,
say) is left out of it, so approving an item does not flag everything below it; a change of
the target's item type does change it. The fingerprint starts with the version of its
calculation (`v2:`): one written by an earlier tyr (`sha256:…` alone, which did not count
the item type) is still compared as it was made. If it still matches, the link stays
reviewed and `tyr check` warns `old-fingerprint`; `tyr check --fix` writes it in the current
form. If it no longer matches, the link is suspect as any other. `tyr check` warns about a
link whose target changed since (`suspect-link`) and one without a fingerprint
(`unreviewed-link`); `--strict` makes CI fail on them. `tyr show`, `tyr trace` and the TUI
mark such links `(suspect)` and `(unreviewed)`. A link the model does not allow, or one to
an obsolete item, gets neither: `check` reports it on its own, and `tyr review` leaves it
out (`not reviewed:`), since it is to be removed or retargeted. `tyr link` and `tyr create`
write the fingerprint, except to an obsolete item (`tyr link --unreviewed` does not: for a
link brought in from another tool where it needed a review, which then shows as unreviewed);
after reviewing, `tyr review ITEM` (in the terminal UI `space` `r`, or `R` in Review) writes
the current one, and `tyr review` alone lists what needs review: with version control, each
suspect link with the commit it was reviewed against, and the
`tyr diff TARGET --base COMMIT` that shows what changed since (in JSON, `history` says
whether the target's history can be read at all). A link an external project writes to an
item here is reviewed there; the list ends with a line per such project, ``1 link from ID
waits for review there (`tyr --project ID review --list`)`` (`elsewhere` in JSON), also in a
project that reviews no link type of its own. There nothing else can wait for review: the
list says so and how to turn review on (`note` in JSON), and `--strict` passes, while
marking links reviewed, and `--link`, are refused. The TUI's [Review
perspective](terminal-ui.md) (`5`) goes through them one link at a time, each beside that
diff. `check --fix` never writes one: a fingerprint says that someone looked. To adopt it in
a project:

1. add `review: true` to the link types to review (and `suspect: false` to fields that
   should not count); `tyr check` now lists every such link as unreviewed;
2. run `tyr review .` once to record the targets as they are, and commit.

## Version control

tyr reads and writes plain files and works without version control. Set `vcs: git` in the
model (`tyr init` does when it finds a git repository) for the history commands:

```sh
tyr impact                   # what my uncommitted changes touch, and what depends on it
tyr impact --base main       # the same for the whole branch, e.g. in a merge request
tyr impact --base main reqs/ # only changes under reqs/
tyr log SW-FMT-1             # when SW-FMT-1 changed
tyr log reqs/sw -n 5         # the last 5 commits that changed items under reqs/sw
tyr log SW-FMT-1 -p          # the same history with what each commit changed in it
tyr log SW-FMT-1 --field status  # only the commits that changed its status
tyr log --depth all          # look through the whole history, however long
tyr diff SW-FMT-1            # what my uncommitted changes did to SW-FMT-1
tyr diff SW-FMT-1 -c 1a2b3c4 # what that commit changed in it
tyr diff --base v1.0         # every item changed since v1.0, part by part
tyr diff reqs/ --base v1.0 --only text --style words
tyr diff SW-FMT-1 --tui      # the same in the terminal UI's Log perspective
tyr log reqs/sw --tui        # browse the commits under reqs/sw and what each changed
```

An item is modified when a changed line is inside it or it moved to another file; one whose
lines differ only in the review fingerprints `tyr review` wrote is listed as `reviewed` and
affects nothing. Affected
items are everything downstream of the changed ones (the direction `tyr trace` shows), plus
items that link to a removed one. tyr runs the `git` program found on `PATH` (`git.exe` on
Windows) and never commits. Other version control systems can be added behind the same
interface (see `docs/architecture.md`).

## Reports that name their source

A report kept as evidence (a CI artifact, a baseline's record) should say which tyr, model
and commit made it. `--stamp` on `check`, `coverage`, `info` and `review --list` (`stamp`
over MCP) adds this, and changes nothing else:

```text
stamp: tyr 0.2.0 (4f2c9a1e07b3), model tyr-model.yaml sha256 3c1f0a2b4c5d, commit 9b0d7e2a1c3f (clean); external acme/regs: model tyr-model.yaml sha256 77e0c1d2a3b4, commit 5a6b7c8d9e0f (clean)
```

In JSON it is `stamp`, with the hashes whole: `tyr` (the version), `build` (the commit tyr
was built from, for the binaries of this repository's workflows; a local build has none),
`model` (`file` and the `sha256` of its bytes), with `vcs: git` `vcs` (`commit`, and
`dirty`: true when the files under the project's root differ from it, files not added yet
and nested projects included, ignored files not; `(uncommitted changes)` in text) or the
`problem` that kept git from being read (the report is made all the same), and `externals`
(each project's `id`, `model` and `vcs` or `problem`). Without `vcs:` there is no commit,
and nothing says so. A stamp holds no date: the same binary, files and commit give the same
report. `tyr --version` names the build commit too, as `tyr 0.2.0 (4f2c9a1e07b3)`.
