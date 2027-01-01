# ADR 0075: One form of a word for every Windows shell

Status: accepted (2027-01).

## Context

tyr shows commands to paste: in hints, in the forms of the web UI, beside a report. Their words were
quoted for a POSIX shell on every system. On Windows the command lands in PowerShell or in `cmd.exe`,
and tyr can't know in which. The two share little:

- `cmd.exe` knows no single quotes. In `'a & b'` it starts a second command at the `&`.
- PowerShell reads `$`, a backtick and curly quotes within double quotes.
- Windows PowerShell 5.1 passes a double quote within a word on without a `\`, PowerShell 7.3 and later
  with one. So no quoted word of PowerShell that holds one reaches a program alike from both. An
  empty word is lost by 5.1.
- `cmd.exe` replaces `%NAME%` also in quotes.

## Decision

- **Double quotes where both read them alike**: `"It's 50 %"`.
- **`--%` before any other word**, and each double quote in it doubled:
  `tyr set SW-1 --title --% "the ""on"" lamp"`. After it PowerShell (since 3.0) hands over the rest of
  the line as it stands, and both versions do so alike. `cmd.exe` passes the `--%` on, and **tyr on
  Windows leaves out an argument `--%`**. A program reads a doubled quote within quotes as one, and
  for `cmd.exe` the text stays in quotes, so that a `&` in it starts nothing.
- **The first character of a variable's name stands outside the quotes**: `"%"P"ATH%"`. No variable is
  called that, so nothing is replaced, and a program joins the parts again.
- **Where no form holds a word, there is no command**: one with a second line, which `cmd.exe` would
  run as a command, or with a `|` or `&&` within curly quotes, where PowerShell would start one. A
  sentence stands in its place, which says why and what does the same without a shell: the terminal
  UI, the web UI, or the form itself. In JSON the command is `null`, and the web UI offers nothing to copy.
  So the type of a word (`shell::Word`) can't be written by `format!`, only by `words!` and `hint!`,
  which know of a word that is none: a hint can't forget the case. A name given to them as plain text
  they can't tell from a word.
- **No command on Windows holds a shortened text.** The web UI's forms show a text of several lines in
  their command by its first one and `…`, and three of many items; on Windows there is none then, and
  every item is named. On Linux and macOS they still do:
  the command can be selected and run, and saves the shortened text.
- **The computer with the project decides.** The server says in its greeting whether it runs on
  Windows; the browser app doesn't ask its own system.
- **One function in the core** (`tyr_core::shell`). Linux and macOS keep the quotes each place had. A
  name or path that a hint once wrote as it is (`name_word`) still is where the shell takes it so, and
  has quotes where it doesn't, such as for a space or a `&`.

## Alternatives turned down

- **Cut the word off, with `…`.** The command starts nothing else, but run all the same it saves the
  shortened text, and nobody is told.
- **A command for each shell, or a setting.** Every hint would be twice as long, or wrong until set.
- **Single quotes, for PowerShell alone.** What `cmd.exe` makes of them can be another command.
- **Double quotes alone.** PowerShell runs what stands in `$(…)`, and drops the backticks of a title.

## Consequences

- Pasted into a tyr older than this one, from `cmd.exe`, a command with `--%` is refused.
- It is not for Git Bash on Windows, which reads `$` and backticks after `--%`.
- Not covered: a curly quote without its partner in one word and a `|` or `&&` in a later one, a word that is `--%` itself, and `!NAME!` in a `cmd.exe` started with `/v:on`.
- On Linux and macOS some hints still write an item's name without quotes; a name with a space needs them.
- The validation cases hold commands as Linux writes them; on Windows `tyr self-test` compares them as
  that system would: words that stand in quotes there. A team's case blessed on Windows that holds a quoted command fits only Windows.
- Over MCP the words stand without `--%` and doubled quotes, since no shell reads them there.
- The rules are tested on every system against a model of the shells, and on Windows with the shells.
