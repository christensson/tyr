# Using tyr in a safety- or security-relevant project

This guide is for a team that keeps its requirements in tyr and must show an assessor that
they are managed as Automotive SPICE, ISO 26262 or ISO/SAE 21434 expect. It says which part
of the setup carries which evidence, what each part must do (the assumptions of use), how
far tyr itself can be trusted, and what tyr does not do.

tyr is one part of the evidence, not all of it. If an assumption is not met, the evidence
it names is missing, whatever tyr reports.

Scope and terms:

- Written with ASIL A and B in mind. For ASIL C and D, check the notation the standard
  recommends for safety requirements, the independence of reviews and the qualification
  methods again.
- A **change review** is the host's record of a proposed change: its diff, discussion,
  approvals and pipeline result (a merge request in GitLab, a pull request in GitHub).
- A **baseline** is a protected, signed tag with its archived evidence.
- The **tool owner** is the named person who answers for tyr's version, model and pipeline.
- Examples use git with GitLab or GitHub. tyr reads history only through git; with another
  system set `vcs: none`: checks, coverage, suspect links and the baseline report still
  work, and the change report, `impact`, `diff` and `log` do not.
- Standards are cited by clause family in [one table](#where-the-standards-are-answered).
  Check the exact sub-clause in your copy before you quote it.

## Each part carries its own share of the evidence

<img src="compliance-parts.svg" width="720" alt="The team process sets the rules for every part. Inputs are pinned, read-only, into the product repository. tyr reads the repository; the host keeps it. CI runs tyr as a required check. Reports, approvals and records go to the baseline evidence archive.">

| Part | It provides | Its evidence |
|---|---|---|
| tyr | Permanent ids, typed fields, link rules, trace across levels and repositories, coverage, suspect links, wording checks, reports that name their source, a self-test of the binary | `tyr check`, `tyr coverage`, `tyr report`, `tyr self-test` |
| Version control and host | History, authorship, change reviews, approvals by a second person, code owners, protected branches and tags | Change reviews, approvals, tags, audit events |
| CI | The gate: tyr's checks on every change review and every baseline | Pipeline results, archived reports |
| Team process | Who reviews what, change requests, baselines, how tyr is trusted | Procedures, review records, the tool reports of ISO 26262-8 clause 11 |
| Other tools | Test results, change requests and problem reports, exchange with customers and suppliers | Test reports, tracker records, conversion records |

`tyr impact`, `tyr diff` and `tyr log` help a reviewer; they are not evidence
(tyr does not classify them, see [validation.md](validation.md#the-uses-of-tyr)).

## Assumptions of use

Each assumption is one rule that can be checked. **Why** names the concern, **If not met**
what is lost, **Show** what an assessor is given. The numbers are stable: quote them in
your procedures.

### The tool

**A1. Use a published tyr release, pinned, with its download checked.**
The pin is the file `.tyr-version`. Check the archive against `SHA256SUMS` and its
provenance attestation, and keep the binary and the release's validation bundle in your
own archive. No release is published yet ([Releases](validation.md#releases)): until the
first one, this cannot be met.
- Why: a report must be reproducible, and the tool identified by version.
- If not met: no tool confidence argument. A development build has no version of its own, no
  published self-test result (`RESULTS`) to compare with and no validation bundle, and the
  next build replaces it.
- Show: `.tyr-version` and its history; the stamp in every report (tyr's version and build
  commit).

**A2. Show that your environment gives the release's results.**
Each release runs `tyr self-test` on every target and publishes the results in its
`RESULTS`: that validates the binary. Run `tyr self-test` yourself when the pinned tyr,
the image or its `git` changes, and on every run while the image is not pinned by digest.
It takes about a second. It must pass, and its `results_sha256` must equal the line of
your target in the release's `RESULTS`.
- Why: tyr's results also depend on the `git` it calls and on the file system. A matching
  digest shows that your environment gives the results the release was validated with.
- If not met: the validation was done on the release's systems only, and nothing shows
  that yours behaves the same.
- Show: the release's `RESULTS` and the self-test report of the last change of tyr, image
  or `git`, archived with each baseline.

**A3. The tool owner reads the changelog and watches the known issues.**
Before a version bump: the new version's "Classified uses" in the
[changelog](../CHANGELOG.md). While a version is in use:
[known-issues.md](known-issues.md) on tyr's main branch. Each reading ends in a recorded
decision: no impact, a workaround, or an update. An update is a change request: self-test
and your own cases pass, `tyr check --fix` has rewritten any `old-fingerprint` in a change
of its own, and `tyr report` of one commit is compared between the two versions.
- Why: known malfunctions must be considered for as long as the tool is used. The self-test
  report lists only the issues known when the binary was built.
- If not met: nobody can say why an update was safe, or whether a malfunction found later
  touched an earlier baseline.
- Show: the tool record, one entry per release and per known issue.

**A4. The tool owner approves every change to the model, the list of known gaps, the ignore
files, the CI files and the pin.** (`tyr-model.yaml`, `tyr-known-gaps.yaml`, `.gitignore`,
`.tyrignore`, the pipeline, `.tyr-version`.)
- Why: these are the tool's configuration. A rule set to `warn`, a dropped `review: true`
  or an ignored directory weakens every later check. So does an exception (`except`) or an
  `out_of_scope` rule that is too wide: each has a reason to review. An entry in
  `tyr-known-gaps.yaml` lets the gate pass over a missing link or field: its reason is
  reviewed too. With `uses:` or
  `from:`, part of the model is another project's: moving its pin is a model change too.
  `tyr report --base` lists the model rules a change made weaker; it does not promise to
  find every weakening.
- If not met: a weakened check passes unnoticed, and every later report rests on it.
- Show: the code-owner rule; the approvals of those changes.

**A5. The model demands what your plan demands.**
At least: a unique `key`, a required integrity-level field (an enum), a status field with
`suspect: false`, a link type with a coverage rule for every trace the standard asks for
(up to the source, down to the tests), `review: true` on those link types (A12), and
wording rules (`required_words`, `one_requirement`) on requirement types.
- Why: tyr checks what the model says and nothing more. A trace without a coverage rule is
  never reported as missing; a type without wording rules has only its title checked.
- If not met: "0 errors" says less than it seems to.
- Show: `tyr model`; a table from each demand of your plan to the model rule that holds it.

### Version control and review

**A6. Set `vcs: git`, and keep requirements in the repository of the code and tests.**
- Why: one history and one baseline for requirements, design, code and tests.
- If not met: no change report, and a suspect link cannot name the version it was reviewed
  against.

**A7. Every requirement change is merged through an approved change review.**
No direct push to main. The approver reads the host's diff of the files, and the pipeline's
`tyr report --base` comment: changed requirements as word diffs, those still called
decided though they changed, links made suspect, findings and gaps introduced, model and input
changes. An item made from existing prose is marked "made from the text", with only the changed
words shown.
- Why: the change review is the record of the change and of its review. The host's diff is
  independent of tyr: it is what makes a wrong write by tyr visible.
- If not met: no record of who reviewed what, and tyr's writes go unchecked.
- Show: the change review, with the report comment and the approvals.

**A8. The approver is not the author, and new commits remove approvals.**
- Why: a second person approves the final content.
- If not met: a change is approved by its author, or changed after approval.

**A9. Code owners approve their areas.** For example the safety manager for
`reqs/safety/`, the security manager for `reqs/security/`, the tool owner for A4's files.
- Why: a `status: approved` field is text that anyone with write access can set. The
  protected merge with the owner's approval is the approval.
- If not met: a status field claims an approval nobody gave.

**A10. Main is protected, and every baseline is a protected, signed tag.**
- Why: a baseline must not move. tyr keeps no baseline of its own: `tyr report` at the tag
  is its record, `--since PREVIOUS_TAG` adds what changed.
- If not met: a baseline can move, and its reports stop matching it.

### Inputs from others

**A11. Each input lives in a repository of its own and is pinned here.**
Customer and supplier requirements and a safety manual's conditions of use: a git
submodule, named in `externals` with `path:` and `readonly: true`, with a `require_incoming`
rule on its item type. A new delivery is a change review there, then a submodule bump here.
- Why: the baseline must say which revision of the input it answers, and an unanswered
  input requirement must be an error. The report's manifest names each input's commit; the
  bump's report lists the input's new and changed requirements.
- Or, without a submodule: name the input's `version` in `externals` (a tag or commit), and let the
  gate's `--require-externals` fail for a copy that is another one.
- If not met: nobody can say which revision was answered. (`readonly: true` guards against
  a mistake only; access control is the host's.)

### Links

**A12. `review: true` is set on every link type that needs impact analysis.**
Only fields whose change must not flag links carry `suspect: false` (a status, a change
request reference).
- Why: when a requirement changes, what is derived from it and what tests it must be looked
  at again. A changed text, field or item type makes the links to it suspect.
- If not met: a changed requirement leaves its derived requirements and tests unchecked,
  and nothing reports it.

**A13. A suspect link is confirmed only after reading both items.**
One target at a time (`tyr review ITEM --to TARGET`), in a change review. Never to make the
pipeline green. `tyr review .` only when adopting `review: true`, in a change that says so.
AI assistants connect with `tyr mcp --readonly`. Without it, `tyr_review` refuses a path, a query
and several items without `to`; that is a guard rail, not a lock: an assistant with a shell can run
`tyr review .` itself.
- Why: a fingerprint says that a link was confirmed, not who confirmed it or how (KI-5).
  The change review carries the who; its report lists the reviews done, and
  the baseline's every reviewed link with the commit that recorded it.
- If not met: the fingerprint is a keystroke, not a review.

**A14. A released item is retired with `tyr obsolete`, never deleted, and no key is used
twice.**
- Why: an identifier must mean the same thing for the life of the product.
- If not met: old baselines, test reports and tracker entries point at nothing, or at
  something else.

### CI and baselines

**A15. CI gates every change review and every baseline, and only the pipeline makes
reports.**
Full history, submodules, no path arguments; the checks of
[CI checks](#ci-checks) as a required check.
- Why: a check is evidence only when no merge can pass it by. A report made by hand has no
  known tool, model or commit.
- If not met: a missing link, a suspect link or an unavailable input reaches the baseline.

**A16. The evidence of each baseline is archived, outside the host.**
With the tag: `tyr report --strict --since PREVIOUS_TAG` in Markdown and JSON, clean and green; the
self-test report; the host's export of the approvals and comments of every change review
since the last baseline; the test results, in the report with `--events` (A17). Kept for as
long as the product's records must be kept. At each baseline, one person samples the trace
matrix against the files (a few items per rule, found with `git grep`, not with tyr) and
records it.
- Why: the host keeps approvals in its database, not in git, and records must outlive the
  host. The sample is the check of tyr's coverage that does not rest on tyr.
- If not met: after a host migration the review records are gone.
- Show: the archive of one baseline, opened.

**A17. What tyr does not do is done elsewhere.**
Test results are in tyr when the run writes them as events: the test runner, or a step
after it, writes a `<tyr-event>` per test into its log or XML, CI gates on
`tyr events --strict` and the baseline's report has `--events` ([Events](guide/events.md)). Running
the tests, and keeping their files with the baseline (A16), stay with CI; an item's status
goes one link up (a test's result on what it `verifies`), not further up `refines`.
tyr's own releases do this with tyr's tests: each publishes the events of its commit's
tests and cases, judged per requirement ([development-process.md](development-process.md)).

| Not in tyr | What covers it |
|---|---|
| Rules across a link: "child ASIL not below parent", decomposition (KI-6) | A small reviewed script over `tyr list --full --format json`; the analysis stays a document |
| Change requests and problem reports | The issue tracker; the change review names the change request (`autolinks` show the ids as links) |
| The tool reports of ISO 26262-8 clause 11 | The team, from tyr's material ([Confidence in tyr](#confidence-in-tyr)) |
| ReqIF import and export | A conversion step, reviewed by count and sample; one commit per import |
| Accounts, roles, who may read what | The host. Read access is per repository: requirements that few may read go in a repository of their own (an external) |
| Requirements still in prose | `tyr doc --all` lists Markdown files without items; `tyr create --prose` makes items of their text |

- Why: an assessor asks for each of these.
- If not met: gaps in test evidence, change control and tool confidence.

## Confidence in tyr

ISO 26262-8 clause 11 asks the team to classify each use of a tool (tool impact TI, tool
error detection TD, giving a tool confidence level TCL) and to qualify the tool from TCL2
up. tyr's [validation.md](validation.md) is written for this. The classification is yours;
the table is the one this guide's setup supports.

| Use | What could go wrong | What catches it without tyr | TI | TD | TCL |
|---|---|---|---|---|---|
| U1 writes (every command that writes: `create`, `set`, `link`, `move`, `delete`, `review`, `edit`, `check --fix`, …; the UIs) | tyr writes something other than asked | The approver reads the host's diff of every changed line (A7) | 2 | 1 | 1 |
| U2 structure and fields (`check`) | An invalid item passes; a file is not read | The approver sees a changed item; nothing for an unchanged or unread one | 2 | 2 | 2 |
| U3 coverage (`coverage`, `check`) | A missing link is counted as present | The baseline's trace sample (A16); nothing at a change | 2 | 2 | 2 |
| U4 suspect links (`check`, `review --list`) | A changed target does not flag its links | The approver sees the target change in the host's diff and can find its links with `git grep` | 2 | 2 | 2 |
| U5 reports (`report`; the JSON and `--stamp` of `check`, `coverage`, `info` and `review --list`) | A report is incomplete or wrong | Change report: the host's diff beside it. Baseline report: the trace sample | 2 | 2 | 2 |
| U6 reading (`show`, `trace`, TUI, web UI, MCP) | A view shows something wrong | No evidence and no approval rests on a view | 1 | – | 1 |
| U7 outcomes from events (`events`, `report --events`) | A requirement passes though a test failed or did not run | The test runner's own summary, for a failure; nothing for a run that stopped or never came unless the model names the runs (`expect_each`, KI-13), nor for a pass older than its requirement's wording where tyr does not know the run's version (KI-14) | 2 | 2 | 2 |

How to read it:

- **Plan for TCL2 for U2–U5 and U7.** In these uses a false "all fine" from tyr is caught by
  people only in part: the gate itself rests on tyr.
- **TCL1 for U1 and U6 holds only with A7** (the approver reads the host's diff, not only
  tyr's report) **and A15** (evidence comes from the pipeline, never from a UI).
- **TCL1 for everything is not defensible with this setup.** It would need a second,
  independent check of each result that matters (for U2 and U3: a reviewed script that
  counts the tags and recomputes coverage from the raw files, compared in CI). U4 and the
  baseline report would still rest on tyr. Such a script is a good extra; it does not
  remove the qualification.
- **`tyr self-test` is not a detection measure.** It shows that the tool works
  (qualification); it does not detect a wrong result on your project. Do not count it
  towards TD.
- If your assessor rates a use TD3 (TCL3): at ASIL A and B the standard's tables recommend
  the same methods for TCL2 and TCL3, so the qualification below still fits. Check the
  tables in your copy.

**Qualification: validation of the tool (method 1c), supported by the development process
(1b).**

- 1c is what carries it. The three things the method asks for, and where they are:
  the tool meets its specified requirements (tyr's `reqs/sw/`, each marked with its `uses`,
  each with at least one validation case that `tyr self-test` runs on your system);
  malfunctions are analysed (the known issues, each with its uses, versions and
  workaround); anomalous conditions are examined (cases for unreadable paths, symbolic
  links, deep trees, files that are not UTF-8, unavailable inputs).
- 1b is support only. [development-process.md](development-process.md) describes the
  process with evidence for each claim, and its gaps: one maintainer, no independent
  review, no assessed process. The standard's method expects an assessed process, so do
  not claim 1b as met. Say so in your rationale: the tables rate 1b above 1c at ASIL A to
  C, and choosing 1c needs this reason.
- 1a (confidence from use) and 1d (developed to a safety standard) are not available.

**What stays the team's:**

- The classification (the *software tool criteria evaluation report*) and the
  qualification (the *software tool qualification report*): your uses, your TI, TD and TCL,
  your rationale for the methods.
- The release's `RESULTS` and the self-test in your environment (A2), archived with each
  baseline (A16).
- Cases for your own model and calls: `tyr self-test --cases DIR`. tyr's cases use small
  models; a model feature you rely on that no case of tyr shows needs a case of yours.
  `--bless` writes the expected reports of a new case; read them before you commit them.
  Team cases change the digest, so compare the digest of a run without them.
- The changelog and the known issues (A3). Report what you find in tyr's
  [issue tracker](https://github.com/christensson/tyr/issues), naming the use.

## CI checks

The pipeline installs the pinned release and fails on a non-zero exit. Ready pipelines for
GitLab and GitHub are in [CI checks for tyr](ci-check-setup.md).

| Command | When | What it shows |
|---|---|---|
| `tyr self-test` | when tyr, the image or `git` changes; every pipeline while the image is not pinned by digest | The binary gives the expected reports here; its digest equals the release's (A2) |
| `tyr check --strict --require-externals --unscanned` | every pipeline; **the gate** | Every item valid, every required link present or a known gap, no link suspect or unreviewed, every input found, the wording rules hold, and no tag in a file the scan skips by its extension |
| `tyr events --strict RESULTS…` | every pipeline that runs the tests, on their result files | Each requirement's status from this run's results. Fails unless every test with a result passed and every requirement passed, on this commit; a requirement without a test fails too. Only the model's own rules excuse one, with their reason: `out of scope` and `no link needed` |
| `tyr coverage --strict` | every pipeline | Each rule as a sentence with its numbers, for the record. Fails on every missing link that isn't a known gap, on a rule without items, on an input that is unavailable, on a file or tag that could not be read, whose items are in no count, on a copy of another project that is not the version the model names, and on an item covered only through a test that isn't there (`no-test-function`). Known gaps (`tyr-known-gaps.yaml`) are counted with their reason, and no rule reads covered by them; gate a release with `tyr known-gaps --strict`. The check above already fails on a missing link; this adds that no rule is over zero items |
| `tyr report --base MERGE_BASE` | change review | The change: word diffs, impact, links made suspect, findings and gaps introduced and closed, reviews done, model and input changes. Posted as a comment, replaced on every push |
| `tyr report --strict --since PREVIOUS_TAG --events 'RESULTS/*.log'` | baseline tag | The baseline, judged as the gates above judge it: manifest, a verdict per gate, every item with its hash, a trace matrix per rule, open findings, what changed since, and the test results with each result file's SHA-256. With `--head TAG` the same later, from any checkout |

- `tyr coverage` and `tyr review --list` exit 1 with `--strict` when something is
  incomplete, and 0 without it. `tyr report` exits 0 whatever it finds (2 when it cannot be
  made, such as for an unknown revision): it is a record, not a gate.
- `--unscanned` does not look into hidden or ignored paths, binary files, or past the
  first MiB of a file (KI-3). That is why A4 puts the ignore files under the tool owner.
- `--stamp` adds to `check`, `coverage`, `info` and `review --list` which tyr, model and
  commit made the result; `tyr report` always carries it.
- The same binary on the same commit, with the same options and the same copies of the other
  projects, gives the same report, byte for byte: a report has no date. Its manifest names the
  options (`options`) and the commit of each copy. Rerunning an old baseline with the archived
  binary is a check you can make.

## Host settings

Feature names change, and some need a paid tier: check your own instance.

| Setting | GitLab | GitHub | For |
|---|---|---|---|
| [ ] Changes only through review | Protected branch: no direct push | Ruleset: require a pull request | A7 |
| [ ] A second person approves | Approval rules; prevent approval by the author and by committers | Required approving reviews | A8 |
| [ ] Approval is of the final content | Remove approvals when commits are added | Dismiss stale approvals; require approval of the most recent push | A8 |
| [ ] Owners approve their areas | CODEOWNERS, code owner approval required | CODEOWNERS, "require review from code owners" | A4, A9 |
| [ ] tyr's check is required | Pipelines must succeed; merged results pipelines | Required status checks; branch up to date | A15 |
| [ ] The combined result is checked | Merge trains | Merge queue | A15 |
| [ ] Baselines cannot move | Protected tags; signed tags | Tag rulesets; signed tags | A10 |
| [ ] Author identity, where your customer or standard asks for it | Signed commits; reject unsigned commits | Require signed commits | A7 |
| [ ] Inputs pinned | A submodule per input | A submodule per input | A11 |
| [ ] Evidence with the tag | Release with assets | Release with assets | A16 |
| [ ] Review records exported | Approvals and comments through the API | Approvals and comments through the API | A16 |
| [ ] Changes to these settings are logged | Audit events | Audit log | all |

Other hosts (Gerrit, Azure DevOps, Gitea, Forgejo, Bitbucket) have the same controls under
other names. The argument does not change: tyr's checks run in the gate, the host decides
who may merge, and the pipeline archives both.

## Known limits of tyr

The list is [known-issues.md](known-issues.md) on tyr's main branch: items `KI-n`, each
with the uses and versions it affects and its workaround. Read it for the version you pin
(A3). How this guide's setup answers those known today:

| Known issue | Answered by |
|---|---|
| KI-1: symbolic links are not followed | `--unscanned` in CI reports them; requirement files as plain files |
| KI-2: nested projects are not read | Run the gate in each project, or make it an external (A11); `--unscanned` names only one whose model does not load |
| KI-3: hidden and ignored paths are never searched | Requirement files outside them; the ignore files under the tool owner (A4) |
| KI-5: a fingerprint does not record who reviewed | The change review's approval (A8, A13) |
| KI-6: rules cannot read a linked item's fields | A reviewed script (A17) |
| KI-7: coverage limited to paths | CI passes no paths (A15) |
| KI-9: an exception's query counts links of other projects by name | Write exceptions over a field of the item; the tool owner approves them (A4) |
| KI-10: two projects with one id are taken for the same | An id of its own for each project; the gate in every project (A15) |
| KI-11: an item in a blockquote is read with the quote's marks | `check --strict` in the gate fails on its warning (A15) |
| KI-13: a run that stopped or never came is not missed | `expect_each` in the model, and all files judged together with `--strict`; without it, each run's file wrapped in its source tag, present, and judged alone, then all together (A15); the runner's own exit status |
| KI-14: a pass is not always known to be of the present wording | `check --strict` and `events --strict` in one pipeline, on committed files, with the commit in every source (A15); read the diffs of the files a change report names `Outside of items`, and the code's own diff, which no report of tyr mentions |
| KI-20: links are judged against the copy of the other project that is there | Its `version` in the model, or a submodule (A11); `--require-externals` in the gate (A15) |
| KI-29: items in a submodule's own files are not compared | A model of its own in the submodule, listed as an external; the change report run there too |
| KI-32: a merge can drop or retire what a branch changed, and the check passes | `not_kept` of `tyr diff --commit HEAD --format json` for each merge since the last run, in the pipeline of the main branch ([After a merge](guide/review-and-history.md#after-a-merge)); the change report read in the review (A12) |
| KI-33: a review stands when its own item is reworded or its link gets another type | In the change report, read the reviews that stand though their item changed since the base (`reviews_kept`) and the links that had another type ([What a review doesn't notice](guide/review-and-history.md#what-a-review-doesnt-notice)) |
| KI-34: a requirement passes without a test in a run where a rule excuses its tests | Read the line `no test in RUN: …` of `tyr events`, or refuse `untested` in its JSON (A15) |

## Where the standards are answered

By clause family; ASPICE process names as in versions 3.1 and 4.0 where they agree. Check
your copy and your version.

| Asks for | Clause or process | Here |
|---|---|---|
| Requirements with a permanent id, status and integrity level; traceable up, down and to verification; verified | ISO 26262-8 clause 6; SYS.2, SWE.1 (consistency and bidirectional traceability) | A5, A7, A12–A15 |
| Configuration management, baselines | ISO 26262-8 clause 7; SUP.8; ISO/SAE 21434 clause 5 (management systems) | A6, A10, A16 |
| Change management with impact analysis | ISO 26262-8 clause 8; SUP.10 | A7, A12, A13, A17 |
| Verification by review, with a record | ISO 26262-8 clause 9 | A7–A9 |
| Records kept and retrievable | ISO 26262-8 clause 10 | A16 |
| Confidence in software tools | ISO 26262-8 clause 11; ISO/SAE 21434 clause 5 (tool management) | A1–A5, [Confidence in tyr](#confidence-in-tyr) |
| Requirements from customers and suppliers | ISO 26262-8 clause 5; ISO/SAE 21434 clause 7; SYS.1 | A11 |
| Problem reports; test results | SUP.9; SWE.4–SWE.6 | A17 (problem reports not in tyr; test results as events) |

Not answered here: the independence levels of ISO 26262-2's confirmation measures (A8 asks
for a second person, which is less than some confirmation reviews need), quality
assurance (SUP.1) and everything about the content of a requirement that only a reader
can judge.
