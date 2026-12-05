# ADR 0013: One server for a project and its externals

Status: accepted (2026-12), built. Amends ADR 0009.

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

- **Every tool takes `project`**: the id of the opened project or of one of its externals,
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
  does not see links from the projects that use it; `check` in each of them reports such a
  link as broken. Refusing that delete is a possible follow-up.
