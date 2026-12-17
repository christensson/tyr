# Several projects

Linking into another tyr project, such as a customer's requirements or a library of
regulations, in the same repository or another one, with git worktrees and several agents
at once.

A project can name other tyr projects, each with its own model, by id:

```yaml
id: acme/brake-controller        # this project's id
externals:
  - id: acme/customer-reqs
    path: ../customer-reqs       # optional: a project in the same repository
  - id: acme/hw-reqs             # in another repository: found as described below
    readonly: true               # maintained elsewhere: not changed from here
```

An id is lower-case parts joined by `/`. The model never says where another repository is
cloned, since that differs per person and per checkout. tyr takes a project's directory
from the first of these that names its id:

1. `--project-path ID=PATH` or the `TYR_PROJECTS` environment variable (`ID=PATH` entries
   separated like `PATH`): for one run or one session, such as CI or an agent.
2. A `tyr-projects.yml` in the project's directory or any directory above it, nearest
   first: for one checkout, or for a folder holding the checkouts that belong together.
3. `path:` in the model: a project in the same repository (or a git submodule, which also
   pins its version).
4. `tyr-projects.yml` beside your `tyr-config.yml`: the usual place of each project on
   this machine.

```sh
tyr projects                          # this project and its externals, and where they are
tyr projects add                      # record the project here in your tyr-projects.yml
tyr projects add ../customer-reqs     # record the project in that directory
tyr projects add --local ../hw-reqs   # in ./tyr-projects.yml: this checkout only
```

The directory must hold a model with the expected id. A project that is not found is
listed as unavailable, and everything else still works.

`readonly: true` on an entry says the project is maintained elsewhere: from this project
tyr changes nothing in it, in any front end (`tyr --project ID`, the terminal and web UIs,
MCP even with `--write-externals`), and a write there is refused with the command that
makes it in the project's own directory, `tyr -C DIR COMMAND`. Only the opened project's
model counts: run in its own directory, or reached as an external of an external, the
project is written as usual; a server started there with `--project` serves it
read-only. `tyr projects`, `tyr info` and `tyr model` mark such an external "read-only
from here"; a running `tyr webui` or `tyr mcp --port` takes a change of the key at its
next start. It guards against a change by mistake; it is not access control.

## Links into another project

A link names its target's project by id. The other project is never changed from here:

```xml
<tyr-link type="satisfies" target="b87445d4-…" project="acme/customer-reqs"/>
```

Link rules name the other project's item types as `<project id>:<type>`, or
`<project id>:*` for any of them, as targets:

```yaml
links:
  - name: satisfies
    from: sys_req
    to: acme/customer-reqs:customer_req
    direction: up
    require_incoming: true     # every customer requirement there is satisfied here
```

```sh
tyr list --project customer-reqs       # what can be linked to (the id's last part is enough)
tyr link SYS-BRK-1 CUS-BRK-1           # found in the other project; writes project="…"
tyr link SYS-BRK-1 customer-reqs:REQ-7 # PROJECT:REF when several projects match
tyr trace SW-BRK-1 --up                # crosses into the other project
tyr show CUS-BRK-1                     # its text, and what links to it from here
```

`show`, `trace` and `list --linked-to` follow links across projects in both directions;
an item of another project is marked with its project id. `list`, `coverage` and `check`
are about this project, with two exceptions that the rules ask for: `check` verifies
every link into an available project (the target exists, is not obsolete, and the link is
allowed), and a `require_incoming` rule on an external type counts that project's items,
so `check` and `coverage` report those that nothing here links to.

When a project is not available, `check` gives one `external-unavailable` warning with the
number of links it could not check (`--strict` fails on it). `coverage` and `info` do not
count what lies there as covered: a rule on that project's item types reads `not checked`,
items whose link goes into it are left out of the counts, and each such rule and the last
line say `not checked: links into PROJECT (not available)`. Use `tyr check
--require-externals` in CI and for releases, where every link must have been checked.

A project that states which part of another it uses in selection items (an item type
marked `selection: true`, see [Selections](items.md#selections)) also gets a
`link-outside-selection` warning for a link into that project to an item no selection item
selects, such as a need allocated to a function of a product the project does not have.
Links into a project no selection selects from are not checked so. [Product
lines](product-lines.md) tells the whole story.

`examples/brake` and `examples/brake-customer-reqs` show this: two projects with different
models side by side, the first linking into the second.

**Git worktrees and several agents.** In one repository, `path:` is relative, so every
worktree sees its own copy and nothing needs configuring. With separate repositories, put
the worktrees that belong together in one folder with a `tyr-projects.yml` (or run
`tyr projects add --local` in each), or set `TYR_PROJECTS` for the session. Both win over
your machine-wide file, so several agents can work on different branches of the same
projects at once. Keep `tyr-projects.yml` out of version control unless every checkout
has the same layout.
