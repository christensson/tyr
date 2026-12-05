//! The model as text (`tyr model`) and as JSON (`tyr model --format json`, the `model`
//! operation).

use serde_json::{Value, json};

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
        if !m.externals.is_empty() {
            s.push_str("externals:\n");
            for e in &m.externals {
                match &e.path {
                    Some(p) => s.push_str(&format!("  {}  at {p}\n", e.id)),
                    None => s.push_str(&format!("  {}\n", e.id)),
                }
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
            s.push('\n');
            for f in &i.fields {
                let mut flags = Vec::new();
                if f.required {
                    flags.push("required");
                }
                if f.unique {
                    flags.push("unique");
                }
                if f.show {
                    flags.push("shown");
                }
                if !f.suspect {
                    flags.push("not in review fingerprints");
                }
                s.push_str(&format!(
                    "    {}: {}{}\n",
                    f.name,
                    f.kind.describe(),
                    if flags.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", flags.join(", "))
                    }
                ));
            }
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
            match l.require_incoming {
                Some(Error) => flags.push("incoming required"),
                Some(Warning) => flags.push("incoming wanted (warn)"),
                None => {}
            }
            match l.require_outgoing {
                Some(Error) => flags.push("outgoing required"),
                Some(Warning) => flags.push("outgoing wanted (warn)"),
                None => {}
            }
            if l.review {
                flags.push("reviewed");
            }
            s.push_str(&format!(
                "  {}: {} → {} ({})\n",
                l.name,
                side(&l.from),
                side(&l.to),
                flags.join(", ")
            ));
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

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "externals": self.externals.iter().map(|e| json!({
                "id": e.id, "path": e.path,
            })).collect::<Vec<_>>(),
            "name": self.name,
            "root": self.root.to_string_lossy(),
            "vcs": self.vcs.map(|v| v.name()),
            "files": self.files.iter().map(|f| {
                let mut v = json!({
                    "name": f.name, "syntax": f.format.name(), "extensions": f.extensions,
                });
                if f.is_markdown() {
                    v["tags"] = json!(f.tags.name());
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
                v
            }).collect::<Vec<_>>(),
            "items": self.items.iter().map(|i| json!({
                "name": i.name,
                "title": i.title.as_ref().map(TitleSource::to_json),
                "files": i.files,
                "paths": i.paths,
                "template": i.template.as_ref().map(|t| self.rel_path(t)),
                "fields": i.fields.iter().map(|f| {
                    let mut v = f.kind.to_json();
                    let o = v.as_object_mut().unwrap();
                    o.retain(|_, v| !v.is_null());
                    o.insert("name".into(), json!(f.name));
                    o.insert("required".into(), json!(f.required));
                    o.insert("unique".into(), json!(f.unique));
                    o.insert("show".into(), json!(f.show));
                    o.insert("suspect".into(), json!(f.suspect));
                    v
                }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "layouts": self.layouts.iter().map(|l| json!({
                "name": l.name,
                "paths": l.paths,
                "items": l.items.iter().map(|(ty, r)| (ty.clone(), json!({
                    "left": r.left, "right": r.right, "before": r.before, "after": r.after,
                }))).collect::<serde_json::Map<String, Value>>(),
            })).collect::<Vec<_>>(),
            "links": self.links.iter().map(|l| json!({
                "name": l.name,
                "from": l.from,
                "to": l.to,
                "direction": if l.direction == Direction::Up { "up" } else { "down" },
                "require_incoming": requirement_json(l.require_incoming),
                "require_outgoing": requirement_json(l.require_outgoing),
                "review": l.review,
            })).collect::<Vec<_>>(),
        })
    }
}

/// `true`, `false` or `"warn"`, as the model file writes it.
fn requirement_json(r: Option<crate::diagnostic::Severity>) -> serde_json::Value {
    match r {
        None => serde_json::Value::Bool(false),
        Some(crate::diagnostic::Severity::Error) => serde_json::Value::Bool(true),
        Some(crate::diagnostic::Severity::Warning) => serde_json::Value::from("warn"),
    }
}
