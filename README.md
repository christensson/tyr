# tyr: Type Your Requirements

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/tyr-logo-dark.svg">
  <img src="docs/tyr-logo.svg" alt="tyr: Type Your Requirements" height="48">
</picture>

`tyr` manages requirements as plain text. Requirements, tests and other items are
`<tyr-item>` nodes in Markdown files and in source-code comments, next to the code
they describe. A model file at the project root says which item types, fields and links
are allowed, and `tyr` checks, lists, traces and edits the items against it.

tyr needs no version control. With `vcs: git` in the model it reads the history for
change impact, logs and diffs, and never commits. It runs on Linux, macOS and Windows.

**What tyr does**

- **Requirements next to the code:** items in Markdown and in the comments of
  [16 languages and any you declare](docs/guide/items.md), checked against
  [your model](docs/guide/model.md).
- **Traceability:** [`trace`](docs/guide/commands.md), coverage of the links your rules
  require (`check`, `info`, `coverage`), [queries](docs/guide/commands.md#queries), the
  next free key for new items.
- **Change impact and history** (with git):
  [`impact`, `log -p` and `diff`](docs/guide/review-and-history.md#version-control), by
  field, link and word; [reviewed links](docs/guide/review-and-history.md#reviewed-links)
  that turn suspect when what they point to changes.
- **A terminal UI and a web UI:** Browse, Document, Search, Check, Review, Impact, Log and
  Model perspectives [in the terminal](docs/guide/terminal-ui.md) and the same
  [in your browser](docs/guide/web-ui.md), with mouse and keyboard.
- **Several projects:** [link into another tyr project](docs/guide/several-projects.md),
  in the same repository or another one, with git worktrees and several agents at once, and
  take its item types, link types, field types and events into your model.
- **Test results:** [read what a run wrote](docs/guide/events.md) and see each
  requirement's status.
- **Product lines:** [one configurable product, several
  projects](docs/guide/product-lines.md), each judged on its part.
- **Scriptable:** JSON from every command, described by `tyr schema`; an
  [MCP server](docs/guide/mcp-server.md) for AI assistants;
  [tab completion](#tab-completion).
- **Careful edits:** a change rewrites only what it changes, and checks it
  ([Editing behaviour](docs/guide/configuration.md#editing-behaviour)).
- **Evidence for safety work:** `tyr report` gives a baseline's or a change's evidence in
  one report (Markdown, JSON or one HTML page), `--stamp` names the tyr, model and commit behind a report, and
  `tyr self-test` validates the installed binary
  ([Using tyr in a safety- or security-relevant project](docs/compliance-guide.md)).

(Týr is the Norse god of law, justice and oaths.)

<!-- sample: brake -->

```console
$ tyr check
ok: 8 items, 10 links, 8 references in 7 files; 0 errors, 0 warnings

$ tyr trace SYS-BRK-1 --down
SYS-BRK-1 7712bd70 sys_req  Brake on pedal press  requirements/system/brake.md:11
Downstream
├─ refines ← SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency
│  └─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
└─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
```

## What it enables

tyr is for teams whose requirements must be traced to the design, the code and the tests,
in safety-related work or wherever a customer asks for the trace, and who would rather
keep them beside the code than in a separate database.

- **Requirements reviewed with the code.** A change to a requirement is a change to a
  file, in the same merge request as the code and tests it affects; `tyr impact --base
  main` lists what it touches downstream, and the diff reads word by word.
- **Gates in CI.** `tyr check --strict` fails on a missing link, a suspect link or a
  requirement worded against your rules, and `tyr coverage --strict` on a rule that isn't
  met. Gaps you accept for now stand in a list with their reason ([known
  gaps](docs/guide/model.md#a-rule-that-starts-softly)) and are counted; any other gap never
  reaches the main branch unnoticed.
- **An assistant that writes, a person who decides.** An AI assistant writes items and
  links through the MCP server while you watch in the terminal or web UI, review what it
  wrote, and answer the places it points you to.
- **Several teams, no server.** A customer's requirements, a library of regulations and
  each team's own project link into one another by id, each in its own repository and
  with its own model.
- **A baseline's evidence from the files.** The report of a baseline or a change comes
  from the files and their history, names the tool and model that made it, and comes out
  the same when made again.

## How it works

An item is a tag around text, in a Markdown file or in a comment of the code:

````markdown
```xml tyr
<tyr-item id="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" type="sw_req" asil="D">
```

### Pedal to actuator latency

When the pedal sensor reports a press, the brake software shall command the actuator
within 10 ms.

```xml tyr
<tyr-field name="key">SW-BRK-1</tyr-field>
<tyr-link type="refines" target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6"/>
</tyr-item>
```
````

```cpp
// <tyr-item id="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" type="test">
// Measures the time from a simulated pedal press to the actuator command.
// <tyr-link type="verifies" target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8"/>
// </tyr-item>
void test_pedal_latency() { … }
```

`tyr-model.yaml` at the project's root says which items, fields and links there may be,
and which links every item needs:

```yaml
items:
  - name: sys_req
    files: [markdown]
  - name: sw_req
    files: [markdown]
    fields:
      - {name: key, type: {type: pattern, regex: 'SW-[A-Z]+-\d+'}, required: true, unique: true}
      - {name: asil, type: {type: enum, values: [QM, A, B, C, D]}}
  - name: test
    files: [cpp, py, rust]
links:
  - {name: refines, from: sw_req, to: sys_req, require_outgoing: true}
  - {name: verifies, from: test, to: [sw_req, sys_req], require_incoming: true}
```

`tyr check` reads every file of the project and reports what breaks the model: an unknown
field, a link the model does not allow or that leads nowhere, a requirement without the
test that should verify it. `tyr coverage` counts each rule, `tyr trace` follows the links
up and down, and with git `tyr impact` names what a change may affect. Every write
(`tyr create`, `set`, `link`, …) changes only its own lines and checks the result.

One core does all of this, and every front end goes through it with the same words:

| Front end | Start with | For | Guide |
|---|---|---|---|
| Command line | `tyr --help` | scripts, CI, a quick look | [Commands](docs/guide/commands.md) |
| Terminal UI | `tyr tui` | browsing, editing and reviewing in a terminal | [Terminal UI](docs/guide/terminal-ui.md) |
| Web UI | `tyr webui` | the same in your browser, with a text editor | [Web UI](docs/guide/web-ui.md) |
| MCP server | `tyr mcp` | AI assistants, over stdio or HTTP | [MCP server](docs/guide/mcp-server.md) |

## Install

With a [Rust toolchain](https://rustup.rs), 1.93 or newer, and on Linux a C compiler (`cc`,
which Rust needs there to link anyway):

```sh
cargo install --path crates/tyr
```

Then enable tab completion (below). The history commands
also need `git` on `PATH`. `cargo install --path crates/tyr --no-default-features` builds
the command line alone, without the terminal UI, the MCP server (over stdio and HTTP) and
the web UI.

### Releases

Releases are prepared, but none is published yet; until the first, install from source as
above or use a development build (below). A release `vX.Y.Z` will be on the
[releases page](https://github.com/christensson/tyr/releases) with archives for the same
systems as the development builds, `SHA256SUMS`, the `tyr self-test` report of each target
and their digests (`RESULTS`), the validation bundle and a build provenance attestation;
its notes are its section of [CHANGELOG.md](CHANGELOG.md). Check a download with
`sha256sum -c SHA256SUMS --ignore-missing` (macOS: `shasum -a 256 -c`) and
`gh attestation verify FILE --repo christensson/tyr`, then run `tyr self-test` with it (see
[Validating tyr](docs/validation.md)). The binaries are not code-signed: see below for opening
them on macOS and Windows.

### Development builds

Ready-made binaries of the latest commit on main are on the
[`dev` pre-release](https://github.com/christensson/tyr/releases/tag/dev): Linux (static,
x86_64 and aarch64), Windows (x86_64) and macOS (universal). They are built automatically
from main after CI passes, and each build replaces the one before. They are not official
releases and may be broken. Each includes the web UI (`tyr webui`). Unpack the archive and
put `tyr` on `PATH`. To check a download, compare `sha256sum FILE` (macOS:
`shasum -a 256 FILE`) with its line in `SHA256SUMS`.

The binaries are not signed:

- macOS quarantines a file downloaded in a browser. Run `xattr -d com.apple.quarantine tyr`,
  or try to open it once and then allow it in System Settings → Privacy & Security →
  "Open Anyway". A file downloaded with `curl` is not quarantined.
- Windows SmartScreen may warn when `tyr.exe` starts: choose "More info" → "Run anyway",
  or before unpacking open the zip's Properties and tick "Unblock".

### Tab completion

Completion is dynamic: item types, link types (only those FROM may use), field names and
enum values, and item keys and ids come from the project you are in. For a multiple field it
offers the values after each comma, after `+=` the values the item lacks and after `-=`
those it has.

| Shell | Add to | Line |
|---|---|---|
| bash | `~/.bashrc` | `source <(tyr completions bash)` |
| zsh | `~/.zshrc` | `source <(tyr completions zsh)` |
| fish | `~/.config/fish/config.fish` | `tyr completions fish \| source` |
| PowerShell | `$PROFILE` | `tyr completions powershell \| Out-String \| Invoke-Expression` |
| elvish | `~/.config/elvish/rc.elv` | `eval (tyr completions elvish \| slurp)` |

## Quick start

```sh
tyr init                     # writes a commented tyr-model.yaml
tyr create sys_req requirements/system.md -f key=REQ-SYS-1 --title "Brake on pedal press" \
  --text "The vehicle shall brake when the driver presses the pedal."
tyr create sw_req requirements/software.md -f key=REQ-SW-1 -l REQ-SYS-1 --title "Pedal latency" \
  --text "The software shall command the brakes within 10 ms of a pedal press."
tyr check                    # fails: REQ-SW-1 has no test yet
tyr create test tests/test_brake.py -l REQ-SW-1 \
  --title "Measures the time from a pedal press to the brake command."
tyr check --strict           # ok
tyr coverage                 # each coverage rule, and the items that miss it
tyr trace REQ-SYS-1 --down   # the requirement, what refines it, and its test
tyr tui                      # or tyr webui, in your browser
```

A `\` at the end of a line continues the command; in a Windows shell, write the command on
one line. The test is an item in a comment of `tests/test_brake.py`: write the test's code
below it. Then change `tyr-model.yaml` to your own item types, fields and links
([The model](docs/guide/model.md)). To keep the project in a directory below, such as
`reqs/`, and still start tyr at the top, begin with `tyr init --index reqs`.

`examples/brake` is a small complete project to try the commands on, and
`examples/markdown` a specification of how tyr shows Markdown, each requirement written in
the syntax it describes. `examples/tractor` is the top of a larger requirements set, a model
and 47 stakeholder requirements that an AI assistant wrote through `tyr mcp`, linking into a
regulations library, `examples/tractor-regulations`. `examples/wiper-platform` is a
configurable product whose requirements name the options they need, and
`examples/wiper-vehicle` a vehicle that states its part of it and is judged on the
product's test results for that part ([Product lines](docs/guide/product-lines.md)).

tyr's own requirements are managed with tyr: the [model](tyr-model.yaml) at the repository
root, stakeholder requirements in [reqs/stakeholder](reqs/stakeholder/), software
requirements in [reqs/sw](reqs/sw/), and a `unittest` or `integrationtest` item in a `///`
comment above every test. Run `tyr info` (how far it is), `tyr coverage` or `tyr trace STK-4 --down` in a checkout.

Next: the [user guide](docs/guide/README.md).

## Documentation

**User guide** ([docs/guide](docs/guide/README.md)), for everyone using tyr:

- [Items](docs/guide/items.md): requirements and tests as items in Markdown and source
  comments, an existing document turned into items, references, lists and tables.
- [The model](docs/guide/model.md): `tyr-model.yaml`: item types, fields, links, coverage
  rules, layouts, documents, autolinks and templates.
- [Commands](docs/guide/commands.md): every command and flag, paths, global options, JSON
  and the query language.
- [Review and history](docs/guide/review-and-history.md): reviewed and suspect links,
  impact, log and diff, reports that name their source.
- [Events](docs/guide/events.md): what a run says of the items, such as test results:
  `<tyr-event>` tags in a run's logs, each requirement's status, in a baseline report.
- [Several projects](docs/guide/several-projects.md): linking into other tyr projects,
  in the same repository or another, with worktrees and several agents; definitions taken
  from them.
- [Product lines](docs/guide/product-lines.md): one configurable product, several
  projects, each stating its part and judged on the product's results for that part.
- [Terminal UI](docs/guide/terminal-ui.md) and [Web UI](docs/guide/web-ui.md): the
  perspectives, the keys, editing and reviewing.
- [MCP server](docs/guide/mcp-server.md): tyr for AI assistants, over stdio or HTTP;
  the [guide for assistants](skills/tyr-requirements/SKILL.md) (`tyr guide`).
- [Your configuration, pins and environment](docs/guide/configuration.md): your editor
  and settings, pinned items, how tyr writes beside other writers, environment variables.

**Reference:** [diagnostic codes](docs/diagnostics.md) (every code `tyr check` reports),
[known issues](docs/known-issues.md), [changelog](CHANGELOG.md); `tyr --help`,
`tyr schema`, `tyr model --schema`.

**For teams in safety- and security-relevant projects:**

- [Using tyr in a safety- or security-relevant project](docs/compliance-guide.md): which
  part of the setup carries which evidence, assumptions of use, what tyr does not do.
- [CI checks for tyr](docs/ci-check-setup.md): GitLab and GitHub pipelines for those gates.
- [Validating tyr](docs/validation.md): the classified uses (U2 structure and fields, U3
  coverage, U4 suspect links, U5 reports, U7 outcomes from events), the cases behind each,
  `tyr self-test` on the installed binary, releases, and what is left to the team.
- [How tyr is developed](docs/development-process.md): the process, for an assessor,
  with what it lacks.

**For contributors:** [architecture](docs/architecture.md), the
[decisions (ADRs)](docs/adr/README.md), [AGENTS.md](AGENTS.md) (notes for coding agents, with
one beside most crates and `xtask`),
[ideas not started](docs/ideas.md), the [web UI's plan](docs/plans/web-ui.md) (built; kept
as the record) and the [agent trials](docs/agent-trials/README.md) (how assistants fare
with tyr's MCP server and guide).

## Development

The workspace has four crates: `crates/tyr-core`, the library with all of tyr's logic and
its API; `crates/tyr`, the `tyr` binary with the CLI, TUI and MCP frontends;
`crates/tyr-server`, the web UI's server, also serving MCP over HTTP; and
`crates/tyr-regex`, the core's regular expressions in the browser. The browser app
`crates/tyr-web` and the build tasks `xtask` are workspaces of their own. The binary's
default cargo features are `tui`, `mcp`, `mcp-http` (`tyr mcp --port`) and `webui`. See
[docs/architecture.md](docs/architecture.md) for the design and how to add an operation, a
frontend or a file format. Notes for coding agents are in [AGENTS.md](AGENTS.md), with
skills in `.claude/skills/`; `skills/tyr-requirements` is the skill shipped to users (also
`tyr guide`).

```sh
cargo xtask verify                          # fmt, clippy, test, check --strict, coverage,
                                            # the test results as events; without the steps
                                            # that the change cannot touch (--all: with them)
cargo xtask verify --web --full             # before a merge: also the web UI (its size held
                                            # to the budget) and CI's feature matrix
cargo xtask verify --web --full --all       # before a release: nothing left out
cargo build -p tyr --no-default-features   # CLI only
cargo xtask test-events run default -- --workspace --locked
                                            # one lane of tests, kept in target/tyr-events
cargo xtask test-events --check             # their events per test item, checked
```

`cargo xtask verify` runs clippy and the tests with and without default features in
parallel, the latter in `target/slim`, and prints one line per step; `--jobs N` (or
`TYR_VERIFY_JOBS`) caps its parallel build jobs, by default at 70 % of the cores (with
`--web`, half of them go to the browser app's checks), while each lane's tests run on 8
threads, or its jobs if more (`TYR_TEST_THREADS` to change it). On Linux `--web` also runs
the browser tests, in a headless Chrome of their own; where there is none, it says that they
are left out.
It leaves out, and names, what a change cannot touch: clippy, the lane without default
features and the browser app's clippy and build, when no file changed since `main` is built
into them (a file it does not know, a removed one or a changed `Cargo.toml` runs every step;
so does `--full`), and in the lane without default features, with `--full` too, the tests that
end the same in both builds: the libraries' and most of the command line's. `--all` runs all
of it.
`--web` adds the browser app's checks and quick build, which `--full` replaces with the release
build in 16 units (a third of the time, about 1 % larger) and `--full --all` with the release
build itself; `--full` adds CI's feature matrix,
tyr-core built for wasm32, its dependency rule, and clippy on CI's pinned Rust, also for
Windows and macOS when those targets are installed. Its last step, "test events", turns
the output of the tests it ran and the self-test's events (kept by its test, else from a run
for them) into events per test item in
`target/tyr-events/` (`cargo xtask test-events`) and judges them with `tyr events`,
strictly with `--web` (ADR 0045). What CI runs is in
[How tyr is developed](docs/development-process.md#verification). A signed tag `vX.Y.Z`
makes a release (`.github/workflows/release.yml`; `cargo xtask release-check vX.Y.Z` first, or
`--dry-run` for the version not tagged yet). tyr's own requirements are tyr items under
`reqs/`, and every test is an item that verifies one: `tyr check` and `tyr coverage` must
stay at 100 % coverage. From the first release on, a change to a classified use goes into the
`[Unreleased]` section of [CHANGELOG.md](CHANGELOG.md) under "Classified uses", naming every case
whose `expected.json` it changes; until then changes add no entries.

## License

MIT: see [LICENSE](LICENSE).
