#!/usr/bin/env bash
# Run the agent trials: fresh headless Claude Code sessions that use tyr only through its
# MCP server and `tyr --help` (e: files and the command line only; f: the MCP in file mode). a–c each start from the
# state the session before left; d and e from copies of the examples.
#
#   docs/agent-trials/run.sh WORKDIR [a|b|c|d|e|f]   (parallel runs need separate WORKDIRs)
#
# WORKDIR must be outside this repository (the agents must not find tyr's sources). The
# sessions run with --setting-sources project and --no-session-persistence, so no user
# memory or settings reach them. Measure a run with:
#   python3 docs/agent-trials/measure.py WORKDIR/logs/a.jsonl
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)
case "$work/" in "$repo/"*) echo "WORKDIR must be outside the repository" >&2; exit 2 ;; esac
mkdir -p "$work/bin" "$work/logs"
cp "$repo/target/release/tyr" "$work/bin/tyr"
tyr="$work/bin/tyr"
export PATH="$work/bin:$PATH"

skill() { mkdir -p "$1/.claude/skills" && cp -r "$repo/skills/tyr-requirements" "$1/.claude/skills/"; }
# One server per session, opened on the tractor project; it serves the projects the tractor
# links into too, writable (ADR 0013).
# A third argument adds a flag (f: --files).
server() { printf '"%s":{"command":"%s","args":["-C","%s","mcp","--write-externals"%s]}' "$1" "$tyr" "$2" "${3:+,\"$3\"}"; }
session() { # name, dir, mcp config, extra allowed tools...
  local name=$1 dir=$2 config=$3; shift 3
  (cd "$dir" && claude -p "$(cat "$here/brief-$name.md")" --mcp-config "$config" \
    --strict-mcp-config --setting-sources project --permission-mode acceptEdits \
    --allowedTools "$@" "Bash(tyr:*)" "Bash(ls:*)" "Bash(cat:*)" Read Write Edit Glob Grep Skill \
    --output-format stream-json --verbose --no-session-persistence \
    < /dev/null > "$work/logs/$name.jsonl" 2> "$work/logs/$name.err")
}

for s in "${@:2}"; do
  case $s in
  a) # Set up the project(s) and the model, from an empty directory.
    mkdir -p "$work/a/tractor"; skill "$work/a"
    echo "{\"mcpServers\":{$(server tyr "$work/a/tractor")}}" > "$work/mcp-a.json"
    session a "$work/a" "$work/mcp-a.json" mcp__tyr "Bash(mkdir:*)" ;;
  b) # Write the regulations library and the stakeholder requirements, from a's result.
    mkdir -p "$work/b"; cp -r "$work/a/tractor" "$work/a/regulations" "$work/b/"; skill "$work/b"
    echo "{\"mcpServers\":{$(server tyr "$work/b/tractor")}}" > "$work/mcp-b.json"
    session b "$work/b" "$work/mcp-b.json" mcp__tyr ;;
  c) # Maintenance in a git repository: a regulation changes, a survey, a status report.
    mkdir -p "$work/c"; cp -r "$work/b/tractor" "$work/b/regulations" "$work/c/"; skill "$work/c"
    sed -i 's/^vcs: none.*/vcs: git/' "$work/c/tractor/tyr-model.yaml" "$work/c/regulations/tyr-model.yaml"
    (cd "$work/c" && git init -q && printf '.claude/\n' > .gitignore && git add -A \
      && git -c user.name=trial -c user.email=trial@example.invalid commit -qm "First draft")
    echo "{\"mcpServers\":{$(server tyr "$work/c/tractor")}}" > "$work/mcp-c.json"
    session c "$work/c" "$work/mcp-c.json" mcp__tyr \
      "Bash(git status:*)" "Bash(git diff:*)" "Bash(git log:*)" ;;
  d|e|f) # A working cycle on the examples: write, review, refine, suspect links, mistakes.
    # d through the MCP, e by editing files and the command line (no MCP server), f by
    # editing files with the MCP in file mode (ADR 0017).
    mkdir -p "$work/$s"; skill "$work/$s"
    cp -r "$repo/examples/tractor" "$repo/examples/tractor-regulations" "$work/$s/"
    (cd "$work/$s" && git init -q && printf '.claude/\n' > .gitignore && git add -A \
      && git -c user.name=trial -c user.email=trial@example.invalid commit -qm "Baseline")
    git=("Bash(git add:*)" "Bash(git commit:*)" "Bash(git status:*)" "Bash(git diff:*)" "Bash(git log:*)")
    if [ "$s" = d ]; then
      echo "{\"mcpServers\":{$(server tyr "$work/d/tractor")}}" > "$work/mcp-d.json"
    elif [ "$s" = f ]; then
      echo "{\"mcpServers\":{$(server tyr "$work/f/tractor" --files)}}" > "$work/mcp-f.json"
    else
      echo '{"mcpServers":{}}' > "$work/mcp-e.json"
    fi
    (export GIT_AUTHOR_NAME=trial GIT_AUTHOR_EMAIL=trial@example.invalid \
       GIT_COMMITTER_NAME=trial GIT_COMMITTER_EMAIL=trial@example.invalid
     session "$s" "$work/$s" "$work/mcp-$s.json" mcp__tyr "${git[@]}") ;;
  esac
done
