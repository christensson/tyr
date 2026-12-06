# Agent trials

Fresh AI-assistant sessions build and maintain a requirements set for a tractor with tyr,
using only its MCP server, `tyr --help` and the skill in `skills/tyr-requirements`. Each
session writes a friction log; the transcripts are measured for round trips, cost, result
sizes and every departure from the MCP. The examples `examples/tractor` and
`examples/tractor-regulations` came from the first run.

- `brief-a.md`: set up the project(s) and the model, from an empty directory.
- `brief-b.md`: write the regulations library and the stakeholder requirements.
- `brief-c.md`: maintenance: a regulation changes, a dealer survey, a status report.
- `brief-d.md`, `brief-e.md`: a working cycle on copies of the examples in git: write,
  two review rounds, refine into one and then two system requirements, suspect links
  after an upstream change and a library amendment, deliberate mistakes, own tasks.
  D works through the MCP; E edits the files and uses the command line (no MCP server).
- `brief-f.md`: the same cycle with the MCP server in file mode (`tyr mcp --files`, ADR
  0017): the session edits the files and uses the tools to read, check and fix.

```sh
cargo build --release
docs/agent-trials/run.sh /tmp/trial a b c
python3 docs/agent-trials/measure.py /tmp/trial/logs/{a,b,c}.jsonl
# D and E start from the examples, not from C. To run them at the same time, give each
# its own WORKDIR (both copy bin/tyr there).
docs/agent-trials/run.sh /tmp/trial d e f
```

## Results

The same briefs, model (claude-fable-5-2) and flags, each session starting from the same
state. "Departures" are file edits and shell commands outside the friction log.

| Session | tyr | Turns | Time | Cost | MCP calls | Departures | Tool results |
|---|---|---|---|---|---|---|---|
| A | 0.2.0 | 36 | 3.7 min | $1.84 | 0 (server did not start) | 34 | 52 kB |
| A | round 1 | 41 | 4.0 min | $2.16 | 21 | 11 (writing the model, the second project) | 50 kB |
| B | 0.2.0 | 153 | 13.2 min | $6.24 | 112 | 30 | 104 kB |
| B | round 1 | 96 | 9.6 min | $4.88 | 82 | 8 (writing the model) | 103 kB |
| C | 0.2.0 | 53 | 2.7 min | $2.52 | 37 | 6 | 146 kB |
| C | round 1 | 43 | 1.9 min | $1.55 | 36 | 0 | 56 kB |
| A | round 2 | 33 | 3.7 min | $1.92 | 24 | 2 (`tyr check` in a shell) | 32 kB |
| B | round 2 | 62 | 7.3 min | $3.53 | 57 | 0 | 53 kB |
| C | round 2 | 38 | 2.0 min | $1.52 | 31 | 0 | 57 kB |

Round 2 serves each session from one server opened on the tractor project, with
`--write-externals` (ADR 0013).

| Session | tyr | Turns | Time | Cost | MCP calls | Departures | Tool results |
|---|---|---|---|---|---|---|---|
| D (MCP) | 3c1528a | 181 | 7.5 min | $3.54 | 134 | 28 (git commits; hand edits to plant mistakes; blank lines) | 123 kB |
| E (by hand) | 3c1528a | 138 | 7.4 min | $3.07 | 0 (none offered) | all: 66 shell, 55 file edits | 116 kB |
| D (MCP) | 29ec302 | 148 | 7.0 min | $3.41 | 119 | 20 (git commits; hand edits to plant mistakes) | 114 kB |
| E (by hand) | 29ec302 | 144 | 7.3 min | $3.26 | 0 (none offered) | all: 80 shell, 52 file edits | 128 kB |
| F (MCP file mode) | 29ec302 | 146 | 7.9 min | $3.63 | 86 | 45 (by design: 25 file edits, git, friction log) | 120 kB |
