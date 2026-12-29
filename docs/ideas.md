# Ideas not started

Wishes noted for later, none of them planned. A change that takes one up adds a
stakeholder requirement for it first (AGENTS.md "Every change").

- ReqIF and CSV; importing test results (JUnit) that hold no tyr tags (ADR 0044).
- **A status that a text change resets** (agent trial finding 20): opt-in on the status
  field. tyr records the item's fingerprint when the status is set, and `tyr check` warns
  `changed-since-status` when the text changed after.
- **Coverage per value of a field** (`tyr coverage --group-by asil`), as `tyr events
  --group-by` counts the results of a run (ADR 0050).
- `tyr check` for ordinary links (`other.md#limits`) that lead nowhere, as a warning a project
  turns on. Today only the write that breaks one names it (ADR 0053).
- One rule for emphasis in the three renderers (`tyr-web/src/md.rs`,
  `tyr/src/tui/markdown.rs`, `formats/title.rs`), as `tyr-core/src/markdown/inline.rs` has it for
  code, formulas, addresses, links and footnotes: the terminal UI may drop a `*` that is no markup
  in an item's *text*, such as `f(char *p, int *q)`. Titles read it right.
- Markdown that neither UI reads as the code hosts do: links by reference (`[text][ref]`),
  character entities other than `&lt;`, code by indent alone, a quote's paragraph that goes on
  without `>`; and footnotes of a whole document, whose prose is read part by part between items.
- `tyr obsolete ITEM --replaced-by OTHER`: the item that took its place, kept on the obsolete
  one, so that `link-to-obsolete` names it and a command moves the links there. Today the
  message says to link the replacement and leaves it to the reader to know which that is.
