//! Validation of a scanned project against its model.

use std::collections::{HashMap, HashSet};

use crate::graph::{Graph, value_text};
use crate::scan::{Diagnostic, Item, Project, Severity, sort_diagnostics};

fn diag(
    it: &Item,
    line: usize,
    col: usize,
    sev: Severity,
    code: &'static str,
    msg: String,
) -> Diagnostic {
    Diagnostic {
        file: it.file.clone(),
        line,
        col,
        severity: sev,
        code,
        message: msg,
    }
}

/// All diagnostics for the project: parse problems plus model violations.
pub fn check(project: &Project, graph: &Graph) -> Vec<Diagnostic> {
    let model = &project.model;
    let items = &project.items;
    let mut out = project.diagnostics.clone();
    let e = Severity::Error;

    // Ids
    let mut first_seen: HashMap<&str, usize> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        match &it.raw_id {
            None => out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "missing-id",
                "item has no id (run `tyr check --fix` to assign one)".into(),
            )),
            Some(raw) if uuid::Uuid::parse_str(raw.trim()).is_err() => out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "invalid-id",
                format!("id '{raw}' is not a UUID"),
            )),
            Some(_) => {
                if let Some(&first) = first_seen.get(it.id.as_str()) {
                    out.push(diag(
                        it,
                        it.line,
                        it.col,
                        e,
                        "duplicate-id",
                        format!(
                            "id {} is also used at {}",
                            it.short_id(),
                            items[first].location()
                        ),
                    ));
                } else {
                    first_seen.insert(&it.id, i);
                }
            }
        }
    }

    // Item types, placement and fields
    let mut unique_seen: HashMap<(String, String), usize> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        if it.item_type.is_empty() {
            out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "missing-type",
                "item has no type attribute".into(),
            ));
            continue;
        }
        let Some(def) = model.item_type(&it.item_type) else {
            let known: Vec<&str> = model.items.iter().map(|i| i.name.as_str()).collect();
            out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "unknown-item-type",
                format!(
                    "unknown item type '{}' (the model defines: {})",
                    it.item_type,
                    known.join(", ")
                ),
            ));
            continue;
        };
        if !def.allows_file_type(&it.file_type) {
            out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "file-type-not-allowed",
                format!(
                    "{} items may not be in {} files (allowed: {})",
                    def.name,
                    it.file_type,
                    def.files.join(", ")
                ),
            ));
        }
        if !def.allows_path(&it.file) {
            out.push(diag(
                it,
                it.line,
                it.col,
                e,
                "path-not-allowed",
                format!(
                    "{} items may not be in {} (allowed: {})",
                    def.name,
                    it.file,
                    def.paths.join(", ")
                ),
            ));
        }
        let mut seen_names: HashSet<&str> = HashSet::new();
        for f in &it.raw_fields {
            if !seen_names.insert(&f.name) {
                out.push(diag(
                    it,
                    f.line,
                    f.col,
                    e,
                    "duplicate-field",
                    format!("field '{}' is given more than once", f.name),
                ));
                continue;
            }
            match def.field(&f.name) {
                None => {
                    let known: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
                    out.push(diag(
                        it,
                        f.line,
                        f.col,
                        e,
                        "unknown-field",
                        if known.is_empty() {
                            format!(
                                "{} items have no fields, but '{}' is given",
                                def.name, f.name
                            )
                        } else {
                            format!(
                                "unknown field '{}' for {} (known: {})",
                                f.name,
                                def.name,
                                known.join(", ")
                            )
                        },
                    ));
                }
                Some(fd) => {
                    if let Err(msg) = fd.kind.parse(&f.value) {
                        out.push(diag(
                            it,
                            f.line,
                            f.col,
                            e,
                            "invalid-field-value",
                            format!("field '{}': {msg}", f.name),
                        ));
                    } else if fd.unique {
                        let v = value_text(&it.fields[&f.name]);
                        match unique_seen.get(&(f.name.clone(), v.clone())) {
                            Some(&first) => out.push(diag(
                                it,
                                f.line,
                                f.col,
                                e,
                                "duplicate-unique-value",
                                format!(
                                    "field '{}' must be unique, but '{v}' is also used at {}",
                                    f.name,
                                    items[first].location()
                                ),
                            )),
                            None => {
                                unique_seen.insert((f.name.clone(), v), i);
                            }
                        }
                    }
                }
            }
        }
        for fd in def.fields.iter().filter(|f| f.required) {
            if !it.fields.contains_key(&fd.name) {
                out.push(diag(
                    it,
                    it.line,
                    it.col,
                    e,
                    "missing-field",
                    format!(
                        "required field '{}' ({}) is missing",
                        fd.name,
                        fd.kind.describe()
                    ),
                ));
            }
        }
    }

    // Links
    for it in items {
        let mut seen: HashSet<(&str, &str)> = HashSet::new();
        for l in &it.links {
            if !seen.insert((&l.link_type, &l.target)) {
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    Severity::Warning,
                    "duplicate-link",
                    format!(
                        "link '{}' to {} is given more than once",
                        l.link_type,
                        crate::scan::short_id(&l.target)
                    ),
                ));
                continue;
            }
            if !model.has_link(&l.link_type) {
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    e,
                    "unknown-link-type",
                    format!(
                        "unknown link type '{}' (the model defines: {})",
                        l.link_type,
                        model.link_names().join(", ")
                    ),
                ));
                continue;
            }
            let Some(&t) = graph.by_id.get(&l.target) else {
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    e,
                    "dangling-link",
                    format!(
                        "link '{}' points to {}, which does not exist",
                        l.link_type, l.target
                    ),
                ));
                continue;
            };
            let target = &items[t];
            if model.item_type(&it.item_type).is_none()
                || model.item_type(&target.item_type).is_none()
            {
                continue; // already reported as unknown item type
            }
            if model
                .link_rule(&l.link_type, &it.item_type, &target.item_type)
                .is_none()
            {
                let allowed = model.links_between(&it.item_type, &target.item_type);
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    e,
                    "link-not-allowed",
                    format!(
                        "'{}' links from {} to {} are not allowed{}",
                        l.link_type,
                        it.item_type,
                        target.item_type,
                        if allowed.is_empty() {
                            String::new()
                        } else {
                            format!(" (allowed: {})", allowed.join(", "))
                        }
                    ),
                ));
            }
        }
    }

    // Required links
    for c in coverage(project, graph) {
        for &i in &c.missing {
            let it = &items[i];
            let (code, msg) = if c.incoming {
                (
                    "missing-incoming-link",
                    format!(
                        "needs at least one incoming '{}' link{}",
                        c.link,
                        from_text(&c.other_types)
                    ),
                )
            } else {
                (
                    "missing-outgoing-link",
                    format!(
                        "needs at least one outgoing '{}' link{}",
                        c.link,
                        to_text(&c.other_types)
                    ),
                )
            };
            out.push(diag(it, it.line, it.col, e, code, msg));
        }
    }

    sort_diagnostics(&mut out);
    out
}

fn from_text(types: &[String]) -> String {
    if types.is_empty() {
        String::new()
    } else {
        format!(" from {}", types.join(" or "))
    }
}

fn to_text(types: &[String]) -> String {
    if types.is_empty() {
        String::new()
    } else {
        format!(" to {}", types.join(" or "))
    }
}

/// Coverage of one `require_incoming` / `require_outgoing` rule.
#[derive(Debug, Clone)]
pub struct Coverage {
    pub link: String,
    /// True for `require_incoming`.
    pub incoming: bool,
    /// Item types the rule applies to.
    pub item_types: Vec<String>,
    /// Item types at the other end of the link.
    pub other_types: Vec<String>,
    pub total: usize,
    pub missing: Vec<usize>,
}

pub fn coverage(project: &Project, graph: &Graph) -> Vec<Coverage> {
    let model = &project.model;
    let items = &project.items;
    let mut out = Vec::new();
    for rule in &model.links {
        for incoming in [true, false] {
            if (incoming && !rule.require_incoming) || (!incoming && !rule.require_outgoing) {
                continue;
            }
            let (subjects, others) = if incoming {
                (&rule.to, &rule.from)
            } else {
                (&rule.from, &rule.to)
            };
            let applies = |t: &str| {
                model.item_type(t).is_some()
                    && (subjects.is_empty() || subjects.iter().any(|s| s == t))
            };
            let mut total = 0;
            let mut missing = Vec::new();
            for (i, it) in items.iter().enumerate() {
                if !applies(&it.item_type) {
                    continue;
                }
                total += 1;
                let edges = if incoming {
                    &graph.incoming[i]
                } else {
                    &graph.outgoing[i]
                };
                let ok = edges.iter().any(|e| {
                    let other = &items[e.other];
                    graph.link_type(items, i, e) == rule.name
                        && (others.is_empty() || others.contains(&other.item_type))
                });
                if !ok {
                    missing.push(i);
                }
            }
            let item_types = if subjects.is_empty() {
                vec!["any".to_string()]
            } else {
                subjects.clone()
            };
            out.push(Coverage {
                link: rule.name.clone(),
                incoming,
                item_types,
                other_types: others.clone(),
                total,
                missing,
            });
        }
    }
    out
}

/// Indices of items that have no id.
pub fn items_without_id(project: &Project) -> Vec<usize> {
    project
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.raw_id.is_none())
        .map(|(i, _)| i)
        .collect()
}
