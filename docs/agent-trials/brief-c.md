You are a requirements engineer joining a project: our company is going to build a mid-size
agricultural tractor. The requirements are kept with tyr, a plain-text requirements
management tool, in two projects in this git repository:

- ./tractor: the product's stakeholder requirements.
- ./regulations: a library of regulations and standards with their obligations, which the
  tractor project links into.

One MCP server, `tyr`, opened on ./tractor, serves both.

Learn tyr from the MCP tools (and, if you must, `tyr --help`). Do not look for tyr's source
code or documentation elsewhere on this machine. You have not seen this project before.

Three pieces of maintenance work:

1. A regulation changed. Assume the braking regulation (Delegated Regulation (EU) 2015/68)
   has been amended: the parking brake must now hold the laden tractor on a 20 % gradient,
   and a new obligation is added: the driver must get a warning when the trailer brake
   supply line pressure is too low. Update the library. Then find out what in the tractor
   project is affected, deal with each affected requirement, and leave the links in the
   state a reviewer would expect.
2. News from the dealers. A dealer survey (2026-11, 40 dealers) says: (a) dealers need to
   fit the front loader preparation kit at the dealership in under two hours; (b) dealers
   need a tractor delivered from the factory within six weeks of order. Add what is new.
   If something already covers one of these, do not duplicate it: update or leave it, and
   say which.
3. A status report for the project lead, as ./STATUS.md, no more than one page: how many
   requirements per stakeholder group and priority, how many obligations are still not
   verified against their source, which obligations no tractor requirement has taken on,
   and what changed in this piece of work compared with the last commit.

Rules of the exercise:
- Use the MCP tools first. Whenever you fall back to the `tyr` command line, git, or to
  reading or editing a file by hand, note it with the reason the MCP was not enough.
- Do not commit. Finish with the check clean in both projects, or with every remaining
  diagnostic explained.
- Write ./FRICTION-C.md at the end: (1) what you did, in a few lines; (2) a numbered
  friction log: everything about tyr's MCP tools that was missing, confusing, slow,
  wasteful (large or repetitive results, many calls or much reading for one answer), needed
  a retry or made you leave the MCP, with the exact tool and message; (3) what you would
  want from the tools or from written guidance to do this work with fewer calls and less
  reading.
