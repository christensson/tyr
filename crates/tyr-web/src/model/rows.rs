//! The Model perspective's Summary as data: the trace schema from the `model` operation's
//! JSON and the coverage rules from `info`'s, through tyr-core's `model::trace`, so that
//! every front end says them alike (ADR 0003). Pure functions, tested natively.

use serde_json::Value;
use tyr_core::diagnostic::Severity;
use tyr_core::model::describe::FieldMark;
use tyr_core::model::done::done_words;
use tyr_core::model::trace::{Obligation, RuleView, Schema};
use tyr_core::model::{Exception, split_qualified};

use super::list;

/// A link rule as the model's JSON gives it, owned, for [`RuleView`].
pub struct Rule {
    name: String,
    from: Vec<String>,
    to: Vec<String>,
    up: bool,
    incoming: (Option<Severity>, Vec<String>),
    outgoing: (Option<Severity>, Vec<String>),
    review: bool,
}

/// The exceptions of a requirement or of a coverage row: `[{items, reason}]`.
pub fn exceptions(v: &Value) -> Vec<Exception> {
    (v.as_array().into_iter().flatten())
        .map(|x| Exception {
            items: x["items"].as_str().unwrap_or("?").to_string(),
            reason: x["reason"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

/// The requirements written `severity: off`, which no coverage rule shows: the rule in
/// words, and its exceptions, which `tyr events` reads.
pub fn exceptions_only(m: &Value) -> Vec<(String, Vec<Exception>)> {
    let mut out = Vec::new();
    for l in m["links"].as_array().into_iter().flatten() {
        let name = l["name"].as_str().unwrap_or("?");
        for (key, subjects, others, incoming) in [
            ("require_incoming", &l["to"], &l["from"], true),
            ("require_outgoing", &l["from"], &l["to"], false),
        ] {
            if l[key]["severity"] != "off" {
                continue;
            }
            let any = |v: &Value, none: &str| match list(v) {
                l if l.is_empty() => none.to_string(),
                l => l.join(", "),
            };
            let links = match list(&l[key]["any_of"]) {
                l if l.is_empty() => name.to_string(),
                l => l.join(" or "),
            };
            out.push((
                format!(
                    "{}: {links} link {} {}",
                    any(subjects, "any"),
                    if incoming { "from" } else { "to" },
                    any(others, "any item")
                ),
                exceptions(&l[key]["except"]),
            ));
        }
    }
    out
}

/// A rule's `require_incoming` or `require_outgoing` as the JSON writes it (`false`,
/// `true`, `"warn"`, or `{any_of, except, severity}`; `off` is none): its severity and the other link names that
/// meet it.
fn requirement(v: &Value, own: &str) -> (Option<Severity>, Vec<String>) {
    match v {
        Value::Bool(true) => (Some(Severity::Error), Vec::new()),
        Value::String(s) if s == "warn" => (Some(Severity::Warning), Vec::new()),
        Value::Object(_) if v["severity"] == "off" => (None, Vec::new()),
        Value::Object(o) => {
            let sev = if o.get("severity").and_then(Value::as_str) == Some("warn") {
                Severity::Warning
            } else {
                Severity::Error
            };
            let others = list(&v["any_of"])
                .into_iter()
                .filter(|n| n != own)
                .collect();
            (Some(sev), others)
        }
        _ => (None, Vec::new()),
    }
}

pub fn rules(m: &Value) -> Vec<Rule> {
    (m["links"].as_array().into_iter().flatten())
        .map(|l| {
            let name = l["name"].as_str().unwrap_or("?").to_string();
            Rule {
                from: list(&l["from"]),
                to: list(&l["to"]),
                up: l["direction"].as_str() != Some("down"),
                incoming: requirement(&l["require_incoming"], &name),
                outgoing: requirement(&l["require_outgoing"], &name),
                review: l["review"] == true,
                name,
            }
        })
        .collect()
}

/// The model's item types, in its order.
pub fn type_names(m: &Value) -> Vec<String> {
    (m["items"].as_array().into_iter().flatten())
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

/// The trace schema of the model's JSON: the matrix's rows, columns and cells.
pub fn schema(m: &Value) -> Schema {
    let owned = rules(m);
    let views: Vec<RuleView> = owned
        .iter()
        .map(|r| RuleView {
            name: &r.name,
            from: &r.from,
            to: &r.to,
            up: r.up,
            incoming: r.incoming.0,
            incoming_any_of: &r.incoming.1,
            outgoing: r.outgoing.0,
            outgoing_any_of: &r.outgoing.1,
            review: r.review,
        })
        .collect();
    Schema::new(&type_names(m), &views)
}

/// A link type in a cell of the matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct CellLink {
    pub name: String,
    /// `required` or `wanted` when a coverage rule asks for it, either way.
    pub need: Option<&'static str>,
    pub review: bool,
    /// What it means, in words, for the tooltip.
    pub tip: String,
}

fn word(s: Severity) -> &'static str {
    match s {
        Severity::Error => "required",
        Severity::Warning => "wanted",
    }
}

/// Whether a rule's side names type `t`, as tyr-core's trace reads it: an empty side names
/// every type of this project, `project:*` every type of that project.
fn side_names(side: &[String], t: &str) -> bool {
    (side.is_empty() && split_qualified(t).is_none())
        || side.iter().any(|s| {
            s == t
                || split_qualified(s).is_some_and(|(p, ty)| {
                    ty == "*" && split_qualified(t).is_some_and(|(q, _)| q == p)
                })
        })
}

/// The other link names that meet the coverage rules asking for link `link` from `from`
/// to `to` (their `any_of`), outgoing (every `from` needs one) or incoming.
fn alternatives(rules: &[Rule], link: &str, from: &str, to: &str, outgoing: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rules {
        let ((sev, also), side, t) = if outgoing {
            (&r.outgoing, &r.from, from)
        } else {
            (&r.incoming, &r.to, to)
        };
        if sev.is_none()
            || !side_names(side, t)
            || (r.name != link && !also.iter().any(|a| a == link))
        {
            continue;
        }
        for n in std::iter::once(&r.name).chain(also) {
            if n != link && !out.contains(n) {
                out.push(n.clone());
            }
        }
    }
    out
}

/// The links of the cell from `from` (row) to `to` (column) of the schema `s` of the model
/// whose rules are `rules`; empty for no link.
pub fn cell(rules: &[Rule], s: &Schema, from: &str, to: &str) -> Vec<CellLink> {
    let Some(e) = s.edge(from, to) else {
        return Vec::new();
    };
    e.links
        .iter()
        .map(|l| {
            let mut tip = vec![format!("{from} {} {to}", l.name)];
            for (sev, whose, outgoing) in [(l.outgoing, from, true), (l.incoming, to, false)] {
                let Some(sev) = sev else { continue };
                let also = alternatives(rules, &l.name, from, to, outgoing);
                let or = if also.is_empty() {
                    String::new()
                } else {
                    format!(" or a {} link", or_list(&also))
                };
                tip.push(format!("every {whose} needs one{or} ({})", word(sev)));
            }
            if l.review {
                tip.push("reviewed: a change to the target makes the link suspect".into());
            }
            CellLink {
                name: l.name.clone(),
                need: l.severity().map(word),
                review: l.review,
                tip: tip.join("; "),
            }
        })
        .collect()
}

/// The link rules that name no type on a side, which the matrix cannot show: their name,
/// source and target types (empty: any type), and whether the target is downstream.
pub fn open_rules(m: &Value) -> Vec<(String, Vec<String>, Vec<String>, bool)> {
    rules(m)
        .into_iter()
        .filter(|r| r.from.is_empty() || r.to.is_empty())
        .map(|r| (r.name, r.from, r.to, !r.up))
        .collect()
}

/// A coverage rule of the `coverage` or `info` result as an obligation, to say it in
/// words and to find what it misses.
pub fn obligation(row: &Value) -> Obligation {
    let types = list(&row["item_types"]);
    Obligation {
        subjects: if types == ["any"] { Vec::new() } else { types },
        links: std::iter::once(row["link"].as_str().unwrap_or("?").to_string())
            .chain(list(&row["any_of"]))
            .collect(),
        others: list(&row["other_types"]),
        incoming: row["direction"] != "outgoing",
        severity: if row["severity"] == "warning" {
            Severity::Warning
        } else {
            Severity::Error
        },
        exceptions: exceptions(&row["not_needed"]),
    }
}

/// The reviewed link types (each once, in the model's order) and the fields whose changes
/// do not make a link suspect, as `type.field`.
pub fn reviewed(m: &Value) -> (Vec<String>, Vec<String>) {
    let mut links: Vec<String> = Vec::new();
    for l in m["links"].as_array().into_iter().flatten() {
        if l["review"] == true
            && let Some(n) = l["name"].as_str()
            && !links.iter().any(|x| x == n)
        {
            links.push(n.to_string());
        }
    }
    let mut fields = Vec::new();
    for t in m["items"].as_array().into_iter().flatten() {
        for f in t["fields"].as_array().into_iter().flatten() {
            if f["suspect"] == false {
                fields.push(format!(
                    "{}.{}",
                    t["name"].as_str().unwrap_or("?"),
                    f["name"].as_str().unwrap_or("?")
                ));
            }
        }
    }
    (links, fields)
}

/// The Summary's contents: each section's anchor and label, and whether the label is a
/// name (shown in mono). Only sections that exist.
pub fn contents(m: &Value) -> Vec<(String, String, bool)> {
    let mut out = vec![
        ("trace".to_string(), "Traceability".to_string(), false),
        ("coverage".into(), "Coverage and review".into(), false),
        ("types".into(), "Item types".into(), false),
    ];
    out.extend(
        type_names(m)
            .into_iter()
            .map(|t| (format!("type-{t}"), t, true)),
    );
    out.push(("links".into(), "Link types".into(), false));
    let some = |k: &str| m[k].as_array().is_some_and(|a| !a.is_empty());
    if some("events") {
        out.push(("events".into(), "Event types".into(), false));
    }
    if some("event_sources") {
        out.push(("event-sources".into(), "Event sources".into(), false));
    }
    if some("externals") {
        out.push(("externals".into(), "External projects".into(), false));
    }
    if m["documents"]["fields"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        out.push(("documents".into(), "Documents".into(), false));
    }
    if some("autolinks") {
        out.push(("autolinks".into(), "Autolinks".into(), false));
    }
    if some("layouts") {
        out.push(("layouts".into(), "Layouts".into(), false));
    }
    out
}

/// `a`, `a or b`, `a, b or c`.
pub fn or_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// How a field's values are given: the enum's values, a pattern, a derive template, or
/// its type (with a number's range: `float 0..`).
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Values(Vec<String>),
    Pattern(String),
    Derived(String),
    Kind(String),
}

/// A mark beside a field or link: its word, its kind (the pill's class: `req`, `uni`,
/// `der`, `dim`, or none) and its meaning for the tooltip.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub word: String,
    pub kind: &'static str,
    pub tip: &'static str,
}

fn mark(word: &str, kind: &'static str, tip: &'static str) -> Mark {
    Mark {
        word: word.to_string(),
        kind,
        tip,
    }
}

/// A field of an item type, or of the documents, as a card's row.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldRow {
    pub name: String,
    /// The name as the model shows it, when that reads apart from the written name
    /// (ADR 0037): the card shows both.
    pub shown: Option<String>,
    pub value: FieldValue,
    /// tyr-core's (`describe::field_marks`) in its order with the terminal UI's words,
    /// then derived and autolinks.
    pub marks: Vec<Mark>,
}

fn number(v: &Value) -> String {
    v.as_f64().map(|n| n.to_string()).unwrap_or_default()
}

/// The fields of the model's JSON `fields` list, names shown as `display` says (ADR 0037).
pub fn field_rows(fields: &Value, display: &tyr_core::display::Display) -> Vec<FieldRow> {
    (fields.as_array().into_iter().flatten())
        .map(|f| {
            let ty = f["type"].as_str().unwrap_or("");
            // A value with a label: the label after it.
            let labels = &f["labels"];
            // A bool with labels lists its two values, as the terminal UI does.
            let written = match list(&f["values"]) {
                v if v.is_empty() && ty == "bool" && labels.is_object() => {
                    vec!["true".to_string(), "false".to_string()]
                }
                v => v,
            };
            let values: Vec<String> = (written.into_iter())
                .map(|v| match labels[v.as_str()].as_str() {
                    Some(l) => format!("{v} ({l})"),
                    None => v,
                })
                .collect();
            let value = if let Some(d) = f["derive"].as_str() {
                // Computed, never written (ADR 0026).
                FieldValue::Derived(d.to_string())
            } else if !values.is_empty() {
                FieldValue::Values(values)
            } else if let Some(r) = f["regex"].as_str() {
                FieldValue::Pattern(r.to_string())
            } else if f.get("min").is_some() || f.get("max").is_some() {
                FieldValue::Kind(format!("{ty} {}..{}", number(&f["min"]), number(&f["max"])))
            } else {
                FieldValue::Kind(ty.to_string())
            };
            // tyr-core's marks in its order and the terminal UI's words, then derived.
            let on = [
                (f["required"] == true, FieldMark::Required),
                (f["unique"] == true, FieldMark::Unique),
                (f["show"] == true, FieldMark::Shown),
                (f["multiple"] == true, FieldMark::Multiple),
                (f["suspect"] == false, FieldMark::NotSuspect),
                (f["with_results"] == true, FieldMark::WithResults),
                (f["added_here"] == true, FieldMark::AddedHere),
                (f["type_here"] == true, FieldMark::TypeHere),
            ];
            let mut marks: Vec<Mark> = (on.into_iter())
                .filter(|(yes, _)| *yes)
                .map(|(_, m)| {
                    let (kind, tip) = match m {
                        FieldMark::Required => ("req", "every item needs it"),
                        FieldMark::Unique => ("uni", "no two items have the same value"),
                        FieldMark::Shown => ("", "shown beside the item's title"),
                        FieldMark::Multiple => ("", "multiple: true"),
                        FieldMark::NotSuspect => {
                            ("dim", "a change to it does not make links suspect")
                        }
                        FieldMark::WithResults => ("", "stands beside each result"),
                        FieldMark::AddedHere => ("dim", "not in the type as taken"),
                        FieldMark::TypeHere => ("dim", "the type taken has another"),
                    };
                    mark(m.ui_word(), kind, tip)
                })
                .collect();
            if f.get("derive").is_some() {
                marks.push(mark(
                    "derived",
                    "der",
                    "computed from the template, never written",
                ));
            }
            if let Some(l) = f.get("autolinks") {
                marks.push(Mark {
                    word: autolink_names(l),
                    kind: "dim",
                    tip: "mentions of other tools' items shown as links",
                });
            }
            if let Some(c) = f["display"].as_str() {
                marks.push(Mark {
                    word: format!("values {c}"),
                    kind: "dim",
                    tip: "how its values read in tyr's views",
                });
            }
            let not_counted = f["not_counted"].as_str();
            let done = done_words(&list(&f["done"]), not_counted);
            marks.extend(done.into_iter().map(|word| Mark {
                word,
                kind: "dim",
                tip: "the values that mean an item is decided",
            }));
            let name = f["name"].as_str().unwrap_or("?").to_string();
            let shown = match f["label"].as_str() {
                Some(l) => l.to_string(),
                None => {
                    tyr_core::display::styled(&name, display.names, &display.words).into_owned()
                }
            };
            FieldRow {
                shown: tyr_core::display::reads_apart(&name, &shown).then_some(shown),
                name,
                value,
                marks,
            }
        })
        .collect()
}

/// A list of autolinks as an item type or field names them: `autolinks: a, b`, or
/// `autolinks: none` for an empty one.
fn autolink_names(v: &Value) -> String {
    match list(v) {
        l if l.is_empty() => "autolinks: none".into(),
        l => format!("autolinks: {}", l.join(", ")),
    }
}

/// Links of one name a type writes (to the types named) or receives (from them).
#[derive(Debug, Clone, PartialEq)]
pub struct Reach {
    pub link: String,
    pub types: Vec<String>,
    /// `required` or `wanted` when every item of the card's type needs such a link.
    pub need: Option<&'static str>,
}

/// An item type as its card shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeCard {
    pub name: String,
    /// The file types and paths its items may be written in.
    pub place: String,
    /// The key field's pattern (or how it is derived, or its type).
    pub key: Option<String>,
    pub links_to: Vec<Reach>,
    pub linked_from: Vec<Reach>,
    pub template: Option<String>,
    /// The wording rules `check --strict` applies, as `tyr model` says them.
    pub wording: Option<String>,
    /// `autolinks: a, b` when the type names its own.
    pub autolinks: Option<String>,
    /// `selection: true`: its items select the items their lists and tables name.
    pub selection: bool,
    /// `test_function: true`: in source code its items stand at a test function.
    pub test_function: bool,
    pub fields: Vec<FieldRow>,
    /// The external projects the type is taken from (ADR 0048); empty: defined here.
    pub taken: String,
}

fn reach(out: &mut Vec<Reach>, link: &str, t: &str, need: Option<Severity>) {
    let need = need.map(word);
    match out.iter_mut().find(|r| r.link == link) {
        Some(r) => {
            if !r.types.iter().any(|x| x == t) {
                r.types.push(t.to_string());
            }
            if need == Some("required") || r.need.is_none() {
                r.need = need.or(r.need);
            }
        }
        None => out.push(Reach {
            link: link.to_string(),
            types: vec![t.to_string()],
            need,
        }),
    }
}

/// The cards of the model's item types, in its order, with the links of the trace schema.
pub fn type_cards(m: &Value) -> Vec<TypeCard> {
    let s = schema(m);
    let display = tyr_core::display::ModelDisplay::from_model_json(m).display;
    let open: Vec<Rule> = (rules(m).into_iter())
        .filter(|r| r.from.is_empty() || r.to.is_empty())
        .collect();
    (m["items"].as_array().into_iter().flatten())
        .map(|t| {
            let name = t["name"].as_str().unwrap_or("?").to_string();
            let mut place = match list(&t["files"]) {
                f if f.is_empty() => "any file".to_string(),
                f => f.join(", "),
            };
            let paths = list(&t["paths"]);
            if !paths.is_empty() {
                place.push_str(&format!(" · {}", paths.join(", ")));
            }
            let (mut links_to, mut linked_from) = (Vec::new(), Vec::new());
            for e in &s.edges {
                for l in &e.links {
                    if e.from == name {
                        reach(&mut links_to, &l.name, &e.to, l.outgoing);
                    }
                    if e.to == name {
                        reach(&mut linked_from, &l.name, &e.from, l.incoming);
                    }
                }
            }
            // A coverage rule open on the other side (any type) makes no edge.
            for r in &open {
                let any = |out: &mut Vec<Reach>, sev: Option<Severity>| {
                    if let Some(sev) = sev
                        && !out.iter().any(|x| x.link == r.name && x.types.is_empty())
                    {
                        out.push(Reach {
                            link: r.name.clone(),
                            types: Vec::new(),
                            need: Some(word(sev)),
                        });
                    }
                };
                if r.to.is_empty() && side_names(&r.from, &name) {
                    any(&mut links_to, r.outgoing.0);
                }
                if r.from.is_empty() && side_names(&r.to, &name) {
                    any(&mut linked_from, r.incoming.0);
                }
            }
            let key = (t["fields"].as_array().into_iter().flatten())
                .find(|f| f["name"] == "key")
                .and_then(|f| {
                    f["regex"]
                        .as_str()
                        .map(str::to_string)
                        .or_else(|| f["derive"].as_str().map(|d| format!("= {d}")))
                        .or_else(|| f["type"].as_str().map(str::to_string))
                });
            let words = |k: &str| list(&t[k]);
            let mut wording = Vec::new();
            if !words("required_words").is_empty() {
                wording.push(format!("one of {}", words("required_words").join(", ")));
            }
            if !words("forbidden_words").is_empty() {
                wording.push(format!("not {}", words("forbidden_words").join(", ")));
            }
            if !words("required_paragraphs").is_empty() {
                wording.push(format!(
                    "paragraphs {}",
                    words("required_paragraphs").join(", ")
                ));
            }
            if t["one_requirement"] == true {
                wording.push("one requirement".into());
            }
            TypeCard {
                place,
                key,
                links_to,
                linked_from,
                template: t["template"].as_str().map(str::to_string),
                wording: (!wording.is_empty()).then(|| wording.join("; ")),
                autolinks: t.get("autolinks").map(autolink_names),
                selection: t["selection"] == true,
                test_function: t["test_function"] == true,
                taken: list(&t["taken_from"]).join(", "),
                fields: field_rows(&t["fields"], &display),
                name,
            }
        })
        .collect()
}

/// A link rule as the Link types table shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkTypeRow {
    pub name: String,
    /// The first rule of its name; a later one reads "″ same".
    pub first: bool,
    /// Which of the rules of its name written in this file it is, from 0.
    pub nth: usize,
    pub up: bool,
    /// Empty: any type.
    pub from: Vec<String>,
    pub to: Vec<String>,
    /// `outgoing required`, `incoming wanted`, …, with the rule in words.
    pub coverage: Vec<(String, &'static str, String)>,
    pub review: bool,
    /// Its targets are left out of the selections on purpose (`outside_selection`).
    pub outside: bool,
    /// The external projects the rule is taken from (ADR 0048); empty: written here.
    pub taken: String,
}

/// The model's link rules, in its order.
pub fn link_rows(m: &Value) -> Vec<LinkTypeRow> {
    let mut seen: Vec<String> = Vec::new();
    let mut written: Vec<String> = Vec::new();
    rules(m)
        .into_iter()
        .zip(m["links"].as_array().into_iter().flatten())
        .map(|(r, l)| {
            let first = !seen.contains(&r.name);
            if first {
                seen.push(r.name.clone());
            }
            let mut coverage = Vec::new();
            for (outgoing, (sev, also)) in [(false, &r.incoming), (true, &r.outgoing)] {
                let Some(sev) = *sev else { continue };
                let links = or_list(
                    &std::iter::once(r.name.clone())
                        .chain(also.iter().cloned())
                        .collect::<Vec<_>>(),
                );
                let (whose, other) = if outgoing {
                    (&r.from, &r.to)
                } else {
                    (&r.to, &r.from)
                };
                let names = |ts: &[String]| {
                    if ts.is_empty() {
                        "item".to_string()
                    } else {
                        or_list(ts)
                    }
                };
                coverage.push((
                    format!(
                        "{} {}",
                        if outgoing { "outgoing" } else { "incoming" },
                        word(sev)
                    ),
                    if sev == Severity::Error {
                        "req"
                    } else {
                        "warn"
                    },
                    format!(
                        "every {} needs a {links} link {} {}",
                        names(whose),
                        if outgoing { "to" } else { "from" },
                        if other.is_empty() {
                            "any item".to_string()
                        } else {
                            or_list(other)
                        }
                    ),
                ));
            }
            let taken = list(&l["taken_from"]).join(", ");
            let nth = written.iter().filter(|w| **w == r.name).count();
            if taken.is_empty() {
                written.push(r.name.clone());
            }
            LinkTypeRow {
                first,
                nth,
                up: r.up,
                coverage,
                review: r.review,
                outside: l["outside_selection"] == true,
                taken,
                name: r.name,
                from: r.from,
                to: r.to,
            }
        })
        .collect()
}

/// An external project: id, path, whether it is read-only from here, and from `info`:
/// whether it is available, its items and the links written here into it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalRow {
    pub id: String,
    pub path: String,
    /// Where to get it, as the model says; empty when it does not.
    pub url: String,
    /// The version of it the model names; empty when it names none.
    pub version: String,
    pub readonly: bool,
    pub available: bool,
    pub items: Option<u64>,
    pub links: Option<u64>,
    /// What the model takes from it, in words as `tyr model` says them (ADR 0048).
    pub takes: String,
    /// What of the link types taken does not hold here, a line each.
    pub left_out: Vec<String>,
}

/// What `externals[].takes` lists, in words: `field types verdict; event types testrun`.
fn takes_words(e: &Value) -> String {
    [
        ("field_types", "field types"),
        ("items", "item types"),
        ("links", "link types"),
        ("event_sources", "event sources"),
        ("events", "event types"),
    ]
    .iter()
    .filter_map(|(key, words)| {
        let names: Vec<&str> = (e["takes"][key].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        (!names.is_empty()).then(|| format!("{words} {}", names.join(", ")))
    })
    .collect::<Vec<_>>()
    .join("; ")
}

pub fn external_rows(m: &Value, info: Option<&Value>) -> Vec<ExternalRow> {
    (m["externals"].as_array().into_iter().flatten())
        .map(|e| {
            let id = e["id"].as_str().unwrap_or("?").to_string();
            let i = info
                .and_then(|i| i["externals"].as_array())
                .and_then(|a| a.iter().find(|x| x["id"] == id.as_str()));
            ExternalRow {
                path: e["path"].as_str().unwrap_or("").to_string(),
                url: e["url"].as_str().unwrap_or("").to_string(),
                version: e["version"].as_str().unwrap_or("").to_string(),
                readonly: e["readonly"] == true,
                available: i.is_none_or(|i| i["available"] != false),
                items: i.and_then(|i| i["items"].as_u64()),
                links: i.and_then(|i| i["links"].as_u64()),
                takes: takes_words(e),
                left_out: list(&e["left_out"]),
                id,
            }
        })
        .collect()
}

/// The model's layouts: name, default paths, and per item type where its fields go
/// (`left: key; right: status`).
pub fn layout_rows(m: &Value) -> Vec<(String, String, Vec<String>)> {
    (m["layouts"].as_array().into_iter().flatten())
        .map(|l| {
            let items = (l["items"].as_object().into_iter().flatten())
                .map(|(ty, r)| {
                    let places: Vec<String> = ["left", "right", "before", "after"]
                        .into_iter()
                        .filter_map(|p| {
                            let v = list(&r[p]);
                            (!v.is_empty()).then(|| format!("{p}: {}", v.join(", ")))
                        })
                        .collect();
                    format!("{ty}: {}", places.join("; "))
                })
                .collect();
            (
                l["name"].as_str().unwrap_or("?").to_string(),
                list(&l["paths"]).join(", "),
                items,
            )
        })
        .collect()
}

/// The model's autolinks as the Model perspective lists them: name, match, address and
/// the text shown (ADR 0031).
pub fn autolink_rows(m: &Value) -> Vec<[String; 4]> {
    (m["autolinks"].as_array().into_iter().flatten())
        .map(|a| {
            let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
            let text = a["text"].as_str().unwrap_or("the match").to_string();
            [s("name"), s("match"), s("url"), text]
        })
        .collect()
}

/// The query for the items of type `t`.
pub fn type_query(t: &str) -> String {
    format!(
        "type == \"{}\"",
        t.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn brake() -> Value {
        json!({
            "items": [{"name": "sys_req", "fields": [{"name": "status", "suspect": false}]},
                {"name": "sw_req"}, {"name": "test"}, {"name": "note"}],
            "links": [
                {"name": "satisfies", "from": ["sys_req"], "to": ["tyr/c:customer_req"], "direction": "up", "require_incoming": true, "review": true},
                {"name": "refines", "from": ["sw_req"], "to": ["sys_req"], "direction": "up", "require_outgoing": "warn", "review": true},
                {"name": "verifies", "from": ["test"], "to": ["sw_req", "sys_req"], "direction": "up",
                    "require_incoming": {"any_of": ["verifies", "checks"], "severity": "error"}},
                {"name": "relates", "direction": "down"}
            ],
            "autolinks": [{"name": "tracker"}]
        })
    }

    /// <tyr-item id="012c4e3c-a496-40ed-abc7-62a906ea436e" type="unittest">
    /// The Summary's matrix comes from the model's JSON in trace order: rows are the types
    /// that write links and columns those they link to, the most upstream first; a cell
    /// names its links with required or wanted, reviewed and a tooltip in words; rules
    /// without types on a side are named apart, and so are the types no rule names.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn matrix_in_trace_order() {
        let m = brake();
        let s = schema(&m);
        assert_eq!(s.sources(), ["sys_req", "sw_req", "test"]);
        assert_eq!(s.targets(), ["tyr/c:customer_req", "sys_req", "sw_req"]);
        assert_eq!(s.untraced(), ["note"]);
        assert_eq!(
            cell(&rules(&m), &s, "sys_req", "tyr/c:customer_req"),
            [CellLink {
                name: "satisfies".into(),
                need: Some("required"),
                review: true,
                tip: "sys_req satisfies tyr/c:customer_req; every tyr/c:customer_req needs one (required); reviewed: a change to the target makes the link suspect".into(),
            }]
        );
        let refines = &cell(&rules(&m), &s, "sw_req", "sys_req")[0];
        assert_eq!((refines.need, refines.review), (Some("wanted"), true));
        assert!(cell(&rules(&m), &s, "sw_req", "test").is_empty());
        assert_eq!(
            open_rules(&m),
            [("relates".to_string(), vec![], vec![], true)]
        );
        assert_eq!(
            contents(&m)
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            [
                "trace",
                "coverage",
                "types",
                "type-sys_req",
                "type-sw_req",
                "type-test",
                "type-note",
                "links",
                "autolinks"
            ]
        );
        assert_eq!(
            reviewed(&m),
            (
                vec!["satisfies".to_string(), "refines".into()],
                vec!["sys_req.status".to_string()]
            )
        );
        assert_eq!(or_list(&["a".into(), "b".into(), "c".into()]), "a, b or c");
    }

    /// <tyr-item id="92de7b2f-056f-4295-8fb6-fc12ad32fe1a" type="unittest">
    /// The Model perspective shows each item type as a card: where its items are written,
    /// its key pattern, the links it writes and receives (merged by name, with required
    /// or wanted; a coverage rule open on the other side with any type), template, wording rules and `test_function`, and its fields with their values (enum
    /// values, a pattern, a derive template, a number's range) and marks in tyr-core's
    /// order and words, then derived and the values that mean done; each link rule with its direction, types (any type when it names none),
    /// coverage in words and review, a repeated name marked as such; the external
    /// projects with what `info` counts and what the model takes from them; and the
    /// layouts.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
    /// <tyr-link type="verifies" target="217008b4-5411-4dc7-8bd6-ad4f50e3b618"></tyr-link>
    /// </tyr-item>
    #[test]
    fn model_rows() {
        let mut m = brake();
        m["items"][1] = json!({"name": "sw_req", "files": ["markdown"], "paths": ["reqs/sw/**"],
        "template": "templates/sw.md.j2", "required_words": ["shall"], "one_requirement": true,
        "test_function": true, "fields": [
            {"name": "key", "type": "pattern", "regex": "SW-\\d+", "required": true, "unique": true, "show": true},
            {"name": "status", "type": "enum", "values": ["draft", "done"], "suspect": false,
             "done": ["done"], "not_counted": "it holds several values"},
            {"name": "latency_ms", "type": "float", "min": 0.0},
            {"name": "budget_ms", "type": "float", "derive": "{latency_ms * 2.0}"},
            {"name": "tags", "type": "string", "multiple": true}
        ]});
        m["externals"] = json!([{"id": "tyr/c", "path": "../c", "readonly": true}, {"id": "gone"}]);
        m["layouts"] = json!([{"name": "sw", "paths": ["reqs/sw/**"],
            "items": {"sw_req": {"left": ["key"], "right": ["status"], "before": [], "after": ["latency_ms"]}}}]);
        let cards = type_cards(&m);
        let sw = &cards[1];
        assert_eq!(sw.place, "markdown · reqs/sw/**");
        assert_eq!(sw.key.as_deref(), Some("SW-\\d+"));
        assert_eq!(
            sw.links_to,
            [Reach {
                link: "refines".into(),
                types: vec!["sys_req".into()],
                need: Some("wanted")
            }]
        );
        assert_eq!(
            sw.linked_from,
            [Reach {
                link: "verifies".into(),
                types: vec!["test".into()],
                need: Some("required")
            }]
        );
        assert_eq!(sw.template.as_deref(), Some("templates/sw.md.j2"));
        assert_eq!(sw.wording.as_deref(), Some("one of shall; one requirement"));
        assert!(sw.test_function && !cards[0].test_function);
        fn words(f: &FieldRow) -> Vec<&str> {
            f.marks.iter().map(|m| m.word.as_str()).collect()
        }
        assert_eq!(sw.fields[0].value, FieldValue::Pattern("SW-\\d+".into()));
        assert_eq!(words(&sw.fields[0]), ["required", "unique", "shown"]);
        assert_eq!(
            sw.fields[1].value,
            FieldValue::Values(vec!["draft".into(), "done".into()])
        );
        assert_eq!(
            words(&sw.fields[1]),
            [
                "not in review fingerprints",
                "done done",
                "not counted: it holds several values"
            ]
        );
        assert_eq!(sw.fields[2].value, FieldValue::Kind("float 0..".into()));
        assert_eq!(
            sw.fields[3].value,
            FieldValue::Derived("{latency_ms * 2.0}".into())
        );
        assert_eq!(words(&sw.fields[3]), ["derived"]);
        assert_eq!(words(&sw.fields[4]), ["several"]);
        assert_eq!(sw.fields[4].marks[0].tip, "multiple: true");
        assert_eq!(cards[3].place, "any file");
        // A coverage rule open on the other side shows with any type.
        let mut open = m.clone();
        open["links"][3] = json!({"name": "relates", "to": ["note"], "require_incoming": "warn"});
        assert_eq!(
            type_cards(&open)[3].linked_from,
            [Reach {
                link: "relates".into(),
                types: vec![],
                need: Some("wanted")
            }]
        );
        assert!(cards[3].links_to.is_empty() && cards[3].fields.is_empty());

        let links = link_rows(&m);
        assert_eq!(
            links[2].coverage,
            [(
                "incoming required".to_string(),
                "req",
                "every sw_req or sys_req needs a verifies or checks link from test".to_string()
            )]
        );
        assert_eq!(links[1].coverage[0].0, "outgoing wanted");
        assert!(links[0].first && links[0].up && links[0].review);
        assert!(links[3].from.is_empty() && !links[3].up);
        m["links"][3]["name"] = json!("verifies");
        assert!(!link_rows(&m)[3].first);

        let info = json!({"externals": [{"id": "tyr/c", "available": true, "items": 3, "links": 2},
            {"id": "gone", "available": false, "links": 0}]});
        let ext = external_rows(&m, Some(&info));
        assert_eq!(
            (ext[0].readonly, ext[0].items, ext[0].links),
            (true, Some(3), Some(2))
        );
        assert!(!ext[1].available && ext[1].items.is_none());
        assert!(external_rows(&m, None)[1].available);
        m["externals"][0]["takes"] =
            json!({"field_types": ["verdict", "feature"], "events": ["testrun"]});
        assert_eq!(
            external_rows(&m, None)[0].takes,
            "field types verdict, feature; event types testrun"
        );
        m["externals"][0]["takes"] = json!({"items": ["test"], "links": ["verifies"]});
        m["externals"][0]["left_out"] = json!(["left out of verifies: a → b (it is not taken)"]);
        let e = &external_rows(&m, None)[0];
        assert_eq!(e.takes, "item types test; link types verifies");
        assert_eq!(
            e.left_out,
            ["left out of verifies: a → b (it is not taken)"]
        );
        assert_eq!(
            layout_rows(&m),
            [(
                "sw".to_string(),
                "reqs/sw/**".to_string(),
                vec!["sw_req: left: key; right: status; after: latency_ms".to_string()]
            )]
        );
        assert_eq!(type_query("sw_req"), r#"type == "sw_req""#);
    }

    /// <tyr-item id="3814a5c7-0a12-4020-9118-dbbd006472c2" type="unittest">
    /// The Model perspective lists the autolinks (name, match, address, the text shown) and
    /// marks the item types and fields that name their own, `none` for an empty list.
    /// <tyr-link type="verifies" target="b5711e78-3faa-474d-b910-83d2c96cb53d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn autolinks_listed() {
        let m = json!({
            "autolinks": [{"name": "tracker", "match": "BUG-(\\d+)", "url": "https://issues.example.com/$1"},
                {"name": "wiki", "match": "W-(\\d+)", "url": "https://wiki.example.com/$1", "text": "wiki $1"}],
            "items": [{"name": "a", "files": ["markdown"], "autolinks": ["wiki"], "fields": [
                {"name": "why", "type": "markdown", "autolinks": ["wiki", "tracker"]},
                {"name": "notes", "type": "text", "autolinks": []}]}],
            "links": []
        });
        assert_eq!(
            autolink_rows(&m),
            [
                [
                    "tracker",
                    "BUG-(\\d+)",
                    "https://issues.example.com/$1",
                    "the match"
                ]
                .map(String::from),
                ["wiki", "W-(\\d+)", "https://wiki.example.com/$1", "wiki $1"].map(String::from),
            ]
        );
        let cards = type_cards(&m);
        assert_eq!(cards[0].autolinks.as_deref(), Some("autolinks: wiki"));
        let marks: Vec<&str> = (cards[0].fields.iter())
            .map(|f| f.marks[0].word.as_str())
            .collect();
        assert_eq!(marks, ["autolinks: wiki, tracker", "autolinks: none"]);
    }

    /// <tyr-item id="c1d7e0a2-5f3b-4e8a-9b61-7a2c4d9e0f13" type="unittest">
    /// A matrix cell's tooltip names the other links that also meet its coverage rule
    /// (`any_of`).
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cell_names_alternatives() {
        let m = brake();
        let s = schema(&m);
        assert_eq!(
            cell(&rules(&m), &s, "test", "sw_req")[0].tip,
            "test verifies sw_req; every sw_req needs one or a checks link (required)"
        );
    }

    /// <tyr-item id="4927df1b-b65a-4182-a1e5-e6965d59cb7c" type="unittest">
    /// A coverage rule of `info`'s result reads as tyr-core's sentence, required or
    /// wanted, with the query for what it misses: alternatives (`any_of`), outgoing
    /// rules and rules over any type alike.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_rows_read_as_sentences() {
        let row = json!({"link": "verifies", "any_of": ["checks"], "direction": "incoming",
            "item_types": ["sw_req", "sys_req"], "other_types": ["test"], "covered": 1, "total": 3});
        let o = obligation(&row);
        assert_eq!(
            o.sentence(),
            "Every sw_req and every sys_req needs a verifies or checks link from test"
        );
        assert_eq!(o.severity_word(), "required");
        assert_eq!(
            o.uncovered_query().unwrap(),
            r#"(type == "sw_req" || type == "sys_req") && !linked_from("verifies") && !linked_from("checks")"#
        );
        let out = obligation(
            &json!({"link": "relates", "direction": "outgoing", "severity": "warning",
            "item_types": ["any"], "other_types": []}),
        );
        assert_eq!(
            out.sentence(),
            "Every item needs a relates link to any item"
        );
        assert_eq!(out.severity_word(), "wanted");
        assert_eq!(out.uncovered_query().unwrap(), r#"!links_to("relates")"#);
    }

    /// <tyr-item id="0c44be0f-04c6-492b-a3ba-6a8693a8b628" type="unittest">
    /// The matrix keeps its row headers in view as it scrolls sideways, the contents row
    /// stays at the pane's top only from 760 px, and in a pane under 760 px a coverage
    /// rule's counts go below its sentence and a card's fields stack, without their
    /// column heads.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn summary_styles() {
        let css = include_str!("../../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.trim_start().starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".mt-matrix th[scope=row]").contains("position: sticky; left: 0;"));
        // The matrix's corner cell shares no class with the notices' corner of the page,
        // whose width it would take.
        let summary = include_str!("summary.rs");
        assert!(summary.contains("class=\"mt-corner\"") && !summary.contains("class=\"corner\""));
        assert!(rule(".mt-matrix .mt-corner").contains("position: sticky; left: 0;"));
        assert!(rule(".mt-scroll").contains("overflow-x: auto"));
        assert!(rule(".mt-toc").contains("position: sticky; top: 0;"));
        let narrow = &css[css
            .find(".mt-toc { position: static; }")
            .expect("narrow contents")..];
        let pane = &narrow[narrow
            .find("@container (max-width: 759.98px)")
            .expect("narrow pane")..];
        assert!(pane[..120].contains(".mt-oblig li { grid-template-columns: minmax(0, 1fr); }"));
        let pane = &pane[..pane.find("\n}").expect("end of the narrow pane")];
        assert!(pane.contains(".mt-fields thead { display: none; }"));
        assert!(pane.contains(".mt-fields tr { display: grid;"));
    }

    /// <tyr-item id="5cd92ead-17ab-44a8-95d1-660d1018b7b9" type="unittest">
    /// The Summary's rows carry a rule's exceptions, count them in its sentence, and list
    /// those of a requirement that is `off` apart, which the matrix does not call required.
    /// <tyr-link type="verifies" target="7db55cd7-720e-4f7a-b2b4-9b006a0bde18"></tyr-link>
    /// </tyr-item>
    #[test]
    fn exceptions_of_a_rule() {
        let except = json!([{"items": "by == \"review\"", "reason": "Reviewed."}]);
        let o = obligation(&json!({"link": "verifies", "direction": "incoming",
            "item_types": ["req"], "other_types": ["test"], "covered": 1, "total": 2,
            "not_needed": [{"items": "by == \"review\"", "reason": "Reviewed.", "count": 3}]}));
        assert_eq!(
            o.sentence(),
            "Every req needs a verifies link from test, with 1 exception"
        );
        let model = |severity: &str| {
            json!({"items": [{"name": "req"}, {"name": "test"}], "links": [
                {"name": "verifies", "from": ["test"], "to": ["req"], "direction": "up",
                    "require_incoming": {"except": except, "severity": severity}}]})
        };
        assert!(exceptions_only(&model("warn")).is_empty());
        let m = model("off");
        let off = exceptions_only(&m);
        assert_eq!(off[0].0, "req: verifies link from test");
        assert_eq!(off[0].1, exceptions(&except));
        // The matrix does not call it required.
        assert_eq!(cell(&rules(&m), &schema(&m), "test", "req")[0].need, None);
    }
}
