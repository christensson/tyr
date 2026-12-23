//! What changed between two versions of a model file, for `diff` and `log`.

use serde_json::Value;

/// The changes between two versions of `tyr-model.yaml`, one line each, such as
/// `links[satisfies].review: (none) → true` or `items[sys_req]: added`. A list whose entries
/// all have a `name` is compared by name. Empty when nothing but comments or layout
/// changed. A version that does not parse gives one line saying so.
pub fn model_changes(old: Option<&str>, new: Option<&str>) -> Vec<String> {
    match (old, new) {
        (None, None) => return Vec::new(),
        (None, Some(_)) => return vec!["the model file was added".to_string()],
        (Some(_), None) => return vec!["the model file was removed".to_string()],
        _ => {}
    }
    let parse = |t: Option<&str>| -> Result<Value, ()> {
        match t {
            None => Ok(Value::Null),
            Some(t) => serde_saphyr::from_str::<Value>(t).map_err(|_| ()),
        }
    };
    let (Ok(a), Ok(b)) = (parse(old), parse(new)) else {
        return vec!["the model file changed (a version of it does not parse)".to_string()];
    };
    let mut out = Vec::new();
    walk("", &a, &b, &mut out);
    out
}

pub(super) fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk(
                    &p,
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if named(x) || named(y) => {
            // Entries with a name by name; any without one by their place among those.
            let name = |v: &Value| v["name"].as_str().map(str::to_string);
            for v in x.iter().filter(|v| name(v).is_some()) {
                let n = name(v).unwrap_or_default();
                match y.iter().find(|w| name(w).as_deref() == Some(&n)) {
                    Some(w) => walk(&format!("{path}[{n}]"), v, w, out),
                    None => out.push(format!("{path}[{n}]: removed")),
                }
            }
            for w in y.iter().filter(|w| name(w).is_some()) {
                let n = name(w).unwrap_or_default();
                if !x.iter().any(|v| name(v).as_deref() == Some(&n)) {
                    out.push(format!("{path}[{n}]: added"));
                }
            }
            let unnamed = |l: &[Value]| -> Vec<Value> {
                l.iter().filter(|v| name(v).is_none()).cloned().collect()
            };
            let (ux, uy) = (unnamed(x), unnamed(y));
            for i in 0..ux.len().max(uy.len()) {
                let p = format!("{path}[#{}]", i + 1);
                match (ux.get(i), uy.get(i)) {
                    (Some(a), Some(b)) => walk(&p, a, b, out),
                    (Some(_), None) => out.push(format!("{p}: removed")),
                    (None, Some(_)) => out.push(format!("{p}: added")),
                    (None, None) => {}
                }
            }
        }
        _ => out.push(format!("{path}: {} → {}", shown(a), shown(b))),
    }
}

/// A list with named entries (item types, fields, link rules, file types).
fn named(list: &[Value]) -> bool {
    list.iter().any(|v| v["name"].is_string())
}

/// A value as a line shows it: plain scalars, compact JSON for the rest, cut at 60
/// characters.
fn shown(v: &Value) -> String {
    let s = match v {
        Value::Null => "(none)".to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(59).collect::<String>())
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0a6e4b8c-3f2d-4e7a-9b1c-5d8f2e6a4c13" type="unittest">
    /// Model changes are listed one per line, named entries by name; comments alone are
    /// no change, and a version that does not parse is said to.
    /// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn model_changes_by_name() {
        let old = concat!(
            "name: P\n",
            "links:\n",
            "  - name: satisfies\n",
            "    from: [sys]\n",
            "    to: [stk]\n",
            "items:\n",
            "  - name: sys\n",
            "  - name: old\n",
        );
        let new = concat!(
            "name: P # renamed? no\n",
            "vcs: git\n",
            "links:\n",
            "  - name: satisfies\n",
            "    from: [sys]\n",
            "    to: [stk]\n",
            "    review: true\n",
            "items:\n",
            "  - name: sys\n",
            "  - name: stk\n",
        );
        assert_eq!(
            model_changes(Some(old), Some(new)),
            vec![
                "items[old]: removed",
                "items[stk]: added",
                "links[satisfies].review: (none) → true",
                "vcs: (none) → git",
            ]
        );
        assert!(model_changes(Some(old), Some(&format!("# c\n{old}"))).is_empty());
        // An entry without a name is compared by its place among those without one.
        let a = "items:\n  - name: a\n  - {fields: []}\n";
        let b = "items:\n  - name: a\n    title: x\n  - {fields: [k]}\n";
        assert_eq!(
            model_changes(Some(a), Some(b)),
            vec![
                "items[a].title: (none) → x",
                "items[#1].fields: [] → [\"k\"]"
            ]
        );
        assert_eq!(
            model_changes(None, Some(old)),
            vec!["the model file was added"]
        );
        assert_eq!(
            model_changes(Some(old), Some("links: [")),
            vec!["the model file changed (a version of it does not parse)"]
        );
    }
}
