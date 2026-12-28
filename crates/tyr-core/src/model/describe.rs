//! The model as text (`tyr model`) and as JSON (`tyr model --format json`, the `model`
//! operation).

use serde_json::{Value, json};

use super::done::{done_marks, not_counted};
use super::shared::Kind;
use super::*;

impl Model {
    /// Human-readable summary of the model.
    pub fn describe(&self) -> String {
        let m = self;
        let mut s = String::new();
        s.push_str(&format!("model: {}\n", m.model_path.display()));
        if let Some(id) = &m.id {
            s.push_str(&format!("id: {id}\n"));
        }
        if m.link_text {
            s.push_str("link text: each link carries its target's key\n");
        }
        match m.plain_keys {
            Some(super::PlainKeys::Warn) => {
                s.push_str("plain keys: check warns about keys written as plain text\n")
            }
            Some(super::PlainKeys::Fix) => s.push_str(
                "plain keys: check warns about keys written as plain text, check --fix makes them references\n",
            ),
            None => {}
        }
        if m.display != crate::display::Display::default() {
            s.push_str(&format!("display: {}\n", display_line(&m.display)));
        }
        if !m.autolinks.is_empty() {
            s.push_str("autolinks:\n");
            for a in m.autolinks.specs() {
                s.push_str(&format!("  {}  {} → {}", a.name, a.pattern, a.url));
                if let Some(t) = &a.text {
                    s.push_str(&format!("  (text {t})"));
                }
                s.push('\n');
            }
        }
        if !m.externals.is_empty() {
            s.push_str("externals:\n");
            for e in &m.externals {
                s.push_str(&format!("  {}", e.id));
                if let Some(p) = &e.path {
                    s.push_str(&format!("  at {p}"));
                }
                if let Some(u) = &e.url {
                    s.push_str(&format!("  from {u}"));
                }
                if let Some(v) = &e.version {
                    s.push_str(&format!("  at version {v}"));
                }
                if e.readonly {
                    s.push_str("  read-only from here");
                }
                let takes = m.takes_words(&e.id);
                if !takes.is_empty() {
                    s.push_str(&format!("  takes {takes}"));
                }
                s.push('\n');
            }
        }
        s.push_str("files:\n");
        for f in m.scanned_file_types() {
            let mut tags = if f.is_markdown() {
                format!(", tags {}", f.tags.name())
            } else {
                String::new()
            };
            if let Some(c) = &f.comment {
                tags.push_str(&format!(", comment {}", c.name()));
            }
            if let Some(t) = &f.title {
                tags.push_str(&format!(", title from {}", t.describe()));
            }
            if let Some(w) = f.line_width {
                tags.push_str(&format!(", line width {w}"));
            }
            match f.write_results {
                Some(false) => tags.push_str(", results not written"),
                Some(true) => tags.push_str(", results written"),
                None => {}
            }
            if f.is_markdown() && f.anchors != crate::model::AnchorStyle::default() {
                tags.push_str(&format!(", {} anchors", f.anchors.name()));
            }
            s.push_str(&format!(
                "  {} ({}{tags}): {}\n",
                f.name,
                f.format.name(),
                f.extensions.join(" ")
            ));
        }
        s.push_str("items:\n");
        for i in &m.items {
            s.push_str(&format!("  {}", i.name));
            if !i.files.is_empty() {
                s.push_str(&format!("  in {}", i.files.join(", ")));
            }
            if !i.paths.is_empty() {
                s.push_str(&format!("  under {}", i.paths.join(", ")));
            }
            if let Some(t) = &i.template {
                s.push_str(&format!("  template {}", m.rel_path(t)));
            }
            if let Some(t) = &i.title {
                s.push_str(&format!("  title from {}", t.describe()));
            }
            if let Some(l) = &i.autolinks {
                s.push_str(&format!("  autolinks: {}", m.autolink_names(l)));
            }
            if i.selection {
                s.push_str("  selection (the items its lists and tables name)");
            }
            if let Some(t) = m.taken_words(Kind::Item, &i.name) {
                s.push_str(&format!("  {t}"));
            }
            s.push('\n');
            describe_fields(&mut s, &i.fields, m, true);
            if let Some(w) = wording(i) {
                s.push_str(&format!("    wording (--strict): {w}\n"));
            }
        }
        let d = &m.documents;
        if !d.fields.is_empty() {
            s.push_str(&format!(
                "documents ({DOC_TYPE}; built in: {}):\n",
                DOC_FIELDS.join(", ")
            ));
            if !d.paths.is_empty() {
                s.push_str(&format!("  required fields under {}\n", d.paths.join(", ")));
            }
            describe_fields(&mut s, &d.fields, m, false);
        }
        s.push_str("links:\n");
        for l in &m.links {
            let side = |v: &Vec<String>| {
                if v.is_empty() {
                    "any".to_string()
                } else {
                    v.join("|")
                }
            };
            let mut flags = vec![if l.direction == Direction::Up {
                "target upstream"
            } else {
                "target downstream"
            }];
            use crate::diagnostic::Severity::{Error, Warning};
            let mut owned: Vec<String> = Vec::new();
            for (dir, req, others, except) in [
                (
                    "incoming",
                    l.require_incoming,
                    &l.incoming_any_of,
                    &l.incoming_except,
                ),
                (
                    "outgoing",
                    l.require_outgoing,
                    &l.outgoing_any_of,
                    &l.outgoing_except,
                ),
            ] {
                let what = match req {
                    Some(Error) => "required",
                    Some(Warning) => "wanted (warn)",
                    None if except.is_empty() => continue,
                    None => "not required (off)",
                };
                let also = if others.is_empty() {
                    String::new()
                } else {
                    format!(" (or {})", others.join(" or "))
                };
                owned.push(format!("{dir}{also} {what}"));
            }
            flags.extend(owned.iter().map(String::as_str));
            if l.review {
                flags.push("reviewed");
            }
            let taken = (l
                .taken
                .then(|| m.taken_words(Kind::Link, &l.name))
                .flatten())
            .map_or(String::new(), |t| format!("  {t}"));
            s.push_str(&format!(
                "  {}: {} → {} ({}){taken}\n",
                l.name,
                side(&l.from),
                side(&l.to),
                flags.join(", ")
            ));
        }
        for t in &m.taken {
            for l in &t.left_out {
                s.push_str(&format!(
                    "  left out of {}, taken from {}: {l}\n",
                    t.name,
                    t.through().join(", ")
                ));
            }
        }
        if !m.event_sources.is_empty() {
            s.push_str("event sources:\n");
            for e in &m.event_sources {
                s.push_str(&format!("  {}", e.name));
                if let Some(d) = &e.default_event {
                    s.push_str(&format!("  default event {d}"));
                }
                if let Some(c) = &e.commit {
                    s.push_str(&format!("  commit in {c}"));
                }
                if let Some(t) = m.taken_words(Kind::EventSource, &e.name) {
                    s.push_str(&format!("  {t}"));
                }
                s.push('\n');
                describe_fields(&mut s, &e.fields, m, false);
                if !e.expect_each.is_empty() {
                    s.push_str(&format!(
                        "    a result is expected in each {} ({} runs), but for what an out_of_scope rule excuses\n",
                        e.expect_each.join(", "),
                        e.expected_runs().len()
                    ));
                }
            }
        }
        if !m.events.is_empty() {
            s.push_str("events:\n");
            for e in &m.events {
                s.push_str(&format!(
                    "  {} ({}): targets {}",
                    e.name,
                    e.label,
                    e.targets.join(", ")
                ));
                if !e.sources.is_empty() {
                    s.push_str(&format!("  from {}", e.sources.join(", ")));
                }
                if let Some(t) = m.taken_words(Kind::Event, &e.name) {
                    s.push_str(&format!("  {t}"));
                }
                s.push('\n');
                describe_fields(&mut s, &e.fields, m, false);
                if let Some(o) = &e.outcome {
                    s.push_str(&format!(
                        "    outcome by {}: pass {}; fail {}",
                        o.field,
                        o.pass.join(", "),
                        if o.fail.is_empty() {
                            "none".to_string()
                        } else {
                            o.fail.join(", ")
                        }
                    ));
                    if !o.through.is_empty() {
                        s.push_str(&format!("; through {}", o.through.join(", ")));
                    }
                    s.push('\n');
                }
                if !e.out_of_scope.is_empty() {
                    s.push_str(
                        "    out of scope in a run when a rule holds for every source; a rule matching tests also excuses the items only they verify:\n",
                    );
                }
                for (k, r) in e.out_of_scope.iter().enumerate() {
                    s.push_str(&format!(
                        "      ({}) {}: {}\n",
                        crate::api::events::letter(k),
                        crate::api::events::rule_words(&r.items, r.sources.as_deref()),
                        r.reason
                    ));
                }
            }
        }
        let rules = m.obligations();
        if !rules.is_empty() {
            s.push_str("coverage rules:\n");
            for o in &rules {
                s.push_str(&format!("  {} ({})\n", o.sentence(), o.severity_word()));
                s.push_str(&exceptions_text(&o.exceptions));
            }
        }
        // `severity: off`: no coverage rule, but `tyr events` reads the exceptions.
        let off = m.exceptions_only();
        if !off.is_empty() {
            s.push_str("exceptions of links not required (off), which `tyr events` reads:\n");
            for o in &off {
                s.push_str(&format!("  {}\n", o.not_required()));
                s.push_str(&exceptions_text(&o.exceptions));
            }
        }
        if !m.layouts.is_empty() {
            s.push_str("layouts (document view):\n");
            for l in &m.layouts {
                s.push_str(&format!("  {}", l.name));
                if !l.paths.is_empty() {
                    s.push_str(&format!("  default under {}", l.paths.join(", ")));
                }
                s.push('\n');
                for (ty, r) in &l.items {
                    let places: Vec<String> = [
                        ("left", &r.left),
                        ("right", &r.right),
                        ("before", &r.before),
                        ("after", &r.after),
                    ]
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(p, v)| format!("{p}: {}", v.join(", ")))
                    .collect();
                    s.push_str(&format!("    {ty}: {}\n", places.join("; ")));
                }
            }
        }
        s.push_str(&format!(
            "Version control: {}\n",
            m.vcs.map_or("none", |v| v.name())
        ));
        s
    }

    /// The model as JSON, without what goes without saying: keys at their default (`required:
    /// false`, `review: false`, an empty `paths`) are left out, and built-in file types that
    /// no item type uses are named in `other_files` only. An answer sized to the question.
    pub fn to_json(&self) -> Value {
        let mut v = self.full_json();
        let used = |name: &str| {
            self.items
                .iter()
                .any(|i| i.files.is_empty() || i.files.iter().any(|f| f == name))
        };
        if let Some(files) = v["files"].as_array_mut() {
            let mut other = Vec::new();
            files.retain(|f| {
                let name = f["name"].as_str().unwrap_or_default();
                let keep = used(name);
                if !keep {
                    other.push(json!(name));
                }
                keep
            });
            v["other_files"] = Value::Array(other);
        }
        let drop = |o: &mut serde_json::Map<String, Value>, defaults: &[(&str, Value)]| {
            for (k, d) in defaults {
                if o.get(*k) == Some(d) {
                    o.remove(*k);
                }
            }
        };
        for i in v["items"].as_array_mut().into_iter().flatten() {
            let o = i.as_object_mut().unwrap();
            drop(
                o,
                &[
                    ("title", Value::Null),
                    ("template", Value::Null),
                    ("paths", json!([])),
                    ("required_words", json!([])),
                    ("forbidden_words", json!([])),
                    ("required_paragraphs", json!([])),
                    ("one_requirement", json!(false)),
                    ("selection", json!(false)),
                ],
            );
            for f in o
                .get_mut("fields")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                drop(
                    f.as_object_mut().unwrap(),
                    &[
                        ("required", json!(false)),
                        ("unique", json!(false)),
                        ("show", json!(false)),
                        ("suspect", json!(true)),
                        ("multiple", json!(false)),
                    ],
                );
            }
        }
        // Documents only when the model gives them fields; their fields as items' are.
        if self.documents.fields.is_empty() {
            if let Some(o) = v.as_object_mut() {
                o.remove("documents");
            }
        } else {
            for f in v["documents"]["fields"]
                .as_array_mut()
                .into_iter()
                .flatten()
            {
                drop(
                    f.as_object_mut().unwrap(),
                    &[
                        ("required", json!(false)),
                        ("unique", json!(false)),
                        ("show", json!(false)),
                        ("suspect", json!(true)),
                        ("multiple", json!(false)),
                    ],
                );
            }
            if let Some(o) = v["documents"].as_object_mut() {
                drop(o, &[("paths", json!([]))]);
            }
        }
        for l in v["links"].as_array_mut().into_iter().flatten() {
            drop(
                l.as_object_mut().unwrap(),
                &[
                    ("require_incoming", json!(false)),
                    ("require_outgoing", json!(false)),
                    ("review", json!(false)),
                ],
            );
        }
        for key in ["event_sources", "events"] {
            for e in v[key].as_array_mut().into_iter().flatten() {
                for f in e["fields"].as_array_mut().into_iter().flatten() {
                    drop(
                        f.as_object_mut().unwrap(),
                        &[
                            ("required", json!(false)),
                            ("unique", json!(false)),
                            ("show", json!(false)),
                            ("suspect", json!(true)),
                            ("multiple", json!(false)),
                        ],
                    );
                }
                if let Some(o) = e.as_object_mut() {
                    drop(
                        o,
                        &[
                            ("default_event", Value::Null),
                            ("commit", Value::Null),
                            ("expect_each", json!([])),
                            ("sources", json!([])),
                            ("outcome", Value::Null),
                            ("out_of_scope", json!([])),
                        ],
                    );
                }
            }
        }
        let rules = self.obligations();
        if !rules.is_empty() {
            v["coverage_rules"] = rules.iter().map(obligation_json).collect();
        }
        if self.display == crate::display::Display::default()
            && let Some(o) = v.as_object_mut()
        {
            o.remove("display");
        } else if let Some(o) = v["display"].as_object_mut() {
            drop(o, &[("words", json!([]))]);
        }
        if let Some(o) = v.as_object_mut() {
            drop(
                o,
                &[
                    ("externals", json!([])),
                    ("other_files", json!([])),
                    ("autolinks", json!([])),
                    ("event_sources", json!([])),
                    ("events", json!([])),
                ],
            );
        }
        v
    }

    fn full_json(&self) -> Value {
        json!({
            "id": self.id,
            "externals": self.externals.iter().map(|e| {
                let mut x = json!({"id": e.id, "path": e.path, "readonly": e.readonly});
                if let Some(u) = &e.url {
                    x["url"] = json!(u);
                }
                if let Some(v) = &e.version {
                    x["version"] = json!(v);
                }
                let takes = self.takes(&e.id);
                if !takes.is_empty() {
                    x["takes"] = takes
                        .into_iter()
                        .map(|(k, names)| (k.key().to_string(), json!(names)))
                        .collect::<serde_json::Map<String, Value>>()
                        .into();
                }
                let left_out = self.left_out(&e.id);
                if !left_out.is_empty() {
                    x["left_out"] = json!(left_out);
                }
                x
            }).collect::<Vec<_>>(),
            "name": self.name,
            "root": self.root.to_string_lossy(),
            "vcs": self.vcs.map_or("none", |v| v.name()),
            "link_text": self.link_text,
            "plain_keys": self.plain_keys.map(|p| match p {
                super::PlainKeys::Warn => "warn",
                super::PlainKeys::Fix => "fix",
            }),
            "files": self.files.iter().map(|f| {
                let mut v = json!({
                    "name": f.name, "syntax": f.format.name(), "extensions": f.extensions,
                });
                if f.is_markdown() {
                    v["tags"] = json!(f.tags.name());
                    v["anchors"] = json!(f.anchors.name());
                }
                if let Some(c) = &f.comment {
                    v["comment"] = json!(c.name());
                }
                if let Some(t) = &f.title {
                    v["title"] = t.to_json();
                }
                if let Some(w) = f.line_width {
                    v["line_width"] = json!(w);
                }
                if let Some(w) = f.write_results {
                    v["write_results"] = json!(w);
                }
                v
            }).collect::<Vec<_>>(),
            "autolinks": self.autolinks.specs().collect::<Vec<_>>(),
            "display": {
                "names": self.display.names.name(),
                "values": self.display.values.name(),
                "words": self.display.words,
            },
            "items": self.items.iter().map(|i| {
                let mut v = json!({
                "name": i.name,
                "title": i.title.as_ref().map(TitleSource::to_json),
                "files": i.files,
                "paths": i.paths,
                "template": i.template.as_ref().map(|t| self.rel_path(t)),
                "fields": i.fields.iter().map(|f| field_json(f, self, true)).collect::<Vec<_>>(),
                "required_words": i.required_words,
                "forbidden_words": i.forbidden_words,
                "required_paragraphs": i.required_paragraphs,
                "one_requirement": i.one_requirement,
                "selection": i.selection,
                });
                if let Some(l) = &i.autolinks {
                    v["autolinks"] = json!(self.autolink_list(l));
                }
                taken_json(self, Kind::Item, &i.name, v)
            }).collect::<Vec<_>>(),
            "documents": {
                "type": DOC_TYPE,
                "builtin": DOC_FIELDS,
                "paths": self.documents.paths,
                "fields": self.documents.fields.iter().map(|f| field_json(f, self, false)).collect::<Vec<_>>(),
            },
            "layouts": self.layouts.iter().map(|l| json!({
                "name": l.name,
                "paths": l.paths,
                "items": l.items.iter().map(|(ty, r)| (ty.clone(), json!({
                    "left": r.left, "right": r.right, "before": r.before, "after": r.after,
                }))).collect::<serde_json::Map<String, Value>>(),
            })).collect::<Vec<_>>(),
            "event_sources": self.event_sources.iter().map(|e| taken_json(self, Kind::EventSource, &e.name, json!({
                "name": e.name,
                "default_event": e.default_event,
                "commit": e.commit,
                "expect_each": e.expect_each,
                "fields": e.fields.iter().map(|f| field_json(f, self, false)).collect::<Vec<_>>(),
            }))).collect::<Vec<_>>(),
            "events": self.events.iter().map(|e| taken_json(self, Kind::Event, &e.name, json!({
                "name": e.name,
                "label": e.label,
                "sources": e.sources,
                "targets": e.targets,
                "fields": e.fields.iter().map(|f| field_json(f, self, false)).collect::<Vec<_>>(),
                "outcome": e.outcome.as_ref().map(|o| json!({
                    "field": o.field, "pass": o.pass, "fail": o.fail, "through": o.through,
                })),
                "out_of_scope": e.out_of_scope.iter().map(|r| json!({
                    "items": r.items, "sources": r.sources, "reason": r.reason,
                })).collect::<Vec<_>>(),
            }))).collect::<Vec<_>>(),
            "links": self.links.iter().map(|l| {
                let v = json!({
                "name": l.name,
                "from": l.from,
                "to": l.to,
                "direction": if l.direction == Direction::Up { "up" } else { "down" },
                "require_incoming": requirement_json(&l.name, l.require_incoming, &l.incoming_any_of, &l.incoming_except),
                "require_outgoing": requirement_json(&l.name, l.require_outgoing, &l.outgoing_any_of, &l.outgoing_except),
                "review": l.review,
                });
                match l.taken {
                    true => taken_json(self, Kind::Link, &l.name, v),
                    false => v,
                }
            }).collect::<Vec<_>>(),
        })
    }
}

/// `v` with `taken_from`, the externals it comes through, when the model takes it (ADR 0048).
fn taken_json(m: &Model, kind: Kind, name: &str, mut v: Value) -> Value {
    if let Some(t) = m.taken(kind, name) {
        v["taken_from"] = json!(t.through());
    }
    v
}

/// An item type's wording rules, which `check --strict` applies, in one line; `None`
/// without any.
pub fn wording(i: &ItemType) -> Option<String> {
    if !has_wording(i) {
        return None;
    }
    let mut parts = Vec::new();
    if !i.required_words.is_empty() {
        parts.push(format!("one of {}", i.required_words.join(", ")));
    }
    if !i.forbidden_words.is_empty() {
        parts.push(format!("not {}", i.forbidden_words.join(", ")));
    }
    if !i.required_paragraphs.is_empty() {
        parts.push(format!("paragraphs {}", i.required_paragraphs.join(", ")));
    }
    if i.one_requirement {
        parts.push("one requirement".to_string());
    }
    Some(parts.join("; "))
}

/// Whether an item type has any wording rule.
pub fn has_wording(i: &ItemType) -> bool {
    !i.required_words.is_empty()
        || !i.forbidden_words.is_empty()
        || !i.required_paragraphs.is_empty()
        || i.one_requirement
}

/// A coverage rule as `tyr model --format json` gives it, with `tyr coverage`'s keys.
fn obligation_json(o: &super::trace::Obligation) -> Value {
    let mut v = json!({
        "sentence": o.sentence(),
        "link": o.links[0],
        "direction": if o.incoming { "incoming" } else { "outgoing" },
        "severity": o.severity,
        "item_types": if o.subjects.is_empty() { vec!["any".to_string()] } else { o.subjects.clone() },
        "other_types": o.others,
    });
    if o.links.len() > 1 {
        v["any_of"] = json!(o.links[1..]);
    }
    if !o.exceptions.is_empty() {
        v["except"] = except_json(&o.exceptions);
    }
    v
}

/// A mark on a field, in the order every front end shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldMark {
    Required,
    Unique,
    Shown,
    Multiple,
    /// `suspect: false`: a change to the field does not make a reviewed link suspect.
    NotSuspect,
    /// Of an item type taken from another project: a field this model adds.
    AddedHere,
    /// Of an item type taken from another project: the key, whose type this model gives.
    TypeHere,
}

impl FieldMark {
    /// The word `tyr model` prints: the model file's word.
    pub fn word(self) -> &'static str {
        match self {
            FieldMark::Required => "required",
            FieldMark::Unique => "unique",
            FieldMark::Shown => "shown",
            FieldMark::Multiple => "multiple",
            FieldMark::NotSuspect => "not in review fingerprints",
            FieldMark::AddedHere => "added here",
            FieldMark::TypeHere => "type set here",
        }
    }

    /// The word the terminal and web UIs show: "several" for `multiple: true`.
    pub fn ui_word(self) -> &'static str {
        match self {
            FieldMark::Multiple => "several",
            m => m.word(),
        }
    }
}

/// The marks of a field, in order (its autolinks apart).
pub fn field_marks(f: &FieldDef) -> Vec<FieldMark> {
    [
        (f.required, FieldMark::Required),
        (f.unique, FieldMark::Unique),
        (f.show, FieldMark::Shown),
        (f.multiple, FieldMark::Multiple),
        (!f.suspect, FieldMark::NotSuspect),
        (f.here == Some(Here::Added), FieldMark::AddedHere),
        (f.here == Some(Here::Type), FieldMark::TypeHere),
    ]
    .into_iter()
    .filter_map(|(on, m)| on.then_some(m))
    .collect()
}

/// One line per field: its name, type and flags.
fn describe_fields(s: &mut String, fields: &[FieldDef], m: &Model, of_items: bool) {
    for f in fields {
        let links = f
            .autolinks
            .as_ref()
            .map(|l| format!("autolinks: {}", m.autolink_names(l)));
        let mut flags: Vec<&str> = field_marks(f).into_iter().map(FieldMark::word).collect();
        if let Some(l) = &links {
            flags.push(l);
        }
        let shown = shown_flags(f, of_items);
        flags.extend(shown.iter().map(String::as_str));
        let kind = match &f.derive {
            Some(d) if d.typed => format!("{}, derived: {}", f.kind.describe(), d.source),
            Some(d) => format!("derived: {}", d.source),
            None => f.kind.describe(),
        };
        s.push_str(&format!(
            "    {}: {}{}\n",
            f.name,
            kind,
            if flags.is_empty() {
                String::new()
            } else {
                format!(" ({})", flags.join(", "))
            }
        ));
    }
}

/// A field as the model's JSON gives it.
fn field_json(f: &FieldDef, m: &Model, of_items: bool) -> Value {
    let mut v = f.kind.to_json();
    let o = v.as_object_mut().unwrap();
    o.retain(|_, v| !v.is_null());
    o.insert("name".into(), json!(f.name));
    o.insert("required".into(), json!(f.required));
    o.insert("unique".into(), json!(f.unique));
    o.insert("show".into(), json!(f.show));
    o.insert("suspect".into(), json!(f.suspect));
    o.insert("multiple".into(), json!(f.multiple));
    if let Some(d) = &f.derive {
        if !d.typed {
            o.remove("type");
        }
        o.insert("derive".into(), json!(d.source));
    }
    if let Some(l) = &f.autolinks {
        o.insert("autolinks".into(), json!(m.autolink_list(l)));
    }
    match f.here {
        Some(Here::Added) => o.insert("added_here".into(), json!(true)),
        Some(Here::Type) => o.insert("type_here".into(), json!(true)),
        None => None,
    };
    if let Some(l) = &f.label {
        o.insert("label".into(), json!(l));
    }
    if let Some(c) = f.value_case {
        o.insert("display".into(), json!(c.name()));
    }
    if !f.labels.is_empty() {
        o.insert("labels".into(), json!(f.labels));
    }
    if !f.done.is_empty() {
        o.insert("done".into(), json!(f.done));
        if let Some(why) = not_counted(f, of_items) {
            o.insert("not_counted".into(), json!(why));
        }
    }
    v
}

/// The model's `display:` in one line: `names sentence, values off, words ASIL, EU`.
fn display_line(d: &crate::display::Display) -> String {
    let mut line = format!("names {}, values {}", d.names.name(), d.values.name());
    if !d.words.is_empty() {
        line.push_str(&format!(", words {}", d.words.join(", ")));
    }
    line
}

/// What a field says of its values and how views show it: `label "…"`, `values title`,
/// `labels a "…"`, `done approved`.
fn shown_flags(f: &FieldDef, of_items: bool) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(l) = &f.label {
        out.push(format!("label \"{l}\""));
    }
    if let Some(c) = f.value_case {
        out.push(format!("values {}", c.name()));
    }
    if !f.labels.is_empty() {
        let l: Vec<String> = (f.labels.iter())
            .map(|(v, l)| format!("{v} \"{l}\""))
            .collect();
        out.push(format!("labels {}", l.join(", ")));
    }
    out.extend(done_marks(f, of_items));
    out
}

impl Model {
    /// The names of the autolinks a list holds (indices into the model's).
    pub fn autolink_list(&self, l: &[usize]) -> Vec<&str> {
        let specs: Vec<&crate::autolink::Spec> = self.autolinks.specs().collect();
        l.iter()
            .filter_map(|&i| specs.get(i))
            .map(|s| s.name.as_str())
            .collect()
    }

    /// A list of autolinks for a line: their names, or `none`.
    fn autolink_names(&self, l: &[usize]) -> String {
        match self.autolink_list(l) {
            v if v.is_empty() => "none".to_string(),
            v => v.join(", "),
        }
    }
}

/// Exceptions under their rule, lettered: the query and the reason.
fn exceptions_text(except: &[super::Exception]) -> String {
    (except.iter().enumerate())
        .map(|(k, x)| format!("    {}\n", x.line(k)))
        .collect()
}

fn except_json(except: &[super::Exception]) -> Value {
    (except.iter())
        .map(|x| json!({"items": x.items, "reason": x.reason}))
        .collect()
}

/// `true`, `false`, `"warn"` or `{any_of, except, severity}`, as the model file writes it.
fn requirement_json(
    name: &str,
    r: Option<crate::diagnostic::Severity>,
    others: &[String],
    except: &[super::Exception],
) -> serde_json::Value {
    if !others.is_empty() || !except.is_empty() {
        let severity = match r {
            Some(crate::diagnostic::Severity::Error) => "error",
            Some(crate::diagnostic::Severity::Warning) => "warn",
            None => "off",
        };
        let mut v = json!({"severity": severity});
        if !others.is_empty() {
            let mut any_of = vec![name.to_string()];
            any_of.extend(others.iter().cloned());
            v["any_of"] = json!(any_of);
        }
        if !except.is_empty() {
            v["except"] = except_json(except);
        }
        return v;
    }
    match r {
        None => serde_json::Value::Bool(false),
        Some(crate::diagnostic::Severity::Error) => serde_json::Value::Bool(true),
        Some(crate::diagnostic::Severity::Warning) => serde_json::Value::from("warn"),
    }
}
