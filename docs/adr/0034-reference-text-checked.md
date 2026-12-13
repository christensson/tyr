# ADR 0034: Reference text is checked against its source

Status: accepted (2026-12). Amends ADR 0003, which only promised a test that each
operation has a command. Amended 2026-12: the reference texts moved from README to the
user guide, `docs/guide/commands.md`, `terminal-ui.md` and `web-ui.md`; the tests are
`commands_doc_follows_help`, `commands_doc_names_every_flag`, `guide_tui_keys` and
`guide_web_keys`.

## Context

The same facts live in several places written by hand: each command's flags in clap and
in README's Commands rows, each UI's keys in its help (`ui::HELP` in the TUI,
`shell::KEYS` in the web UI) and in README's key tables, each argument's meaning in the
core (`api/<op>.rs`) and in clap's help. Doc drift was in 9 of 11 review-fix commits in a
review of 2026-12-09, and touched README in 19 of the 42 such commits after it.

README's rows and key tables say more than their source: links, examples, where a key
works, how flags nest (`[--mcp [--mcp-readonly|--mcp-files] [--port N]]`). They cannot be
produced from the source without losing that. Measured on 2026-12-11, the hand-made
synopses were right: no synopsis named a flag its command lacks; the flags left out were
`--expected` on nine commands (for agents, named once in "Editing behaviour"),
`--readonly` and `--no-mouse` on six `--tui` rows, and `doc --line`. The web keys table
and its help named the same keys; the terminal UI's table lacked `z t`, `z s` and `z v`.

## Decision

- **A reference text that repeats a source in its own words is checked by a test against
  that source.** The guide's Commands rows (`docs/guide/commands.md`) name every flag of
  their command and no flag it lacks (`commands_doc_names_every_flag`); each UI's keys
  table in the guide names the keys of its UI's help, and no key the help lacks
  (`guide_tui_keys`, `guide_web_keys`).
  Exceptions are listed in the test with their reason.
- **A reference text that is the source in another form is generated and checked**, as a
  whole file or between markers, refreshed with `TYR_BLESS=1`: `docs/diagnostics.md`
  and `docs/adr/README.md`, the ADR index, today, the key tables once each UI has one key
  table.
- **A new reference text is generated or checked from the start**, never only copied.
- Flag help against the registry follows the same rule, as a blessed list of differences
  (a later change).

## Alternatives considered

- **Generate the command synopses from clap.** Rejected: they are right today, a
  generator loses their nesting, rewrites about 50 rows and needs argument groups in clap
  only for looks; the test catches the same drift (a flag added, renamed or removed).
- **Generate whole README rows.** Rejected: loses the links and examples.
- **Set clap's help from the operation's schema at build time.** Rejected for now: the
  CLI has its own voice and examples in `--help`.
- **Golden files for command output.** Rejected, as in ADR 0030's context.

## Consequences

- A new flag or key fails the tests until the guide names it, in the same change, as
  AGENTS.md already asks.
- The checks see names, not meaning: a key whose README description is wrong still
  passes, and a flag named only in another command's example counts. Review keeps reading
  the words.
- A key written without backticks in the terminal UI's table is not seen by its check;
  that table writes every key in backticks. A key counts as named when it stands anywhere
  in the table, also in another key's row.
- AGENTS.md names the tests.
