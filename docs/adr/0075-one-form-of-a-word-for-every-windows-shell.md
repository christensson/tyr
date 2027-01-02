# ADR 0075: One form of a word for every Windows shell

Status: accepted (2027-01).

## Context

tyr shows commands to paste: in hints, in the forms of the web UI, beside a report. Their words were
quoted for a POSIX shell on every system. On Windows the command lands in PowerShell or in `cmd.exe`,
and tyr can't know in which. The two share little:

- `cmd.exe` knows no single quotes. In `'a & b'` it starts a second command at the `&`.
- PowerShell reads `$`, a backtick and curly quotes within double quotes, and takes a word that goes
  on after its first closing quote for two arguments.
- Windows PowerShell 5.1 puts a command line together and passes a double quote within a word on
  without a `\`; PowerShell 7.3 and later build a list of arguments, and a quote arrives as one. So no
  word of PowerShell that holds one reaches a program alike from both. 5.1 also loses an empty word, and
  the quote that it puts after a word with a space is escaped by a `\` at the word's end.
- `cmd.exe` replaces `%NAME%` and `%NAME:a=b%` also in quotes, the latter over several words.

## Decision

- **Bare words, and double quotes, where all of them read those alike**: `SW-1`, `"It's 50 %"`.
- **A character that one of them reads in quotes stands between two quoted parts**: the `$` of a
  variable or of `$(…)`, the first `%` of `%NAME%`, and a `\` at the end or before such a part:
  `--title="costs "$"5"`, `--text="100 "%"PATH% of"`, `C":\R&D"\`. A `$` before a quote names no
  variable, a name with a quote in it is no variable of `cmd.exe`, and a program joins the parts again.
- **Such a word begins outside the quotes**, or PowerShell would part it: with the name of a flag or
  field and `=`, its first letters and digits (`costs" "$"5"`), or a first `$`, `%` or `/`. One that
  begins otherwise, and an empty one, has a form only behind `--flag=`, and is written so: `--text=`.
- **The strings of a query stand in single quotes**, which mean the same to tyr:
  `-q "key in ['A-1', 'B-2']"`. A query with a quote inside a string, or a comment, is left as it is.
- **Where no form holds a word, there is no command**: one with a line break, a double quote, a curly
  one (PowerShell ends a string at it), a backtick or `$$`, one that has a space and ends in `\`, and, by
  itself, one that is empty, is `--%`, or needs such parts and begins with a sign that can't stand before
  them. A sentence stands in its place, which says why and what does the same without a shell: the
  terminal UI, the web UI, or the form itself. In JSON the command is `null`, and the web UI offers
  nothing to copy.
  So the type of a word (`shell::Word`) can't be written by `format!`, only by `words!` and `hint!`,
  which know of a word that is none: a hint can't forget the case. A name given to them as plain text
  they can't tell from a word.
- **No command holds a shortened text, on any system.** The web UI's forms once showed a text of several
  lines by its first one and `…`, and three of many items: such a command can be selected and run, and
  saves the shortened text. On Linux and macOS the whole text now stands in single quotes with its line
  breaks, every item is named, and the command can be copied; a long one scrolls in its box. On Windows
  there is none for a text of several lines. Items made of several chosen texts are given on Linux and
  macOS as JSON on standard input (`--from - <<'EOF'`); on Windows their command only names a file, and
  there is nothing to copy.
- **The computer with the project decides.** The server says in its greeting whether it runs on
  Windows; the browser app doesn't ask its own system.
- **One function in the core** (`tyr_core::shell`). Linux and macOS keep the quotes each place had. A
  name or path that a hint once wrote as it is (`name_word`) still is where the shell takes it so, and
  has quotes where it doesn't, such as for a space or a `&`. A value that begins with `-` is joined to its
  flag there (`--text='- One'`), which would else be read as another flag.

## Alternatives turned down

- **Cut the word off, with `…`.** The command starts nothing else, but run all the same it saves the
  shortened text, and nobody is told.
- **A command for each shell, or a setting.** Every hint would be twice as long, or wrong until set.
- **Single quotes, for PowerShell alone.** What `cmd.exe` makes of them can be another command.
- **Double quotes alone.** PowerShell runs what stands in `$(…)`, and drops the backticks of a title.
- **`--%`, after which PowerShell hands over the rest of the line as it stands**, with each quote
  doubled. Windows PowerShell does so. PowerShell 7.3 and later part that rest at every space and pass
  each piece on with its quotes as text (`NativeCommandParameterBinder.cs`), so that a title of two words
  arrives in two. And `cmd.exe` passes the sign on, which tyr would have to drop.
- **An encoding that tyr decodes**, or telling from the arguments what was meant: a command would not
  say what it saves, and a wrong guess would save something else.

## Consequences

- A title or text with a double quote has no command on Windows, nor has one with a backtick, such as
  the name of a command in Markdown. It is mostly the forms of the web UI that hold such a text; they
  write it all the same.
- Linux hands a program no word over 128 kB: a command with a longer text is refused by the shell
  ("Argument list too long") and saves nothing. The form writes it.
- It is not for Git Bash on Windows, which reads `$"5"` otherwise.
- Not covered: `!NAME!` in a `cmd.exe` started with `/v:on`.
- The validation cases hold commands as Linux writes them; on Windows `tyr self-test` compares them as
  that system would: words that stand in quotes there. A team's case blessed on Windows that holds a quoted command fits only Windows.
- Over MCP the words stand in quotes as on Linux, since no shell reads them there.
- The rules are tested on every system against a model of the three shells, and on Windows with the
  shells themselves.
