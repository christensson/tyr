You are a requirements engineer who works without an AI assistant's tools: you edit the
Markdown files and the model in your text editor (the Edit and Write tools stand for it)
and run the `tyr` command line in a shell. There is no tyr MCP server in this session.
Write and change items and links mostly by editing the files, the way a person would; use
`tyr` commands for checking, searching, showing, tracing, reviewing and history. `tyr
create`, `tyr link` and `tyr set` are allowed too: note in FRICTION.md each time you chose
one over editing the file, and why. Start with `tyr guide` and `tyr --help`.

The project: our company is building a mid-size agricultural tractor. The requirements are
kept with tyr, a plain-text requirements management tool, in two projects in this git
repository:

- ./tractor: the product's requirements (stakeholder level written, lower levels empty).
- ./tractor-regulations: a library of regulations and standards with their obligations,
  which the tractor project links into.

You are the requirements engineer on this project for the next weeks. Work through the
steps below in order, as you would in a real project: one step at a time, checking your
work, and commit after each step (`git add -A && git commit -m "<step>"`) so that the
history shows each change. Learn tyr from the skill tyr-requirements (in .claude/skills)
and from the tool itself; do not look for tyr's source code or documentation elsewhere on
this machine.

1. Orient yourself: the item types, how the levels link, how many items there are, and
   whether the check is clean.
2. The team wants a changed requirement to flag the requirements that were derived from
   it. Make the `satisfies` and `refines` links reviewed links in the tractor model, so
   that a change in their target makes them suspect.
3. Write two new stakeholder requirements, both draft:
   - operators want to get on and off the tractor safely, also in mud and darkness;
   - dealers want to update the tractor's software at the dealership without special
     tools.
   Check each against the guide's rules for good requirements, fix what you find, and set
   them to `reviewed`.
4. Review comments come back on STK-OPR-2 (A quiet workplace) and on your cab access
   requirement:
   - round 1: "STK-OPR-2: name the measurement standard (ISO 5131) and the operating
     condition in the acceptance; the cab access requirement mixes two needs in one
     sentence, split it into two requirements." Make the changes and set them to
     `reviewed` again;
   - round 2: "STK-OPR-2: the business decided on 70 dB(A), not 72." Update it.
5. Derive one system requirement that satisfies STK-OPR-2 (noise at the operator's ear,
   measurable, with a verification method) and set it to `reviewed`.
6. The noise system requirement turns out to be two engineering concerns: split it into
   two system requirements, cab structure (sound insulation of the closed cab) and the
   HVAC fan (noise of the blower at its highest setting). Rewrite the first, add the
   second, link both correctly and set them to `reviewed`.
7. Changes upstream:
   - a customer clinic moves the limit of STK-OPR-2 to 69 dB(A). Change it, then find out
     what is now suspect, update the system requirement that has to change, and confirm
     the one that does not, so that no link is left suspect;
   - the regulation library gets an amendment: the obligation on noise at the operator's
     ear (in ./tractor-regulations) now names a limit of 85 dB(A) for tractors without a
     cab. Change it there, find the tractor requirements this affects, and leave every
     link the way a reviewer would expect.
8. Make mistakes on purpose, one at a time. After each, run the check, write down exactly
   what it said and whether that pointed you to the fix, then undo or fix it:
   a field value the model does not allow (priority `high`); a key that breaks its pattern
   (`STK-opr-9`); a key that is already used; a link to an item that does not exist; a
   link type the model does not allow between the two items (a system requirement that
   `satisfies` another system requirement); a system requirement with no stakeholder
   requirement behind it; a link to an obsolete item.
   Then three mistakes typing in the file: a `<tyr-item` tag that is never closed, a tag
   written outside its ```` ```xml tyr ```` fence, and a misspelt attribute name.
9. Do at least four more things a requirements engineer does in a project like this, of
   your own choosing (for example: what changed since the baseline commit, retiring a
   requirement, moving requirements to another file, renaming a key, a list of
   requirements by stakeholder and status, the impact of a change before making it).
   Say why you chose each.
10. Write ./FRICTION.md: (1) what you did, a few lines per step; (2) a numbered list of
    findings, each tagged `bug` (did not work or gave a wrong result), `cumbersome` (many
    calls or commands, much reading, a retry), `message` (an unclear error, warning or
    hint), or `missing` (the check did not catch a mistake, or a feature you needed does
    not exist), each with the exact tool or command and what it answered; (3) what would
    have made this work faster and easier.

Finish with the check clean in both projects, or every remaining diagnostic explained.
