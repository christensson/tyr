<!-- tyr-report -->
# tyr report: change
<!-- sha256 DIGEST: with this, --out knows its own report -->

**Check:** ok (0 errors, 11 warnings, 1 known gap) · **Coverage:** 2 of 3 rules met, 1 missing link, known · **Decided:** sys_req 2 of 2 approved, sw_req 1 of 3 approved · **Review:** 7 links suspect, 2 unreviewed

**The change:** findings 11 introduced, 0 closed · gaps 1 introduced, 0 closed, 1 accepted · 7 links made suspect · 0 reviews done · **the model changed** · **inputs changed**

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
| known gaps | `tyr-known-gaps.yaml` sha256 `69ae88f090ca20cd51b8f303a8a8a46b523341e16e654f6db5798165a2f67912` |
| commit | `the-commit` (uncommitted changes) |
| options | `--base HEAD` |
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

#### SW-BRK-1 Pedal to actuator latency (modified, requirements/software/brake-sw.md:4)

- `latency_ms`: `10` → `8`

> ### Pedal to actuator latency
>
> When the pedal sensor reports a press, the brake software shall command the actuator
> within <del>10 ms[^budget].</del> <ins>8 &lt;ms> & *no* more.</ins>
>
> ```diff
> -// The command path is: sensor ISR -> filter -> actuator queue.
> +// The command path is: sensor ISR -> median -> actuator queue.
> ```
>
> | Step | Budget (ms) |
> |:-----|------------:|
> | sensor ISR | 1 |
> | filter | <del>3</del> <ins>2</ins> |
> | actuator queue | 6 |
>
> > [!WARNING]
> > ASIL D: a change to this budget needs a safety review.
>
> [^budget]: A small share of the 150 ms the customer allows (CUS-BRK-2), leaving the rest
>   to the actuator and the brakes.

#### SW-BRK-2 Brake &lt;b&gt;light&lt;/b&gt; \| `on_off` output (modified, requirements/software/brake-sw.md:35)

> ### Brake <del>light output</del> <ins>&lt;b>light&lt;/b> | `on_off` *out*put</ins>
>
> While the actuator command is active, the brake software shall drive the brake light
> output high, as &lt;tyr-ref target="90d90628-8b5a-426d-8caf-9f707e50f4ff">[SYS-BRK-2](../system/brake.md#brake-light)&lt;/tyr-ref> requires.

#### SYS-BRK-1 Brake on pedal press (modified, requirements/system/brake.md:11)

- `standard`:

  > ISO <del>26262</del> <ins>&#96;26262&#96; &#124;</ins> functional safety &lt;https://en.wikipedia.org/wiki/ISO_26262>

#### SYS-BRK-2 Brake light (modified, requirements/system/brake.md:30)

- `status`: `review` → `approved`
- link added: `satisfies` → tyr/brake-customer-reqs:CUS-BRK-1

> ### Brake light
>
> The brake controller **shall** switch on the brake light while the brakes are applied:
>
> - while <del>the pedal is</del> pressed;
> - when the controller brakes on its own, such as in an emergency stop.

#### tyr/brake-customer-reqs:CUS-BRK-2 Short reaction time (modified, [tyr/brake-customer-reqs] requirements/customer.md:19)

> ### Short reaction time
>
> The brakes shall start to act no later than <del>150</del> <ins>120</ins> ms after the driver presses the brake pedal.

Outside of items, 3 files with items or events changed: `src/lib.rs`, `tests/test_light.py`, `src/new & old.c`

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
| **4a31d54d** The brake light output follows the actuator command. | 1 | verifies SW-BRK-2 (suspect) |

**Links made suspect:**

| Item | Link | Target | State | Why |
|---|---|---|---|---|
| 1cb97a70 | verifies | SW-BRK-1 | suspect | its target changed since the review |
| 1cb97a70 | verifies | SYS-BRK-1 | suspect | its target changed since the review |
| 4a31d54d | verifies | SW-BRK-2 | suspect | its target changed since the review |
| SW-BRK-1 | refines | SYS-BRK-1 | suspect | its target changed since the review |
| SW-BRK-2 | refines | SYS-BRK-2 | suspect | its target changed since the review |
| SYS-BRK-1 | satisfies | tyr/brake-customer-reqs:CUS-BRK-2 | suspect | its target changed since the review |
| a40ea637 | verifies | SYS-BRK-2 | suspect | its target changed since the review |

</details>

<details><summary>Findings (11 introduced, 0 closed)</summary>

**Introduced:**

| Severity | Code | Item | Place | Message |
|---|---|---|---|---|
| warning | `stale-ref` |  | requirements/overview.md:16 | reference to SW-BRK-2 is out of date: it reads "[SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where tyr writes "[SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)"; `tyr check --fix` rewrites it |
| warning | `stale-query` |  | requirements/overview.md:27 | &lt;tyr-query&gt;'s text is out of date: its line 1 reads "- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)" where the query gives "- [SW-BRK-2: Brake &amp;lt;b&gt;light&amp;lt;/b&gt; \| `on_off` output](software/brake-sw.md#brake-blightb--on_off-output)" (and 1 more line); `tyr check --fix` rewrites it |
| warning | `suspect-link` | SW-BRK-1 | requirements/software/brake-sw.md:30 | 'refines' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-1`); if the link still holds, confirm it (`tyr review SW-BRK-1 --to SYS-BRK-1`) |
| warning | `suspect-link` | SW-BRK-2 | requirements/software/brake-sw.md:45 | 'refines' link to SYS-BRK-2 is suspect: SYS-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-2`); if the link still holds, confirm it (`tyr review SW-BRK-2 --to SYS-BRK-2`) |
| warning | `unreviewed-link` | SW-BRK-3 | requirements/software/brake-sw.md:62 | 'refines' link to SYS-BRK-1 has not been reviewed: read both items, then confirm it (`tyr review SW-BRK-3 --to SYS-BRK-1`) |
| warning | `suspect-link` | SYS-BRK-1 | requirements/system/brake.md:25 | 'satisfies' link to CUS-BRK-2 is suspect: CUS-BRK-2 reads otherwise in project 'tyr/brake-customer-reqs' as found here than when the link was reviewed. Is that copy up to date (`tyr projects`)? Then see what changed (`tyr review --list --to tyr/brake-customer-reqs:CUS-BRK-2`); if the link still holds, confirm it (`tyr review SYS-BRK-1 --to tyr/brake-customer-reqs:CUS-BRK-2`) |
| warning | `unreviewed-link` | SYS-BRK-2 | requirements/system/brake.md:42 | 'satisfies' link to CUS-BRK-1 has not been reviewed: read both items, then confirm it (`tyr review SYS-BRK-2 --to tyr/brake-customer-reqs:CUS-BRK-1`) |
| warning | `suspect-link` | a40ea637 | src/lib.rs:12 | 'verifies' link to SYS-BRK-2 is suspect: SYS-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-2`); if the link still holds, confirm it (`tyr review a40ea637 --to SYS-BRK-2`) |
| warning | `suspect-link` | 1cb97a70 | tests/test_latency.cpp:7 | 'verifies' link to SW-BRK-1 is suspect: SW-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SW-BRK-1`); if the link still holds, confirm it (`tyr review 1cb97a70 --to SW-BRK-1`) |
| warning | `suspect-link` | 1cb97a70 | tests/test_latency.cpp:8 | 'verifies' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-1`); if the link still holds, confirm it (`tyr review 1cb97a70 --to SYS-BRK-1`) |
| warning | `suspect-link` | 4a31d54d | tests/test_light.py:7 | 'verifies' link to SW-BRK-2 is suspect: SW-BRK-2 changed since the link was reviewed. See what changed (`tyr review --list --to SW-BRK-2`); if the link still holds, confirm it (`tyr review 4a31d54d --to SW-BRK-2`) |

0 findings unchanged

</details>

<details><summary>Coverage gaps (1 introduced, 0 closed, 1 accepted)</summary>

- Every sw_req needs a refines link to sys_req: 2 of 2 → 3 of 3
- Every sw_req and every sys_req needs a verifies link from test: 4 of 4 → 4 of 5; missing now: SW-BRK-3; 1 known gap accepted, still missing: SW-BRK-3 (No &lt;bench&gt; \| yet.); known gaps 0 → 1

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
- known gaps of 'incoming verifies from test': 1 more: SW-BRK-3: No &lt;bench&gt; | yet.

**The model changed:**

- `links[verifies].require_incoming: true → warn`
- `known gaps of 'incoming verifies from test': 0 → 1 (1 added, 0 taken off)`

</details>

<details><summary>Inputs (1 project)</summary>

**`tyr/brake-customer-reqs`**: `commit-in-12` → its working tree

- **tyr/brake-customer-reqs:CUS-BRK-2** Short reaction time (modified): suspect now: SYS-BRK-1 satisfies tyr/brake-customer-reqs:CUS-BRK-2

</details>

ok: 0 errors, 11 warnings, 1 known gap
