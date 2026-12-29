//! Dynamic tab completion: candidates come from the model and items of the current project.
//!
//! The shell runs `tyr` again with the words typed so far; clap_complete calls these
//! completers for the argument under the cursor. Outside a project, or on any error, they
//! return nothing, so Tab never prints noise.

use std::ffi::OsStr;
use std::path::PathBuf;

use clap_complete::engine::CompletionCandidate;

use tyr_core::api::{Access, Workspace, create};
use tyr_core::graph::ItemRef;
use tyr_core::model::{FieldKind, Model};

/// Words typed so far, after the `--` that clap_complete's shell scripts insert, without the
/// word being completed.
fn typed_words() -> Vec<String> {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let start = args
        .iter()
        .position(|a| a == "--")
        .map(|i| i + 1)
        .unwrap_or(0);
    let mut words: Vec<String> = args[start..].to_vec();
    // bash says which word the cursor is in; other shells pass the words up to the cursor.
    match std::env::var("_CLAP_COMPLETE_INDEX")
        .ok()
        .and_then(|i| i.parse::<usize>().ok())
    {
        Some(i) if i <= words.len() => words.truncate(i),
        _ => {
            words.pop();
        }
    }
    words
}

/// The directory to discover the project from: `-C DIR` if typed, else the current directory.
fn start_dir(words: &[String]) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut it = words.iter();
    while let Some(w) = it.next() {
        if w == "-C" {
            if let Some(d) = it.next() {
                return cwd.join(d);
            }
        } else if let Some(d) = w.strip_prefix("-C") {
            return cwd.join(d);
        }
    }
    cwd
}

/// Positional words after subcommand `sub`, skipping options and their values.
fn positionals_after(words: &[String], sub: &str, opts_with_value: &[&str]) -> Vec<String> {
    let Some(i) = words.iter().position(|w| w == sub) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut it = words[i + 1..].iter();
    while let Some(w) = it.next() {
        if w.starts_with('-') && w.len() > 1 {
            if !w.contains('=') && (opts_with_value.contains(&w.as_str()) || w == "-C") {
                it.next();
            }
            continue;
        }
        out.push(w.clone());
    }
    out
}

const GLOBAL_OPTS: [&str; 4] = ["-C", "--format", "--color", "--project-path"];

fn ws() -> Option<Workspace> {
    Workspace::open_with(
        &start_dir(&typed_words()),
        Access::ReadOnly,
        crate::config::locations(),
    )
    .ok()
}

fn model() -> Option<Model> {
    Model::discover_plain(&start_dir(&typed_words())).ok()
}

fn cand(value: impl Into<String>, help: impl Into<String>) -> CompletionCandidate {
    let help: String = help.into();
    CompletionCandidate::new(value.into()).help((!help.is_empty()).then(|| help.into()))
}

fn filter(current: &OsStr, c: Vec<CompletionCandidate>) -> Vec<CompletionCandidate> {
    let cur = current.to_string_lossy();
    c.into_iter()
        .filter(|c| c.get_value().to_string_lossy().starts_with(cur.as_ref()))
        .collect()
}

/// Item references: unique keys and short ids, each described by type and title.
fn item_candidates(s: &Workspace, only: Option<&[usize]>) -> Vec<CompletionCandidate> {
    let mut out = Vec::new();
    let all: Vec<usize> = (0..s.project().items.len()).collect();
    // Obsolete items only where they are asked for: `tyr obsolete`, or with `--obsolete`.
    let words = typed_words();
    let with_obsolete = words.iter().any(|w| w == "obsolete" || w == "--obsolete");
    for &i in only.unwrap_or(&all) {
        let sum = s.summary(i);
        if sum.id.is_empty() || (sum.obsolete && !with_obsolete) {
            continue;
        }
        let desc = format!("{} {}", sum.item_type, sum.title);
        if let Some(k) = &sum.key {
            out.push(cand(k.clone(), desc.clone()));
        }
        let mut help = desc;
        if let Some(k) = &sum.key {
            help = format!("{k} {help}");
        }
        out.push(cand(sum.short_id.clone(), help));
    }
    out
}

pub fn items(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(s) = ws() else {
        return Vec::new();
    };
    filter(current, item_candidates(&s, None))
}

pub fn item_types(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(m) = model() else { return Vec::new() };
    filter(
        current,
        m.items.iter().map(|i| cand(i.name.clone(), "")).collect(),
    )
}

pub fn link_types(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(m) = model() else { return Vec::new() };
    filter(
        current,
        m.link_names().into_iter().map(|n| cand(n, "")).collect(),
    )
}

fn field_value_candidates(kind: &FieldKind) -> Vec<String> {
    match kind {
        FieldKind::Enum(v) => v.clone(),
        FieldKind::Bool => vec!["true".into(), "false".into()],
        _ => Vec::new(),
    }
}

/// `--field` for `known-gaps`: the fields some item type requires.
pub fn required_fields(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(m) = model() else { return Vec::new() };
    let mut names: Vec<&str> = (m.items.iter().flat_map(|t| &t.fields))
        .filter(|f| f.required)
        .map(|f| f.name.as_str())
        .collect();
    names.sort();
    names.dedup();
    filter(current, names.into_iter().map(|n| cand(n, "")).collect())
}

/// `--field` for `list`: any field name of the model; after `=`, its values.
pub fn fields_any(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(m) = model() else { return Vec::new() };
    let defs: Vec<_> = m.items.iter().flat_map(|i| i.fields.iter()).collect();
    complete_field(current, &defs, "")
}

/// ITEM… NAME=VALUE… for `set`: an item first, then more items and the first one's fields;
/// with a query, any field of the model.
pub fn set_args(current: &OsStr) -> Vec<CompletionCandidate> {
    let words = typed_words();
    if queried(&words) {
        return fields_any(current);
    }
    let pos = positionals_after(&words, "set", &set_opts());
    if pos.is_empty() {
        return items(current);
    }
    let mut out = fields_for_set(current);
    let field = |w: &str| w.contains('=');
    if !field(&current.to_string_lossy()) && !pos[1..].iter().any(|w| field(w)) {
        out.extend(items(current));
    }
    out
}

/// Whether the items are given by a query.
fn queried(words: &[String]) -> bool {
    (words.iter()).any(|w| w == "-q" || w == "--query" || w.starts_with("--query="))
}

/// The options of `set` that take a value.
fn set_opts() -> Vec<&'static str> {
    [
        &GLOBAL_OPTS[..],
        &[
            "--title",
            "--replace",
            "--with",
            "--text",
            "--from",
            "-f",
            "--field",
            "-q",
            "--query",
            "--expected",
        ],
    ]
    .concat()
}

/// NAME=VALUE for `set`: the fields of the first ITEM typed so far; `NAME-=` offers the
/// values it has.
fn fields_for_set(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(s) = ws() else { return Vec::new() };
    let words = typed_words();
    let pos = positionals_after(&words, "set", &set_opts());
    let Some(i) = pos.first().and_then(|r| s.resolve(r).ok()) else {
        return Vec::new();
    };
    let it = s.item(i);
    let Some(def) = s.project().model.item_type(&it.item_type) else {
        return Vec::new();
    };
    let cur = current.to_string_lossy();
    let have = |d: &tyr_core::model::FieldDef| {
        it.raw_fields
            .iter()
            .find(|f| f.name == d.name)
            .and_then(|f| d.values(&f.value).ok())
            .unwrap_or_default()
    };
    // `NAME-=`: only the values the item has.
    if let Some((left, _)) = cur.split_once("-=")
        && let Some(d) = def.field(left).filter(|d| d.multiple)
    {
        return filter(
            current,
            have(d)
                .into_iter()
                .map(|v| cand(format!("{left}-={v}"), ""))
                .collect(),
        );
    }
    let defs: Vec<_> = def.fields.iter().collect();
    let mut out = complete_field(current, &defs, "+-");
    out.extend(filter(current, next_free(current, &defs)));
    // `NAME+=`: only the values the item does not have.
    match cur.split_once("+=").and_then(|(left, _)| def.field(left)) {
        Some(d) if d.multiple => {
            let have = have(d);
            out.into_iter()
                .filter(|c| {
                    let v = c.get_value().to_string_lossy();
                    let last = v.rsplit([',', '=']).next().unwrap_or_default();
                    !have.iter().any(|h| h == last)
                })
                .collect()
        }
        _ => out,
    }
}

/// `--field` for `create`: fields of the TYPE typed so far.
pub fn fields_for_create(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(m) = model() else { return Vec::new() };
    let words = typed_words();
    let pos = positionals_after(
        &words,
        "create",
        &[
            &GLOBAL_OPTS[..],
            &[
                "--title", "--text", "-f", "--field", "--after", "-l", "--link", "--like",
            ],
        ]
        .concat(),
    );
    let defs: Vec<_> = match pos.first().and_then(|t| m.item_type(t)) {
        Some(def) => def.fields.iter().collect(),
        None => m.items.iter().flat_map(|i| i.fields.iter()).collect(),
    };
    let mut out = complete_field(current, &defs, "+");
    out.extend(next_free(current, &defs));
    filter(current, out)
}

/// Unique keys: `key=PREFIX#` for each prefix in use, which takes the next free number.
fn next_free(current: &OsStr, defs: &[&tyr_core::model::FieldDef]) -> Vec<CompletionCandidate> {
    let cur = current.to_string_lossy();
    let Some((name, _)) = cur.split_once('=') else {
        return Vec::new();
    };
    if !defs
        .iter()
        .any(|d| d.name == name && d.unique && d.derive.is_none())
    {
        return Vec::new();
    }
    let Some(s) = ws() else { return Vec::new() };
    let values: Vec<String> = (s.project().items.iter())
        .filter_map(|it| it.fields.get(name).map(tyr_core::graph::value_text))
        .collect();
    let prefixes: std::collections::BTreeSet<&str> = (values.iter())
        .filter_map(|v| create::key::number_prefix(v))
        .collect();
    (prefixes.into_iter())
        .map(|p| {
            let next = create::next_free(s.project(), name, p);
            cand(format!("{name}={p}#"), format!("next free: {next}"))
        })
        .collect()
}

/// `NAME=` and the values after it; `ops` names the operators (`+`, `-`) a multiple field
/// takes before the `=` here.
fn complete_field(
    current: &OsStr,
    defs: &[&tyr_core::model::FieldDef],
    ops: &str,
) -> Vec<CompletionCandidate> {
    let cur = current.to_string_lossy();
    let mut out = Vec::new();
    if let Some((left, value)) = cur.split_once('=') {
        // `name+=` and `name-=` add to and remove from a multiple field.
        let (name, op) = match left.strip_suffix(['+', '-']) {
            Some(n) if !defs.iter().any(|d| d.name == left) => (n, &left[n.len()..]),
            _ => (left, ""),
        };
        let allowed = op.is_empty() || ops.contains(op);
        for d in defs
            .iter()
            .filter(|d| d.name == name && allowed && (op.is_empty() || d.multiple))
        {
            // A multiple field: the values not given yet, after the last comma.
            let (prefix, given): (&str, Vec<&str>) = match value.rfind(',') {
                Some(at) if d.multiple => (
                    &value[..=at],
                    value[..at].split(',').map(str::trim).collect(),
                ),
                _ => ("", Vec::new()),
            };
            for v in field_value_candidates(&d.kind) {
                if !given.contains(&v.as_str()) {
                    out.push(cand(format!("{name}{op}={prefix}{v}"), ""));
                }
            }
        }
    } else {
        for d in defs {
            let c = format!("{}=", d.name);
            if !out
                .iter()
                .any(|o: &CompletionCandidate| o.get_value() == c.as_str())
            {
                let help = if d.multiple {
                    format!("{}, several separated by commas", d.kind.describe())
                } else {
                    d.kind.describe()
                };
                out.push(cand(c, help));
            }
        }
    }
    filter(current, out)
}

/// `--link` for `create`: `LINKTYPE=` and, after it, items; or items directly.
pub fn create_links(current: &OsStr) -> Vec<CompletionCandidate> {
    let Some(s) = ws() else {
        return Vec::new();
    };
    let cur = current.to_string_lossy();
    let m = &s.project().model;
    let words = typed_words();
    let pos = positionals_after(
        &words,
        "create",
        &[
            &GLOBAL_OPTS[..],
            &[
                "--title", "--text", "-f", "--field", "--after", "-l", "--link", "--like",
            ],
        ]
        .concat(),
    );
    let from_type = pos.first().cloned().unwrap_or_default();
    let mut out = Vec::new();
    if let Some((lt, _)) = cur.split_once('=') {
        let targets: Vec<usize> = (0..s.project().items.len())
            .filter(|&i| m.link_rule(lt, &from_type, &s.item(i).item_type).is_some())
            .collect();
        for c in item_candidates(&s, Some(&targets)) {
            let v = format!("{lt}={}", c.get_value().to_string_lossy());
            out.push(cand(
                v,
                c.get_help().map(|h| h.to_string()).unwrap_or_default(),
            ));
        }
    } else {
        for l in &m.links {
            if l.allows_from(&from_type) || from_type.is_empty() {
                let c = format!("{}=", l.name);
                if !out
                    .iter()
                    .any(|o: &CompletionCandidate| o.get_value() == c.as_str())
                {
                    out.push(cand(c, "link type"));
                }
            }
        }
        out.extend(item_candidates(&s, None));
    }
    filter(current, out)
}

/// `link FROM [LINKTYPE] TO…`
pub fn link_args(current: &OsStr) -> Vec<CompletionCandidate> {
    link_like(current, "link")
}

/// `unlink FROM [LINKTYPE] TO…`: only links FROM actually has.
pub fn unlink_args(current: &OsStr) -> Vec<CompletionCandidate> {
    link_like(current, "unlink")
}

fn link_like(current: &OsStr, sub: &str) -> Vec<CompletionCandidate> {
    let Some(s) = ws() else {
        return Vec::new();
    };
    let words = typed_words();
    let opts = [
        &GLOBAL_OPTS[..],
        &["-q", "--query", "--expected", "--instead-of"],
    ]
    .concat();
    let pos = positionals_after(&words, sub, &opts);
    if queried(&words) {
        // The sources are the query's: a link type, then the targets.
        let mut out = match pos.is_empty() {
            true => link_types(current),
            false => Vec::new(),
        };
        out.extend(items(current));
        return out;
    }
    let m = &s.project().model;
    let items = &s.project().items;
    let out = match pos.as_slice() {
        [] => item_candidates(&s, None),
        [from, rest @ ..] => {
            let Ok(f) = s.resolve(from) else {
                return Vec::new();
            };
            let from_it = &items[f];
            let typed_link = rest.first().filter(|w| m.has_link(w)).cloned();
            // Candidate targets.
            let targets: Vec<usize> = if sub == "unlink" {
                s.graph().outgoing[f]
                    .iter()
                    .filter(|e| {
                        typed_link
                            .as_deref()
                            .is_none_or(|l| items[f].links[e.link].link_type == l)
                    })
                    .map(|e| e.other)
                    .collect()
            } else {
                (0..items.len())
                    .filter(|&t| t != f)
                    .filter(|&t| match &typed_link {
                        Some(l) => m
                            .link_rule(l, &from_it.item_type, &items[t].item_type)
                            .is_some(),
                        None => !m
                            .links_between(&from_it.item_type, &items[t].item_type)
                            .is_empty(),
                    })
                    .collect()
            };
            let mut out = Vec::new();
            if rest.is_empty() {
                // Second word: a link type FROM may use, or directly TO.
                let names: Vec<String> = if sub == "unlink" {
                    let mut v: Vec<String> =
                        from_it.links.iter().map(|l| l.link_type.clone()).collect();
                    v.dedup();
                    v
                } else {
                    m.links
                        .iter()
                        .filter(|l| l.allows_from(&from_it.item_type))
                        .map(|l| l.name.clone())
                        .collect()
                };
                let mut seen = Vec::new();
                for n in names {
                    if !seen.contains(&n) {
                        out.push(cand(n.clone(), "link type"));
                        seen.push(n);
                    }
                }
            }
            out.extend(item_candidates(&s, Some(&targets)));
            // Items of external projects, after the project's own.
            let w = s.snapshot().world();
            let mut external = Vec::new();
            if sub == "unlink" {
                for &(li, t) in w
                    .cross
                    .outgoing
                    .get(&ItemRef::local(f))
                    .into_iter()
                    .flatten()
                {
                    if typed_link
                        .as_deref()
                        .is_none_or(|l| from_it.links[li].link_type == l)
                    {
                        external.push(t);
                    }
                }
            } else {
                for x in &m.externals {
                    let Some(k) = w.index_of(&x.id) else { continue };
                    let Some(member) = w.member(k) else { continue };
                    for i in 0..member.project.items.len() {
                        let t = ItemRef {
                            project: k,
                            item: i,
                        };
                        let ty = w.type_name(t, 0);
                        let allowed = match &typed_link {
                            Some(l) => m.link_rule(l, &from_it.item_type, &ty).is_some(),
                            None => !m.links_between(&from_it.item_type, &ty).is_empty(),
                        };
                        if allowed {
                            external.push(t);
                        }
                    }
                }
            }
            for t in external {
                let sum = s.summary_ref(t);
                if sum.id.is_empty() || sum.obsolete {
                    continue;
                }
                let desc = format!(
                    "{} {} [{}]",
                    sum.item_type,
                    sum.title,
                    sum.project.as_deref().unwrap_or_default()
                );
                match &sum.key {
                    Some(k) => out.push(cand(k.clone(), desc)),
                    None => out.push(cand(sum.short_id.clone(), desc)),
                }
            }
            out
        }
    };
    filter(current, out)
}
