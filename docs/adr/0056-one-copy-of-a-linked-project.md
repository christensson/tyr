# ADR 0056: One copy of a linked project in a server

Status: accepted (2026-12). Amends ADR 0020 (the server's hub of workspaces) and ADR 0030
(what a rescan reads). ADR 0009, 0013, 0047 and 0048 stand.

## Context

A server keeps a workspace for each project it serves, and each loaded every project it could
reach. A product that lists the projects using it, to see their links (ADR 0048), reaches all
of them, and each of them reaches it: with N of them, N + 1 workspaces held N + 1 projects
each. With 20 projects of 1,000 items the server took 1.5 GB at the start and more than twice
that after a few writes; with 50 it did not start on a normal machine. The command line, which
loads one view and ends, has no such problem.

A loaded project does not depend on who opened it: its items and its graph come from the files
of its directory, its model, and the models that model takes definitions from, found from its
own directory. The links between projects are kept apart, one set per workspace. The one
exception is a project opened through a `tyr-index.yaml`, which says so in its model.

## Decision

- **The workspaces of a server share one copy of each project**, by the path of its model
  file. Not by its id: two directories holding one project stay two copies, each answered for
  those that use it. A path spelled in two ways costs a second copy, never a wrong answer.
- **A copy stands for a read in two cases only**, since a stale copy would be a wrong verdict:
  1. It was read in the same **round** (one opening of the server, one look or walk over its
     projects, or the part of one between two writes, under the hub's gate), with the same model, and the files the asking workspace
     found have the times they had before the copy was read. The model is the same when its
     own text and that of every model it takes definitions from are. Comparing the times
     matters: a file changed after the first workspace read it and before the second looked
     would else be missed for good, as the second would note the new time. A project just
     opened has not looked yet: it is walked after the opening, and read again as the walk
     found it; at the start of the server only where the walk differs from what was read.
  2. What was just read is the same as the copy, parse by parse. This is how a write, which
     reads by itself, and the rounds after it come together on one copy.
- **Never because a model looks unchanged.** A definition taken from another project changes
  with that project's model, not with one's own.
- **Only files as they are now are shared.** A project read at another version lives for one
  request. What an operation writes in memory to try a change is not shared either.
- **A round looks at each project's files once.** A walk is kept for the round by model file,
  the times a look read by path; each workspace gives the entries its own numbers. What a
  round reads it reads after its look, so a file changed in between has another time at the
  next look. The walk every `watch.walk_every` (ADR 0030) stays the net under a missed event
  and under a file without tags that gains its first one in place.
- **A project that can't be loaded is looked for by itself.** Each workspace that uses one asks
  on every look whether it can be loaded now, or is missing for another reason. When it can,
  only it is read, and walked after that; the others are kept, as their files were just
  compared. Before, one missing project made every change read everything again, and its
  return was noticed only with the next change of another file.
- **Locks, revisions and events stay per project.** A read keeps the copies it started with; one
  that no workspace and no read holds is freed.
- **A change is listed once.** Every project that uses the changed one gets its own `changed`
  event, as its links and check may differ, and its windows read it anew. That event names the
  changed project in `externals`; `files` and `items` hold the project's own only, and one
  where both are empty makes no row in Activity and marks nothing. With 20 projects using a
  product, one change made 21 rows, so that five pushed out all else the list keeps. What the
  change did to such a project is said where it is worse: its windows, and the terminal UI's
  status line, say how much more check finds and which project changed. `model` says that the
  project's model reads otherwise, also by a definition it takes: no file of its own tells.
- **A query reads the shared copy too, and keeps none.** What the queries over one project share
  is kept for each state of each workspace that asks: the links between that project and the
  others, by the asking project's view of whose links count (ADR 0048), the references resolved
  so far and the documents' fields. The items and the graphs are not in it, but taken from the
  state that is asked, for as long as the query runs. Before, each workspace kept a copy of all
  items of every project it asked, made again at each write: with 20 projects asking a product
  of 1,000 items, 95 of the server's 430 MB. Keeping a hold on the shared copy would not do
  either: what was found is kept when files read back the same, and would hold the copy before.
- **The command line, MCP on standard input and the terminal UI keep one view**, so they have
  nothing to share. A missing project no longer makes them read everything again either.

## Alternatives turned down

- **Opening a project when a window asks for it.** Every request would have a state more, and
  the names that `autolinks` shows need all projects anyway. With shared copies all can be
  open from the start.
- **Comparing time stamps alone, without rounds.** The files of the projects that definitions
  are taken from are not among a project's own files, so its times do not say that its model
  still holds.
- **One workspace for all projects.** Which copy of a project another sees depends on who
  asks (`tyr-projects.yml`), and so do its links' names.

- **One event for all projects a change reaches.** Each has its own revision and check counts,
  and a window follows the revisions of the project it shows.

## Consequences

- Memory: about 5 MB for each project of 1,000 items, and a part that grows with the square of
  their number (links joined, times of files), as much again at 50 projects. What the allocator
  keeps of freed copies comes on top; on Linux ADR 0072 keeps that small.
- **A write goes before the rest of a look.** A look over many projects takes a second or more,
  and it holds the gate that writes wait for. While one waits, the look lets the gate go between
  two projects, and goes on behind the write in a new round: a copy never stands for a read across
  that pause, since the write may have come in between. It looks at one project at least before
  each pause, so it ends however many writes come. A project looked at before the write sees it
  on the next look, as after any write (`hub/look.rs`).
- A server keeps the parses from its first scan on, not from its first rescan on. Opening one
  project alone costs about a tenth more time.
- Each workspace still joins the links of all the projects it reaches, and is checked, after
  every change of one of them; and each compares the times of all their files at every look.
  Both grow with the square of the number of projects, the second in memory only.
  `cargo xtask bench linked N` measures it.
- A new way to read a project in the server must go through a round or compare with the copy.
  The tests `a_family_answers_as_a_fresh_load` and
  `a_change_while_the_projects_are_looked_at_is_read_later` hold this.
- What is kept with a state (`api::Memo`) may hold no project, for the same reason
  (`projects_asking_a_product_copy_none_of_it`, `a_query_answers_from_the_state_it_is_asked_in`).
