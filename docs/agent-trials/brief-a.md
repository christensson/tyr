You are a requirements engineer starting a new product project, and you work with `tyr`, a
plain-text requirements management tool. `tyr` is on the PATH, and a tyr MCP server is
configured for the directory `./tractor` (tools named mcp__tyr__*). Learn tyr only from its
MCP tools and from `tyr --help` / `tyr <command> --help`. Do not look for tyr's source code
or documentation elsewhere on this machine.

The project: our company is going to build a tractor (a mid-size agricultural tractor for
the EU market first, other markets later). We need the requirements structure before any
engineering starts.

This session's task: set up the tyr project(s) and the model (tyr-model.yaml), not the
requirements themselves. Think about:
- stakeholder requirements from the customers of the tractor (farmers, operators, dealers,
  service technicians), and requirements from our own company (producibility,
  profitability, serviceability, brand and so on);
- requirements that come from regulations and standards. Decide whether these are their
  own kind of item, or are told apart by a field;
- the tractor has mechanics, electrics/electronics, software, industrial design and other
  domains. Decide which requirement types the model needs for the levels below the
  stakeholder requirements, and how they link upward;
- whether some of this belongs in a separate, external tyr project that the tractor project
  links into. If so, create it as a sibling directory of ./tractor;
- the fields a good requirement needs (for example key, status, priority, source,
  rationale, verification method) and which of them the model should enforce.

We stop at requirements: do not design the tractor. In this session, write at most one or
two sample items per item type to prove the model works, and leave the rest for later.

Rules of the exercise:
- Use the MCP tools first. Whenever you fall back to the `tyr` command line or to writing
  or editing a file by hand, note it, with the reason the MCP was not enough.
- Finish with `tyr check` clean, or with every remaining diagnostic explained.
- Write ./FRICTION-A.md at the end: (1) the model decisions you made and why, in a few
  lines each; (2) a numbered friction log: everything about tyr that was missing,
  confusing, slow, needed a retry or made you leave the MCP, with the exact tool or command
  and the message you got; (3) what you would want from the tool or from written guidance
  to do this faster and with fewer calls.
