# tyr: Type Your Requirements

```
    ╱│╲
   ╱ │ ╲    tyr
     │      Type Your Requirements
```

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
- **Traceability:** [`trace`](docs/guide/commands.md), coverage of the links your rules require
  (`check`, `info`, `coverage`), [queries](docs/guide/commands.md#queries), the next free key for new items.
- **Change impact and history** (with git): [`impact`, `log -p` and `diff`](docs/guide/review-and-history.md#version-control),
  by field, link and word.
- **A terminal UI:** [Browse, Document, Search, Check, Review, Impact and Log](docs/guide/terminal-ui.md) perspectives, an actions menu,
  links that open in your browser, mouse and keyboard.
- **Several projects:** [link into another tyr project](docs/guide/several-projects.md), in the same
  repository or another one, with git worktrees and several agents at once.
- **Scriptable:** JSON from every command, described by `tyr schema`; an
  [MCP server](docs/guide/mcp-server.md) for AI assistants; [tab completion](#tab-completion).
- **Careful edits:** a change rewrites only what it changes, and checks it
  ([Editing behaviour](docs/guide/configuration.md#editing-behaviour)).

(Týr is the Norse god of law, justice and oaths.)

```console
$ tyr check
ok: 8 items, 10 links in 6 files; 0 errors, 0 warnings

$ tyr trace SYS-BRK-1 --down
SYS-BRK-1 7712bd70 sys_req  Brake on pedal press  requirements/system/brake.md:7
Downstream
├─ refines ← SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency
│  └─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
└─ verifies ← 1cb97a70 test  Measures the time from a simulated pedal press …
```

## Install

With a [Rust toolchain](https://rustup.rs), 1.93 or newer:

```sh
cargo install --path crates/tyr
```

Then enable tab completion (see [Tab completion](#tab-completion)). The history commands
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
[Validating tyr](#validating-tyr)). The binaries are not code-signed: see below for opening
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

## Quick start

```sh
tyr init                     # writes a commented tyr-model.yaml; edit it
                             # (tyr init --index reqs: the project in reqs/, opened from here)
tyr create sys_req requirements/system.md --title "Brake on pedal press" -f key=REQ-SYS-1
tyr create sw_req requirements/software.md --title "Pedal latency" -f key=REQ-SW-1 -l REQ-SYS-1
tyr check                    # reports that REQ-SW-1 has no test verifying it yet
tyr tui
```

`examples/brake` is a small complete project to try the commands on, and
`examples/markdown` a specification of how tyr shows Markdown, each requirement written in
the syntax it describes. `examples/tractor` is the top of a larger requirements set, a model
and 47 stakeholder requirements that an AI assistant wrote through `tyr mcp`, linking into a
regulations library, `examples/tractor-regulations`.

tyr's own requirements are managed with tyr: the [model](tyr-model.yaml) at the repository
root, stakeholder requirements in [reqs/stakeholder](reqs/stakeholder/), software
requirements in [reqs/sw](reqs/sw/), and a `unittest` or `integrationtest` item in a `///`
comment above every test. Run `tyr info`, `tyr coverage` or `tyr trace STK-4 --down` in a checkout.

## User guide

The manual is in [docs/guide](docs/guide/):

- [Items](docs/guide/items.md)
- [The model: `tyr-model.yaml`](docs/guide/model.md)
- [Commands](docs/guide/commands.md)
- [Review and history](docs/guide/review-and-history.md)
- [Several projects](docs/guide/several-projects.md)
- [Terminal UI](docs/guide/terminal-ui.md)
- [Web UI](docs/guide/web-ui.md)
- [MCP server](docs/guide/mcp-server.md)
- [Your configuration, pins and environment](docs/guide/configuration.md)

## Self-test of the installed binary

A team that relies on tyr's reports in a safety-related project validates the tool where
it is used: `tyr self-test` runs the binary it is on the validation cases it carries
(`validation/cases`, each a small project with a fault, a near miss and the reports
expected of it), in a directory of its own outside any project, in your CI image or on
your machine. Nothing else is needed: no project, no source, no other program but git for
the change cases.

Each case is run as `check`, `coverage`, `info`, and `report` and `review --list` where
the case expects them, as separate processes with `--format json` and tyr's environment
variables cleared, so that your configuration cannot change a report (a case's `--strict`
goes to `check`, `coverage` and `review --list`, the gates, and to `report` for its
verdict); the whole JSON and
the exit status are compared with the case's, and every case runs twice and must give the
same reports twice. A case that `check --fix` fixes is also fixed on a copy, which must
leave nothing else changed. First a control case whose expected report is wrong in one
line must be found to differ in that line, or the run proves nothing and fails. Three
cases are built when it runs: 1,000 files in a tree 40 directories deep, symbolic links
(not on Windows) and paths it cannot read (not on Windows, not as root); and each change
case's history (`report-change-*`: its base committed in a new git repository, the head
laid over it, then `report --base HEAD` and `--since HEAD`). One a system cannot build
(without git, the change cases) is listed as not run, with the reason, never as passed.
Run it as an ordinary user, as the release's results were made: as root, permissions
deny nothing, so the case of paths it cannot read is not run, and `results_sha256` then
differs from the release's.

The report, Markdown (`--format json` for JSON), names tyr's version and build, the
target, the binary and its SHA-256, the system, the date, the SHA-256 of the cases, the
control's difference, each classified use (U2 structure and fields, U3 coverage, U4
suspect links, U5 reports) with its requirements, their cases and a verdict, and every
case with its title, the requirements it verifies and its verdict (the descriptions are in
`validation/cases.md`), and the known issues of its version as known when it was built
(from [docs/known-issues.md](docs/known-issues.md), which holds the current list). Its
`results_sha256` leaves out the date, duration, paths and system: two runs of one binary
give the same value. The exit status is 0 when it passed,
1 when it did not.

Your own acceptance cases, for the way your model uses tyr, run the same way with
`--cases DIR`: each directory in DIR is a case, a project (its `tyr-model.yaml` and
files) with its `expected.json`, reported apart as team cases; one that fails fails the
run. `expected.json` holds `args`, written by hand (`--strict`, `--unscanned` and
`--require-externals` for `check`, `--type T` and `--rule R` for `coverage`, and paths),
optionally `codes` (diagnostic codes its check must give), and the reports. Write a new
case's project and, if it needs them, `{"args": [...]}`; `--bless` then writes its
reports from the run, and the run does not pass: read them before committing (they are
what the case will hold tyr to), then run without `--bless`. A case that already holds
reports is never changed; an `args` entry no command of a case takes fails the case.

```sh
tyr self-test --out reports     # reports/tyr-self-test-0.2.0-x86_64-unknown-linux-musl.md, .json
tyr self-test --cases acceptance --bless
```


## Tab completion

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

## Validating tyr

A team that relies on tyr's reports in a safety-related project validates the tool in its own
environment: [docs/validation.md](docs/validation.md) says which uses of tyr can be
classified (U2 structure and fields, U3 coverage, U4 suspect links, U5 reports), what tyr
provides for each (the requirements marked with the use, the cases that verify them,
`tyr self-test`, `--stamp` and `tyr report`), how to run it and what is left to the team.
[docs/development-process.md](docs/development-process.md) describes how tyr is developed
and checked, and what that process lacks; [docs/known-issues.md](docs/known-issues.md) lists
the known malfunctions and limits per version, and [CHANGELOG.md](CHANGELOG.md) what changed
in each classified use, version by version.

## Development

The workspace has three crates: `crates/tyr-core`, the library with all of tyr's logic and
its API; `crates/tyr`, the `tyr` binary with the CLI, TUI and MCP frontends; and
`crates/tyr-server`, the web UI's server, also serving MCP over HTTP. The browser app
`crates/tyr-web` and the build tasks `xtask` are workspaces of their own. The binary's
default cargo features are `tui`, `mcp`, `mcp-http` (`tyr mcp --port`) and `webui`. See
[docs/architecture.md](docs/architecture.md) for the design, how to add an operation, a
frontend or a file format, and [docs/adr/](docs/adr/) for the decisions behind it.
Diagnostic codes are listed in [docs/diagnostics.md](docs/diagnostics.md).
Notes for coding agents are in [AGENTS.md](AGENTS.md), with skills in `.claude/skills/`;
`skills/tyr-requirements` is the skill shipped to users (also `tyr guide`), and
`docs/agent-trials/` measures how agents fare with it.

```sh
cargo xtask verify                          # fmt, clippy, test, check --strict, coverage
cargo xtask verify --web --full             # also the web UI (release wasm and its size
                                            # budget) and CI's feature matrix
cargo build -p tyr --no-default-features   # CLI only
```

`cargo xtask verify` runs clippy and the tests with and without default features in
parallel, the latter in `target/slim`, and prints one line per step; `--jobs N` (or
`TYR_VERIFY_JOBS`) caps its parallel build jobs, by default at 70 % of the cores, while
each lane's tests run on 8 threads, or its jobs if more (`TYR_TEST_THREADS` to change
it). `--web` adds the browser app's checks and quick build; `--full` adds CI's feature
matrix, tyr-core built for wasm32, its dependency rule, and clippy on CI's pinned Rust, also for Windows and
macOS when those targets are installed (with `--web`, the app's clippy on that Rust, its
release build on that Rust and its size budgets). CI runs clippy, the tests and the build without
frontends, with `--locked`, on Linux, macOS and Windows on Rust 1.93.1, and on Linux also
fmt, `tyr check --strict --unscanned` and `tyr coverage` on the repository, the tests
without frontends, the feature matrix, tyr-core for wasm32 and its dependency rule; a job checks
the web app's fmt and clippy, builds it with `wasm-opt` and checks its size budgets, and a
non-blocking job runs clippy and the tests on the latest stable Rust; `cargo deny`
checks the dependencies' licences, sources and advisories (`deny.toml`). A signed tag
`vX.Y.Z` makes a release (`.github/workflows/release.yml`; `cargo xtask release-check
vX.Y.Z` first, or `--dry-run` for the version not tagged yet). tyr's own
requirements are tyr items under `reqs/`, and every test is an item that verifies one:
`tyr check` and `tyr coverage` must stay at 100 % coverage. A change to a classified use goes
into the `[Unreleased]` section of [CHANGELOG.md](CHANGELOG.md) under "Classified uses",
naming every case whose `expected.json` it changes.
