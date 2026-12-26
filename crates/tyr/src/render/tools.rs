/// The prefix of the MCP tools' names.
pub const TOOL_PREFIX: &str = "tyr_";

/// Messages are written for the command line; over MCP, a command in backticks
/// (`` `tyr review SW-1 --to SYS-2` ``) is named as its tool (`` `tyr_review (SW-1, to: SYS-2)` ``).
pub fn for_tools(msg: &str) -> String {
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
        out.push_str(&as_tool(&cmd[4..]).unwrap_or_else(|| cmd.to_string()));
        rest = &span[end..];
    }
    out.push_str(rest);
    out
}

/// An error for MCP: [`for_tools`], and each flag that stands alone between backticks named
/// as the argument it is there, `` `--group-by` `` as `` `group_by` ``. Only an error names
/// flags so; other messages may quote the project's text, which stays as written.
#[cfg(feature = "mcp")]
pub fn error_for_tools(msg: &str) -> String {
    let msg = for_tools(msg);
    let mut out = String::new();
    let mut rest = msg.as_str();
    while let Some(at) = rest.find("`--") {
        let (before, flag) = (&rest[..=at], &rest[at + 3..]);
        out.push_str(before);
        let end = (flag.find(|c: char| !c.is_ascii_lowercase() && c != '-')).unwrap_or(flag.len());
        match end > 0 && flag[end..].starts_with('`') {
            true => out.push_str(&flag[..end].replace('-', "_")),
            false => out.push_str(&rest[at + 1..at + 3 + end]),
        }
        rest = &flag[end..];
    }
    out.push_str(rest);
    out
}

/// `review SW-1 --to SYS-2` as `tyr_review (SW-1, to: SYS-2)`, if it is an operation.
fn as_tool(cmd: &str) -> Option<String> {
    // `-C DIR COMMAND` runs in another directory: over MCP, the tool of a server started
    // there (`tyr_check` on `tyr -C sw/reqs mcp`).
    if let Some(rest) = cmd.strip_prefix("-C ") {
        let rest = rest.trim_start();
        let end = match rest.strip_prefix('"') {
            Some(q) => q.find('"')? + 2,
            None => rest.find(char::is_whitespace).unwrap_or(rest.len()),
        };
        let (dir, rest) = rest.split_at(end);
        let server = format!("tyr -C {dir} mcp");
        return Some(match rest.trim() {
            "" => server,
            rest => format!("{}` on `{server}", as_tool(rest)?),
        });
    }
    // The user's own files: no tool changes them.
    if ["projects add", "projects remove"]
        .iter()
        .any(|c| cmd.starts_with(c))
    {
        return None;
    }
    let mut words: Vec<&str> = cmd.split_whitespace().collect();
    // The global `--project ID` before the command is the tool's `project` argument.
    let project = match words.as_slice() {
        ["--project", id, ..] => {
            let id = id.to_string();
            words.drain(..2);
            Some(id)
        }
        _ => None,
    };
    let first = *words.first()?;
    let name = match first {
        "check" if words.contains(&"--fix") => "assign_ids",
        "doc"
            if words
                .iter()
                .any(|w| ["--replace", "--add", "--from"].contains(w)) =>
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
    while let Some(w) = rest.next() {
        match w.strip_prefix("--") {
            Some(flag) => {
                let flag = flag.replace('-', "_");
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
