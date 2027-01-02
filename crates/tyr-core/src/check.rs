//! Validation of a scanned project against its model.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::graph::{ItemRef, Member, World, value_text};
use crate::known_gaps::{Accepted, Known, Missing};
use crate::markdown::Words;
use crate::model::{Model, TagStyle};
use crate::scan::{Item, Project};

mod broken_links;
mod messages;
mod shared_ids;

pub(crate) use broken_links::{not_said_twice, without_the_advice};
pub(crate) use messages::{Conflicts, FIRST_GET_IT, first_get_it, without_the_copy};
use messages::{Copies, There, dangling_link, duplicate_id, obsolete_message, review_diags};

/// What a `link-not-allowed` message adds: the link types allowed between the two types,
/// else what the source type may link to at all.
fn allowed_text(model: &crate::model::Model, from: &str, allowed: &[&str]) -> String {
    if !allowed.is_empty() {
        return format!(" (allowed: {})", allowed.join(", "));
    }
    model.links_from_text(from)
}

/// The selections of the opened project and what they are about, for the links into other
/// projects: each worked out once for a check (ADR 0047).
struct Outside {
    sel: std::sync::Arc<crate::query::Selections>,
    about: HashMap<usize, Option<About>>,
}

/// What the opened project's selections ask of one project.
struct About {
    /// The selection items that look in it, whatever they find, and their types.
    names: Vec<String>,
    types: Vec<String>,
    /// The item types they are about: a link to another, such as a test, is no part of the
    /// project's scope.
    items: HashSet<String>,
}

impl Outside {
    /// `None` when the model has no selection types.
    fn new(w: &World) -> Option<Outside> {
        if w.own().project.model.selection_types().is_empty() {
            return None;
        }
        let sel = crate::query::Selections::of(w).ok()?;
        Some(Outside {
            sel,
            about: HashMap::new(),
        })
    }

    /// For a link into item `t` of project `k` (`pid`): what is wrong when some selection item
    /// looks in that project and none selects `t` (`link-outside-selection`); nothing while
    /// what they select of it is not known.
    fn told(&mut self, w: &World, k: usize, t: usize, pid: &str) -> Option<String> {
        let sel = &self.sel;
        let about = (self.about.entry(k).or_insert_with(|| About::of(w, sel, k))).as_ref()?;
        let m = w.member(k)?;
        let r = ItemRef {
            project: k,
            item: t,
        };
        if sel.any(r) || !about.items.contains(&m.project.items[t].item_type) {
            return None;
        }
        let target = crate::graph::key_or_short(m.project, &m.project.items[t]);
        Some(format!(
            "to {pid}:{target}, which no selection of this project includes (selections from {pid}: {}); select it in a {} item, or link to an item they select",
            about.names.join(", "),
            about.types.join(" or ")
        ))
    }

    /// For a link of item `from` that is meant to leave the selection, to item `t` of project
    /// `k` (`pid`): what is wrong when `t` is selected all the same
    /// (`link-inside-selection`). One selection item, such as an order, says for itself what
    /// it leaves out: another one may select it.
    fn still(
        &mut self,
        w: &World,
        from: usize,
        (k, t): (usize, usize),
        pid: &str,
    ) -> Option<String> {
        let sel = &self.sel;
        (self.about.entry(k).or_insert_with(|| About::of(w, sel, k))).as_ref()?;
        let r = ItemRef {
            project: k,
            item: t,
        };
        if !sel.any(r) {
            return None;
        }
        let itself = (sel.items.binary_search_by_key(&from, |s| s.item).ok())
            .map(|n| &sel.items[n])
            .filter(|s| s.looks_in.contains(&k));
        if itself.is_some_and(|s| !s.selected.contains(&r)) {
            return None;
        }
        let own = w.own().project;
        let by: Vec<String> = (sel.items.iter())
            .filter(|s| itself.is_none_or(|i| i.item == s.item) && s.selected.contains(&r))
            .map(|s| crate::graph::key_or_short(own, &own.items[s.item]))
            .collect();
        let project = w.member(k)?.project;
        let target = crate::graph::key_or_short(project, &project.items[t]);
        Some(format!(
            "to {pid}:{target}, which this project still selects ({}): both apply; leave it out of the selection, or remove the link",
            by.join(", ")
        ))
    }
}

impl About {
    fn of(w: &World, sel: &crate::query::Selections, k: usize) -> Option<About> {
        let own = w.own().project;
        let from: Vec<&crate::query::Selecting> = (sel.items.iter())
            .filter(|s| s.looks_in.contains(&k))
            .collect();
        if from.is_empty() || !sel.known(k) {
            return None;
        }
        let m = w.member(k)?;
        let types: BTreeSet<&str> = (from.iter())
            .map(|s| own.items[s.item].item_type.as_str())
            .collect();
        let mut items: HashSet<String> = HashSet::new();
        for s in &from {
            for r in s.selected.iter().filter(|r| r.project == k) {
                #[cfg(test)]
                crate::growth::step();
                let ty = &m.project.items[r.item].item_type;
                if !items.contains(ty) {
                    items.insert(ty.clone());
                }
            }
            let asked = s.asks_for.iter().filter(|(p, _)| *p == k);
            items.extend(asked.map(|(_, ty)| ty.clone()));
        }
        items.extend(crate::api::events::scope::types_out_of_scope(w, k, &types));
        Some(About {
            names: (from.iter())
                .map(|s| crate::graph::key_or_short(own, &own.items[s.item]))
                .collect(),
            types: types.iter().map(|t| format!("`{t}`")).collect(),
            items,
        })
    }
}

/// `link-not-allowed`: no rule of the model allows a link of this type from the item's type
/// to `to` (a type of this project, or qualified with another project's id).
fn not_allowed(
    model: &crate::model::Model,
    it: &Item,
    l: &crate::scan::Link,
    to: &str,
) -> Diagnostic {
    let allowed = model.links_between(&it.item_type, to);
    diag(
        it,
        l.line,
        l.col,
        Severity::Error,
        Code::LinkNotAllowed,
        format!(
            "'{}' links from {} to {to} are not allowed{}",
            l.link_type,
            it.item_type,
            allowed_text(model, &it.item_type, &allowed)
        ),
    )
}

/// A link whose target is written by key (or short id) and names item `r`: `link-by-key`,
/// or `link-not-allowed` when the model allows no such link to that item, which
/// `check --fix` then leaves as written.
fn link_by_key(
    w: &World,
    model: &crate::model::Model,
    (host, it): (ItemRef, &Item),
    l: &crate::scan::Link,
    r: ItemRef,
) -> Diagnostic {
    if let Some(d) = forbidden_by_key(w, model, it, l, r) {
        return d;
    }
    let target = w.item(r);
    // `check --fix` leaves the links of an item that shares its id, and one to such an item.
    let first = crate::linktext::unsettled(w, host).or_else(|| crate::linktext::unsettled(w, r));
    if uuid::Uuid::parse_str(&l.target).is_ok() {
        let pid = w.ids[r.project].unwrap_or_default();
        let fix = first.unwrap_or_else(|| format!("`tyr check --fix` writes project=\"{pid}\""));
        return diag(
            it,
            l.line,
            l.col,
            Severity::Error,
            Code::LinkByKey,
            format!(
                "link '{}' points to {}, an item of project '{pid}', but does not name the \
                 project; {fix}",
                l.link_type,
                crate::scan::short_id(&l.target)
            ),
        );
    }
    if let Some(first) = first {
        return diag(
            it,
            l.line,
            l.col,
            Severity::Error,
            Code::LinkByKey,
            format!(
                "link '{}' names {} by key or short id, but a link holds its target's id; {first}",
                l.link_type, l.target
            ),
        );
    }
    let project = match (r.project, &l.project) {
        (0, _) | (_, Some(_)) => String::new(),
        (k, None) => format!(" in project '{}'", w.ids[k].unwrap_or_default()),
    };
    let (id, fix) = match (target.id.as_str(), r.project) {
        ("", 0) => (
            ", and it has none yet".to_string(),
            "`tyr check --fix` writes both",
        ),
        ("", k) => (
            format!(
                ", and it has none yet in project '{}'",
                w.ids[k].unwrap_or_default()
            ),
            "`tyr check --fix` there gives it one, then `tyr check --fix` here writes it",
        ),
        (_, k) if w.other_version(k) => (
            project,
            "first get the version of that project that this model names (see `external-version-differs`)",
        ),
        (id, _) => (format!(": {id}{project}"), "`tyr check --fix` writes it"),
    };
    diag(
        it,
        l.line,
        l.col,
        Severity::Error,
        Code::LinkByKey,
        format!(
            "link '{}' names {} by key or short id, but a link holds its target's id{id}; {fix}",
            l.link_type, l.target
        ),
    )
}

/// For a link written by key that names item `r`: `link-not-allowed` when the model knows
/// both types and allows no such link between them.
fn forbidden_by_key(
    w: &World,
    model: &crate::model::Model,
    it: &Item,
    l: &crate::scan::Link,
    r: ItemRef,
) -> Option<Diagnostic> {
    (!crate::linktext::allowed(w, it, l, r)).then(|| not_allowed(model, it, l, &w.type_name(r, 0)))
}

/// With `link_text: true`: a link whose text is not its target's key. Where the target's id
/// does not stand for it, nobody knows whose key it is to be: in this project the finding
/// about that id is all there is to say.
fn stale_link_text(
    out: &mut Vec<Diagnostic>,
    w: &World,
    (host, it): (ItemRef, &Item),
    l: &crate::scan::Link,
    r: ItemRef,
) {
    let target = crate::linktext::unsettled(w, r);
    if r.is_local() && target.is_some() {
        return;
    }
    let want = crate::linktext::text_for(w, r);
    let what = match l.text.as_deref() {
        Some(t) if t == want => return,
        Some(t) => format!("has the text '{t}', but its target's key is {want}"),
        None => format!("has no text; it is to carry its target's key, {want}"),
    };
    let fix = (target.or_else(|| crate::linktext::unsettled(w, host)))
        .unwrap_or_else(|| "`tyr check --fix` writes it".into());
    let message = format!(
        "'{}' link to {want} {what} (link_text: true; {fix})",
        l.link_type
    );
    out.push(diag(
        it,
        l.line,
        l.col,
        Severity::Warning,
        Code::StaleLinkText,
        match w.other_version(r.project) {
            true => first_get_it(&message),
            false => message,
        },
    ));
}

fn diag(it: &Item, line: usize, col: usize, sev: Severity, code: Code, msg: String) -> Diagnostic {
    Diagnostic {
        item: None,
        file: it.file.clone(),
        line,
        col,
        severity: sev,
        code,
        message: msg,
    }
}

/// The first ATX heading (`# …`) of Markdown `text`, outside code fences.
fn markdown_heading(text: &str) -> Option<&str> {
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if t.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if t.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            return Some(t);
        }
    }
    None
}

/// The remedy for a unique value given twice: a value ending in a number gets the next
/// free one of its prefix in `numbered`, any other a placeholder; `name` names the item.
fn another_value(numbered: Option<&Project>, field: &str, value: &str, name: &str) -> String {
    let name = crate::api::name_word(name);
    let prefix = value.trim_end_matches(|c: char| c.is_ascii_digit());
    match numbered.filter(|_| prefix.len() < value.len()) {
        Some(p) => {
            let next = crate::api::create::next_free(p, field, prefix);
            let value = crate::api::name_flag(field, &next);
            crate::hint!(
                "the next free is {next} (`tyr set {} --field {}`)",
                name,
                value
            )
        }
        None => crate::hint!(
            "give one of them another value (`tyr set {} --field {field}=VALUE`)",
            name
        ),
    }
}

/// Whether the link `l` of the opened project leads to no item, in a project that is loaded.
fn dangling(w: &World, l: &crate::scan::Link) -> bool {
    let own = w.own().project;
    let loaded = crate::graph::is_local(own, l)
        || (l.project.as_deref())
            .and_then(|p| w.member(w.index_of(p)?))
            .is_some();
    loaded
        && crate::linktext::by_id(w, 0, l).is_none()
        && crate::linktext::by_key(w, 0, l).is_none()
}

/// Check the fields written on one item or document of type `def` in `file` (its tag at
/// `line`, `col`): unknown, duplicated, invalid, repeated and non-unique values, and with
/// `required` the required ones missing. `unique_seen` holds where each unique value was
/// first given (`location`: "by 8b8e724f at file:line" or "at file:line"). `name` is how a
/// command names the subject (an item's short id, a document's path); `numbered` is the
/// project whose numbers give the next free value of a duplicate (items only); `copy` that
/// the item is reported as a `duplicate-id`. `needs` tells whether a required field without a
/// value is reported; `conflicts` the files that hold both sides of a merge at once.
#[allow(clippy::too_many_arguments)]
fn check_fields<'a>(
    def: &crate::model::ItemType,
    file: &'a str,
    (line, col): (usize, usize),
    raw_fields: &[crate::scan::RawFieldValue],
    fields: &std::collections::BTreeMap<String, serde_json::Value>,
    (location, name, numbered, copy): (String, &str, Option<&Project>, bool),
    needs: &dyn Fn(&str) -> bool,
    conflicts: &Conflicts,
    unique_seen: &mut HashMap<(String, String), (String, &'a str)>,
    out: &mut Vec<Diagnostic>,
) {
    let e = Severity::Error;
    let d = |line: usize, col: usize, severity: Severity, code: Code, message: String| Diagnostic {
        item: None,
        file: file.to_string(),
        line,
        col,
        severity,
        code,
        message,
    };
    // A copy of an item, id and all, is reported once: as the `duplicate-id` it is.
    let same_item = |first: &str| copy && first.starts_with(&format!("by {name} at "));
    let mut seen_names: HashSet<&str> = HashSet::new();
    for f in raw_fields {
        if !seen_names.insert(&f.name) {
            out.push(d(
                f.line,
                f.col,
                e,
                Code::DuplicateField,
                format!("field '{}' is given more than once", f.name),
            ));
            continue;
        }
        match def.field(&f.name) {
            None => {
                let known: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
                let layout = if def.name == crate::model::DOC_TYPE && f.name == "layout" {
                    "; the layout is named by tyr-layout=\"…\""
                } else {
                    ""
                };
                out.push(d(
                    f.line,
                    f.col,
                    e,
                    Code::UnknownField,
                    if known.is_empty() && def.name == crate::model::DOC_TYPE {
                        format!(
                            "the model gives documents no fields (`documents: fields:`), but '{}' is given{layout}",
                            f.name
                        )
                    } else if known.is_empty() {
                        format!(
                            "{} items have no fields, but '{}' is given",
                            def.name, f.name
                        )
                    } else {
                        format!(
                            "unknown field '{}' for {} (known: {}){}{layout}",
                            f.name,
                            def.name,
                            known.join(", "),
                            crate::diagnostic::suggestion(&f.name, &known)
                        )
                    },
                ));
            }
            Some(fd) if fd.derive.is_some() => out.push(d(
                f.line,
                f.col,
                e,
                Code::WrittenDerivedField,
                format!(
                    "field '{}' is derived ({}): the value written here is ignored; remove it",
                    f.name,
                    fd.derive.as_ref().map_or("", |d| d.source.as_str())
                ),
            )),
            // A blank value is no value: `required` says so below.
            Some(_) if f.value.trim().is_empty() => {}
            Some(fd) => {
                if matches!(fd.kind, crate::model::FieldKind::Markdown)
                    && let Some(h) = markdown_heading(&f.value)
                {
                    out.push(d(
                        f.line,
                        f.col,
                        Severity::Warning,
                        Code::HeadingInField,
                        format!(
                            "field '{}' holds the heading '{h}', which renders as a heading of the document; use bold text",
                            f.name
                        ),
                    ));
                }
                if let Err(why) = fd.parse(&f.value) {
                    let mut msg = format!("{why}{}", fd.whose_type());
                    // Several values in a field that holds one.
                    let parts: Vec<&str> = f.value.split(',').map(str::trim).collect();
                    if !fd.multiple
                        && parts.len() > 1
                        && parts.iter().all(|p| fd.kind.parse(p).is_ok())
                    {
                        msg = "it holds one value; give it `multiple: true` in the model to hold several".into();
                    }
                    out.push(d(
                        f.line,
                        f.col,
                        e,
                        Code::InvalidFieldValue,
                        format!("field '{}': {msg}", f.name),
                    ));
                } else if fd.multiple && !fd.repeated(&f.value).is_empty() {
                    out.push(d(
                        f.line,
                        f.col,
                        Severity::Warning,
                        Code::RepeatedValue,
                        format!(
                            "field '{}' gives {} more than once",
                            f.name,
                            fd.repeated(&f.value).join(", ")
                        ),
                    ));
                } else if fd.unique {
                    let v = value_text(&fields[&f.name]);
                    match unique_seen.get(&(f.name.clone(), v.clone())) {
                        Some((first, _)) if same_item(first) => {}
                        Some((first, there)) => out.push(d(
                            f.line,
                            f.col,
                            e,
                            Code::DuplicateUniqueValue,
                            format!(
                                "field '{}' must be unique, but '{v}' is also used {first}; {}",
                                f.name,
                                (conflicts.resolve_first([file, there]))
                                    .unwrap_or_else(|| another_value(numbered, &f.name, &v, name))
                            ),
                        )),
                        None => {
                            unique_seen.insert((f.name.clone(), v), (location.clone(), file));
                        }
                    }
                }
            }
        }
    }
    // Derived values that must be unique: they have no place of their own, so the item's.
    for fd in def.fields.iter().filter(|f| f.unique && f.derive.is_some()) {
        let Some(v) = fields.get(&fd.name) else {
            continue;
        };
        let v = value_text(v);
        match unique_seen.get(&(fd.name.clone(), v.clone())) {
            Some((first, _)) if same_item(first) => {}
            Some((first, there)) => out.push(d(
                line,
                col,
                e,
                Code::DuplicateUniqueValue,
                format!(
                    "derived field '{}' must be unique, but '{v}' is also used {first}{}",
                    fd.name,
                    (conflicts.resolve_first([file, there]))
                        .map_or(String::new(), |says| format!("; {says}"))
                ),
            )),
            None => {
                unique_seen.insert((fd.name.clone(), v), (location.clone(), file));
            }
        }
    }
    for fd in def.fields.iter().filter(|f| f.required) {
        if crate::known_gaps::field_is_empty(fields, &fd.name) && needs(&fd.name) {
            let written = raw_fields.iter().any(|f| f.name == fd.name);
            out.push(d(
                line,
                col,
                e,
                Code::MissingField,
                format!(
                    "required field '{}' ({}) is {}",
                    fd.name,
                    fd.kind.describe(),
                    if written { "empty" } else { "missing" }
                ),
            ));
        }
    }
}

/// A diagnostic about the model itself, reported at the model file.
pub(crate) fn model_diag(
    model: &crate::model::Model,
    sev: Severity,
    code: Code,
    message: String,
) -> Diagnostic {
    Diagnostic {
        item: None,
        file: model.rel_path(&model.model_path),
        line: 1,
        col: 1,
        severity: sev,
        code,
        message,
    }
}

/// The project that `d` says is not available, where nothing is lost by saying so of many
/// together: nothing is at its place, and nothing here points into it. A project that is
/// there and cannot be read is not among them: its fault is to be seen.
pub fn only_absent(d: &Diagnostic) -> Option<&str> {
    if d.code != Code::ExternalUnavailable {
        return None;
    }
    let (id, rest) = (d.message.strip_prefix("project '")?).split_once("' is not available (")?;
    let why = rest.strip_suffix("); 0 links into it were not checked (see `tyr projects`)")?;
    let absent = why == crate::api::NOT_FOUND
        || why == crate::api::NOT_LOADED
        || (why.ends_with(" does not exist") && !why.starts_with("invalid model "));
    absent.then_some(id)
}

/// Add to what is said of a value refused by a type another project defines that the copy of
/// that project is not the version named: the field knows only its own model.
fn of_other_versions(w: &World, out: &mut [Diagnostic]) {
    for (k, pid) in w.ids.iter().enumerate() {
        let Some(pid) = pid.filter(|_| w.other_version(k)) else {
            continue;
        };
        let end = format!(" from {pid} as found here)");
        for d in out.iter_mut().filter(|d| d.message.ends_with(&end)) {
            d.message.push_str(FIRST_GET_IT);
        }
    }
}

/// All diagnostics for the opened project: parse problems plus model violations. Links
/// into external projects are checked against those that are loaded.
pub fn check(w: &World) -> Vec<Diagnostic> {
    check_known(w).0
}

/// [`check`], with the gaps it doesn't report because the project knows them (ADR 0065), in
/// the order of its entries and items: whoever tells the first tells how many the second are.
pub fn check_known(w: &World) -> (Vec<Diagnostic>, Vec<Known>) {
    judge(w, true)
}

/// [`check`] as if the project had no list of known gaps.
pub(crate) fn check_without_list(w: &World) -> Vec<Diagnostic> {
    judge(w, false).0
}

fn judge(w: &World, with_list: bool) -> (Vec<Diagnostic>, Vec<Known>) {
    let Member { project, graph } = w.own();
    count_run(&project.model.root);
    let model = &project.model;
    let items = &project.items;
    let mut out = project.diagnostics.clone();
    let e = Severity::Error;

    let conflicts = Conflicts::of(w);

    // Ids
    let mut first_seen: HashMap<&str, usize> = HashMap::new();
    let mut later: HashMap<&str, usize> = HashMap::new();
    for &i in &graph.copies {
        *later.entry(items[i].id.as_str()).or_default() += 1;
    }
    for (i, it) in items.iter().enumerate() {
        crate::stop::here();
        match &it.raw_id {
            None => out.push(diag(
                it,
                it.line,
                it.col,
                e,
                Code::MissingId,
                "item has no id (run `tyr check --fix` to assign one)".into(),
            )),
            Some(raw) if uuid::Uuid::parse_str(raw.trim()).is_err() => out.push(diag(
                it,
                it.line,
                it.col,
                e,
                Code::InvalidId,
                format!(
                    "id '{raw}' is not a UUID: take `id=\"{raw}\"` out of the tag, then `tyr \
                     check --fix` writes one; name the item by its key where a link has '{raw}'"
                ),
            )),
            Some(_) => {
                if let Some(&first) = first_seen.get(it.id.as_str()) {
                    out.push(diag(
                        it,
                        it.line,
                        it.col,
                        e,
                        Code::DuplicateId,
                        duplicate_id(
                            (project, graph),
                            &items[first],
                            it,
                            &Copies {
                                of_this: 1 + later.get(it.id.as_str()).copied().unwrap_or(1),
                                all: graph.copies.len(),
                            },
                            &conflicts,
                        ),
                    ));
                } else {
                    first_seen.insert(&it.id, i);
                }
            }
        }
    }

    // Items whose test function is gone, as the scan found them.
    for it in items.iter() {
        if let Some(why) = &it.no_test {
            let message = messages::no_test_function((project, graph), it, why);
            let (line, col) = (it.line, it.col);
            let warning = Severity::Warning;
            out.push(diag(it, line, col, warning, Code::NoTestFunction, message));
        }
    }

    // Document ids: optional, but a UUID unique among items and documents when given.
    let mut doc_ids: HashMap<&str, &str> = HashMap::new();
    for doc in &project.docs {
        let Some(raw) = &doc.raw_id else { continue };
        let d = |code: Code, message: String| Diagnostic {
            item: None,
            file: doc.key.clone(),
            line: doc.line,
            col: doc.col,
            severity: e,
            code,
            message,
        };
        if uuid::Uuid::parse_str(raw.trim()).is_err() {
            out.push(d(Code::InvalidId, format!("id '{raw}' is not a UUID")));
        } else if let Some(&first) = first_seen.get(doc.id.as_str()) {
            out.push(d(
                Code::DuplicateId,
                format!(
                    "id {} is also used at {}",
                    crate::scan::short_id(&doc.id),
                    items[first].location()
                ),
            ));
        } else if let Some(first) = doc_ids.insert(&doc.id, &doc.key) {
            out.push(d(
                Code::DuplicateId,
                format!(
                    "id {} is also used by the document {first}",
                    crate::scan::short_id(&doc.id),
                ),
            ));
        }
    }

    // Document fields; required ones only in the documents `documents: paths` covers.
    let mut doc_unique: HashMap<(String, String), (String, &str)> = HashMap::new();
    for doc in &project.docs {
        check_fields(
            &model.documents,
            &doc.key,
            (doc.line, doc.col),
            &doc.raw_fields,
            &doc.fields,
            (
                format!("at {}:{}", doc.key, doc.line),
                &doc.key,
                None,
                false,
            ),
            &|_| model.documents.allows_path(&doc.key),
            &conflicts,
            &mut doc_unique,
            &mut out,
        );
    }

    // Item types, placement and fields
    let mut unique_seen: HashMap<(String, String), (String, &str)> = HashMap::new();
    // The items known to lack a required field, by its name.
    let accepted = Accepted::new(w);
    let by_field = match with_list {
        true => accepted.fields(),
        false => HashMap::new(),
    };
    let nobody = HashMap::new();
    let known_field = |name: &str| by_field.get(name).unwrap_or(&nobody);
    let known_fields = std::cell::RefCell::new(Vec::new());
    for (i, it) in items.iter().enumerate() {
        if it.item_type.is_empty() {
            out.push(diag(
                it,
                it.line,
                it.col,
                e,
                Code::MissingType,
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
                Code::UnknownItemType,
                format!(
                    "unknown item type '{}' (the model defines: {})",
                    it.item_type,
                    known.join(", ")
                ),
            ));
            continue;
        };
        place_diags(def, it, &mut out);
        check_fields(
            def,
            &it.file,
            (it.line, it.col),
            &it.raw_fields,
            &it.fields,
            (
                format!("by {} at {}", it.short_id(), it.location()),
                it.short_id(),
                Some(project),
                graph.is_copy(i) && uuid::Uuid::parse_str(&it.id).is_ok(),
            ),
            &|field| match known_field(field).get(&ItemRef::local(i)) {
                Some(&entry) => {
                    let item = ItemRef::local(i);
                    known_fields.borrow_mut().push(Known { entry, item });
                    false
                }
                None => true,
            },
            &conflicts,
            &mut unique_seen,
            &mut out,
        );
    }

    // Derived values that could not be computed.
    for de in &project.derive_errors {
        let message = format!("derived field '{}' {}", de.field, de.message);
        match de.item.and_then(|i| items.get(i)) {
            Some(it) => out.push(diag(
                it,
                it.line,
                it.col,
                Severity::Warning,
                Code::DeriveFailed,
                message,
            )),
            None => {
                if let Some(doc) = project.docs.get(de.doc) {
                    out.push(Diagnostic {
                        item: None,
                        file: doc.key.clone(),
                        line: doc.line,
                        col: doc.col,
                        severity: Severity::Warning,
                        code: Code::DeriveFailed,
                        message,
                    });
                }
            }
        }
    }

    // Links
    let here = There {
        project,
        graph,
        k: 0,
        pid: None,
        conflicts: &conflicts,
        other_version: false,
    };
    let mut unchecked: std::collections::BTreeMap<&str, usize> = Default::default();
    // The opened project's selections, once a link into another project asks (ADR 0047).
    let mut outside: Option<Option<Outside>> = None;
    for (i, it) in items.iter().enumerate() {
        let mut seen: HashSet<(&str, &str, Option<&str>)> = HashSet::new();
        for l in &it.links {
            if !seen.insert((&l.link_type, &l.target, l.project.as_deref())) {
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    Severity::Warning,
                    Code::DuplicateLink,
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
                    Code::UnknownLinkType,
                    format!(
                        "unknown link type '{}' (the model defines: {})",
                        l.link_type,
                        model.link_names().join(", ")
                    ),
                ));
                continue;
            }
            if !crate::graph::is_local(project, l) {
                let pid = l.project.as_deref().unwrap_or_default();
                if !model.externals.iter().any(|x| x.id == pid) {
                    out.push(diag(
                        it,
                        l.line,
                        l.col,
                        e,
                        Code::UnknownProject,
                        format!(
                            "link '{}' names project '{pid}', which the model does not \
                             list under externals",
                            l.link_type
                        ),
                    ));
                    continue;
                }
                let Some(m) = w.index_of(pid).and_then(|k| w.member(k)) else {
                    *unchecked.entry(pid).or_insert(0) += 1;
                    continue;
                };
                let k = w.index_of(pid).unwrap_or(0);
                let there = There {
                    project: m.project,
                    graph: m.graph,
                    k,
                    pid: Some(pid),
                    conflicts: &conflicts,
                    other_version: w.other_version(k),
                };
                let Some(&t) = m.graph.by_id.get(&l.target) else {
                    if let Some(r) = crate::linktext::by_key(w, 0, l) {
                        out.push(link_by_key(w, model, (ItemRef::local(i), it), l, r));
                        continue;
                    }
                    out.push(diag(
                        it,
                        l.line,
                        l.col,
                        e,
                        Code::DanglingLink,
                        dangling_link(
                            w,
                            l,
                            it,
                            &crate::graph::unique_name(project, graph, it),
                            &there,
                        ),
                    ));
                    continue;
                };
                let target = &m.project.items[t];
                review_diags(&mut out, (project, graph), it, l, &there, target);
                if model.link_text {
                    let r = ItemRef {
                        project: w.index_of(pid).unwrap_or(0),
                        item: t,
                    };
                    stale_link_text(&mut out, w, (ItemRef::local(i), it), l, r);
                }
                if target.obsolete && !it.obsolete {
                    out.push(diag(
                        it,
                        l.line,
                        l.col,
                        Severity::Warning,
                        Code::LinkToObsolete,
                        obsolete_message(
                            l,
                            it,
                            &crate::graph::unique_name(project, graph, it),
                            &there,
                            target,
                        ),
                    ));
                }
                let to = crate::model::qualified(pid, &target.item_type);
                if model.item_type(&it.item_type).is_some()
                    && model.link_rule(&l.link_type, &it.item_type, &to).is_none()
                {
                    out.push(not_allowed(model, it, l, &to));
                }
                if !it.obsolete
                    && !target.obsolete
                    && let Some(outside) = outside.get_or_insert_with(|| Outside::new(w))
                    && let Some((code, m)) =
                        match model.leaves_selection(&l.link_type, &it.item_type, &to) {
                            true => (outside.still(w, i, (k, t), pid))
                                .map(|m| (Code::LinkInsideSelection, m)),
                            false => (outside.told(w, k, t, pid))
                                .map(|m| (Code::LinkOutsideSelection, m)),
                        }
                {
                    out.push(diag(
                        it,
                        l.line,
                        l.col,
                        Severity::Warning,
                        code,
                        format!("link '{}' {m}", l.link_type),
                    ));
                }
                continue;
            }
            let Some(&t) = graph.by_id.get(&l.target) else {
                if let Some(r) = crate::linktext::by_key(w, 0, l) {
                    out.push(link_by_key(w, model, (ItemRef::local(i), it), l, r));
                    continue;
                }
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    e,
                    Code::DanglingLink,
                    if l.target.is_empty() {
                        format!("link '{}' has an empty target", l.link_type)
                    } else if let [a, rest @ .., b] = crate::linktext::ambiguous(w, 0, l).as_slice()
                    {
                        let mut names: Vec<String> = vec![format!("'{a}'")];
                        names.extend(rest.iter().map(|p| format!("'{p}'")));
                        format!(
                            "link '{}' names {} by key, which is an item in projects {} and \
                             '{b}'; write project=\"…\" to say which",
                            l.link_type,
                            l.target,
                            names.join(", ")
                        )
                    } else if (project.docs.iter()).any(|d| d.id == l.target || d.key == l.target) {
                        format!(
                            "link '{}' points to the document {}; links point to items, not \
                             to documents",
                            l.link_type, l.target
                        )
                    } else {
                        let from = crate::graph::unique_name(project, graph, it);
                        dangling_link(w, l, it, &from, &here)
                    },
                ));
                continue;
            };
            let target = &items[t];
            review_diags(&mut out, (project, graph), it, l, &here, target);
            if model.link_text {
                stale_link_text(&mut out, w, (ItemRef::local(i), it), l, ItemRef::local(t));
            }
            if target.obsolete && !it.obsolete {
                out.push(diag(
                    it,
                    l.line,
                    l.col,
                    Severity::Warning,
                    Code::LinkToObsolete,
                    obsolete_message(
                        l,
                        it,
                        &crate::graph::unique_name(project, graph, it),
                        &here,
                        target,
                    ),
                ));
            }
            if model.item_type(&it.item_type).is_none()
                || model.item_type(&target.item_type).is_none()
            {
                continue; // already reported as unknown item type
            }
            if model
                .link_rule(&l.link_type, &it.item_type, &target.item_type)
                .is_none()
            {
                out.push(not_allowed(model, it, l, &target.item_type));
            }
        }
    }

    let mut unchecked_refs = std::collections::BTreeMap::new();
    crate::refs::check(w, &mut out, &mut unchecked_refs);
    let mut unchecked_queries = std::collections::BTreeMap::new();
    let mut told = HashSet::new();
    crate::refs::check_queries(w, &mut out, &mut unchecked_queries, &mut told);
    let mut unchecked_columns = std::collections::BTreeMap::new();
    crate::refs::check_tables(w, &mut out, &mut unchecked_columns, &mut told);
    if model.plain_keys.is_some() {
        out.extend(plain_keys(w));
    }
    out.extend(broken_links::broken_links(project, graph));

    // Exceptions from a required link that cannot work: they excuse nothing (ADR 0049).
    for (severity, code, p) in crate::exceptions::problems(w) {
        out.push(model_diag(model, severity, code, p));
    }
    // Rules of what a run is not meant to judge that name nothing there (ADR 0046).
    for (severity, code, p) in crate::api::events::scope::problems(w, &model.events) {
        out.push(model_diag(model, severity, code, p));
    }

    // Rules that read a selection no item states (ADR 0047).
    let events: Vec<_> = model.events.iter().collect();
    out.extend(crate::api::events::stale::without_selection(w, &events));

    // Cycles of one link type: reported once each, on the item whose link closes it.
    link_cycles(project, graph, &mut out);

    // External projects that could not be loaded, and rules naming types they lack.
    for x in &model.externals {
        let Some(k) = w.index_of(&x.id) else { continue };
        match w.member(k) {
            None => {
                let n = unchecked.get(x.id.as_str()).copied().unwrap_or(0);
                let r = unchecked_refs.get(&x.id).copied().unwrap_or(0);
                let q = unchecked_queries.get(&x.id).copied().unwrap_or(0);
                let c = unchecked_columns.get(&x.id).copied().unwrap_or(0);
                let count = |n: usize, one: &str, many: &str| {
                    format!("{n} {}", if n == 1 { one } else { many })
                };
                let mut parts = vec![count(n, "link", "links")];
                if r > 0 {
                    parts.push(count(r, "reference", "references"));
                }
                if q > 0 {
                    parts.push(count(q, "query", "queries"));
                }
                if c > 0 {
                    parts.push(count(c, "table column", "table columns"));
                }
                let last = parts.pop().expect("one part");
                let what = if parts.is_empty() {
                    last
                } else {
                    format!("{} and {last}", parts.join(", "))
                };
                let r = r + q + c;
                out.push(model_diag(
                    model,
                    Severity::Warning,
                    Code::ExternalUnavailable,
                    format!(
                        "project '{}' is not available ({}); {what} into it {} not checked \
                         (see `tyr projects`)",
                        x.id,
                        w.problems[k]
                            .and_then(|p| p.lines().next())
                            .unwrap_or("not loaded"),
                        if n + r == 1 { "was" } else { "were" },
                    ),
                ));
            }
            Some(m) => {
                if let Some(why) = w.versions[k].and_then(|v| v.warning(&x.id)) {
                    out.push(model_diag(
                        model,
                        Severity::Warning,
                        Code::ExternalVersionDiffers,
                        why,
                    ));
                }
                for rule in &model.links {
                    for t in &rule.to {
                        if let Some((p, ty)) = crate::model::split_qualified(t)
                            && p == x.id
                            && ty != "*"
                            && m.project.model.item_type(ty).is_none()
                        {
                            out.push(model_diag(
                                model,
                                e,
                                Code::UnknownItemType,
                                format!(
                                    "links '{}': project '{p}' has no item type '{ty}'",
                                    rule.name
                                ),
                            ));
                        }
                    }
                }
                // `through: [PROJECT:LINK]` names a link type of that project (ADR 0047).
                for ev in &model.events {
                    let through = ev.outcome.iter().flat_map(|o| o.through.iter());
                    for l in through {
                        if let Some((p, name)) = crate::model::split_qualified(l)
                            && p == x.id
                            && !m.project.model.has_link(name)
                        {
                            out.push(model_diag(
                                model,
                                e,
                                Code::UnknownLinkType,
                                format!(
                                    "events '{}': outcome: through '{l}': project '{p}' has no link type '{name}'",
                                    ev.name
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }

    for n in crate::not_read::elsewhere(w) {
        let id = n.project.as_deref().unwrap_or_default();
        let which = format!("; `tyr --project {id} check` names what is wrong");
        let message = n.text() + &which;
        out.push(model_diag(
            model,
            Severity::Warning,
            Code::ItemsNotRead,
            message,
        ));
    }

    out.extend(shared_ids::shared_ids(w));

    // Required links
    // Links written by key, with the item each names: reported as `link-by-key` already,
    // so the rule they would meet is not reported too.
    let keyed: Vec<(usize, ItemRef, &str)> =
        items
            .iter()
            .enumerate()
            .flat_map(|(i, it)| {
                it.links.iter().filter_map(move |l| {
                    let r = crate::linktext::by_key(w, 0, l)?;
                    // Only a link the model allows between the two items would meet a rule.
                    (model.has_link(&l.link_type) && crate::linktext::allowed(w, it, l, r))
                        .then_some((i, r, l.link_type.as_str()))
                })
            })
            .collect();
    let mut known = known_fields.into_inner();
    let rules = coverage_with(w, &|_| true, true, !accepted.is_empty());
    for c in &rules {
        let listed = c.known.iter().filter(|_| with_list);
        known.extend((listed.clone()).map(|&(entry, item)| Known { entry, item }));
        let accepted: HashSet<ItemRef> = listed.map(|(_, r)| *r).collect();
        let meets = |ty: &str| c.link == ty || c.any_of.iter().any(|a| a == ty);
        let keyed_from = |i: usize| keyed.iter().any(|&(s, _, ty)| s == i && meets(ty));
        let keyed_to = |r: ItemRef| keyed.iter().any(|&(_, t, ty)| t == r && meets(ty));
        for &i in &c.missing {
            let it = &items[i];
            if accepted.contains(&ItemRef::local(i)) {
                continue;
            }
            if (c.incoming && keyed_to(ItemRef::local(i))) || (!c.incoming && keyed_from(i)) {
                continue;
            }
            let (code, msg) = if c.incoming {
                (
                    Code::MissingIncomingLink,
                    format!(
                        "{}{}{}",
                        needs(true, &c.link, &c.any_of, &c.other_types),
                        refused_text(w, c, i),
                        may_be_in_text(&c.may_be_in)
                    ),
                )
            } else {
                // Links of the rule to obsolete items of the types it counts are there but do
                // not count: say so, each target once, another project's with its id.
                let mut obsolete: Vec<String> = it
                    .links
                    .iter()
                    .filter(|l| l.link_type == c.link || c.any_of.contains(&l.link_type))
                    .filter_map(|l| crate::linktext::by_id(w, 0, l))
                    .filter(|&r| w.item(r).obsolete)
                    .filter(|&r| {
                        c.other_types.is_empty() || c.other_types.contains(&w.type_name(r, 0))
                    })
                    .map(|r| {
                        let key = crate::linktext::text_for(w, r);
                        match (r.project, w.ids[r.project]) {
                            (0, _) | (_, None) => key,
                            (_, Some(pid)) => format!("{pid}:{key}"),
                        }
                    })
                    .collect();
                let mut seen = std::collections::HashSet::new();
                obsolete.retain(|k| seen.insert(k.clone()));
                // A link of the rule to no item is reported as `dangling-link`, which says what
                // to do: not also to add the link that is written.
                let lost: Vec<String> = (it.links.iter())
                    .filter(|l| l.link_type == c.link || c.any_of.contains(&l.link_type))
                    .filter(|l| !l.target.is_empty() && dangling(w, l))
                    .map(|l| crate::scan::short_id(&l.target).to_string())
                    .collect();
                let command = match lost.is_empty() {
                    true => crate::hint!(
                        " (`tyr link {} {} TARGET`)",
                        crate::api::name_word(&crate::graph::unique_name(project, graph, it)),
                        c.link
                    ),
                    false => String::new(),
                };
                let lost = match lost.as_slice() {
                    [] => String::new(),
                    [one] => format!("; its link to {one} leads to no item"),
                    many => format!("; its links to {} lead to no item", many.join(", ")),
                };
                let why = match obsolete.as_slice() {
                    [] => String::new(),
                    [one] => format!("; the link to {one} does not count: it is obsolete"),
                    many => format!(
                        "; the links to {} do not count: they are obsolete",
                        many.join(", ")
                    ),
                };
                (
                    Code::MissingOutgoingLink,
                    format!(
                        "{}{why}{lost}{command}",
                        needs(false, &c.link, &c.any_of, &c.other_types),
                    ),
                )
            };
            out.push(diag(it, it.line, it.col, c.severity, code, msg));
        }
        // Items of another project that this project must cover.
        for &r in &c.missing_external {
            if keyed_to(r) || accepted.contains(&r) {
                continue;
            }
            let m = w.member(r.project).expect("loaded");
            let it = &m.project.items[r.item];
            let pid = w.ids[r.project].unwrap_or_default();
            let key =
                crate::graph::item_key(m.project, it).unwrap_or_else(|| it.short_id().to_string());
            out.push(Diagnostic {
                item: Some(format!("{pid}:{key}")),
                file: format!("[{pid}] {}", it.file),
                line: it.line,
                col: it.col,
                severity: c.severity,
                code: Code::MissingIncomingLink,
                message: format!(
                    "{key} of project '{pid}' {} of this project",
                    needs(true, &c.link, &c.any_of, &c.other_types)
                ),
            });
        }
    }

    // Tag style
    for it in items {
        if let Some(tags) = wrong_tag_style(project, it) {
            out.push(diag(
                it,
                it.line,
                it.col,
                Severity::Warning,
                Code::TagStyle,
                match tags {
                    TagStyle::Fenced => {
                        "tags are not in ```xml tyr blocks, so rendered Markdown does not \
                        show them together; `tyr check --fix` rewrites them (files: tags: fenced)"
                            .into()
                    }
                    TagStyle::Hidden => "tags are visible, but the model asks for plain tags; \
                        `tyr check --fix` rewrites them (files: tags: hidden)"
                        .into(),
                },
            ));
        }
    }

    // The documents' `<tyr-doc>` tags follow the same style.
    for d in &project.docs {
        if let Some(tags) = wrong_doc_tag_style(project, d) {
            out.push(Diagnostic {
                item: None,
                file: d.key.clone(),
                line: d.line,
                col: d.col,
                severity: Severity::Warning,
                code: Code::TagStyle,
                message: match tags {
                    TagStyle::Fenced => "the document's <tyr-doc> is not in an ```xml tyr \
                        block, so rendered Markdown shows nothing of it; `tyr check --fix` \
                        rewrites it (files: tags: fenced)"
                        .into(),
                    TagStyle::Hidden => "the document's <tyr-doc> is visible, but the model \
                        asks for plain tags; `tyr check --fix` rewrites it (files: tags: hidden)"
                        .into(),
                },
            });
        }
    }

    // Text of the template that `create` writes when no title or text is given: the
    // built-in one's `TODO: …`, or a type's own template rendered without text, read once
    // per type and file kind; with the item's fields, for a template that reads them, only
    // for an item whose text starts as the template's does.
    let mut templates: HashMap<(&str, bool), Option<(String, bool)>> = HashMap::new();
    let placeholder =
        |it: &Item, def: &crate::model::ItemType, md: bool, body: &str, fields: bool| {
            let own = crate::template::body_without_title(&it.data, &it.title);
            let start: String = body.chars().take(20).collect();
            if !own.starts_with(&start) {
                return None;
            }
            if !fields {
                return (own == body).then(|| body.to_string());
            }
            // As written, as `create` gives them to the template (`50`, not `50.0`).
            let values = it
                .raw_fields
                .iter()
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect();
            crate::template::placeholder_body(def, md, &values).filter(|b| *b == own)
        };
    for it in items.iter().filter(|it| !it.obsolete) {
        let (what, flag, value) = if it.title.trim() == crate::template::TITLE_PLACEHOLDER {
            ("the title", "--title", "TITLE")
        } else if crate::template::has_text_placeholder(&it.data) {
            ("the text", "--text", "TEXT")
        } else if let Some(def) = model.item_type(&it.item_type)
            && let Some(path) = &def.template
            && let md = model
                .file_type(&it.file_type)
                .is_some_and(|f| f.is_markdown())
            && let Some((body, fields)) =
                templates.entry((def.name.as_str(), md)).or_insert_with(|| {
                    crate::template::placeholder_body(def, md, &std::collections::BTreeMap::new())
                        .map(|b| (b, crate::template::reads_fields(def)))
                })
            && let Some(body) = placeholder(it, def, md, body, *fields)
        {
            let first = body.lines().next().unwrap_or("");
            let shown = match first.char_indices().nth(40) {
                Some((k, _)) => format!("{}…", &first[..k]),
                None => first.to_string(),
            };
            let name = path.strip_prefix(&model.root).unwrap_or(path);
            out.push(diag(
                it,
                it.line,
                it.col,
                Severity::Warning,
                Code::Placeholder,
                crate::hint!(
                    "the text is still the placeholder of the template {} (`{shown}`): write \
                     the real one (`tyr set {} --text TEXT`)",
                    name.display().to_string().replace('\\', "/"),
                    crate::api::name_word(&crate::graph::key_or_short(project, it))
                ),
            ));
            continue;
        } else {
            continue;
        };
        out.push(diag(
            it,
            it.line,
            it.col,
            Severity::Warning,
            Code::Placeholder,
            crate::hint!(
                "{what} is still the template's placeholder (`TODO: …`): write the real one \
                 (`tyr set {} {flag} {value}`)",
                crate::api::name_word(&crate::graph::key_or_short(project, it))
            ),
        ));
    }

    if with_list {
        out.extend(crate::known_gaps::problems(w, &rules));
    }

    drop_after_nested(items, &mut out);
    of_other_versions(w, &mut out);
    sort_diagnostics(&mut out);
    known.sort();
    (out, known)
}

/// How many times [`check`] ran over the project at each root.
static RUNS: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn count_run(root: &std::path::Path) {
    let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    *runs.entry(root.to_path_buf()).or_default() += 1;
}

/// How many times [`check`] ran over the project at `root` in this process: tests show
/// with it that one state is checked once.
#[doc(hidden)]
pub fn runs(root: &std::path::Path) -> usize {
    let runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    runs.get(root).copied().unwrap_or(0)
}

/// Warn `link-cycle` for each cycle among the links of one type that names the types it
/// links (`A refines B refines A`, or a link to the item itself): a depth-first walk per
/// link type, without recursion,
/// in time linear in the items and links; a link back to an item still on the walk's path
/// closes a cycle, reported on that link with the path it closes.
fn link_cycles(project: &Project, graph: &crate::graph::Graph, out: &mut Vec<Diagnostic>) {
    let items = &project.items;
    let mut types: Vec<&str> = items
        .iter()
        .flat_map(|it| it.links.iter().map(|l| l.link_type.as_str()))
        .collect();
    types.sort_unstable();
    types.dedup();
    // A link type that names no types (`relates`, any to any) is an association, often
    // written both ways: not a trace, so no cycle to warn about.
    let model = &project.model;
    types.retain(|ty| {
        model
            .links
            .iter()
            .any(|r| r.name == *ty && !(r.from.is_empty() && r.to.is_empty()))
    });
    // 0: not reached, 1: on the path, 2: done.
    let mut state = vec![0u8; items.len()];
    for ty in types {
        state.iter_mut().for_each(|s| *s = 0);
        for start in 0..items.len() {
            if state[start] != 0 {
                continue;
            }
            // The path: each item with the index of its next edge to follow.
            let mut path: Vec<(usize, usize)> = vec![(start, 0)];
            state[start] = 1;
            while let Some(&mut (i, ref mut next)) = path.last_mut() {
                let Some(e) = graph.outgoing[i].get(*next) else {
                    state[i] = 2;
                    path.pop();
                    continue;
                };
                *next += 1;
                if items[i].links[e.link].link_type != ty {
                    continue;
                }
                match state[e.other] {
                    0 => {
                        state[e.other] = 1;
                        path.push((e.other, 0));
                    }
                    1 => {
                        let from = path.iter().position(|(k, _)| *k == e.other).unwrap_or(0);
                        let mut names: Vec<String> = path[from..]
                            .iter()
                            .map(|(k, _)| crate::graph::unique_name(project, graph, &items[*k]))
                            .collect();
                        names.push(names[0].clone());
                        let it = &items[i];
                        let l = &it.links[e.link];
                        out.push(diag(
                            it,
                            l.line,
                            l.col,
                            Severity::Warning,
                            Code::LinkCycle,
                            format!(
                                "the '{ty}' links go round in a cycle: {}",
                                names.join(" → ")
                            ),
                        ));
                    }
                    _ => {}
                }
            }
        }
    }
}

/// An item missing its `</tyr-item>` swallows the next item's tags: after the `nested-item`
/// error, what follows from it (the second item's fields and links as duplicates, its
/// opening tag as text in a tag block) is left out.
fn drop_after_nested(items: &[Item], out: &mut Vec<Diagnostic>) {
    let nested: Vec<(&str, usize, usize)> = out
        .iter()
        .filter(|d| d.code == Code::NestedItem)
        .filter_map(|d| {
            items
                .iter()
                .filter(|it| it.file == d.file && it.line <= d.line && d.line <= it.end_line)
                .max_by_key(|it| it.line)
                .map(|it| (it.file.as_str(), d.line, it.end_line))
        })
        .collect();
    if nested.is_empty() {
        return;
    }
    out.retain(|d| {
        !matches!(
            d.code,
            Code::TextInTagBlock | Code::DuplicateField | Code::DuplicateLink
        ) || !nested
            .iter()
            .any(|&(f, from, to)| d.file == f && from <= d.line && d.line <= to)
    });
}

/// What a finding of a missing link says of its rule: `needs at least one incoming 'verifies'
/// link from test`.
pub(crate) fn needs(incoming: bool, link: &str, any_of: &[String], others: &[String]) -> String {
    let links = std::iter::once(link).chain(any_of.iter().map(String::as_str));
    let links: Vec<String> = links.map(|n| format!("'{n}'")).collect();
    let (way, others) = match incoming {
        true => ("incoming", from_text(others)),
        false => ("outgoing", to_text(others)),
    };
    format!(
        "needs at least one {way} {} link{others}",
        links.join(" or ")
    )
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

/// The rules only `tyr check --strict` applies: every item has a title, and the text of an
/// item follows its type's wording rules: one of `required_words` as a whole word, in any
/// case; none of `forbidden_words`; a paragraph starting with each of
/// `required_paragraphs`; with `one_requirement`, one sentence holding a required word.
/// Text in alerts (`> [!NOTE]`), code and HTML comments do not count. Its codes are
/// [`crate::diagnostic::ONLY_STRICT`].
pub fn strict(project: &Project) -> Vec<Diagnostic> {
    let of = |items: &[Item]| {
        let mut out = Vec::new();
        for it in items {
            strict_of(&project.model, it, &mut out);
        }
        out
    };
    // Items are independent: a large project shares them out over the cores, as in `derive`.
    let threads = if cfg!(target_arch = "wasm32") || project.items.len() < 2000 {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
    };
    if threads == 1 {
        return of(&project.items);
    }
    std::thread::scope(|sc| {
        let parts = project.items.chunks(project.items.len().div_ceil(threads));
        let found: Vec<_> = parts.map(|part| sc.spawn(|| of(part))).collect();
        // In the items' order, so that the report is the same whoever was done first.
        (found.into_iter())
            .flat_map(|h| h.join().expect("a wording check panicked"))
            .collect()
    })
}

/// The file type and the path that item type `def` does not allow `it` in.
fn place_diags(def: &crate::model::ItemType, it: &Item, out: &mut Vec<Diagnostic>) {
    let e = Severity::Error;
    if !def.allows_file_type(&it.file_type) {
        out.push(diag(
            it,
            it.line,
            it.col,
            e,
            Code::FileTypeNotAllowed,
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
            Code::PathNotAllowed,
            format!(
                "{} items may not be in {} (allowed: {})",
                def.name,
                it.file,
                def.paths.join(", ")
            ),
        ));
    }
}

/// What `model` says of the place and the fields of one item and, with `wording`, of its text: the findings
/// that need no other item ([`crate::diagnostic::Code::of_item_alone`]).
pub(crate) fn alone(model: &Model, it: &Item, wording: bool) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if let Some(def) = model.item_type(&it.item_type) {
        place_diags(def, it, &mut out);
        fields_alone(def, &it.file, &it.raw_fields, &it.fields, &mut out);
    }
    if wording {
        strict_of(model, it, &mut out);
    }
    out
}

/// [`alone`] of a document.
pub(crate) fn document_alone(model: &Model, d: &crate::scan::Document) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    fields_alone(&model.documents, &d.key, &d.raw_fields, &d.fields, &mut out);
    if !model.documents.allows_path(&d.key) {
        out.retain(|d| d.code != Code::MissingField);
    }
    out
}

fn fields_alone(
    def: &crate::model::ItemType,
    file: &str,
    raw: &[crate::scan::RawFieldValue],
    fields: &std::collections::BTreeMap<String, serde_json::Value>,
    out: &mut Vec<Diagnostic>,
) {
    let subject = (String::new(), "", None, false);
    let mut seen = HashMap::new();
    check_fields(
        def,
        file,
        (1, 1),
        raw,
        fields,
        subject,
        &|_| true,
        &Conflicts::none(),
        &mut seen,
        out,
    );
    out.retain(|d| d.code.of_item_alone());
}

/// [`strict`] of one item.
fn strict_of(model: &Model, it: &Item, out: &mut Vec<Diagnostic>) {
    if it.title.trim().is_empty() {
        out.push(diag(
            it,
            it.line,
            it.col,
            Severity::Error,
            Code::MissingTitle,
            "item has no title".into(),
        ));
    }
    let Some(def) = model.item_type(&it.item_type) else {
        return;
    };
    // The UIs ask this at each start: the text is read only where a rule is on it.
    if !crate::model::describe::has_wording(def) {
        return;
    }
    #[cfg(test)]
    crate::growth::step();
    let mut push = |code, message| {
        out.push(diag(it, it.line, it.col, Severity::Error, code, message));
    };
    // The obligation belongs in the item's own text, not in a note beside it, nor in code or a
    // comment. Those go first: what looks like an alert in them is none.
    let text = Words::of(&it.data);
    let own = crate::markdown::without_alerts(&text.text);
    let has_word =
        |text: &str| words(text).any(|w| def.required_words.iter().any(|r| is_lower_of(r, w)));
    if !def.required_words.is_empty() && !has_word(&own) {
        let only_there = if has_word(&text.text) {
            " (words in a note or other alert do not count)"
        } else if has_word(&it.data) {
            " (words in code or an HTML comment do not count)"
        } else {
            ""
        };
        push(
            Code::MissingRequiredWord,
            format!(
                "the text has none of the words {} (required_words of {}){only_there}",
                def.required_words.join(", "),
                def.name
            ),
        );
    }
    let blocks = blocks(&own);
    let words_of: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
    let forbidden = forbidden_in(&words_of.join("\n"), &def.forbidden_words);
    if !forbidden.is_empty() {
        push(
            Code::ForbiddenWord,
            format!(
                "the text uses {} (forbidden_words of {}): say what is meant, measurably",
                quoted_list(&forbidden),
                def.name
            ),
        );
    }
    let required = |b: &Block| {
        matches!(b.kind, BlockKind::Paragraph | BlockKind::ListItem)
            && def
                .required_paragraphs
                .iter()
                .any(|p| starts_with(&b.text, p))
    };
    let missing: Vec<&str> = (def.required_paragraphs.iter())
        .filter(|p| {
            !blocks.iter().any(|b| {
                matches!(b.kind, BlockKind::Paragraph | BlockKind::ListItem)
                    && starts_with(&b.text, p)
            })
        })
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        push(
            Code::MissingParagraph,
            format!(
                "no paragraph starts with {} (required_paragraphs of {}): add {} starting so",
                quoted_list(&missing),
                def.name,
                if missing.len() == 1 {
                    "one"
                } else {
                    "one each"
                }
            ),
        );
    }
    if def.one_requirement {
        // A required paragraph ending in `:` takes the list right after it with it.
        let mut found: Vec<&str> = Vec::new();
        let mut under = false;
        for b in &blocks {
            if required(b) {
                under = b.text.trim_end_matches(['*', '_', ' ']).ends_with(':');
                continue;
            }
            if under && b.kind == BlockKind::ListItem {
                continue;
            }
            under = false;
            if matches!(b.kind, BlockKind::Paragraph | BlockKind::ListItem) {
                found.extend(sentences(&b.text).into_iter().filter(|s| has_word(s)));
            }
        }
        if found.len() > 1 {
            let starts: Vec<String> = found
                .iter()
                .map(|s| text.as_written(&sentence_start(s)))
                .collect();
            push(
                Code::SeveralRequirements,
                format!(
                    "{} sentences hold one of the words {} (one_requirement of {}): {}; split the item, one requirement each",
                    found.len(),
                    def.required_words.join(", "),
                    def.name,
                    quoted_list(&starts)
                ),
            );
        }
    }
}

/// `"a", "b"` for a message.
fn quoted_list(items: &[impl AsRef<str>]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|i| format!("\"{}\"", i.as_ref()))
        .collect();
    quoted.join(", ")
}

/// The text's words, as written, in order: runs of letters and digits. Code within a line
/// ([`Words::is_code`]) is none.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Whether `word` in lower case is `lower`; without a copy of a plain word, since every word
/// of every item is asked.
fn is_lower_of(lower: &str, word: &str) -> bool {
    match word.is_ascii() {
        true => {
            lower.len() == word.len()
                && (lower.bytes().zip(word.bytes())).all(|(l, w)| l == w.to_ascii_lowercase())
        }
        false => word.to_lowercase() == lower,
    }
}

/// Whether two words are the same in lower case.
fn same_word(a: &str, b: &str) -> bool {
    match a.is_ascii() && b.is_ascii() {
        true => a.eq_ignore_ascii_case(b),
        false => a.to_lowercase() == b.to_lowercase(),
    }
}

/// The entries of `forbidden` (words or phrases, as the model writes them) that occur in
/// `text` as whole words, in any case, in the model's order. Code within a line parts a phrase.
fn forbidden_in<'a>(text: &str, forbidden: &'a [String]) -> Vec<&'a str> {
    if forbidden.is_empty() {
        return Vec::new();
    }
    let parts: Vec<Vec<&str>> = (text.split(Words::is_code))
        .map(|part| words(part).collect())
        .collect();
    (forbidden.iter())
        .filter(|f| {
            let Some(first) = words(f).next() else {
                return false;
            };
            let rest = words(f).count() - 1;
            parts.iter().any(|ws| {
                (0..ws.len().saturating_sub(rest)).any(|at| {
                    same_word(ws[at], first)
                        && words(f).zip(&ws[at..]).all(|(f, w)| same_word(f, w))
                })
            })
        })
        .map(String::as_str)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Paragraph,
    ListItem,
    /// A heading, a table row or a footnote: words count, sentences and starts do not.
    Other,
}

/// A paragraph, list item, heading, table row or footnote of a text, joined to one line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    kind: BlockKind,
    text: String,
}

/// The blocks of a [`Words`]'s text, setext underlines and a blockquote's `>` left out.
fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut open = false;
    // Lines in the open block, to tell a setext heading's text.
    let mut lines = 0;
    for line in text.lines() {
        let mut t = line.trim();
        while let Some(r) = t.strip_prefix('>') {
            t = r.trim_start();
        }
        if t.is_empty() {
            open = false;
            continue;
        }
        if t.len() >= 2 && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-')) {
            // A setext underline makes the line above a heading; a rule otherwise.
            if open
                && lines == 1
                && let Some(b) = out.last_mut()
            {
                b.kind = BlockKind::Other;
            }
            open = false;
            continue;
        }
        let footnote = t.starts_with("[^") && t.contains("]:");
        let (kind, rest) = if t.starts_with('#') || t.starts_with('|') || footnote {
            (BlockKind::Other, t)
        } else {
            match list_item(t) {
                (true, r) => (BlockKind::ListItem, r),
                (false, r) => (BlockKind::Paragraph, r),
            }
        };
        match out.last_mut() {
            // A paragraph's next line, or a list item's or footnote's continuation.
            Some(last) if open && kind == BlockKind::Paragraph && last.kind != BlockKind::Other => {
                last.text.push(' ');
                last.text.push_str(rest);
                lines += 1;
            }
            Some(last) if open && kind == BlockKind::Paragraph && footnote_open(last) => {
                last.text.push(' ');
                last.text.push_str(rest);
                lines += 1;
            }
            _ => {
                out.push(Block {
                    kind,
                    text: rest.to_string(),
                });
                // Headings and table rows stand alone.
                open = !(t.starts_with('#') || t.starts_with('|'));
                lines = 1;
            }
        }
    }
    out
}

/// A piece of a text, to compare it with another text's word for word: its line breaks and the
/// marks of its lists and quotes make no difference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Passage {
    /// A sentence of a paragraph or of a list item.
    Sentence(String),
    Heading,
    /// A table's row or a footnote.
    Other(String),
    /// There is a block of code: not read.
    Code,
}

/// The passages of an item's text, HTML comments left out.
pub(crate) fn passages(text: &str) -> Vec<Passage> {
    let read = Words::of(text);
    let one_line = |s: &str| {
        let words: Vec<&str> = s.split_whitespace().collect();
        read.as_written(&words.join(" "))
    };
    let mut out = Vec::new();
    for b in blocks(&read.text) {
        match b.kind {
            BlockKind::Other if b.text.starts_with(['|', '[']) => {
                out.push(Passage::Other(one_line(&b.text)));
            }
            BlockKind::Other => out.push(Passage::Heading),
            _ => {
                out.extend((sentences(&b.text).into_iter()).map(|s| Passage::Sentence(one_line(s))))
            }
        }
    }
    let code = |b: &crate::markdown::Block| b.kind == crate::markdown::BlockKind::Code;
    // One in a list or a quote is no block of its own.
    if text.contains("```")
        || text.contains("~~~")
        || crate::markdown::blocks(text).iter().any(code)
    {
        out.push(Passage::Code);
    }
    out
}

/// Whether a block is a footnote, whose following lines continue it.
fn footnote_open(b: &Block) -> bool {
    b.kind == BlockKind::Other && b.text.starts_with("[^")
}

/// Whether a trimmed line starts a list item, and the line without its marker.
fn list_item(t: &str) -> (bool, &str) {
    for m in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(m) {
            return (true, r.trim_start());
        }
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0
        && let Some(r) = (t[digits..].strip_prefix(". ")).or_else(|| t[digits..].strip_prefix(") "))
    {
        return (true, r.trim_start());
    }
    (false, t)
}

/// Whether a block starts with `prefix`, in any case and with emphasis left out on both
/// sides (`**Acceptance:**`, `**Acceptance**:`).
pub(crate) fn starts_with(block: &str, prefix: &str) -> bool {
    fn plain(s: &str) -> impl Iterator<Item = char> {
        s.chars()
            .filter(|c| !matches!(c, '*' | '_'))
            .flat_map(char::to_lowercase)
    }
    if plain(prefix).next().is_none() {
        return false;
    }
    // Only as much of the block as the prefix has.
    let mut block = plain(block).skip_while(|c| c.is_whitespace());
    (plain(prefix).skip_while(|c| c.is_whitespace())).all(|c| block.next() == Some(c))
}

/// A block's sentences: it is split after `.`, `!` or `?`, and what closes around it (emphasis,
/// a bracket, a quote, a footnote's mark), followed by a space or its end, but not after an
/// abbreviation (`e.g.`, `i.e.`, `cf.`). Where that is less sure, behind what closes and after a
/// number or a file's name (`0.5.`, `a.yaml.`), only before a word with a capital first and small
/// letters after it: not `shows "Stop." and`, `meets 4.1. and`, `shows "Ready?" ASCII text`.
fn sentences(block: &str) -> Vec<&str> {
    const SHORT: [&str; 8] = [
        "cf.", "etc.", "approx.", "vs.", "no.", "fig.", "resp.", "incl.",
    ];
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in block.char_indices() {
        if i < start || !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let end = i + 1 + closing(&block[i + 1..]);
        if !block[end..].is_empty() && !block[end..].starts_with(' ') {
            continue;
        }
        if c == '.' && end < block.len() {
            let word = block[..=i].rsplit(' ').next().unwrap_or_default();
            let word = word.trim_start_matches(OPENING).to_lowercase();
            if SHORT.contains(&word.as_str()) || is_abbreviation(&word) {
                continue;
            }
            if word[..word.len() - 1].contains('.') && goes_on(&block[end..]) {
                continue;
            }
        }
        if end > i + 1 && goes_on(&block[end..]) {
            continue;
        }
        let s = block[start..end].trim();
        if !s.is_empty() {
            out.push(s);
        }
        start = end;
    }
    let s = block[start..].trim();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

/// What may open around a word.
const OPENING: [char; 11] = ['(', '[', '"', '\'', '*', '_', '`', '“', '‘', '«', '„'];

/// How much of the start of `rest`, the text behind a sentence's mark, closes around it.
fn closing(rest: &str) -> usize {
    let mut at = 0;
    loop {
        let rest = &rest[at..];
        at += match rest.chars().next() {
            Some(c) if "*_)]\"'”’»“`".contains(c) => c.len_utf8(),
            Some('[') if rest.starts_with("[^") => match rest.find([']', ' ']) {
                Some(p) if rest[p..].starts_with(']') => p + 1,
                _ => return at,
            },
            _ => return at,
        };
    }
}

/// Whether `word`, in small letters, is an abbreviation with dots, one or two letters before
/// each: `e.g.`, `p.m.`, `ph.d.`. What stands before it without a space is no part of it.
fn is_abbreviation(word: &str) -> bool {
    let own = word
        .rsplit(|c: char| !(c.is_alphanumeric() || c == '.'))
        .next();
    let parts: Vec<&str> = own.unwrap_or_default().split_terminator('.').collect();
    let short =
        |p: &&str| (1..=2).contains(&p.chars().count()) && p.chars().all(char::is_alphabetic);
    parts.len() > 1 && parts.iter().all(short)
}

/// Whether the text behind a mark that may end no sentence goes on with this one: it does unless
/// a capital starts its next word, and no acronym or number (`shows "Ready?" ASCII text`).
fn goes_on(rest: &str) -> bool {
    let word = rest.trim_start_matches([' ', '*', '_']);
    let mut word = word.chars();
    !(word.next().is_some_and(char::is_uppercase)
        && word.next().is_none_or(|c| c.is_lowercase() || c == ' '))
}

/// A sentence's first words, to name it in a message.
fn sentence_start(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() <= 6 {
        words.join(" ")
    } else {
        format!("{}…", words[..6].join(" "))
    }
}

/// This project's keys, each to its item's id: the keys `plain_keys` looks for. A key two
/// items share names neither; an obsolete item's key is left alone, as a mention of
/// history, and so is that of an item whose id another item has, which a reference would
/// lead to as well.
pub fn key_index(project: &Project, graph: &crate::graph::Graph) -> HashMap<String, String> {
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut shared = std::collections::HashSet::new();
    for (i, it) in project
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| !it.obsolete)
    {
        let Some(k) = crate::graph::item_key(project, it) else {
            continue;
        };
        let settled = it.id.is_empty() || graph.sound_id(&project.items, i);
        if keys.insert(k.clone(), it.id.clone()).is_some() || !settled {
            shared.insert(k);
        }
    }
    keys.retain(|k, _| !shared.contains(k));
    keys
}

/// The keys of the items of the projects that the model lists, each with the id of (the first)
/// one: as plain text, such a key may mean that project's item.
pub fn keys_elsewhere<'a>(w: &World<'a>) -> HashMap<String, &'a str> {
    let mut keys = HashMap::new();
    for &k in &crate::users::Listed::new(w).loaded {
        let (Some(m), Some(id)) = (w.member(k), w.ids[k]) else {
            continue;
        };
        for key in (m.project.items.iter()).filter_map(|it| crate::graph::item_key(m.project, it)) {
            keys.entry(key).or_insert(id);
        }
    }
    keys
}

/// With `plain_keys` in the model: a warning for each key of an item of this project
/// written as plain text in an item's text or a document's prose (ADR 0018).
fn plain_keys(w: &World) -> Vec<Diagnostic> {
    let (project, graph) = (w.own().project, w.own().graph);
    let index = key_index(project, graph);
    let elsewhere = keys_elsewhere(w);
    let keys: HashMap<&str, &str> = (index.iter())
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let fix = project.model.plain_keys == Some(crate::model::PlainKeys::Fix);
    let mut out = Vec::new();
    for file in project.documents() {
        let path = project.model.root.join(file);
        // The text the scan read, when it kept it: the state's own, not the file's now.
        // A file that cannot be read now is reported by the scan.
        let found = match project.parses.get(file).and_then(|p| p.text()) {
            Some(text) => crate::edit::plain_keys_of(&project.model, &path, text, &keys),
            None => crate::edit::plain_keys(&project.model, &path, &keys),
        };
        let Ok(found) = found else {
            continue;
        };
        let quoted = |f: &str| crate::shell::single_quoted(f, "/._-+:@,");
        for p in found {
            let from = match &p.host {
                Some(id) => (project.items.iter()).find(|it| &it.id == id).map_or_else(
                    || id[..8].to_string(),
                    |it| crate::graph::key_or_short(project, it),
                ),
                None => quoted(file),
            };
            let word = match &p.host {
                Some(_) => crate::api::name_word(&from),
                None => crate::shell::word(file, quoted),
            };
            let how = if fix {
                "`tyr check --fix` writes it as a reference".to_string()
            } else if p.mentions > 1 && elsewhere.contains_key(&p.key) {
                // `--all` leaves it: the text may mean either.
                format!(
                    "it stands {} times in {from}'s text, and {} has an item with this key too: for this project's, write `<tyr-ref target=\"{}\"/>` in its place and run `tyr check --fix`",
                    p.mentions, elsewhere[&p.key], p.key
                )
            } else if p.mentions > 1 {
                crate::hint!(
                    "it stands {} times in {from}'s text: `tyr ref {} --all` writes it and every other key there as references",
                    p.mentions,
                    word
                )
            } else {
                crate::hint!(
                    "`tyr ref {} {}` writes it as a reference",
                    word,
                    crate::api::name_word(&p.key)
                )
            };
            out.push(Diagnostic {
                item: None,
                file: file.to_string(),
                line: p.line,
                col: p.col,
                severity: Severity::Warning,
                code: Code::PlainKey,
                message: format!("{} is written as plain text; {how}", p.key),
            });
        }
    }
    out
}

/// The links from other projects into item `i`, which lacks the link of `c`, that do not
/// count, for the end of its message: the first with the reason.
fn refused_text(w: &World, c: &Coverage, i: usize) -> String {
    let Some((_, links)) = c.refused.iter().find(|(k, _)| *k == i) else {
        return String::new();
    };
    let Some((r, why)) = links.first() else {
        return String::new();
    };
    let more = match links.len() {
        1 => String::new(),
        n => format!(" (nor do {} more)", n - 1),
    };
    format!(
        "; the link from {}:{} does not count{more}: {why}",
        w.ids[r.project].unwrap_or_default(),
        crate::linktext::text_for(w, *r)
    )
}

/// That a missing link may be written in a project that is not available, for the end of its
/// message: missing all the same, as nobody can tell (ADR 0048).
fn may_be_in_text(projects: &[String]) -> String {
    match projects {
        [] => String::new(),
        p => format!("; it may be {}", crate::users::in_unavailable(p)),
    }
}

/// An exception of a rule, and the items it excuses from the link (ADR 0049).
#[derive(Debug, Clone)]
pub struct NotNeeded {
    pub exception: crate::model::Exception,
    pub subjects: Vec<ItemRef>,
    /// Those of `subjects` that have the link all the same.
    pub linked: Vec<ItemRef>,
    /// Its query fails on some item: `check` tells it.
    pub failing: bool,
}

/// Coverage of one `require_incoming` / `require_outgoing` rule.
#[derive(Debug, Clone)]
pub struct Coverage {
    pub link: String,
    /// Other link names that meet the rule (its `any_of`).
    pub any_of: Vec<String>,
    /// True for `require_incoming`.
    pub incoming: bool,
    /// How a missing link is reported: `warn` rules give warnings.
    pub severity: Severity,
    /// Item types the rule applies to.
    pub item_types: Vec<String>,
    /// Item types at the other end of the link.
    pub other_types: Vec<String>,
    /// Subjects counted: items of this project and of loaded external ones, without the
    /// `unchecked` ones.
    pub total: usize,
    /// Items of this project that lack the link.
    pub missing: Vec<usize>,
    /// Items of external projects that lack a link from this project.
    pub missing_external: Vec<ItemRef>,
    /// External projects whose items the rule covers, or into which an `unchecked` item's
    /// link goes, but that are not loaded.
    pub unavailable: Vec<String>,
    /// Items of this project whose only link the rule counts goes into a project that is not
    /// loaded: taken as given by `check`, but not counted as covered (nor in `total`).
    pub unchecked: Vec<usize>,
    /// The projects that may use this one and are not available, when items of it lack the
    /// link: it may be written there ([`crate::users`]). They are `missing` all the same.
    pub may_be_in: Vec<String>,
    /// Items of `missing` that have a link of the rule's names in another project all the
    /// same, each with those items and why the link does not count (ADR 0048).
    pub refused: Vec<(usize, Vec<(ItemRef, String)>)>,
    /// The other projects whose links cover items of this one, each with how many it covers
    /// (ADR 0048).
    pub covered_from: Vec<(String, usize)>,
    /// The projects, by their place in the world, whose copy is not known to be the version the
    /// model names and by which the rule counts: their items, an item here that only their items or
    /// links cover, or what an exception follows links into.
    pub other_version: BTreeSet<usize>,
    /// The items covered only by items here whose test function is gone or switched off
    /// (`no-test-function`): the link is there, the test is not. Those a test of another project
    /// covers are none: that project's check says it.
    pub test_gone: Vec<ItemRef>,
    /// The items of the rule's types that it does not count, since an earlier item has their id
    /// ([`crate::graph::Graph::is_copy`]): neither covered nor missing a link.
    pub copies: Vec<ItemRef>,
    /// The items the rule's exceptions excuse, by exception (none without `except`): not in
    /// `total`, `missing` nor `unchecked`.
    pub not_needed: Vec<NotNeeded>,
    /// Those of `missing` and `missing_external` that the project's list of known gaps names
    /// for this rule (ADR 0065), each with its entry's place there, by entry and item. They
    /// are missing, never covered.
    pub known: Vec<(usize, ItemRef)>,
    /// The items of this project covered only by a link that another machine may lack: one in a
    /// project that uses this one, or into a copy that is not the version named.
    pub unsure: Vec<usize>,
    /// With [`coverage_with`] asked for them: each covered subject with the items at the
    /// other end of the links that cover it, in the order of the subjects.
    pub covering: Vec<(ItemRef, Vec<ItemRef>)>,
}

impl Coverage {
    /// The links that meet the rule: `satisfies`, or `satisfies or complies_with`.
    pub fn links_text(&self) -> String {
        std::iter::once(self.link.as_str())
            .chain(self.any_of.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" or ")
    }

    /// The rule as an obligation, to say it in words.
    pub fn obligation(&self) -> crate::model::trace::Obligation {
        crate::model::trace::Obligation {
            subjects: if self.item_types == ["any"] {
                Vec::new()
            } else {
                self.item_types.clone()
            },
            links: std::iter::once(&self.link)
                .chain(&self.any_of)
                .cloned()
                .collect(),
            others: self.other_types.clone(),
            incoming: self.incoming,
            severity: self.severity,
            exceptions: (self.not_needed.iter())
                .map(|n| n.exception.clone())
                .collect(),
        }
    }

    /// As [`Coverage::links_text`], each name quoted: `'satisfies' or 'complies_with'`.
    pub fn links_quoted(&self) -> String {
        std::iter::once(&self.link)
            .chain(&self.any_of)
            .map(|n| format!("'{n}'"))
            .collect::<Vec<_>>()
            .join(" or ")
    }
}

pub fn coverage(w: &World) -> Vec<Coverage> {
    coverage_where(w, &|_| true, true)
}

/// Coverage counting only the items `keep` accepts (by index) as subjects of the rules;
/// links to and from other items still count. Obsolete items are never subjects, and links
/// to or from them never count: a retired item neither needs nor gives coverage. Nor is the
/// later of two items with one id ([`crate::graph::Graph::copies`]) a subject, though its
/// links count.
///
/// A rule may name item types of external projects as targets (`project:type`). With
/// `require_incoming`, those external items are subjects too when `externals` is set: each
/// needs a link from this project. With `require_outgoing`, a link into an external
/// project counts; one into a project that is not loaded is taken as given.
///
/// An item of this project that needs an incoming link may have it from a project that uses
/// this one ([`crate::users`]). While such a project is not loaded, an item without the
/// link here is missing it, and `may_be_in` names the project.
pub fn coverage_where(w: &World, keep: &dyn Fn(usize) -> bool, externals: bool) -> Vec<Coverage> {
    coverage_with(w, keep, externals, false)
}

/// [`coverage_where`], with `covering`: for each covered subject, the items whose links
/// cover it (`tyr report`'s trace matrices).
pub fn coverage_with(
    w: &World,
    keep: &dyn Fn(usize) -> bool,
    externals: bool,
    covering: bool,
) -> Vec<Coverage> {
    coverage_by(&w.own().project.model, w, keep, externals, covering)
}

/// [`coverage_with`] by the rules of `model`, which may be those of another version than the
/// items: whether a gap was closed or is only not asked for any longer.
pub(crate) fn coverage_by(
    model: &Model,
    w: &World,
    keep: &dyn Fn(usize) -> bool,
    externals: bool,
    covering: bool,
) -> Vec<Coverage> {
    let Member { project, graph } = w.own();
    let items = &project.items;
    let users = crate::users::Users::new(w);
    let accepted = Accepted::new(w);
    // Mostly none: nothing more is looked at then.
    let doubted: BTreeSet<usize> = (1..w.ids.len())
        .filter(|&k| w.version_in_doubt(k))
        .collect();
    // Whether every one of `by`, which cover an item, stands at no test.
    let without_test = items.iter().any(|it| it.no_test.is_some());
    let is_gone = |r: &ItemRef| r.is_local() && items[r.item].no_test.is_some();
    let all_gone = |by: &[ItemRef]| by.iter().all(is_gone) && !by.is_empty();
    let mut out = Vec::new();
    for rule in &model.links {
        for incoming in [true, false] {
            let Some(severity) = (if incoming {
                rule.require_incoming
            } else {
                rule.require_outgoing
            }) else {
                continue;
            };
            let (subjects, also) = if incoming {
                (&rule.to, &rule.incoming_any_of)
            } else {
                (&rule.from, &rule.outgoing_any_of)
            };
            // The rule's own name and its alternatives; every rule of a name counts.
            let names: Vec<&str> = std::iter::once(rule.name.as_str())
                .chain(also.iter().map(String::as_str))
                .collect();
            let counted: Vec<&crate::model::LinkRule> = model
                .links
                .iter()
                .filter(|r| names.contains(&r.name.as_str()))
                .collect();
            // A link of type `name` from an item of type `from` to one of type `to` counts.
            let counts = |name: &str, from: &str, to: &str| {
                counted
                    .iter()
                    .any(|r| r.name == name && r.allows_from(from) && r.allows_to(to))
            };
            let meets =
                |name: &str, to: &str| counted.iter().any(|r| r.name == name && r.allows_to(to));
            // The other end's types, of the rules that can reach the rule's items.
            let others = crate::model::trace::other_types(model, rule, incoming);
            let applies = |t: &str| {
                model.item_type(t).is_some()
                    && (subjects.is_empty() || subjects.iter().any(|s| s == t))
            };
            let mut total = 0;
            let mut missing = Vec::new();
            let mut missing_external = Vec::new();
            let mut unavailable: Vec<String> = Vec::new();
            let mut unchecked = Vec::new();
            let mut covers: Vec<(ItemRef, Vec<ItemRef>)> = Vec::new();
            let mut refused = Vec::new();
            let mut unsure = Vec::new();
            // How many items each other project covers, by its place in the world.
            let mut from: BTreeMap<usize, usize> = BTreeMap::new();
            // The items excepted, asked for all at once, and those found with the link.
            let external_subjects: Vec<usize> = (rule.external_projects().into_iter())
                .filter(|_| incoming && externals)
                .filter_map(|p| w.index_of(p))
                .collect();
            let except = rule.exceptions(incoming);
            let mut test_gone = Vec::new();
            let mut copies = Vec::new();
            let mut other_version = BTreeSet::new();
            if !doubted.is_empty() {
                let mut named = rule.external_projects();
                named.retain(|_| incoming);
                let asked = crate::users::asked_by(w, except.iter().map(|x| x.items.as_str()));
                other_version.extend(doubted.iter().copied().filter(|&k| {
                    w.ids[k].is_some_and(|id| named.contains(&id) || asked.contains(id))
                }));
            }
            let is_subject = |r: ItemRef, m: &Member| {
                let it = &m.project.items[r.item];
                !it.obsolete
                    && !m.graph.is_copy(r.item)
                    && match r.is_local() {
                        true => applies(&it.item_type) && keep(r.item),
                        false => rule.allows_to(&w.type_name(r, 0)),
                    }
            };
            let excepted = if except.is_empty() {
                Default::default()
            } else {
                let mut all: Vec<ItemRef> = Vec::new();
                for k in std::iter::once(0).chain(external_subjects.iter().copied()) {
                    let Some(m) = w.member(k) else { continue };
                    all.extend(
                        (0..m.project.items.len())
                            .map(|item| ItemRef { project: k, item })
                            .filter(|&r| is_subject(r, &m)),
                    );
                }
                crate::exceptions::excepted(w, (0, rule, incoming), except, &all)
            };
            let mut not_needed: Vec<NotNeeded> = (except.iter().enumerate())
                .map(|(n, x)| NotNeeded {
                    failing: excepted.problems.iter().any(|(k, _)| *k == n),
                    exception: x.clone(),
                    subjects: Vec::new(),
                    linked: Vec::new(),
                })
                .collect();
            for (i, it) in items.iter().enumerate() {
                crate::stop::here();
                if !applies(&it.item_type) || !keep(i) || it.obsolete {
                    continue;
                }
                // A duplicate's copy is reported as `duplicate-id`: links to its id reach the
                // first item, so it would lack them all. It is told as not counted.
                if graph.is_copy(i) {
                    copies.push(ItemRef::local(i));
                    continue;
                }
                if let Some(&n) = excepted.by.get(&ItemRef::local(i)) {
                    let n = &mut not_needed[n];
                    n.subjects.push(ItemRef::local(i));
                    if !covering_of(w, &users, incoming, i, &counts).is_empty() {
                        n.linked.push(ItemRef::local(i));
                    }
                    continue;
                }
                total += 1;
                let edges = if incoming {
                    &graph.incoming[i]
                } else {
                    &graph.outgoing[i]
                };
                // Whether a link here covers it for sure: from no test that is gone.
                let mut here = false;
                let mut ok = false;
                for e in edges {
                    let other = &items[e.other];
                    let (from, to) = if incoming {
                        (&other.item_type, &it.item_type)
                    } else {
                        (&it.item_type, &other.item_type)
                    };
                    if !other.obsolete && counts(graph.link_type(items, i, e), from, to) {
                        ok = true;
                        here = other.no_test.is_none();
                        if here {
                            break;
                        }
                    }
                }
                if !ok && !incoming {
                    // A link into another project.
                    let r = ItemRef::local(i);
                    ok = w
                        .cross
                        .outgoing
                        .get(&r)
                        .into_iter()
                        .flatten()
                        .any(|&(li, t)| {
                            !w.item(t).obsolete
                                && counts(
                                    &it.links[li].link_type,
                                    &it.item_type,
                                    &w.type_name(t, 0),
                                )
                        });
                    // One into a project that is not loaded: given, but not checked.
                    let into = (!ok)
                        .then(|| {
                            it.links.iter().find_map(|l| {
                                let p = l.project.as_deref()?;
                                (names.contains(&l.link_type.as_str())
                                    && counted.iter().any(|r| {
                                        r.name == l.link_type
                                            && r.allows_from(&it.item_type)
                                            && r.external_projects().contains(&p)
                                    })
                                    && w.index_of(p).is_some_and(|k| w.member(k).is_none()))
                                .then_some(p)
                            })
                        })
                        .flatten();
                    if let Some(p) = into {
                        total -= 1;
                        unchecked.push(i);
                        if !unavailable.iter().any(|u| u == p) {
                            unavailable.push(p.to_string());
                        }
                        continue;
                    }
                }
                if incoming {
                    let theirs: BTreeSet<usize> =
                        (users.linking(i, &counts).iter().map(|r| r.project)).collect();
                    ok |= !theirs.is_empty();
                    for k in theirs {
                        *from.entry(k).or_default() += 1;
                    }
                }
                let gone = ok
                    && !here
                    && without_test
                    && all_gone(&covering_of(w, &users, incoming, i, &counts));
                if gone {
                    test_gone.push(ItemRef::local(i));
                }
                if ok && !here && !gone && !doubted.is_empty() {
                    // By one that is the version named the item is covered in that version too.
                    // A test that is gone beside it covers nothing.
                    let by: BTreeSet<usize> = covering_of(w, &users, incoming, i, &counts)
                        .iter()
                        .filter(|r| !is_gone(r))
                        .map(|r| r.project)
                        .collect();
                    if by.is_subset(&doubted) {
                        other_version.extend(by);
                    }
                }
                if ok && !here && !gone && !accepted.is_empty() {
                    let sure = |&&(li, t): &&(usize, ItemRef)| {
                        !w.other_version(t.project)
                            && !w.item(t).obsolete
                            && counts(&it.links[li].link_type, &it.item_type, &w.type_name(t, 0))
                    };
                    let into = w.cross.outgoing.get(&ItemRef::local(i));
                    if incoming || !into.into_iter().flatten().any(|x| sure(&x)) {
                        unsure.push(i);
                    }
                }
                if !ok {
                    missing.push(i);
                    if incoming {
                        let why = users.not_counted(i, &meets, &counts);
                        if !why.is_empty() {
                            refused.push((i, why));
                        }
                    }
                } else if covering {
                    covers.push((
                        ItemRef::local(i),
                        covering_of(w, &users, incoming, i, &counts),
                    ));
                }
            }
            let may_be_in = match incoming && !missing.is_empty() {
                true => users.unknown.iter().map(|p| p.to_string()).collect(),
                false => Vec::new(),
            };
            if incoming {
                for p in rule.external_projects() {
                    let Some(k) = w.index_of(p) else { continue };
                    // Named even when its items are not counted (paths given): a rule
                    // into a missing project is never shown as met.
                    let Some(m) = w.member(k) else {
                        if !unavailable.iter().any(|u| u == p) {
                            unavailable.push(p.to_string());
                        }
                        continue;
                    };
                    if !externals {
                        continue;
                    }
                    for (i, it) in m.project.items.iter().enumerate() {
                        crate::stop::here();
                        let r = ItemRef {
                            project: k,
                            item: i,
                        };
                        if it.obsolete || !rule.allows_to(&w.type_name(r, 0)) {
                            continue;
                        }
                        if m.graph.is_copy(i) {
                            copies.push(r);
                            continue;
                        }
                        let to = w.type_name(r, 0);
                        let ok =
                            w.cross
                                .incoming
                                .get(&r)
                                .into_iter()
                                .flatten()
                                .any(|&(src, li)| {
                                    let from = w.item(src);
                                    src.is_local()
                                        && !from.obsolete
                                        && counts(&from.links[li].link_type, &from.item_type, &to)
                                });
                        if let Some(&n) = excepted.by.get(&r) {
                            not_needed[n].subjects.push(r);
                            if ok {
                                not_needed[n].linked.push(r);
                            }
                            continue;
                        }
                        total += 1;
                        if !ok {
                            missing_external.push(r);
                        } else if covering || without_test {
                            let mut by: Vec<ItemRef> = (w.cross.incoming.get(&r).into_iter())
                                .flatten()
                                .filter(|&&(src, li)| {
                                    let from = w.item(src);
                                    src.is_local()
                                        && !from.obsolete
                                        && counts(&from.links[li].link_type, &from.item_type, &to)
                                })
                                .map(|&(src, _)| src)
                                .collect();
                            by.dedup();
                            if all_gone(&by) {
                                test_gone.push(r);
                            }
                            if covering {
                                covers.push((r, by));
                            }
                        }
                    }
                }
            }
            let item_types = if subjects.is_empty() {
                vec!["any".to_string()]
            } else {
                subjects.clone()
            };
            let mut known = Vec::new();
            if !accepted.is_empty() {
                let named = accepted.without(&Missing::Link {
                    incoming,
                    links: names.iter().map(|n| n.to_string()).collect(),
                    others: others.clone(),
                });
                known.extend(
                    (missing.iter().map(|&i| ItemRef::local(i)))
                        .chain(missing_external.iter().copied())
                        .filter_map(|r| Some((*named.get(&r)?, r))),
                );
                known.sort();
            }
            out.push(Coverage {
                link: rule.name.clone(),
                any_of: also.clone(),
                incoming,
                severity,
                item_types,
                other_types: others,
                total,
                missing,
                missing_external,
                unavailable,
                unchecked,
                may_be_in,
                other_version,
                test_gone,
                copies,
                refused,
                covered_from: (from.into_iter())
                    .filter_map(|(k, n)| Some((w.ids[k]?.to_string(), n)))
                    .collect(),
                not_needed,
                known,
                unsure,
                covering: covers,
            });
        }
    }
    out
}

/// The items whose links cover item `i` of this project (`incoming`: links
/// into it, also from the projects that use this one, else out of it, also into other
/// projects), each once, in link order. `counts` tells whether a link of a name between two
/// types counts for the rule.
fn covering_of(
    w: &World,
    users: &crate::users::Users,
    incoming: bool,
    i: usize,
    counts: &dyn Fn(&str, &str, &str) -> bool,
) -> Vec<ItemRef> {
    let Member { project, graph } = w.own();
    let items = &project.items;
    let it = &items[i];
    let edges = if incoming {
        &graph.incoming[i]
    } else {
        &graph.outgoing[i]
    };
    let mut out: Vec<ItemRef> = Vec::new();
    for e in edges {
        let other = &items[e.other];
        let (from, to) = if incoming {
            (&other.item_type, &it.item_type)
        } else {
            (&it.item_type, &other.item_type)
        };
        if !other.obsolete && counts(graph.link_type(items, i, e), from, to) {
            let r = ItemRef::local(e.other);
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    if incoming {
        out.extend(users.linking(i, counts));
    } else {
        let r = ItemRef::local(i);
        for &(li, t) in w.cross.outgoing.get(&r).into_iter().flatten() {
            if !w.item(t).obsolete
                && counts(&it.links[li].link_type, &it.item_type, &w.type_name(t, 0))
                && !out.contains(&t)
            {
                out.push(t);
            }
        }
    }
    out
}

/// The tag style the model asks for, if the item is written in the other one.
pub fn wrong_tag_style(project: &Project, it: &Item) -> Option<TagStyle> {
    let want = project.model.file_type(&it.file_type)?.tags;
    let written = it.tag_style?;
    (!written.is(want)).then_some(want)
}

/// The tag style the model asks for, if the document's `<tyr-doc>` is written in the other
/// one.
pub fn wrong_doc_tag_style(project: &Project, d: &crate::scan::Document) -> Option<TagStyle> {
    let written = d.tag_style?;
    let want = (project.model)
        .file_type_for(std::path::Path::new(&d.key))?
        .tags;
    (!written.is(want)).then_some(want)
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

#[cfg(test)]
mod tests {
    use super::{blocks, forbidden_in, is_lower_of, sentence_start, sentences, starts_with, words};
    use crate::api::{Access, Workspace};
    use crate::diagnostic::Code;

    /// <tyr-item id="6b0de0c4-41a7-4f5d-8a3e-9e2c5d7b1f77" type="unittest">
    /// The wording rules find the same words, phrases and starts without copying each word of a
    /// text in lower case as they did with it: in every document of the repository, and in
    /// letters whose lower case is longer, depends on their place or has emphasis in it.
    /// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wording_reads_words_as_copies_of_them() {
        fn copies(text: &str) -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_lowercase)
                .collect()
        }
        fn starts(block: &str, prefix: &str) -> bool {
            let plain = |s: &str| -> String {
                s.chars()
                    .filter(|c| !matches!(c, '*' | '_'))
                    .flat_map(char::to_lowercase)
                    .collect()
            };
            let p = plain(prefix);
            !p.is_empty() && plain(block).trim_start().starts_with(p.trim_start())
        }
        let entries: Vec<String> = [
            "shall",
            "İstanbul",
            "ΟΔΟΣ",
            "as appropriate",
            "e.g.",
            "the the",
            "Straße",
            "tyr",
            "Acceptance:",
            "**Accept",
            "* ",
            "--",
            "ACCEPTANCE",
            "x y z",
        ]
        .map(str::to_string)
        .to_vec();
        let mut texts: Vec<String> = [
            "",
            "The door SHALL. İSTANBUL ΟΔΟΣ οδος STRASSE straße",
            "**Acceptance**: seen",
            " _*Accept*ance:_ x",
            "the",
            "As  appropriate the The x-y z",
            "* a",
            "-- b",
        ]
        .map(str::to_string)
        .to_vec();
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for dir in ["docs", "docs/guide", "docs/adr", "reqs/sw"] {
            for f in std::fs::read_dir(top.join(dir)).unwrap() {
                let f = f.unwrap().path();
                if f.extension().is_some_and(|e| e == "md") {
                    texts.push(std::fs::read_to_string(f).unwrap());
                }
            }
        }
        let mut found = 0;
        for text in &texts {
            let was = copies(text);
            let old: Vec<&str> = (entries.iter())
                .filter(|f| {
                    let fw = copies(f);
                    !fw.is_empty() && was.windows(fw.len()).any(|w| w == fw.as_slice())
                })
                .map(String::as_str)
                .collect();
            assert_eq!(forbidden_in(text, &entries), old);
            found += old.len();
            for e in &entries {
                let lower = e.to_lowercase();
                let now = words(text).any(|w| is_lower_of(&lower, w));
                assert_eq!(now, was.contains(&lower), "{e}");
                for b in blocks(text) {
                    assert_eq!(
                        starts_with(&b.text, e),
                        starts(&b.text, e),
                        "{e}: {}",
                        b.text
                    );
                }
                assert_eq!(starts_with(text, e), starts(text, e), "{e}");
            }
        }
        assert!(texts.len() > 60 && found > 60, "{} {found}", texts.len());
    }

    /// <tyr-item id="5e285b0b-27c7-441a-8f76-b4f4ecbdd4c5" type="unittest">
    /// The wording helpers: phrases match whole words across punctuation and case, as the
    /// model writes them; blocks are paragraphs and list items, with headings (setext too),
    /// table rows and footnotes kept apart and code, HTML comments and a quote's `>` left
    /// out; a block starts with a paragraph start whatever the emphasis; sentences end at
    /// `.`, `!` or `?` before a space, not inside a number nor after an abbreviation.
    /// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wording_helpers() {
        use super::{Block, BlockKind};
        let f = [
            "Easily".to_string(),
            "as appropriate".into(),
            "fast".into(),
            "e.g.".into(),
        ];
        assert_eq!(
            forbidden_in("Done EASILY, as\nappropriate; breakfast, e.g. this.", &f),
            ["Easily", "as appropriate", "e.g."]
        );
        let b = blocks(
            &crate::markdown::Words::of(concat!(
                "### Title\n\nThe pump shall run.\nIt shall stop.\n\n",
                "```\nshall\n```\n- **Acceptance:** one\n- two\n  more\n1. three\n\n",
                "| a | b |\n|---|---|\n\n<!-- it shall\nnot -->\n> Quoted text.\n\n",
                "    indented code\n\nSetext\n------\n\n[^n]: A note\n  that goes on.\n",
            ))
            .text,
        );
        let (p, l, o) = (BlockKind::Paragraph, BlockKind::ListItem, BlockKind::Other);
        let want = [
            (o, "### Title"),
            (p, "The pump shall run. It shall stop."),
            (l, "**Acceptance:** one"),
            (l, "two more"),
            (l, "three"),
            (o, "| a | b |"),
            (o, "|---|---|"),
            (p, "Quoted text."),
            (o, "Setext"),
            (o, "[^n]: A note that goes on."),
        ];
        let want: Vec<Block> = (want.iter())
            .map(|(kind, text)| Block {
                kind: *kind,
                text: text.to_string(),
            })
            .collect();
        assert_eq!(b, want);
        assert!(starts_with(&b[2].text, "acceptance:"));
        assert!(starts_with("**Acceptance**: x", "Acceptance:"));
        assert!(starts_with("Acceptance: x", "**Acceptance:**"));
        assert!(!starts_with(&b[1].text, "acceptance:"));
        assert_eq!(
            sentences(
                "It shall take 1.5 s. Really? Yes! It logs, e.g. errors, i.e. all, cf. x. end"
            ),
            [
                "It shall take 1.5 s.",
                "Really?",
                "Yes!",
                "It logs, e.g. errors, i.e. all, cf. x.",
                "end"
            ]
        );
        // Behind a number, a version or a file's name, and behind what closes around a sentence.
        for first in [
            "It shall hold below 0.5.",
            "It shall meet v1.2.",
            "It shall read a.yaml.",
            "**It shall close.**",
            "(It shall close now.)",
            "It shall show \"closed.\"",
            "It shall show “closed!”",
            "It shall close.[^1]",
            "**It shall close.**[^a][^b]",
            "It shall wait...",
        ] {
            for next in [
                "The pump shall stop.",
                "**The** pump shall stop.",
                "A pump shall stop.",
            ] {
                let text = format!("{first} {next}");
                assert_eq!(sentences(&text).last(), Some(&next), "{text}");
            }
        }
        // Not where the sentence goes on, nor after an abbreviation.
        for one in [
            "It shall meet 4.1. and shall log.",
            "It shall show \"Stop.\" and shall log.",
            "It shall run (at 0.5.) and shall log.",
            "It shall log, e.g. Errors, (i.e. All), at 5 p.m. UTC, z.B. Fehler, Ph.D. Work.",
            "It shall log (see fig. 3, etc.) and stop.",
            "It shall log a.b at 1.5 s and 0.5.",
            "It shall show \"Fault!\" (F-12) and shall log.",
            "It shall show \"Wait...\" 3 times and shall log.",
            "It shall show \"Ready?\" ASCII text and shall log.",
            "It shall use the (min.) T1 and shall log.",
            "Es soll „Halt!“ 3 mal zeigen und soll es loggen.",
            "It shall log.[^1 X",
        ] {
            assert_eq!(sentences(one), [one]);
        }
        assert_eq!(
            sentence_start("one two three four five six seven"),
            "one two three four five six…"
        );
    }

    /// <tyr-item id="b10affa8-790e-4677-b3d0-f9887c4641ef" type="unittest">
    /// A `warn` coverage rule reports missing links as warnings with the usual code, its
    /// coverage keeps the severity, a `true` rule still gives errors, and a value other than
    /// true, false or warn is a model error.
    /// <tyr-link type="verifies" target="a8fc3bda-3070-4e27-aadd-4c12ba1e0073"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_that_warns() {
        use crate::diagnostic::Severity;
        let d = tempfile::tempdir().unwrap();
        let model = |incoming: &str| {
            format!(
                "items:\n  - name: stk\n  - name: sys\nlinks:\n  - {{name: satisfies, from: sys, to: stk, require_incoming: {incoming}, require_outgoing: true}}\n"
            )
        };
        std::fs::write(d.path().join("tyr-model.yaml"), model("warn")).unwrap();
        std::fs::write(
            d.path().join("r.md"),
            "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"stk\">\nNeed.\n</tyr-item>\n\n<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"sys\">\nShall.\n</tyr-item>\n",
        )
        .unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let found: Vec<(Code, Severity)> = super::check(&ws.snapshot().world())
            .into_iter()
            .filter(|d| d.code != Code::TagStyle)
            .map(|d| (d.code, d.severity))
            .collect();
        assert_eq!(
            found,
            [
                (Code::MissingIncomingLink, Severity::Warning),
                (Code::MissingOutgoingLink, Severity::Error)
            ]
        );
        let cov = super::coverage(&ws.snapshot().world());
        assert_eq!(cov[0].severity, Severity::Warning);
        assert_eq!((cov[0].total, cov[0].missing.len()), (1, 1));

        std::fs::write(d.path().join("tyr-model.yaml"), model("true")).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        assert!(
            super::check(&ws.snapshot().world())
                .iter()
                .filter(|d| d.code != Code::TagStyle)
                .all(|d| d.severity == Severity::Error)
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model("maybe")).unwrap();
        let e = Workspace::open(d.path(), Access::ReadOnly).err().unwrap();
        assert!(e.message.contains("true, false or warn"), "{}", e.message);
    }

    /// <tyr-item id="c6f1d0a2-8e47-4b3c-9a15-2d7e6b0f4c81" type="unittest">
    /// The later of two items with one id is reported as `duplicate-id` only: it is no
    /// subject of an incoming or outgoing rule, so neither `check` nor coverage counts it as
    /// missing a link, while its own links still cover the items they reach and items with
    /// ids of their own are still reported.
    /// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
    /// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn duplicate_copy_is_no_subject() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: stk\n  - name: sys\n\
             links:\n  - {name: satisfies, from: sys, to: stk, require_incoming: true, \
             require_outgoing: true}\n",
        )
        .unwrap();
        let item = |n: u8, ty: &str, to: Option<u8>| {
            let link = to.map_or(String::new(), |t| {
                format!(
                    "<tyr-link type=\"satisfies\" target=\"{t:08}-0000-4000-8000-000000000000\"/>\n"
                )
            });
            format!(
                "<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"{ty}\">\n{link}Text.\n</tyr-item>\n\n"
            )
        };
        let a = [
            item(1, "stk", None),
            item(3, "stk", None),
            item(4, "stk", None),
            item(2, "sys", Some(1)),
            item(5, "sys", None),
            item(6, "sys", Some(1)),
        ];
        // The copies: of a need, of a sys whose link covers stk 4, of a sys without links.
        let b = [
            item(1, "stk", None),
            item(2, "sys", Some(4)),
            item(6, "sys", None),
        ];
        std::fs::write(d.path().join("a.md"), a.concat()).unwrap();
        std::fs::write(d.path().join("b.md"), b.concat()).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let found: Vec<(Code, String, usize)> = super::check(&ws.snapshot().world())
            .into_iter()
            .map(|d| (d.code, d.file, d.line))
            .collect();
        assert_eq!(
            found,
            [
                (Code::MissingIncomingLink, "a.md".to_string(), 5),
                (Code::MissingOutgoingLink, "a.md".to_string(), 18),
                (Code::DuplicateId, "b.md".to_string(), 1),
                (Code::DuplicateId, "b.md".to_string(), 5),
                (Code::DuplicateId, "b.md".to_string(), 10),
            ]
        );
        let cov = super::coverage(&ws.snapshot().world());
        assert_eq!(
            (cov[0].incoming, cov[0].total, cov[0].missing.len()),
            (true, 3, 1)
        );
        assert_eq!(
            (cov[1].incoming, cov[1].total, cov[1].missing.len()),
            (false, 3, 1)
        );
    }

    /// <tyr-item id="e260a80d-1f0d-4880-8c88-d477ed11df85" type="unittest">
    /// Of an item without a type its links are checked, each that leads nowhere, stands twice
    /// or is of an unknown type reported, but not what a type decides: its fields, its place, its
    /// wording, and whether the model allows a link from it.
    /// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_of_an_item_without_a_type_are_checked() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    paths: ['reqs/**']\n    \
             required_words: [shall]\n    fields: [{name: owner, type: string, required: true}]\n  - name: test\n\
             links:\n  - {name: verifies, from: test, to: req}\n",
        )
        .unwrap();
        let id = |n: u8| format!("{n:08}-0000-4000-8000-000000000000");
        let link = |ty: &str, n: u8| format!("<tyr-link type=\"{ty}\" target=\"{}\"/>\n", id(n));
        std::fs::create_dir(d.path().join("reqs")).unwrap();
        let req = format!(
            "<tyr-item id=\"{}\" type=\"req\" owner=\"ann\">\nIt shall.\n</tyr-item>\n",
            id(1)
        );
        std::fs::write(d.path().join("reqs/r.md"), req).unwrap();
        let links = [
            link("verifies", 1),
            link("verifies", 1),
            link("verifies", 9),
            link("proves", 1),
        ];
        let bare = format!(
            "<tyr-item id=\"{}\" size=\"3\">\nNo type.\n{}</tyr-item>\n",
            id(2),
            links.concat()
        );
        std::fs::write(d.path().join("a.md"), bare).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let mut all = super::check(&ws.snapshot().world());
        all.extend(super::strict(ws.project()));
        let found: Vec<(Code, usize)> = all.into_iter().map(|d| (d.code, d.line)).collect();
        assert_eq!(
            found,
            [
                (Code::MissingType, 1),
                (Code::DuplicateLink, 4),
                (Code::DanglingLink, 5),
                (Code::UnknownLinkType, 6),
            ]
        );
    }

    /// <tyr-item id="3e8b1c47-5a2d-4f69-9b0e-7c4d2a1f8e63" type="unittest">
    /// A requirement counts a link of its name under any rule of that name, and a link of
    /// any name in its `any_of`; the diagnostic names every counted link, the model reads
    /// back as written, and an `any_of` name that is not a link name is a model error.
    /// <tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_by_link_name_with_alternatives() {
        use crate::diagnostic::Severity;
        let d = tempfile::tempdir().unwrap();
        let model = |any_of: &str| {
            format!(
                "items:\n  - name: stk\n  - name: sys\n  - name: note\n  - name: reg\nlinks:\n  \
                 - {{name: satisfies, from: sys, to: stk, require_incoming: true}}\n  \
                 - {{name: satisfies, from: note, to: stk}}\n  \
                 - {{name: complies_with, from: sys, to: reg, require_outgoing: {{any_of: [{any_of}], severity: warn}}}}\n"
            )
        };
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            model("satisfies, complies_with"),
        )
        .unwrap();
        let item = |id: &str, ty: &str, link: Option<(&str, &str)>| {
            let link = link
                .map(|(t, to)| format!("<tyr-link type=\"{t}\" target=\"{to}\"/>\n"))
                .unwrap_or_default();
            format!("<tyr-item id=\"{id}\" type=\"{ty}\">\nText.\n{link}</tyr-item>\n\n")
        };
        let (stk1, stk2, stk3) = (
            "11111111-1111-4111-8111-111111111111",
            "12111111-1111-4111-8111-111111111111",
            "13111111-1111-4111-8111-111111111111",
        );
        let reg = "21111111-1111-4111-8111-111111111111";
        let text = [
            item(stk1, "stk", None),
            item(stk2, "stk", None),
            item(stk3, "stk", None),
            item(reg, "reg", None),
            // Covers stk1 under the other `satisfies` rule.
            item(
                "31111111-1111-4111-8111-111111111111",
                "note",
                Some(("satisfies", stk1)),
            ),
            // Meets `complies_with`'s requirement by `satisfies`, and covers stk2.
            item(
                "41111111-1111-4111-8111-111111111111",
                "sys",
                Some(("satisfies", stk2)),
            ),
            item(
                "42111111-1111-4111-8111-111111111111",
                "sys",
                Some(("complies_with", reg)),
            ),
            item("43111111-1111-4111-8111-111111111111", "sys", None),
        ]
        .concat();
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let found: Vec<(Code, Severity, String, String)> = super::check(&ws.snapshot().world())
            .into_iter()
            .filter(|d| d.code != Code::TagStyle)
            .map(|d| {
                // These items have no key: name them by the id of the item at the line.
                let id = ws
                    .project()
                    .items
                    .iter()
                    .find(|it| it.line == d.line)
                    .map(|it| it.short_id().to_string())
                    .unwrap_or_default();
                (d.code, d.severity, id, d.message)
            })
            .collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(
            (found[0].0, found[0].1, found[0].2.as_str()),
            (Code::MissingIncomingLink, Severity::Error, &stk3[..8])
        );
        assert_eq!(
            (found[1].0, found[1].1, found[1].2.as_str()),
            (Code::MissingOutgoingLink, Severity::Warning, "43111111")
        );
        assert!(
            found[1].3.contains("'complies_with' or 'satisfies'"),
            "{}",
            found[1].3
        );
        let json = ws.project().model.to_json();
        assert_eq!(
            json["links"][2]["require_outgoing"],
            serde_json::json!({"any_of": ["complies_with", "satisfies"], "severity": "warn"})
        );

        std::fs::write(d.path().join("tyr-model.yaml"), model("traces")).unwrap();
        let e = Workspace::open(d.path(), Access::ReadOnly).err().unwrap();
        assert!(e.message.contains("any_of names 'traces'"), "{}", e.message);
    }

    /// <tyr-item id="537554dc-d9d5-41c6-b2c1-ce7682530734" type="unittest">
    /// With `tags: fenced`, code-span and mixed items get `tag-style`, and so does a plain
    /// `<tyr-doc>` (not one in a blockquote); text in an `xml tyr` block that is not a tag
    /// gets `text-in-tag-block`; fenced items and a fenced `<tyr-doc>` get neither.
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tag_style_and_text_in_tag_block() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let text = r#"`<tyr-item id="11111111-1111-4111-8111-111111111111" type="req">`

Spans.

`</tyr-item>`

```xml tyr
<tyr-item id="22222222-2222-4222-8222-222222222222" type="req">
```

Mixed.

</tyr-item>

```xml tyr
<tyr-item id="33333333-3333-4333-8333-333333333333" type="req">
```

Fenced.

```xml tyr
  note: this is not a tag
</tyr-item>
```
"#;
        std::fs::write(d.path().join("r.md"), text).unwrap();
        // A document's tag: plain is flagged, fenced is not, and one in a blockquote (no
        // fences there) is left alone.
        std::fs::write(d.path().join("d.md"), "# D\n\n<tyr-doc/>\n").unwrap();
        std::fs::write(d.path().join("f.md"), "```xml tyr\n<tyr-doc/>\n```\n").unwrap();
        std::fs::write(d.path().join("q.md"), "> <tyr-doc/>\n").unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let mut found: Vec<(String, Code, usize, usize)> = super::check(&ws.snapshot().world())
            .into_iter()
            .map(|d| (d.file, d.code, d.line, d.col))
            .collect();
        found.sort_by_key(|f| (f.0.clone(), f.2));
        let at = |f: &str, c, l, k| (f.to_string(), c, l, k);
        assert_eq!(
            found,
            [
                at("d.md", Code::TagStyle, 3, 1),
                at("r.md", Code::TagStyle, 1, 2),
                at("r.md", Code::TagStyle, 8, 1),
                at("r.md", Code::TextInTagBlock, 22, 3),
            ],
            "{found:?}"
        );
    }

    /// <tyr-item id="1272096c-54e1-4dcf-8e4f-701ea0d6e7cc" type="unittest">
    /// `long-tag` for an opening tag past `line_width`, not for one within it, not for one
    /// with only id and type, and not without the setting; a hand-wrapped tag in the wrong
    /// style still gets `tag-style`.
    /// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_tags() {
        let d = tempfile::tempdir().unwrap();
        let text = r#"<tyr-item id="11111111-1111-4111-8111-111111111111" type="req" note="a fairly long note">

Long.

</tyr-item>

<tyr-item id="22222222-2222-4222-8222-222222222222" type="req" note="short">

Short.

</tyr-item>

<tyr-item id="33333333-3333-4333-8333-333333333333" type="req-with-a-very-long-type-name">

Bare.

</tyr-item>

<tyr-item id="44444444-4444-4444-8444-444444444444" type="req"
  note="wrapped by hand">

Wrapped.

</tyr-item>
"#;
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let codes = |model: &str| -> Vec<(Code, usize)> {
            std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            super::check(&ws.snapshot().world())
                .into_iter()
                .filter(|d| d.code != Code::UnknownItemType && d.code != Code::UnknownField)
                .map(|d| (d.code, d.line))
                .collect()
        };
        let items = "items:\n  - name: req\n    fields: [{name: note, type: string}]\n";
        assert_eq!(
            codes(&format!(
                "files:\n  - {{name: markdown, line_width: 80}}\n{items}"
            )),
            [
                (Code::LongTag, 1),
                (Code::TagStyle, 1),
                (Code::TagStyle, 7),
                (Code::TagStyle, 13),
                (Code::TagStyle, 19)
            ]
        );
        assert_eq!(
            codes(&format!(
                "files:\n  - {{name: markdown, tags: hidden}}\n{items}"
            )),
            []
        );
    }

    /// <tyr-item id="0e73a992-6041-4319-ad13-daba7cafc0ae" type="unittest">
    /// A key two items share names neither: each is named by its short id, a unique key
    /// stays the name, and a duplicate ending in a number gets the next free value.
    /// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
    /// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn shared_keys_are_named_by_short_id() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: r\n    fields:\n      - {name: key, type: string, unique: true}\n",
        )
        .unwrap();
        let item = |id: &str, key: &str| {
            format!(
                "<tyr-item id=\"{id}\" type=\"r\">\n<tyr-field name=\"key\">{key}</tyr-field>\nText.\n</tyr-item>\n\n"
            )
        };
        std::fs::write(
            d.path().join("r.md"),
            item("11111111-1111-4111-8111-111111111111", "R-7")
                + &item("22222222-2222-4222-8222-222222222222", "R-7")
                + &item("33333333-3333-4333-8333-333333333333", "R-2"),
        )
        .unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let (p, g) = (ws.project(), ws.graph());
        let names: Vec<String> = (p.items.iter())
            .map(|it| crate::graph::unique_name(p, g, it))
            .collect();
        assert_eq!(names, ["11111111", "22222222", "R-2"]);
        assert_eq!(
            super::another_value(Some(p), "key", "R-7", "22222222"),
            "the next free is R-8 (`tyr set 22222222 --field key=R-8`)"
        );
        assert_eq!(
            super::another_value(Some(p), "key", "R-x", "22222222"),
            "give one of them another value (`tyr set 22222222 --field key=VALUE`)"
        );
    }
}
