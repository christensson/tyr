# ADR 0038: What a check reads, and when it may pass

Status: accepted (2026-12). Amends ADR 0036 (files the scan does not read); keeps ADR 0002
(typed errors) and ADR 0030 (what a long-running front end watches).

## Context

A check that is to stand as evidence (STK-45) must not pass over items it never read. Fault
seeding found ways it did: a directory the walk could not enter was passed over without a
word (the walk's error was dropped in the scan, in `--unscanned` and in the long-running
walk alike), and a file that could not be read was only a warning, which `tyr check`
without `--strict` passes.

## Decision

- **Every file of a scanned type is read or named.** A walk error is an `unreadable`
  diagnostic at the path it is about: an **error** for a directory the walk cannot list
  ("its files are not scanned") and for a file the scan cannot read, since nothing can be
  said of either; a **warning** for a line of an ignore file that is not a pattern, since more
  is then read, not less (`ignore` passes over an ignore file it cannot open).
- **The long-running walk reports what the one-shot scan reports.** The disk state
  (`disk::DiskState`) keeps what its walk could not read, by project; a rescan adds it as
  the scan does, and a change in it (a directory turned unreadable, or readable again) is
  a change that rescans that project. A write's read-back, which does not walk, keeps what
  the last walk found.
- `--unscanned` leaves walk errors to the scan: one diagnostic per cause.

## Alternatives

- **`unreadable` a warning, failing only with `--strict`.** Rejected: a check without
  `--strict` would pass with items unread.

## Consequences

- A project with an unreadable path fails `tyr check` until the path is readable or listed
  in `.tyrignore`.
