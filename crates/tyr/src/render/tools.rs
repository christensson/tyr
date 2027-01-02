//! Messages reworded for MCP: a command in backticks as the tool and its arguments.

/// The prefix of the MCP tools' names.
pub const TOOL_PREFIX: &str = "tyr_";

/// Messages are written for the command line; over MCP, a command in backticks
/// (`` `tyr review SW-1 --to SYS-2` ``) is named as its tool (`` `tyr_review (SW-1, to: SYS-2)` ``).
pub fn for_tools(msg: &str) -> String {
    for_tools_from(msg, tyr_core::shell::on_windows())
}

/// [`for_tools`], the commands of `msg` written as on Windows when `windows`.
pub(crate) fn for_tools_from(msg: &str, windows: bool) -> String {
    if !msg.contains("`tyr ") {
        return msg.to_string();
    }
    let mut out = String::new();
    let mut rest = msg;
    while let Some(at) = rest.find("`tyr ") {
        let (before, span) = rest.split_at(at + 1);
        out.push_str(before);
        let Some(end) = span.find('`') else {
            rest = span;
            break;
        };
        let cmd = &span[..end];
        out.push_str(&as_tool(&cmd[4..], windows).unwrap_or_else(|| {
            // No tool does it: the command, without what only Windows' shells need.
            match windows && for_windows(cmd) {
                true => plainly(&tyr_core::shell::windows_words(cmd)),
                false => cmd.to_string(),
            }
        }));
        rest = &span[end..];
    }
    out.push_str(rest);
    out
}

/// An error for MCP: [`for_tools`], and each flag it names as the argument it is there
/// ([`tyr_core::api::flags_as_arguments`]).
#[cfg(feature = "mcp")]
pub fn error_for_tools(msg: &str) -> String {
    for_tools(&tyr_core::api::flags_as_arguments(msg))
}

/// The words of a command, `"in quotes"` of either kind kept together, as
/// `tyr_core::api::command_word` writes them.
fn words_of(cmd: &str) -> Vec<&str> {
    let mut quote = None;
    let mut before = ' ';
    cmd.split(move |c: char| {
        match quote {
            Some(q) if q == c => quote = None,
            None if matches!(c, '"' | '\'') && (before.is_whitespace() || before == '=') => {
                quote = Some(c)
            }
            _ => {}
        }
        before = c;
        c.is_whitespace() && quote.is_none()
    })
    .filter(|w| !w.is_empty())
    .collect()
}

/// Where the first word of `cmd` ends, none in an open quote. A `\` escapes
/// in a POSIX shell alone: on Windows it stands in paths, also at their end.
fn word_end(cmd: &str, windows: bool) -> Option<usize> {
    let (mut quote, mut escaped) = (None, false);
    for (at, c) in cmd.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (None | Some('"'), '\\') if !windows => escaped = true,
            (Some(q), _) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, _) if c.is_whitespace() => return Some(at),
            _ => {}
        }
    }
    quote.is_none().then_some(cmd.len())
}

/// The command of `words`, each quoted as it is on Linux.
fn plainly(words: &[String]) -> String {
    let posix = tyr_core::api::posix_word;
    let all = (words.iter()).map(
        |w| match w.strip_prefix("--").and_then(|f| f.split_once('=')) {
            Some((flag, value)) => format!("--{flag}={}", posix(value)),
            None => posix(w),
        },
    );
    all.collect::<Vec<_>>().join(" ")
}

/// Whether `cmd` has a word as only Windows' shells need it: a flag within the quotes, or quotes that
/// begin within a word, or nothing after `=`.
fn for_windows(cmd: &str) -> bool {
    let mut quote = None;
    let mut before = ' ';
    cmd.contains("\"--")
        || cmd.ends_with('=')
        || cmd.chars().any(|c| {
            let within =
                quote.is_none() && ((c == '"' && before != ' ') || (c == ' ' && before == '='));
            match quote {
                Some(q) if q == c => quote = None,
                // An example in tyr's own text may have single ones.
                None if c == '"' || (c == '\'' && matches!(before, ' ' | '=')) => quote = Some(c),
                _ => {}
            }
            before = c;
            within
        })
}

/// `review SW-1 --to SYS-2` as `tyr_review (SW-1, to: SYS-2)`, if it is an operation.
fn as_tool(cmd: &str, windows: bool) -> Option<String> {
    // As Windows' shells need it (ADR 0075): the words themselves, quoted as elsewhere.
    if windows && for_windows(cmd) {
        let words = tyr_core::shell::windows_words(cmd);
        return match words.as_slice() {
            [c, dir, rest @ ..] if c == "-C" => {
                let server = tyr_core::words!("tyr -C {} mcp", tyr_core::shell::windows_word(dir));
                match rest {
                    [] => server.text().map(str::to_string),
                    rest => Some(format!(
                        "{}` on `{}",
                        as_tool(&plainly(rest), false)?,
                        server.text()?
                    )),
                }
            }
            words => as_tool(&plainly(words), false),
        };
    }
    // `-C DIR COMMAND` runs in another directory: over MCP, the tool of a server started
    // there (`tyr_check` on `tyr -C sw/reqs mcp`).
    if let Some(rest) = cmd.strip_prefix("-C ") {
        let rest = rest.trim_start();
        let (dir, rest) = rest.split_at(word_end(rest, windows)?);
        let server = format!("tyr -C {dir} mcp");
        return Some(match rest.trim() {
            "" => server,
            rest => format!("{}` on `{server}", as_tool(rest, windows)?),
        });
    }
    // The user's own files: no tool changes them.
    if ["projects add", "projects remove"]
        .iter()
        .any(|c| cmd.starts_with(c))
    {
        return None;
    }
    // Nor does one confirm a whole project: the user does.
    if cmd == "review ." {
        return None;
    }
    let mut words: Vec<&str> = words_of(cmd);
    // The global `--project ID` before the command is the tool's `project` argument.
    let project = match words.as_slice() {
        ["--project", id, ..] => {
            let id = id.to_string();
            words.drain(..2);
            Some(id)
        }
        _ => None,
    };
    // `tyr --project ID` alone: any tool, with that argument.
    if let (Some(id), []) = (&project, words.as_slice()) {
        return Some(format!("project: {id}"));
    }
    let first = *words.first()?;
    let name = match first {
        "check" if words.contains(&"--fix") => "assign_ids",
        "doc"
            if words
                .iter()
                .any(|w| ["--replace", "--add", "--move", "--from"].contains(w)) =>
        {
            "edit_doc"
        }
        "model"
            if words
                .iter()
                .any(|w| ["--replace", "--content", "--check", "--from"].contains(w)) =>
        {
            "edit_model"
        }
        n => n,
    };
    if name == "assign_ids" {
        words.retain(|w| *w != "--fix");
    }
    // `point` is a tool of its own, not an operation of the core.
    if name != "point" {
        tyr_core::api::ops::find(name).ok()?;
    }
    let mut args: Vec<String> = Vec::new();
    let mut rest = words[1..].iter().peekable();
    // After a `--` alone every word is an operand, also one that begins with `-`.
    let mut operands = false;
    while let Some(w) = rest.next() {
        if *w == "--" && !operands {
            operands = true;
            continue;
        }
        match w.strip_prefix("--").filter(|_| !operands) {
            Some(flag) => {
                let (flag, joined) = match flag.split_once('=') {
                    Some((flag, value)) => (flag, Some(value)),
                    None => (flag, None),
                };
                let flag = flag.replace('-', "_");
                if let Some(v) = joined {
                    args.push(format!("{flag}: {v}"));
                    continue;
                }
                match rest.next_if(|v| !v.starts_with("--")) {
                    Some(v) => args.push(format!("{flag}: {v}")),
                    None => args.push(format!("{flag}: true")),
                }
            }
            None => args.push(w.to_string()),
        }
    }
    if let Some(id) = project {
        args.push(format!("project: {id}"));
    }
    Some(if args.is_empty() {
        format!("{TOOL_PREFIX}{name}")
    } else {
        format!("{TOOL_PREFIX}{name} ({})", args.join(", "))
    })
}
