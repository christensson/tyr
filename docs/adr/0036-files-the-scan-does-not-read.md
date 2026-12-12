# ADR 0036: Files the scan does not read

Status: accepted (2026-12). Keeps ADR 0006 (features opt-in) and ADR 0030 (what a
long-running front end watches).

## Context

The scan reads a walked file only when its extension belongs to a file type some item type
may live in. Three kinds of file drop out without a word, and an item in them is simply
not there: an extension no file type has (`.ipp`, `.inl`, `.tcc` before the built-in `cpp`
had them), a built-in format no item type lists (a `.c` test when the test type lists
`files: [cpp, py, rust]`), and hidden or ignored paths (`.ci/`, a `build/` in
`.gitignore`). `tyr check` and `tyr info` stay the same when such a file holds a test;
only when the lost item was the only one verifying something does a missing link show.

A search of the skipped files for `<tyr-item`, measured with a warm page cache: on tyr's
own repository (289 files read, 50 skipped, 745 KB) under 1 ms, with no hit; on a
synthetic tree of 20,000 files (half of them read, the other half `.ipp`, `.txt`,
`.json` and binaries) 42 ms became 50 ms (+19 %); with 800 MB of assets not ignored, 76 ms
uncapped and 50 ms reading at most 1 MiB of each file. Searching hidden and ignored paths
too would walk 132,000 files and 65 GB in tyr's own repository (`target/`, `.git`).

## Decision

- **The scan reads by extension**, as before; README and the guide say so and how to add
  an extension (a file type's `extensions` in the model).
- **The built-in `cpp` format also reads** `.hh .hxx .ipp .inl .tcc .tpp .ixx .cppm .cu
  .cuh`: the common C++ cases work without a model setting.
- **Skipped files are searched only on request**: `tyr check --unscanned` (`unscanned` of
  the `check` operation) walks as the scan does and searches each file it does not read
  for `<tyr-item`, leaving out binary files (a NUL byte in the first 8 KiB) and reading at
  most 1 MiB of each. Each hit is an `unscanned-tag` **error** at the first tag, naming
  the extension or file type and how to have it read or left out (`.tyrignore`): the flag
  is an explicit request, as `--require-externals` makes `external-unavailable` an error.
  It is read from disk on every call, not kept in the snapshot's check.
- **Hidden and ignored paths are never searched**: they are left out on purpose.

## Alternatives

- **A warning on every scan.** Rejected: +19 % scan time on a mixed tree for every
  command; the TUI's and server's walk (ADR 0030) would have to track every file's stamp;
  warnings for everyone with tags in exported `.txt` or `.html` files.
- **Searching hidden and ignored paths.** Rejected: ignored is the user's deliberate
  choice, and the cost (65 GB in tyr's own repository).
- **A CI recipe with `git grep`.** Not instead: it finds every file that mentions a tag in
  prose or code (32 false positives in tyr's own repository); the search here looks only
  at files the scan skipped.

## Consequences

- CI and an assessment run `tyr check --unscanned` to show that no item dropped out of
  the trace; without the flag nothing more is read.
- Existing C++ projects now read the new extensions: tags ignored before appear, with any
  diagnostics they bring.
- A model setting (`unscanned: warn`) can make the search part of every check later, if a
  project asks (ADR 0006).
