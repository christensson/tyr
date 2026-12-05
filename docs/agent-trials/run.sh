#!/usr/bin/env bash
# Run the agent trials: fresh headless Claude Code sessions that use tyr only through its
# MCP server and `tyr --help`. Each session starts from the state the session before it left.
#
#   docs/agent-trials/run.sh WORKDIR [a|b|c]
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
server() { printf '"%s":{"command":"%s","args":["-C","%s","mcp"]}' "$1" "$tyr" "$2"; }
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
    echo "{\"mcpServers\":{$(server tyr-tractor "$work/b/tractor"),$(server tyr-regulations "$work/b/regulations")}}" > "$work/mcp-b.json"
    session b "$work/b" "$work/mcp-b.json" mcp__tyr-tractor mcp__tyr-regulations ;;
  c) # Maintenance in a git repository: a regulation changes, a survey, a status report.
    mkdir -p "$work/c"; cp -r "$work/b/tractor" "$work/b/regulations" "$work/c/"; skill "$work/c"
    sed -i 's/^vcs: none.*/vcs: git/' "$work/c/tractor/tyr-model.yaml" "$work/c/regulations/tyr-model.yaml"
    (cd "$work/c" && git init -q && printf '.claude/\n' > .gitignore && git add -A \
      && git -c user.name=trial -c user.email=trial@example.invalid commit -qm "First draft")
    echo "{\"mcpServers\":{$(server tyr-tractor "$work/c/tractor"),$(server tyr-regulations "$work/c/regulations")}}" > "$work/mcp-c.json"
    session c "$work/c" "$work/mcp-c.json" mcp__tyr-tractor mcp__tyr-regulations \
      "Bash(git status:*)" "Bash(git diff:*)" "Bash(git log:*)" ;;
  esac
done
