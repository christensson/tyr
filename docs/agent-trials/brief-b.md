You are a requirements engineer. Our company is going to build a mid-size agricultural
tractor, for the EU market first and other markets later. A colleague has set up two tyr
projects (tyr is a plain-text requirements management tool):

- ./tractor: the product's requirements.
- ./regulations: a library of regulations and standards and the obligations in them, which
  the tractor project links into.

One MCP server, `tyr`, opened on ./tractor, serves both.

Each has a tyr-model.yaml and one or two sample items per type. Learn tyr from the MCP
tools (and, if you must, `tyr --help`). Do not look for tyr's source code or documentation
elsewhere on this machine.

Your task: write the top of the requirements set, and stop there.

1. In ./regulations: the regulations and standards that matter for an EU agricultural
   tractor (type approval, braking, roll-over protection, operator safety and noise,
   emissions, functional safety of control systems, ISOBUS, cybersecurity and whatever else
   you judge relevant), about 8 to 10 documents, each with its main obligations, about 25
   obligations in all. You write from memory: say so in the item where a clause number or
   limit value must be verified against the source.
2. In ./tractor: the stakeholder requirements, about 40 in all:
   - customers: farmers who buy it, operators who drive it, dealers, service technicians;
   - our company: producibility, profitability and cost, serviceability and aftersales,
     brand;
   - authorities: the obligations we take on, linked to the items in ./regulations.
   Good requirements: one need each, verifiable, with rationale and a source, no design.
   Organise them in documents a person would want to read (sensible files, a title and a
   short introduction per document, sections where it helps).
3. Do NOT write system, subsystem or discipline requirements. The sample ones may stay or
   go, as you judge. If the model's rules then complain, decide what to do and explain.
4. Review your work: read the set back, check coverage and consistency, fix what you find.
   If the model itself should change, change it and say why.

Rules of the exercise:
- Use the MCP tools first. Whenever you fall back to the `tyr` command line or to writing
  or editing a file by hand, note it with the reason the MCP was not enough.
- Finish with the check clean in both projects, or with every remaining diagnostic
  explained.
- Write ./FRICTION-B.md at the end: (1) what you produced, in a few lines; (2) a numbered
  friction log: everything about tyr's MCP tools that was missing, confusing, slow,
  wasteful (large or repetitive results, many calls for one job), needed a retry or made
  you leave the MCP, with the exact tool and message; (3) what you would want from the
  tools or from written guidance to do this job with fewer calls and less reading.
