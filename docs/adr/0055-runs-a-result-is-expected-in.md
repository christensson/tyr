# ADR 0055: Runs a result is expected in

Status: accepted (2026-12). Adds to ADR 0044 (events) and ADR 0046 (out of scope of a run),
and to ADR 0054 what a commit of results is.

## Context

One pass was enough. With the files of several machines judged together, a test that passed on
one of them passed, and a machine that stopped halfway, wrote an empty file or never came was
not missed (KI-13). tyr could not know better: nothing said how many runs there should be.

A second gap was next to it. A gate that fails on results of another commit
(`events-other-commit`) could not be passed by a project that keeps its results in the
repository, since a commit cannot name itself.

## Decision

- **The model names what makes runs different**: `expect_each: [machine, variant]` on an event
  source. A result is expected in each combination of the values. Without the key nothing
  changes.
- **Only fields whose values the model fixes** (`enum`, `bool`): a machine that no file names can
  be missed only if the model names it. At most 100 runs, so that a list of the missing ones can
  be read.
- **Judged within each run as before** (one pass is enough, a rerun counts), and over the runs a
  target passes only when it passed in each. A failure counts wherever it happened. A target
  that passed in some is `partly`, and the runs without a result are named.
- **`out_of_scope` says which runs need no result.** One mechanism, with its reasons, and one
  test for both questions: a run is asked for a result of a target exactly when a result there
  would not be warned of (`event-out-of-scope`), rules without `sources` aside, which excuse and
  never warn. Of a run that no file came from only the named fields are known, so a rule that reads
  another one does not hold there: a missing value read as `null` would make `lane != "web"`
  true, and excuse a machine that never came. Sources of a type without the key expect nothing
  beside the named runs. For an item, the runs that it and the target both need count, so a requirement of one
  edition passes by its test in that edition; a run that only the target doesn't need is named (ADR 0046).
- **A gate with the key has no gaps**: an event type that expects results is judged though no file
  has any, and a test without a result fails `--strict` though it links to nothing.
- **Each project says what it needs.** An event source taken from another project may have its
  own `expect_each`, in place of that project's. Twenty projects that judge one product's
  results need different variants of it, and the product's model is not theirs to change. The key
  takes nothing from the definition itself: which sources are read and what they may say stays.
- **A commit that only adds results is no other version.** This is the one place where a gate gets
  softer, so it is taken narrowly: every commit since the run's has one parent, the
  commit before it, wrote at least one file, and wrote only plain files that the command read, that hold
  an event or its source, and that no project loaded reads itself. All else, in the whole
  repository, makes it another version. It holds in either direction: a tag may stand on the
  tested commit, and the run of a second machine follow on the commit that has the results of
  the first. A file that a commit added is known as a result by its text too, line ends aside:
  results kept in a release's tag are judged from where a copy of them lies. A report or a
  document committed beside them still makes another version, as nothing but its name would tell
  it from a file that matters; the warning names it.
- **tyr's own model does not use the key** (ADR 0045): its gate per system judges one system's
  files, and the tests that run on one system only are the model's `out_of_scope` rules.

## Alternatives turned down

- **The number of files or runs on the command line.** It is not reviewed with the model, and it
  does not say which run is missing.
- **Expecting the runs that were there last time.** A machine that was dropped is missed for
  ever, and one that never came never is.
- **A key at the event type.** Which fields tell runs apart is a property of the source; two event
  types of one source would repeat it.
- **A list of the runs written out.** Clearer for a few, but a new variant is forgotten; the
  combinations that do not exist are excused by a rule, with a reason.
- **`required` for the named fields.** A source without the value would be an error at the field;
  now its passes count for no run and a note says so, and `required` stays the project's choice.
- **Ignoring the paths of results by a setting.** A setting that names a folder would hide a change
  of anything put there; what was read and holds events is known without one.

## Consequences

- One machine's file alone never passes `--strict` in a model with the key: the gate is one job
  over all files, and each machine's own job ends with its test runner's exit status.
- `--group-by` keeps to the fields of items: a requirement has no machine. The table of the runs is
  always shown.
- `tyr report --base` names each way in which fewer runs are expected.
