"""Measure a headless session's stream-json log: round trips, time, cost, tool use,
result bytes, departures from the MCP and tool errors."""
import json
import sys
from collections import Counter


def measure(path):
    calls = {}
    names = Counter()
    result_bytes = Counter()
    errors = []
    departures = []
    final = {}
    for line in open(path):
        try:
            o = json.loads(line)
        except ValueError:
            continue
        if o.get("type") == "result":
            final = o
        m = o.get("message")
        if not isinstance(m, dict) or not isinstance(m.get("content"), list):
            continue
        for c in m["content"]:
            if c.get("type") == "tool_use":
                calls[c["id"]] = c
                names[c["name"]] += 1
                n, inp = c["name"], c.get("input", {})
                if n in ("Edit", "Write") and "FRICTION" not in inp.get("file_path", "") \
                        and "STATUS" not in inp.get("file_path", ""):
                    departures.append(f"{n} {inp.get('file_path', '')}")
                if n == "Bash":
                    departures.append(f"Bash {inp.get('command', '')[:100]}")
            elif c.get("type") == "tool_result":
                use = calls.get(c.get("tool_use_id"), {})
                content = c.get("content")
                size = len(json.dumps(content)) if content is not None else 0
                result_bytes[use.get("name", "?")] += size
                if c.get("is_error"):
                    text = content if isinstance(content, str) else json.dumps(content)
                    errors.append(f"{use.get('name')}: {text[:160]}")
    mcp = sum(v for k, v in names.items() if k.startswith("mcp__"))
    print(f"== {path}")
    print(f"round trips {final.get('num_turns')}  time {final.get('duration_ms', 0) / 60000:.1f} min"
          f"  cost ${final.get('total_cost_usd', 0):.2f}")
    print(f"tool calls {sum(names.values())} (MCP {mcp})  result bytes MCP "
          f"{sum(v for k, v in result_bytes.items() if k.startswith('mcp__')) / 1000:.0f} kB,"
          f" all {sum(result_bytes.values()) / 1000:.0f} kB")
    print("by tool:", ", ".join(f"{k.replace('mcp__', '')}={v}" for k, v in names.most_common()))
    print("bytes by tool:", ", ".join(f"{k.replace('mcp__', '')}={v // 1000}k"
                                      for k, v in result_bytes.most_common(8)))
    print(f"departures ({len(departures)}):")
    for d in departures:
        print("  ", d)
    print(f"errors ({len(errors)}):")
    for e in errors:
        print("  ", e)


for p in sys.argv[1:]:
    measure(p)
