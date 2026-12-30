//! What changed between two versions of a model file, for `diff` and `log`.

use serde_json::Value;

/// The changes between two versions of `tyr-model.yaml`, one line each, such as
/// `links[satisfies].review: (none) → true` or `items[sys_req]: added`. A list whose entries
/// all have a `name` (externals: an `id`) is compared by it, several of one name (link rules)
/// one by one, as `links[verifies#2]`. Empty when nothing but comments or layout changed. A version that does not parse gives one line saying so.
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
            let name = |v: &Value| name_of(v).map(str::to_string);
            let mut names: Vec<String> = Vec::new();
            for n in x.iter().chain(y).filter_map(name) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            let of = |l: &[Value], n: &str| -> Vec<Value> {
                (l.iter().filter(|v| name(v).as_deref() == Some(n)))
                    .cloned()
                    .collect()
            };
            for n in names {
                let at = |i: Option<usize>| match i {
                    None => format!("{path}[{n}]"),
                    Some(i) => format!("{path}[{n}#{}]", i + 1),
                };
                entries(at, &of(x, &n), &of(y, &n), out);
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
        (Value::Array(x), Value::Array(y)) if is_long(a) || is_long(b) => {
            out.push(format!("{path}: {}", list_change(x, y)));
        }
        _ => {
            let (a, b) = (text_of(a), text_of(b));
            out.push(format!("{path}: {} → {}", cut(&a, &[&b]), cut(&b, &[&a])));
        }
    }
}

/// The changes between the entries of one name, such as the rules of a link type: each is
/// compared with its own earlier version. Entries that are the same in both are left out
/// first, so that one added or removed before others does not shift them; then those between
/// the same types are compared, and the rest in order. `at` writes the path of one: with its place among them where there
/// are several, in the new version unless it was removed.
pub(super) fn entries(
    at: impl Fn(Option<usize>) -> String,
    x: &[Value],
    y: &[Value],
    out: &mut Vec<String>,
) {
    let several = x.len() > 1 || y.len() > 1;
    let at = |i: usize| at(several.then_some(i));
    let mut new: Vec<usize> = (0..y.len()).collect();
    let mut old: Vec<usize> = Vec::new();
    for (i, v) in x.iter().enumerate() {
        match new.iter().position(|&j| y[j] == *v) {
            Some(k) => {
                new.remove(k);
            }
            None => old.push(i),
        }
    }
    // Then those between the same types: a change of what such a rule requires.
    let ends = |v: &Value| (v["from"].clone(), v["to"].clone());
    let mut rest: Vec<usize> = Vec::new();
    for i in old {
        match new.iter().position(|&j| ends(&y[j]) == ends(&x[i])) {
            Some(k) => {
                let j = new.remove(k);
                walk(&at(j), &x[i], &y[j], out);
            }
            None => rest.push(i),
        }
    }
    let old = rest;
    for k in 0..old.len().max(new.len()) {
        match (old.get(k), new.get(k)) {
            (Some(&i), Some(&j)) => walk(&at(j), &x[i], &y[j], out),
            (Some(&i), None) => {
                let before = match several && !y.is_empty() {
                    true => " (its number before)",
                    false => "",
                };
                out.push(format!("{}: removed{before}", at(i)));
            }
            (None, Some(&j)) => out.push(format!("{}: added", at(j))),
            (None, None) => {}
        }
    }
}

/// A list with named entries (item types, fields, link rules, file types, externals).
fn named(list: &[Value]) -> bool {
    list.iter().any(|v| name_of(v).is_some())
}

/// What an entry of a list is called: its name, else its id (an external project).
fn name_of(v: &Value) -> Option<&str> {
    v["name"].as_str().or_else(|| v["id"].as_str())
}

/// The longest value, or list of them, that a line shows whole.
const SHOWN: usize = 60;

/// A value in a line: plain scalars, compact JSON for the rest.
fn text_of(v: &Value) -> String {
    match v {
        Value::Null => "(none)".to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn is_long(v: &Value) -> bool {
    text_of(v).chars().count() > SHOWN
}

/// `s` cut at [`SHOWN`] characters. Where one of `others`, the values it stands against, would
/// be cut to the same, the part from where they differ: old and new never look alike.
fn cut(s: &str, others: &[&str]) -> String {
    /// How much stands before the first difference.
    const LEAD: usize = 20;
    let head = |s: &str| match s.char_indices().nth(SHOWN) {
        None => s.to_string(),
        Some(_) => format!("{}…", s.chars().take(SHOWN - 1).collect::<String>()),
    };
    let whole = head(s);
    let same = (others.iter().filter(|o| **o != s && head(o) == whole))
        .map(|o| s.chars().zip(o.chars()).take_while(|(a, b)| a == b).count())
        .max();
    match same {
        None => whole,
        Some(n) => {
            let from: String = s.chars().skip(n.saturating_sub(LEAD)).collect();
            format!("…{}", head(&from))
        }
    }
}

/// What came to a list too long for a line and what went: `+ crimson, − red`. As many of each as a line
/// holds and how many more there are, so that neither hides the other.
fn list_change(old: &[Value], new: &[Value]) -> String {
    let texts = |l: &[Value]| -> Vec<String> { l.iter().map(text_of).collect() };
    let (old, new) = (texts(old), texts(new));
    // Each as often as it is there more.
    let not_in = |a: &[String], b: &[String]| -> Vec<String> {
        let mut left: Vec<&String> = b.iter().collect();
        (a.iter())
            .filter(|v| match left.iter().position(|x| x == v) {
                Some(k) => {
                    left.swap_remove(k);
                    false
                }
                None => true,
            })
            .cloned()
            .collect()
    };
    let (came, went) = (not_in(&new, &old), not_in(&old, &new));
    if came.is_empty() && went.is_empty() {
        return "the same values in another order".to_string();
    }
    let mut parts = Vec::new();
    for (sign, these, those) in [("+", &came, &went), ("−", &went, &came)] {
        let against: Vec<&str> = those.iter().map(String::as_str).collect();
        let mut length = 0;
        let mut said: Vec<String> = Vec::new();
        for v in these {
            let v = format!("{sign} {}", cut(v, &against));
            length += v.chars().count() + 2;
            if !said.is_empty() && length > SHOWN {
                break;
            }
            said.push(v);
        }
        let more = these.len() - said.len();
        if more > 0 {
            said.push(format!("{sign} {more} more"));
        }
        parts.extend(said);
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0a6e4b8c-3f2d-4e7a-9b1c-5d8f2e6a4c13" type="unittest">
    /// Model changes are listed one per line, named entries by name and external projects by
    /// id; comments alone are no change, and a version that does not parse is said to.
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
        // An external project is named by its id.
        let of = |v: &str| {
            format!("externals:\n  - {{id: demo/lib, version: {v}}}\n  - {{id: demo/x}}\n")
        };
        assert_eq!(
            model_changes(Some(&of("v1.0")), Some(&of("v2.0"))),
            vec!["externals[demo/lib].version: v1.0 → v2.0"]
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

    /// <tyr-item id="1768f2a4-9029-4b90-ac8a-80681871027f" type="unittest">
    /// Link rules that share a name are compared one by one, each with its own earlier
    /// version: a change of the second is shown as the second's, one added or removed does
    /// not make the others look changed, and their order is no change.
    /// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rules_of_one_name_are_compared_one_by_one() {
        let model = |rules: &[&str]| {
            (rules.iter()).fold("links:\n".to_string(), |s, r| {
                format!("{s}  - {{name: verifies, {r}}}\n")
            })
        };
        let changes = |a: &[&str], b: &[&str]| model_changes(Some(&model(a)), Some(&model(b)));
        let (a, b) = ("from: test, to: a", "from: test, to: b");
        assert_eq!(
            changes(&[a, b], &[a, "from: test, to: b, require_incoming: true"]),
            ["links[verifies#2].require_incoming: (none) → true"]
        );
        assert_eq!(changes(&[a], &[a, b]), ["links[verifies#2]: added"]);
        assert_eq!(
            changes(&[a, b], &[b]),
            ["links[verifies#1]: removed (its number before)"]
        );
        // One removed and the other changed: the change is of the one with its types.
        assert_eq!(
            changes(&[a, b], &["from: test, to: b, require_incoming: warn"]),
            [
                "links[verifies#1].require_incoming: (none) → warn",
                "links[verifies#1]: removed (its number before)"
            ]
        );
        assert_eq!(changes(&[a, b], &[b, a]), Vec::<String>::new());
        assert_eq!(
            changes(&[a, b], &["from: test, to: c", "from: rig, to: b"]),
            [
                "links[verifies#1].to: a → c",
                "links[verifies#2].from: test → rig"
            ]
        );
        assert_eq!(changes(&[a], &[b]), ["links[verifies].to: a → b"]);
    }

    /// <tyr-item id="6d2e8f1b-4c7a-4b09-8e53-f0a9c1d7b264" type="unittest">
    /// Of a list of values too long for a line the values that came and went are named, each kind also where the other is long; a list only in another order says so. Two long
    /// values that begin alike are shown from where they differ, never as the same text twice.
    /// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_list_names_what_came_and_went() {
        let change = |a: &str, b: &str| {
            let of = |v: &str| format!("x:\n  values: {v}\n");
            let mut out = model_changes(Some(&of(a)), Some(&of(b)));
            assert_eq!(out.len(), 1, "{out:?}");
            let line = out.remove(0);
            line.strip_prefix("x.values: ").unwrap().to_string()
        };
        let many = |n: usize| (0..n).map(|n| format!("colour{n}")).collect::<Vec<_>>();
        let list = |v: &[String]| format!("[{}]", v.join(", "));
        let before = [many(12), vec!["red".into()]].concat();
        let after = [many(12), vec!["crimson".into()]].concat();
        assert_eq!(change(&list(&before), &list(&after)), "+ crimson, − red");
        let twice = [before.clone(), vec!["red".into()]].concat();
        assert_eq!(change(&list(&before), &list(&twice)), "+ red");
        // Two that a line holds stand there whole.
        assert_eq!(change("[a, b]", "[a]"), "[\"a\",\"b\"] → [\"a\"]");
        // One that went stands there beside many that came, and the other way round.
        let long = change("[red]", &list(&many(12)));
        assert_eq!(
            long,
            "+ colour0, + colour1, + colour2, + colour3, + colour4, + 7 more, − red"
        );
        assert!(change(&list(&many(12)), "[red]").starts_with("+ red, − colour0"));
        let mut turned = many(12);
        turned.reverse();
        let order = "the same values in another order";
        assert_eq!(change(&list(&many(12)), &list(&turned)), order);
        // Long values that differ late, in a list and alone.
        let end = |e: &str| format!("{}{e}", "é".repeat(80));
        let part = format!("…{}", "é".repeat(20));
        assert_eq!(
            change(&list(&[end("a")]), &list(&[end("b")])),
            format!("+ {part}b, − {part}a")
        );
        assert_eq!(change(&end("a"), &end("b")), format!("{part}a → {part}b"));
        assert_eq!(change(&end(""), &end("b")), format!("{part} → {part}b"));
        let whole = change(&end("a"), "short");
        assert_eq!(whole, format!("{}… → short", "é".repeat(59)));
    }
}
