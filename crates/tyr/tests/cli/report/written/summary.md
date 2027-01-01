<!-- tyr-report -->
# tyr report: baseline
<!-- sha256 DIGEST: with this, --out knows its own report -->

**Check:** ok (0 errors, 11 warnings) · **Coverage:** 2 of 3 rules met, 1 missing link · **Decided:** sys_req 2 of 2 approved, sw_req 1 of 3 approved · **Review:** 7 links suspect, 1 unreviewed · **Events:** not all pass (0 errors, 1 warning) · **Test results:** 1 fail, 2 pass, all outdated; through verifies: 1 fail, 1 no link, 3 outdated pass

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
| options | `--summary --events test-results/hil.xml --events test-results/run.log` |
| events | `test-results/hil.xml` sha256 `4b18b3d3e76d6b97968dd962185073dc6106a0e25284ce69f05c1ef9854befaa` |
| events | `test-results/run.log` sha256 `7682cfaef54329329249525fe7e745fadfd3fc868be1da6d55a486ece0750675` |
| external `tyr/brake-customer-reqs` | model sha256 `d94be8954d9c`, commit `commit-in-12` (uncommitted changes) |

</details>

<details><summary>Items (8)</summary>

- **Decided:** sys_req: 2, 2 approved
- **Decided:** sw_req: 3, 1 draft, 1 approved, 1 without a status

</details>

<details><summary>Trace (3 rules, 1 gap)</summary>

### Every tyr/brake-customer-reqs:customer_req needs a satisfies link from sys_req

3 of 3 linked

### Every sw_req needs a refines link to sys_req

3 of 3 linked

### Every sw_req and every sys_req needs a verifies link from test

4 of 5 linked (a warning rule)

</details>

<details><summary>Open (11 findings, 8 links to review)</summary>

</details>

<details><summary>Reviewed links (2)</summary>

</details>

not all pass: check ok (0 errors, 11 warnings); events not all pass (0 errors, 1 warning)
