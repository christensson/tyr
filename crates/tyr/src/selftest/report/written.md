# tyr self-test report

**Failed, and 3 requirements not tested and 1 of your cases not run: git cannot be run: `git` is missing; none of its cases is carried.**

- Not tested: SW-A-3, SW-A-4 (git cannot be run: `git` is missing)
- Not tested: SW-A-5 (none of its cases is carried)
- Not run: `ours`

- tyr 0.2.0 (0123456789ab), x86_64-unknown-linux-gnu
- binary `/usr/bin/tyr`, sha256 `b1`
- cases sha256 `c1` (3 cases and a control), index sha256 `d1`
- run 2027-01-01T00:00:00Z on linux x86_64 (Ubuntu 26.04), 1.5 s, 10 processes

**Verdict: FAIL.** The control was noticed; 1 of 2 cases failed: `wrong`; 1 not run on this system (listed below); your 4 cases: 1 passed, 1 failed, 1 not run, 1 got their expected report written (blessed: run again without --bless to check them); 1 of your cases expects an error: `about-it`; requirements with a failed case: SW-A-1; 3 requirements not tested (named above); requirements tested only by the cases that ran here: SW-A-2.

Results sha256: `e1`

## The control

Its expected report is wrong on purpose (line 10 for 9): the run must find that one line, and nothing else.

check:

```diff
  …
         "file": "r.md",
-       "line": 10,
+       "line": 9,
  …
```

## U2 structure and fields

| Requirement | Cases | Verdict |
|---|---|---|
| SW-A-1 Read `a\|b` as it is | `wrong`, `right` | fail |
| SW-A-2 Two cases | `right`, `no-git` | pass |
| SW-A-3 No case | `no-git` | not run |

## Not run on this system

- `no-git`: git cannot be run: `git` is missing

## Team cases

From `acceptance`.

### `about-it`: pass

### `mistyped`: fail

every command gave an error: no file 'nowhere'

```diff
If the case is about that error, add `"expects": "error"` to expected.json
```

### `new`: blessed

expected.json written from this run

### `ours`: not run

## Known issues of tyr 0.2.0, as known when it was built

### KI-1: A `tag` in snake_case \*is\* read

A limit of U2, U3, since 0.1.0, fixed in 0.9.0; affects SW-A-1; https://example.com/1.

An item behind a link (`>`) is not read: `check` says nothing.

Issues found after this build are added to the current list: https://github.com/christensson/tyr/blob/main/docs/known-issues.md

## Cases

Each case's description (its fault, near miss, expected report and the malfunction it would reveal) is its item in `validation/cases.md` at this version's tag (in a release, its validation bundle); `validation/index.json`, whose SHA-256 is above, gives each item's hash. A difference shows the expected lines with `-`, those given with `+`.

### `*`: fail

**Each case twice**

Verifies SW-A-1, SW-A-2.

case wrong failed

### `no-git`: not run

**A change**

Verifies SW-A-1, SW-A-2.

### `right`: pass

**A first line with `<`**

Verifies SW-A-1, SW-A-2.

### `wrong`: fail

**A value that is not allowed**

Verifies SW-A-1, SW-A-2.

check:

```diff
  …
         "file": "r.md",
-       "line": 10,
+       "line": 9,
  …
```

check: exit status 0, expected 1
