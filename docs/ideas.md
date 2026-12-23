# Ideas not started

Wishes noted for later, none of them planned. A change that takes one up adds a
stakeholder requirement for it first (AGENTS.md "Every change").

- A trace matrix report; baselines; ReqIF and CSV; importing JUnit results without tags.
- **A status that a text change resets** (agent trial finding 20): opt-in on the status
  field. tyr records the item's fingerprint when the status is set, and `tyr check` warns
  `changed-since-status` when the text changed after.
- **Coverage per value of a field** (`tyr coverage --group-by asil`), as `tyr events
  --group-by` counts the results of a run (ADR 0050).
