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
     projects, under the hub's gate), with the same model, and the files the asking workspace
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
- **Locks, revisions and events stay per project.** A read keeps the copies it started with; one
  that no workspace and no read holds is freed.
- **The command line, MCP on standard input and the terminal UI are as before.** They keep one
  view, so there is nothing to share.

## Alternatives turned down

- **Opening a project when a window asks for it.** Every request would have a state more, and
  the names that `autolinks` shows need all projects anyway. With shared copies all can be
  open from the start.
- **Comparing time stamps alone, without rounds.** The files of the projects that definitions
  are taken from are not among a project's own files, so its times do not say that its model
  still holds.
- **One workspace for all projects.** Which copy of a project another sees depends on who
  asks (`tyr-projects.yml`), and so do its links' names.

## Consequences

- Memory grows with the number of projects, not with its square: about 10 MB for each 1,000
  items.
- A server keeps the parses from its first scan on, not from its first rescan on. Opening one
  project alone costs about a tenth more time.
- Each workspace still walks and checks every project it reaches at every look; the time of a
  look still grows with the square, though it is small.
- A new way to read a project in the server must go through a round or compare with the copy.
  The tests `a_family_answers_as_a_fresh_load` and
  `a_change_while_the_projects_are_looked_at_is_read_later` hold this.
