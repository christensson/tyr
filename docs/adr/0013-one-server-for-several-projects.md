# ADR 0013: One server for a project and its externals

Status: accepted (2026-12). Amends ADR 0009.

## Context

ADR 0009 makes an external project read-only from the project that links into it: its own
project governs it. Over MCP that meant one server per project. In the tractor trials
(`docs/agent-trials`) that cost the most of any remaining gap:

- Session A had to maintain a regulations library beside the tractor project. With one
  server it left the MCP for the command line seven times. With two, every tool schema is
  loaded twice (2 × 9 kB in session C), and so is the guidance.
- Session B ran two servers. A delete in the library could not see the tractor's links to
  the deleted item, and a new library project could not be created from the tractor's
  server at all.

The person maintaining both is the same. What ADR 0009 protects is that each project is
checked against its own model, and that the files of a dependent project never decide what
is valid in a library.

## Decision

- **Every tool takes `project`** (but `tyr_guide`, the same in every project): the id of the opened project or of one of its externals,
  or the id's last part when no other project ends the same way. The server locates the
  project as `tyr projects` shows it and runs the operation there, as if it had been started
  in that directory: with that project's model, its paths and its own externals. The opened
  project stays the default.
- **Writing is opt-in.** An external project is served read-only unless the server is
  started with `tyr mcp --write-externals`. "External is read-only" becomes "read-only
  unless served for writing". A read-only server (`--readonly`) writes nowhere.
- **An external with a location but no model yet** can be created: `init` with `project`
  writes the starter model in the directory the location names. A library is then started
  from its user's server.
- The `project` argument is added by the server, only when the opened project has
  externals, so a project without externals pays nothing for it.
- **On the command line** the same: `tyr --project ID COMMAND` runs any command in that
  project. It writes there without an opt-in, as `-C DIR` always could: the command line
  is the person's own, while a server's reach is set by whoever configured it.
- **`list` keeps its own `project`**, in both front ends: it lists that project's items as
  seen from the opened one, so a query sees the links the opened project writes into them
  (`!linked_from("satisfies")` finds what nothing here covers). Run in the other project,
  it could not.

## Alternatives considered

- **`dir` on every tool**, a path instead of an id. It would serve any directory, which a
  server should not, and a path differs on every machine where an id does not.
- **Loading every external read-write in one workspace**, so that one call could change
  two projects. It mixes two models in one write, which is what ADR 0009 rules out.
- **Keeping one server per project** and only removing the duplicated guidance. That
  halves the cost but leaves the library uncreatable and the departures in place.

## Consequences

- One server for a project and its libraries: one set of tool schemas, one guide.
- A change in a library is still checked against the library's model only. A delete there
  does not see links from the projects that use it, unless its model lists them
  (2026-12: it is then refused, and ADR 0009 says what is told of a listed project that
  is not available); `check` in each of them reports such a link as broken.

## Addendum (2026-12): the web UI writes the project it shows; read-only externals

### The web UI

- The web UI is the person's own front end, as the command line is: logged in through the
  address only the person who started it gets. It changes whichever served project is
  chosen in the top bar, the externals included, as `tyr --project ID` and
  `tyr --project ID tui` do, without an opt-in; `--readonly` changes nothing. An agent
  over the server's MCP endpoint still needs `--write-externals`, which `tyr webui` now
  takes only with `--mcp`.
- A web write goes to the project shown, never to another: an item of another project
  shown in the opened project's item pane offers no write, only "edit it there", one
  click away. The selector marks an external with ↗ and its tooltip says that changes are
  written to its files; a write's notice names the project.
- Alternatives: an "Allow edits in this project" action per project (consent the command
  line and the terminal UI do not ask for, soon clicked through; server state an agent
  must not reach); reviews only (a special access level: "why can I mark it reviewed but
  not fix the typo?").

### Read-only externals

- **An entry under `externals` may say `readonly: true`**: the project is maintained
  elsewhere, and from the opened project tyr changes nothing in it, in every front end:
  `tyr --project ID`, the terminal UI opened there, MCP (with `--write-externals` too: the
  most restrictive setting wins, as `--readonly` does) and the web UI. A team decides it
  once, in the model, where everyone sees it.
- **Only the opened project's model counts.** The entry is this project's statement about
  its own reach, not a lock on the other project: run in its own directory (or with
  `tyr -C DIR`), the external is the opened project and is written as usual; an external of
  an external is not marked by its own model's entries, only by one in the opened model.
- **A refusal names the way there**: the exact command in the external's own directory,
  `tyr -C DIR COMMAND`, the directory as `tyr projects` shows it; hints that would run a
  command there (reviewing a link written there) give that command instead of
  `tyr --project ID`. The flag guards against a change by mistake; it is not access
  control.
- **The entry counts while tyr runs** (2026-12-31). A server read it at its start: turned
  off, the project stayed read-only without a word, and turned on, writes went on; after a
  new `path` it wrote the folder the model no longer named. The server now takes what the
  model says of each external after every read of it, and looks at the model file before a
  write into one, once more when it holds that project's write lock. A tyr opened with
  `--project` asks the model of the project that opened it the same way. A model that can't
  be read allows no such write: tyr can't tell. Where it only lacks another project it takes
  definitions from, its entries can be read, and that project's model can be repaired from
  here. Rejected: a warning to restart, which leaves the dangerous direction open; hiding
  the buttons alone, since MCP and an open form write too.
- Alternatives: marking it in the external's own model (a library would then decide for
  every project using it, and its own maintainers would need a way round); inheriting the
  mark through externals of externals (a rule nobody sees in the opened model).
