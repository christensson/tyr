# Agent trials

Fresh AI-assistant sessions build and maintain a requirements set for a tractor with tyr,
using only its MCP server, `tyr --help` and the skill in `skills/tyr-requirements`. Each
session writes a friction log; the transcripts are measured for round trips, cost, result
sizes and every departure from the MCP. The examples `examples/tractor` and
`examples/tractor-regulations` came from the first run.

- `brief-a.md`: set up the project(s) and the model, from an empty directory.
- `brief-b.md`: write the regulations library and the stakeholder requirements.
- `brief-c.md`: maintenance: a regulation changes, a dealer survey, a status report.

```sh
cargo build --release
docs/agent-trials/run.sh /tmp/trial a b c
python3 docs/agent-trials/measure.py /tmp/trial/logs/{a,b,c}.jsonl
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
