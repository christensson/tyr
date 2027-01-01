<!-- tyr-report -->
# tyr report: baseline
<!-- sha256 DIGEST: with this, --out knows its own report -->

**Check:** ok (0 errors, 12 warnings) · **Coverage:** 2 of 3 rules met, 1 missing link · **Decided:** sys_req 2 of 2 approved, sw_req 1 of 3 approved · **Review:** 7 links suspect, 2 unreviewed · **Events:** not all pass (0 errors, 1 warning) · **Test results:** 1 fail, 2 pass, all outdated; through verifies: 1 fail, 1 no link, 3 outdated pass

**The run in short:**

- fail (1)
  - **SW-BRK-2** Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output ← 4a31d54d fail (1 of 2 results failed, 1 not concluded; link suspect)
- no link (1)
  - **SW-BRK-3** Fade &amp; &lt;i&gt;wear&lt;/i&gt;
- outdated pass (3)
  - **SW-BRK-1** Pedal to actuator latency ← 1cb97a70 pass (link suspect)
  - **SYS-BRK-1** Brake on pedal press ← 1cb97a70 pass (link suspect)
  - **SYS-BRK-2** Brake light ← a40ea637 pass (link suspect)

<details><summary>Manifest</summary>

| | |
|---|---|
| project | Brake controller |
| tyr | VERSION |
| model | `tyr-model.yaml` sha256 `1df225e1d8347a2cb86a13a326066db3158f198e78aaed007da748ef8cb570ea` |
| commit | `the-commit` (uncommitted changes) |
| options | `--field asil --field status --events test-results/hil.xml --events test-results/run.log --group-by asil` |
| events | `test-results/hil.xml` sha256 `4b18b3d3e76d6b97968dd962185073dc6106a0e25284ce69f05c1ef9854befaa` |
| events | `test-results/run.log` sha256 `7682cfaef54329329249525fe7e745fadfd3fc868be1da6d55a486ece0750675` |
| external `tyr/brake-customer-reqs` | model sha256 `d94be8954d9c`, commit `commit-in-12` (uncommitted changes) |

</details>

<details><summary>Items (8)</summary>

- **Decided:** sys_req: 2, 2 approved
- **Decided:** sw_req: 3, 1 draft, 1 approved, 1 without a status

| Item | Type | Title | asil | status | Place | Hash |
|---|---|---|---|---|---|---|
| SW-BRK-1 | sw_req | Pedal to actuator latency | D | approved | requirements/software/brake-sw.md:4 | `37299ee88fc00805` |
| SW-BRK-2 | sw_req | Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output | B | draft | requirements/software/brake-sw.md:35 | `2d18e599643e8a4d` |
| SW-BRK-3 | sw_req | Fade &amp; &lt;i&gt;wear&lt;/i&gt; | QM |  | requirements/software/brake-sw.md:50 | `37cb64e66e8238ad` |
| SYS-BRK-1 | sys_req | Brake on pedal press | D | approved | requirements/system/brake.md:11 | `ce39b26cb7f45800` |
| SYS-BRK-2 | sys_req | Brake light | B | approved | requirements/system/brake.md:30 | `e10dbc04d6bd0578` |
| a40ea637 | test | Brake light switches on while braking, as SW-BRK-2 requires. |  |  | src/lib.rs:10 | `0191ea655cee83dc` |
| 1cb97a70 | test | Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms. |  |  | tests/test_latency.cpp:4 | `8c07ae5be65f83d4` |
| 4a31d54d | test | The brake light output follows the actuator command. |  |  | tests/test_light.py:5 | `c29554e6cbf92b46` |

</details>

<details><summary>Trace (3 rules, 1 gap)</summary>

### Every tyr/brake-customer-reqs:customer_req needs a satisfies link from sys_req

3 of 3 linked

| Item | Linked from |
|---|---|
| **tyr/brake-customer-reqs:CUS-BRK-1** Braking on demand | SYS-BRK-1, SYS-BRK-2 |
| **tyr/brake-customer-reqs:CUS-BRK-2** Short reaction time | SYS-BRK-1 |
| **tyr/brake-customer-reqs:CUS-BRK-3** Visible braking | SYS-BRK-2 |

| Item | Links to |
|---|---|
| **SYS-BRK-1** Brake on pedal press | tyr/brake-customer-reqs:CUS-BRK-1, tyr/brake-customer-reqs:CUS-BRK-2 |
| **SYS-BRK-2** Brake light | tyr/brake-customer-reqs:CUS-BRK-1, tyr/brake-customer-reqs:CUS-BRK-3 |

### Every sw_req needs a refines link to sys_req

3 of 3 linked

| Item | Links to |
|---|---|
| **SW-BRK-1** Pedal to actuator latency | SYS-BRK-1 |
| **SW-BRK-2** Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output | SYS-BRK-2 |
| **SW-BRK-3** Fade &amp; &lt;i&gt;wear&lt;/i&gt; | SYS-BRK-1 |

| Item | Linked from |
|---|---|
| **SYS-BRK-1** Brake on pedal press | SW-BRK-1, SW-BRK-3 |
| **SYS-BRK-2** Brake light | SW-BRK-2 |

### Every sw_req and every sys_req needs a verifies link from test

4 of 5 linked (a warning rule)

**Missing (1):**

| Item | asil | status |
|---|---|---|
| **SW-BRK-3** Fade &amp; &lt;i&gt;wear&lt;/i&gt; | QM |  |

| Item | Linked from |
|---|---|
| **SW-BRK-1** Pedal to actuator latency | 1cb97a70 |
| **SW-BRK-2** Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output | 4a31d54d |
| **SYS-BRK-1** Brake on pedal press | 1cb97a70 |
| **SYS-BRK-2** Brake light | a40ea637 |

| Item | Links to |
|---|---|
| **1cb97a70** Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms. | SW-BRK-1, SYS-BRK-1 |
| **4a31d54d** The brake light output follows the actuator command. | SW-BRK-2 |
| **a40ea637** Brake light switches on while braking, as SW-BRK-2 requires. | SYS-BRK-2 |

</details>

<details><summary>Open (12 findings, 9 links to review)</summary>

| Severity | Code | Item | Place | Message |
|---|---|---|---|---|
| warning | `stale-ref` |  | requirements/overview.md:16 | reference to SW-BRK-2 is out of date: it reads "[SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where tyr writes "[SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)"; `tyr check --fix` rewrites it |
| warning | `stale-query` |  | requirements/overview.md:27 | &lt;tyr-query&gt;'s text is out of date: its line 1 reads "- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where the query gives "- [SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)" (and 1 more line); `tyr check --fix` rewrites it |
| warning | `suspect-link` | SW-BRK-1 | requirements/software/brake-sw.md:30 | 'refines' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-1`); if the link still holds, confirm it (`tyr review SW-BRK-1 --to SYS-BRK-1`) |
| warning | `suspect-link` | SW-BRK-2 | requirements/software/brake-sw.md:45 | 'refines' link to SYS-BRK-2 is suspect: SYS-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-2`); if the link still holds, confirm it (`tyr review SW-BRK-2 --to SYS-BRK-2`) |
| warning | `missing-incoming-link` | SW-BRK-3 | requirements/software/brake-sw.md:50 | needs at least one incoming 'verifies' link from test |
| warning | `unreviewed-link` | SW-BRK-3 | requirements/software/brake-sw.md:62 | 'refines' link to SYS-BRK-1 has not been reviewed: read both items, then confirm it (`tyr review SW-BRK-3 --to SYS-BRK-1`) |
| warning | `suspect-link` | SYS-BRK-1 | requirements/system/brake.md:25 | 'satisfies' link to CUS-BRK-2 is suspect: CUS-BRK-2 reads otherwise in project 'tyr/brake-customer-reqs' as found here than when the link was reviewed. Is that copy up to date (`tyr projects`)? Then see what changed (`tyr review --list --to tyr/brake-customer-reqs:CUS-BRK-2`); if the link still holds, confirm it (`tyr review SYS-BRK-1 --to tyr/brake-customer-reqs:CUS-BRK-2`) |
| warning | `unreviewed-link` | SYS-BRK-2 | requirements/system/brake.md:42 | 'satisfies' link to CUS-BRK-1 has not been reviewed: read both items, then confirm it (`tyr review SYS-BRK-2 --to tyr/brake-customer-reqs:CUS-BRK-1`) |
| warning | `suspect-link` | a40ea637 | src/lib.rs:12 | 'verifies' link to SYS-BRK-2 is suspect: SYS-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-2`); if the link still holds, confirm it (`tyr review a40ea637 --to SYS-BRK-2`) |
| warning | `suspect-link` | 1cb97a70 | tests/test_latency.cpp:7 | 'verifies' link to SW-BRK-1 is suspect: SW-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SW-BRK-1`); if the link still holds, confirm it (`tyr review 1cb97a70 --to SW-BRK-1`) |
| warning | `suspect-link` | 1cb97a70 | tests/test_latency.cpp:8 | 'verifies' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-1`); if the link still holds, confirm it (`tyr review 1cb97a70 --to SYS-BRK-1`) |
| warning | `suspect-link` | 4a31d54d | tests/test_light.py:7 | 'verifies' link to SW-BRK-2 is suspect: SW-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SW-BRK-2`); if the link still holds, confirm it (`tyr review 4a31d54d --to SW-BRK-2`) |

| Item | Link | Target | State | Why |
|---|---|---|---|---|
| 1cb97a70 | verifies | SW-BRK-1 | suspect | its target changed since the review |
| 1cb97a70 | verifies | SYS-BRK-1 | suspect | its target changed since the review |
| 4a31d54d | verifies | SW-BRK-2 | suspect | its target changed since the review |
| SW-BRK-1 | refines | SYS-BRK-1 | suspect | its target changed since the review |
| SW-BRK-2 | refines | SYS-BRK-2 | suspect | its target changed since the review |
| SW-BRK-3 | refines | SYS-BRK-1 | unreviewed | no review recorded |
| SYS-BRK-1 | satisfies | tyr/brake-customer-reqs:CUS-BRK-2 | suspect | its target changed since the review |
| SYS-BRK-2 | satisfies | tyr/brake-customer-reqs:CUS-BRK-1 | unreviewed | no review recorded |
| a40ea637 | verifies | SYS-BRK-2 | suspect | its target changed since the review |

</details>

<details><summary>Reviewed links (2)</summary>

Of each link whose target is as it was reviewed, the last column names the commit that recorded the review. It does not say who judged it, or when before that commit.

| Item | Link | Target | Review recorded in |
|---|---|---|---|
| SYS-BRK-1 | satisfies | tyr/brake-customer-reqs:CUS-BRK-1 | commit-8 of 2027-01-01, one of 9 links, with the item; SYS-BRK-1 changed since (standard) |
| SYS-BRK-2 | satisfies | tyr/brake-customer-reqs:CUS-BRK-3 | commit-8 of 2027-01-01, one of 9 links, with the item; SYS-BRK-2 changed since (text) |

</details>

<details><summary>Test results (3 targets: 1 fail, 2 pass, all outdated; 5 items through verifies: 1 fail, 1 no link, 3 outdated pass)</summary>

Outcome by `status`: pass `passed`; fail `failed`, `error`; any other value not concluded.

| Source | Type | Fields | Place | Holds |
|---|---|---|---|---|
| 1 | ci-run | commit 3f9a1c2e, environment hil-rig-2, 2026-12-15T11:40Z, 1 more field in the file | test-results/hil.xml:3 | 2 events on 2 targets, another commit |
| 2 | ci-run | commit 3f9a1c2e, environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, 1 more field in the file | test-results/run.log:1 | 3 events on 3 targets, another commit |

| Target | Outcome | Events |
|---|---|---|
| **4a31d54d** The brake light output follows the actuator command. | fail | not concluded (skipped): environment hil-rig-2, 2026-12-15T11:40Z, note rig without a light output (test-results/hil.xml:5, source 1)<br>fail (failed): environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, note light off 30 ms after the actuator command (test-results/run.log:11, source 2) |
| **1cb97a70** Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms. | pass (outdated for SW-BRK-1, SYS-BRK-1) | pass (passed): environment hil-rig-2, 2026-12-15T11:40Z, note worst case 9.1 ms &gt; 7.9 ms in simulation (test-results/hil.xml:4, source 1)<br>pass (passed): environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, note worst case 7.9 ms (test-results/run.log:5, source 2) |
| **a40ea637** Brake light switches on while braking, as SW-BRK-2 requires. | pass (outdated for SYS-BRK-2) | pass (passed): environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z (test-results/run.log:8, source 2) |

pass: every test linked to it passed. Whether they test all it says, tyr doesn't know.

Through `verifies`:

All items by asil:

| asil | fail | no link | outdated pass | in all |
|---|---:|---:|---:|---:|
| QM | - | 1 | - | 1 |
| B | 1 | - | 1 | 2 |
| D | - | - | 2 | 2 |
| in all | 1 | 1 | 3 | 5 |

Of each link from a test, the last column names the commit that recorded its review, as the link stands now. It does not say who judged it, or when before that commit.

| Item | asil | status | Status | Targets | Review recorded in |
|---|---|---|---|---|---|
| **SW-BRK-2** Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output | B | draft | fail | 4a31d54d fail (link suspect) | suspect |
| **SW-BRK-3** Fade &amp; &lt;i&gt;wear&lt;/i&gt; | QM |  | no link |  |  |
| **SW-BRK-1** Pedal to actuator latency | D | approved | outdated pass | 1cb97a70 pass (link suspect) | suspect |
| **SYS-BRK-1** Brake on pedal press | D | approved | outdated pass | 1cb97a70 pass (link suspect) | suspect |
| **SYS-BRK-2** Brake light | B | approved | outdated pass | a40ea637 pass (link suspect) | suspect |

</details>

<details><summary>Events: notes on the run</summary>

- the project has uncommitted changes; whether the runs saw them is not known

</details>

<details><summary>Events: problems (0 errors, 1 warning)</summary>

| Severity | Code | Item | Place | Message |
|---|---|---|---|---|
| warning | `events-other-commit` |  | test-results/hil.xml:3 | field 'commit' names commit '3f9a1c2e', not commit commit-in-12, which this report is of: these events were made on another version (this source and 1 more); that is no commit of this repository (or this is a shallow clone), so whether the items changed since is not known |

</details>

not all pass: check ok (0 errors, 12 warnings); events not all pass (0 errors, 1 warning)
