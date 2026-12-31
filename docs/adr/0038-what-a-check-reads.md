# ADR 0038: What a check reads, and when it may pass

Status: accepted (2026-12). Amends ADR 0036 (files the scan does not read); keeps ADR 0002
(typed errors) and ADR 0030 (what a long-running front end watches).

## Context

A check that is to stand as evidence (STK-45) must not pass over items it never read. Fault
seeding found ways it did: a directory the walk could not enter was passed over without a
word (the walk's error was dropped in the scan, in `--unscanned` and in the long-running
walk alike), a check over no items passed even `--strict` and coverage gave such a rule
100 %, a required field written empty passed as given, a code fence or string literal never closed hid the items after it, and a
file that could not be read, or was not UTF-8 though it held tags, was
only a warning at its first line, which `tyr check` without `--strict` passes.

## Decision

- **Every file of a scanned type is read or named.** A walk error is an `unreadable`
  diagnostic at the path it is about: an **error** for a directory the walk cannot list
  ("its files are not scanned") and for a file the scan cannot read, since nothing can be
  said of either; a **warning** for a line of an ignore file that is not a pattern, since more
  is then read, not less (`ignore` passes over an ignore file it cannot open).
- **And every tag of tyr's form is read or named** (amended 2026-12-27). A tag starting with
  `tyr-` that is none of tyr's, misspelt or written by a newer tyr, was text without a word:
  its item or link was in no check, and coverage counted without it. It is still read as
  text, and is an `unknown-tag` **error**, also without `--strict`. The parser reports it
  where it would read a tag of tyr's, so what is an example stays one (a code span within a
  line, a code fence, a string literal, `&lt;`); an address or a path in angle brackets
  (`<tyr-users@example.org>`), the tags of events files, and with an underscore any name but
  tyr's own (`<tyr_core::Item>` is code) are none. A pair is one finding, at the misspelt tag.
- **`not-utf8` is an error where items are lost.** A file that is not UTF-8 is an error
  when its bytes hold `<tyr-` in ASCII or in UTF-16 (LE or BE), else a warning as before:
  a Latin-1 `°` in a comment of a file without items must not fail every legacy project.
  It is reported at the first byte that is not UTF-8, and a UTF-16 file (byte-order mark)
  is named as such.
- **An item in a string of a language read roughly is a warning, `item-not-read`.** One reader
  follows what the strings of shell, JavaScript, C#, Lua and SQL may hold (`comment/strings.rs`),
  but no regular expression, no text of a page, no quote escaped as one database alone has it: that
  takes a parser per language. Where such a string holds an item behind a comment's mark, tyr cannot
  tell whether it is one, and says so: an item is read or told, never neither (`scan/in_string.rs`). The strings of the other languages are read exactly, and
  hold such text on purpose (tyr's own tests).
- **A file whose only line ends are CR is an error, `item-not-read`, where it holds a tag.**
  To tyr it is one line, so a fence, a heading or a comment has no place in it. An error, as
  for `not-utf8`, since no such file is right; nothing of it is read, or half of it would be.
- **Tags after a region never closed are an error, `unclosed-code`.** An unclosed code
  fence (in Markdown, or in a comment, where documentation comments hold fences) or a
  string literal of several lines never terminated runs to the end of the file and hides
  every tag after it. The views record the first such opener (the lexer tells a literal
  closed on the last byte from one never closed); the scan reports it, at the opener,
  only when `<tyr-item` occurs after it, so an unclosed fence without a tag after it stays
  legal Markdown. Every format passes a conformance row for it.
- **A blank field value is no value**, in one place: a value empty after trimming is left
  out of an item's and a document's `fields` (kept in `raw_fields`, so edits and the item
  hash see the bytes) and skipped by the field checks. A required field so written is
  `missing-field` ("is empty"); a blank int, enum or url is no longer an invalid value; a
  blank unique value is not compared; a blank key does not name the item; queries see the
  field absent; and a blank counted field no longer counts in a review fingerprint (the
  current form, ADR 0006; an older-form fingerprint is still compared with its blanks, so
  no link turns suspect for it).
- **A check over nothing does not pass a gate.** `check` whose project or paths hold no
  item warns `no-items` once, at the model file: `tyr check` after `tyr init` passes,
  `tyr check --strict` (the CI gate) fails. Coverage gives a rule over no items no share
  (`percent` absent at `total: 0`), and its last line counts such rules apart (`no items
  yet`) instead of calling them met; its exit status stays 0. A PATH that does not exist
  stays an error; a glob matching nothing is the `no-items` case.
- **Symbolic links and nested projects stay unread, but `--unscanned` searches behind
  them.** Following links stays off: a target outside the root has no project-relative
  path, and one inside is read at its own path. Writing follows none either (amended
  2026-12-27): it replaced the link by a file, so that every item of a linked document stood
  twice, or changed a file outside that no scan reads. `edit::writable` refuses a path with a
  link below the root, the model too, and names the real file; the root itself may be reached
  through one. A nested project stays its own project. On request,
  `--unscanned` searches a link to a file outside the root (any extension) and walks a
  link to a directory outside the root as the scan walks (not one holding the root: that
  would search the project again); and it enters a directory
  skipped as a nested project whose model does not load (a valid one is checked by its
  own `tyr check`). Hits are `unscanned-tag` errors saying why the file was skipped.
- **The long-running walk reports what the one-shot scan reports.** The disk state
  (`disk::DiskState`) keeps what its walk could not read, by project; a rescan adds it as
  the scan does, and a change in it (a directory turned unreadable, or readable again) is
  a change that rescans that project. A write's read-back, which does not walk, keeps what
  the last walk found.
- `--unscanned` leaves walk errors to the scan: one diagnostic per cause.
- **A gate that counts items is not green while an item may be unread** (2026-12). `coverage --strict`
  and `events --strict` may be the only gate somebody looks at, and an item in such a file is in no
  total. They count the places (`not_read.rs`) and fail; without `--strict` they say it. Of another
  project `check` warns once, only where this one links into it or has a rule about it: a product
  would else hear every mistake of the projects it lists (ADR 0009).
- **One list of reasons to doubt a coverage** (`api/coverage/doubts.rs`): `coverage`, its `--strict`,
  `info`, `report` and both UIs read it, so that no two of them disagree on whether it is complete.

## Alternatives

- **`unreadable` a warning, failing only with `--strict`.** Rejected: a check without
  `--strict` would pass with items unread.
- **A blank value as missing only for `required` fields.** Rejected: an empty key would
  still name items and collide as a unique value; and a blank value as
  `invalid-field-value` would fail a field left empty on purpose.
- **Following symbolic links.** Rejected for the reasons above. For writing also because the
  file might be another project's, whose rules this one cannot check.
- **`not-utf8` always an error.** Rejected: legacy sources in Latin-1 without a tag would
  fail every check for files with nothing to read.

- **An unknown tag as a warning.** Rejected: `tyr check` without `--strict` would pass with an
  item unread, unlike every other tag it cannot read (`malformed-tag`).

## Consequences

- A document that shows a `<tyr-…>` placeholder of its own as plain text fails `tyr check` until
  it is in backticks.

- A project with an unreadable path, or a tagged file that is not UTF-8, fails `tyr check`
  until the path is readable, saved as UTF-8 or listed in `.tyrignore`.
