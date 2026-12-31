# ADR 0072: The Linux program brings its allocator

Status: accepted (2026-12). Adds to ADR 0056.

## Context

A server of a product and the projects that use it replaces copies of them at each write. What
becomes of the memory they leave is up to the allocator, and on Linux that is the C library's:

- **glibc's** (a tyr built by hand) keeps nearly all of it, spread over an arena for each thread.
  With 50 projects and two browsers a server rested at 1.7 to 2.4 GB, 0.5 GB of it in use.
- **musl's** (the released program, one static file for every distribution) gives it back at once,
  but has one lock for all threads. The same server took 6.5 to 8 s and 40 to 47 s of processor
  time to start, where glibc takes 2 s and 3 s; `tyr check` of tyr's own repository took 0.47 s
  instead of 0.08 s.

## Decision

- **On Linux the program allocates with mimalloc** (`main.rs`), whichever C library it is built for:
  tests, trials and a tyr built by hand then run what is released.
- **Without transparent huge pages** (`no_thp`). mimalloc asks the system for them otherwise, and
  the start with 50 projects then costs 14 to 19 s of processor time, nearly all in the kernel. The
  feature leaves the asking out. `MIMALLOC_ALLOW_THP=0` starts no faster, and it switches
  huge pages off for the process and for every program it starts (git, the editor). On a system that
  gives huge pages unasked (`always` in `/sys/kernel/mm/transparent_hugepage/enabled`) the
  feature does less; that wasn't measured.
- **The program alone.** `tyr-core` and the browser app don't depend on it. On Windows and macOS the
  system's allocator stays: neither was found slow, and neither was measured.

Measured with 50 projects of 1,000 items on a busy x86_64 laptop. The musl program was compiled
there with a stand-in for the C compiler that `build.yml` installs; ARM wasn't measured:

| | glibc, its own allocator | glibc, mimalloc | musl, mimalloc |
|---|---|---|---|
| Start, processor time | 2.2 to 2.5 s | 1.5 to 2.0 s | 2.3 to 2.5 s |
| Memory at the start | 520 MB | 500 MB | 490 MB |
| Two browsers, at rest after 30 writes | 1,740 MB | 610 MB | 620 MB |
| At most until then | 1,750 MB | 670 MB | 680 MB |
| `tyr check` of tyr's own repository | 0.08 s | 0.07 s | 0.07 s |

## Alternatives turned down

- **A glibc build beside the musl one.** As fast, but it needs a system at least as new as the one it
  was built on, keeps the most memory, and a second archive needs its own self-test.
- **`malloc_trim` after each look.** For glibc alone, with an `unsafe` call; the released program
  would gain nothing.
- **Fewer arenas.** Threads wait for each other: twice the processor time for a write.
- **jemalloc.** No faster than mimalloc, with a higher peak.

## Consequences

- **The first dependency with C code**, compiled from the source in the crate `libmimalloc-sys`.
  `Cargo.lock` gains four crates (`mimalloc`, `libmimalloc-sys`, `cc`, `find-msvc-tools`), the
  program 0.2 MB. `cargo deny` checks their licences, and reports advisories on
  them, as for every other.
- **Building on Linux needs a C compiler**, which Rust needs there to link; for musl one that has
  musl's headers (`musl-gcc`, installed by `build.yml`).
- A program can have one `#[global_allocator]`. The one that counts allocations in tests
  (`alloc_count.rs`) is in `tyr-core`'s own tests, a program without this one.
