# Ideas not started

Wishes noted for later, none of them planned. A change that takes one up adds a
stakeholder requirement for it first (AGENTS.md "Every change").

- A trace matrix report; baselines; ReqIF and CSV; importing JUnit results.
- **A status that a text change resets** (agent trial finding 20): opt-in on the status
  field. tyr records the item's fingerprint when the status is set, and `tyr check` warns
  `changed-since-status` when the text changed after.
- **Test results as items that link to their tests.** The test runner, or a tool after it,
  writes a result item per test run (verdict, tyr version, commit, environment) that links
  to the test's item, into an artifact kept with the pipeline, not in version control.
  tyr's links and coverage could then show which requirements have passing tests in a
  given baseline. Could be built into tyr or as external tooling; named in
  `docs/compliance-guide.md`.
