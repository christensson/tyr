<!-- tyr-report -->
# tyr report: change
<!-- sha256 DIGEST: with this, --out knows its own report -->

**Check:** ok (0 errors, 12 warnings) · **Coverage:** 2 of 3 rules met, 1 missing link · **Decided:** sys_req 2 of 2 approved, sw_req 1 of 3 approved · **Review:** 7 links suspect, 2 unreviewed

**The change:** findings 12 introduced, 0 closed · gaps 1 introduced, 0 closed · 7 links made suspect · 0 reviews done · **the model changed** · **inputs changed**

**Outside of items:** 3 files with items or events changed: `src/lib.rs`, `tests/test_light.py`, `src/new & old.c`

**Decided at HEAD:** sw_req 1 approved; of these 0 the same, 1 changed and still approved

**Decided at HEAD:** sys_req 1 approved; of these 0 the same, 1 changed and still approved · 1 newly approved

2 reviews stand though the item they are written in changed since HEAD: SYS-BRK-1 → tyr/brake-customer-reqs:CUS-BRK-1 (standard), SYS-BRK-2 → tyr/brake-customer-reqs:CUS-BRK-3 (text)

<details><summary>Manifest</summary>

| | |
|---|---|
| project | Brake controller |
| tyr | VERSION |
| model | `tyr-model.yaml` sha256 `1df225e1d8347a2cb86a13a326066db3158f198e78aaed007da748ef8cb570ea` |
| commit | `the-commit` (uncommitted changes) |
| options | `--base HEAD --limit 2 --diff-marks markdown` |
| external `tyr/brake-customer-reqs` | model sha256 `d94be8954d9c`, commit `commit-in-12` (uncommitted changes) |
| base | HEAD, commit `commit-in-12`, model `tyr-model.yaml` sha256 `0e592046cff9`, `tyr/brake-customer-reqs` at `commit-in-12` |
| head | working tree, commit `commit-in-12`, model `tyr-model.yaml` sha256 `1df225e1d834`, `tyr/brake-customer-reqs` at `commit-in-12` |

</details>

<details><summary>Changed items (7)</summary>

#### 224333b9 Sensor filtering (removed, requirements/software/brake-sw.md:50)

- link removed: `relates` → SW-BRK-1

> ### Sensor filtering
>
> The pedal sensor is filtered with a 3-sample median before use.

#### SW-BRK-3 Fade &amp; &lt;i&gt;wear&lt;/i&gt; (added, requirements/software/brake-sw.md:50)

- `asil`: (none) → `QM`
- `key`: (none) → `SW-BRK-3`
- link added: `refines` → SYS-BRK-1

> ### Fade & &lt;i>wear&lt;/i>
>
> The software shall report a worn pad.
>
> 1. once a day
> 2. > to the | driver

… and 5 more: the full report has them all.

Outside of items, 3 files with items or events changed: `src/lib.rs`, `tests/test_light.py` and 1 more

</details>

<details><summary>Decided at HEAD, and not the same now (2)</summary>

Nothing here was set back by tyr. An item that changed and is still decided carries the yes that another content got: read whether it holds.

| Item | Was | Now | What changed |
|---|---|---|---|
| SW-BRK-1 Pedal to actuator latency | approved | approved | text, latency_ms |
| SYS-BRK-1 Brake on pedal press | approved | approved | standard |

</details>

<details><summary>Impact (3 items affected, 4 more changed themselves, 7 links made suspect)</summary>

| Affected | Distance | Via |
|---|---|---|
| **a40ea637** Brake light switches on while braking, as SW-BRK-2 requires. | 1 | verifies SYS-BRK-2 (suspect) |
| **1cb97a70** Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms. | 1 | verifies SW-BRK-1 (suspect) |

… and 1 more: the full report has them all.

**Links made suspect:**

| Item | Link | Target | State | Why |
|---|---|---|---|---|
| 1cb97a70 | verifies | SW-BRK-1 | suspect | its target changed since the review |
| 1cb97a70 | verifies | SYS-BRK-1 | suspect | its target changed since the review |

… and 5 more: the full report has them all.

</details>

<details><summary>Findings (12 introduced, 0 closed)</summary>

**Introduced:**

| Severity | Code | Item | Place | Message |
|---|---|---|---|---|
| warning | `stale-ref` |  | requirements/overview.md:16 | reference to SW-BRK-2 is out of date: it reads "[SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where tyr writes "[SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)"; `tyr check --fix` rewrites it |
| warning | `stale-query` |  | requirements/overview.md:27 | &lt;tyr-query&gt;'s text is out of date: its line 1 reads "- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where the query gives "- [SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)" (and 1 more line); `tyr check --fix` rewrites it |

… and 10 more: the full report has them all.

0 findings unchanged

</details>

<details><summary>Coverage gaps (1 introduced, 0 closed)</summary>

- Every sw_req needs a refines link to sys_req: 2 of 2 → 3 of 3
- Every sw_req and every sys_req needs a verifies link from test: 4 of 4 → 4 of 5; missing now: SW-BRK-3

</details>

<details><summary>Reviews done (0)</summary>

</details>

<details><summary>2 reviews stand though the item they are written in changed since HEAD</summary>

A review stands until the target changes: nothing waits for a review here. Read whether the changed item still fits its target.

| Item | Link | Target | Changed in the item |
|---|---|---|---|
| SYS-BRK-1 | satisfies | tyr/brake-customer-reqs:CUS-BRK-1 | standard |
| SYS-BRK-2 | satisfies | tyr/brake-customer-reqs:CUS-BRK-3 | text |

</details>

<details><summary>Model (changed: for the tool owner)</summary>

**Rules weakened (for the tool owner):**

- links[verifies].require_incoming became warn

**The model changed:**

- `links[verifies].require_incoming: true → warn`

</details>

<details><summary>Inputs (1 project)</summary>

**`tyr/brake-customer-reqs`**: `commit-in-12` → its working tree

- **tyr/brake-customer-reqs:CUS-BRK-2** Short reaction time (modified): suspect now: SYS-BRK-1 satisfies tyr/brake-customer-reqs:CUS-BRK-2

</details>

ok: 0 errors, 12 warnings
