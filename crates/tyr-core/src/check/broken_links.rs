//! What `check` says of a link between documents that leads nowhere, and the command that
//! changes that link alone (`broken_links:`; ADR 0067). Which links those are is found with the
//! scan ([`crate::scan::Broken`]).

use std::collections::HashMap;

use crate::api::{command_word, operands};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::{Graph, unique_name};
use crate::scan::{Broken, Lead, Project, Why};

/// How a message of one starts, up to what may be said otherwise in another version of the
/// project: the same finding there has the same start.
pub(crate) fn without_the_advice(message: &str) -> &str {
    let ends = [" leads nowhere", " is not there"];
    let at = ends
        .iter()
        .filter_map(|e| Some(message.find(e)? + e.len()))
        .min();
    &message[..at.unwrap_or(message.len())]
}

/// How the finding of `lead` begins: what is wrong, without why.
fn start(lead: &Lead) -> String {
    match lead.picture {
        true => format!("the picture {} is not there", lead.written),
        false => format!("the link {} leads nowhere", lead.written),
    }
}

/// `findings`, lines of what a write changed in the check, without the links that lead nowhere
/// which `lost` names already, by document, address and line, and those that lead somewhere again.
pub(crate) fn not_said_twice(
    findings: Vec<String>,
    project: &Project,
    graph: &Graph,
    lost: &[(&str, &str, usize)],
) -> Vec<String> {
    let names = names(project, graph);
    let place = |b: &Broken| (b.file.clone(), b.lead.written.clone());
    let gone: Vec<(String, String)> = (lost.iter())
        .map(|(file, link, _)| (file.to_string(), link.to_string()))
        .collect();
    let mut left: Vec<String> = Vec::new();
    // What the call wrote itself, to a place it then took away: no edit alone found it.
    let mut own: Vec<String> = Vec::new();
    for b in &project.broken_links {
        if lost.contains(&(b.file.as_str(), b.lead.written.as_str(), b.lead.line)) {
            continue;
        }
        let m = message(b, &names);
        if gone.contains(&place(b)) {
            own.push(m.clone());
        }
        left.push(m);
    }
    let code = format!("warning[{}]: ", Code::BrokenLink);
    let as_now = |f: &String| (f.strip_prefix(&code)).is_some_and(|m| left.iter().any(|l| l == m));
    let exact: Vec<&str> = (findings.iter().filter(|f| as_now(f)))
        .map(|f| without_the_advice(&f[code.len()..]))
        .collect();
    // One that an earlier edit of the call found may stand on another line now.
    let kept: Vec<bool> = (findings.iter())
        .map(|f| match f.strip_prefix(&code) {
            Some(_) if as_now(f) => true,
            Some(m) => {
                let start = without_the_advice(m);
                !exact.contains(&start) && left.iter().any(|l| without_the_advice(l) == start)
            }
            None => true,
        })
        .collect();
    let mut out: Vec<String> = (findings.into_iter().zip(kept))
        .filter_map(|(f, kept)| kept.then_some(f))
        .collect();
    for m in own.iter().map(|m| format!("{code}{m}")) {
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// The name a command finds each item by; none of an id that two have.
fn names<'a>(project: &'a Project, graph: &Graph) -> HashMap<&'a str, Option<String>> {
    let mut names: HashMap<&str, Option<String>> = HashMap::new();
    for it in &project.items {
        (names.entry(it.id.as_str()))
            .and_modify(|n| *n = None)
            .or_insert_with(|| Some(unique_name(project, graph, it)));
    }
    names.insert("", None);
    names
}

/// A warning for each link of `project` that leads nowhere.
pub(super) fn broken_links(project: &Project, graph: &Graph) -> Vec<Diagnostic> {
    if project.broken_links.is_empty() {
        return Vec::new();
    }
    let names = names(project, graph);
    (project.broken_links.iter())
        .map(|b| Diagnostic {
            item: None,
            file: b.file.clone(),
            line: b.lead.line,
            col: b.lead.col,
            severity: Severity::Warning,
            code: Code::BrokenLink,
            message: message(b, &names),
        })
        .collect()
}

fn message(b: &Broken, names: &HashMap<&str, Option<String>>) -> String {
    let lead = &b.lead;
    let written = &lead.written;
    // The address without its anchor, and in the angle brackets it is written in.
    let (from, to) = match written.starts_with('<') {
        true => ("<", ">"),
        false => ("", ""),
    };
    let bare = written.trim_start_matches('<').trim_end_matches('>');
    let path = bare.split_once('#').map_or(bare, |(p, _)| p);
    let own = lead.to == b.file;
    let mend = |new: &str| mend(b, names, &format!("{from}{new}{to}"));
    match &b.why {
        Why::NoFile { elsewhere } => {
            let start = start(lead);
            if let Some((what, with)) = no_scheme(bare) {
                return format!("{start}: {what}; {}", mend(&with));
            }
            let gone = format!("there is no file {}", lead.to);
            match elsewhere {
                Some((path, address)) => {
                    format!("{start}: {gone}, but there is {path}; {}", mend(address))
                }
                None => format!("{start}: {gone}; {}", mend("PATH")),
            }
        }
        Why::Capitals { path, address } => format!(
            "{} on systems that tell capitals from small letters: the file is written {path}; {}",
            start(lead),
            mend(address)
        ),
        Why::NoAnchor { near } => {
            let file = match own {
                true => "this document".to_string(),
                false => lead.to.clone(),
            };
            let anchor = lead.anchor.as_deref().unwrap_or_default();
            let start = format!("{}: {file} has no anchor", start(lead));
            match near {
                Some(near) => format!(
                    "{start} #{anchor}; did you mean #{near}? {}",
                    capital(&mend(&format!("{path}#{near}")))
                ),
                None => crate::hint!(
                    "{start} #{anchor} (`tyr doc {} --outline` lists its headings); {}",
                    operands(&[command_word(&lead.to)]),
                    mend(&format!("{path}#ANCHOR"))
                ),
            }
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    (c.next()).map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// What an address lacks that names a web page or a mailbox and not a file, and the whole one.
fn no_scheme(address: &str) -> Option<(&'static str, String)> {
    let host = address.split(['/', '#', '?']).next().unwrap_or_default();
    let name = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if let Some((who, at)) = address.split_once('@')
        && name(at)
        && at.contains('.')
        && !who.is_empty()
        && !who.contains('/')
    {
        return Some((
            "a mail address starts with mailto:",
            format!("mailto:{address}"),
        ));
    }
    let domain = host.rsplit_once('.').is_some_and(|(_, end)| {
        matches!(
            end,
            "org" | "com" | "net" | "io" | "dev" | "edu" | "gov" | "eu"
        )
    });
    (name(host) && (host.starts_with("www.") || domain)).then(|| {
        (
            "a web address starts with https://",
            format!("https://{address}"),
        )
    })
}

/// The command that changes the address of `b` to `new`; without one that finds it alone, where
/// to change it.
fn mend(b: &Broken, names: &HashMap<&str, Option<String>>, new: &str) -> String {
    let Lead {
        address_line: line,
        edit,
        item,
        ..
    } = &b.lead;
    let by_hand = || match new.contains("PATH") || new.contains("ANCHOR") {
        true => format!("change it on line {line}"),
        false => format!("write {new} on line {line}"),
    };
    let Some(e) = edit else {
        return by_hand();
    };
    let old = format!("{}{}{}", e.before, b.lead.written, e.after);
    let old = crate::shell::option("--replace", &old, posix_quoted);
    let new = format!("{}{new}{}", e.before, e.after);
    let new = crate::shell::option("--with", &new, posix_quoted);
    // A name that begins with `-` stands behind the options.
    let change = |command: &str, name: &str, line: &str| {
        let word = command_word(name);
        let options = crate::words!("{}{} {}", line, old, new);
        match name.starts_with('-') {
            true => crate::hint!("mend it with `tyr {} {} -- {}`", command, options, word),
            false => crate::hint!("mend it with `tyr {} {} {}`", command, word, options),
        }
    };
    match item {
        None => change("doc", &b.file, &format!("--line {} ", e.line)),
        Some(id) => match names.get(id.as_str()).cloned().flatten() {
            Some(name) => change("set", &name, ""),
            None => by_hand(),
        },
    }
}

/// `text` in quotes: it holds parentheses, brackets or quotes. In double ones where that needs no
/// `\\`, which would be no part of the text over MCP.
fn posix_quoted(text: &str) -> String {
    if text.contains('\'') && !text.contains(['"', '$', '`', '\\', '!']) {
        return format!("\"{text}\"");
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}
