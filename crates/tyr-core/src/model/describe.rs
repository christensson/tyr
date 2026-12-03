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
        s.push_str("files:\n");
        for f in m.scanned_file_types() {
            let tags = if f.syntax == Syntax::Markdown {
                format!(", tags {}", f.tags.name())
            } else {
                String::new()
            };
            s.push_str(&format!(
                "  {} ({}{tags}): {}\n",
                f.name,
                f.syntax.name(),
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
            if l.require_incoming {
                flags.push("incoming required");
            }
            if l.require_outgoing {
                flags.push("outgoing required");
            }
            s.push_str(&format!(
                "  {}: {} → {} ({})\n",
                l.name,
                side(&l.from),
                side(&l.to),
                flags.join(", ")
            ));
        }
        s
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "root": self.root.to_string_lossy(),
            "files": self.files.iter().map(|f| {
                let mut v = json!({
                    "name": f.name, "syntax": f.syntax.name(), "extensions": f.extensions,
                });
                if f.syntax == Syntax::Markdown {
                    v["tags"] = json!(f.tags.name());
                }
                v
            }).collect::<Vec<_>>(),
            "items": self.items.iter().map(|i| json!({
                "name": i.name,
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
                    v
                }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "links": self.links.iter().map(|l| json!({
                "name": l.name,
                "from": l.from,
                "to": l.to,
                "direction": if l.direction == Direction::Up { "up" } else { "down" },
                "require_incoming": l.require_incoming,
                "require_outgoing": l.require_outgoing,
            })).collect::<Vec<_>>(),
        })
    }
}
