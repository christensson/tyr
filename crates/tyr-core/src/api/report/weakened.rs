//! What a change of the model makes weaker, in words, for the tool owner to read in
//! `tyr report` (ADR 0041).

use crate::diagnostic::Severity;

/// The rules of `new` weaker than in `old`, in words: a required link no longer required
/// or only warned about, a reviewed link type no longer reviewed, a required field no
/// longer required or gone, a link type with a rule removed.
pub(super) fn weakened(old: &crate::model::Model, new: &crate::model::Model) -> Vec<String> {
    let mut out = Vec::new();
    let same_key = |a: &crate::model::LinkRule, b: &crate::model::LinkRule| {
        a.name == b.name && a.from == b.from && a.to == b.to
    };
    for (at, o) in old.links.iter().enumerate() {
        // The rule of the same name and types (the second such for the second), else the
        // only one of its name.
        let nth = old.links[..at].iter().filter(|x| same_key(x, o)).count();
        let named: Vec<_> = new.links.iter().filter(|n| n.name == o.name).collect();
        let only = match named.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let same = (named.iter().copied())
            .filter(|n| same_key(n, o))
            .nth(nth)
            .or(only);
        let Some(n) = same else {
            if o.require_incoming.is_some() || o.require_outgoing.is_some() || o.review {
                out.push(format!(
                    "link type '{}' was removed, with its rules",
                    o.name
                ));
            }
            continue;
        };
        for (what, a, b) in [
            ("require_incoming", o.require_incoming, n.require_incoming),
            ("require_outgoing", o.require_outgoing, n.require_outgoing),
        ] {
            match (a, b) {
                (Some(_), None) => {
                    out.push(format!("links[{}].{what} was turned off", o.name));
                }
                (Some(Severity::Error), Some(Severity::Warning)) => {
                    out.push(format!("links[{}].{what} became warn", o.name));
                }
                _ => {}
            }
        }
        if o.review && !n.review {
            out.push(format!("links[{}].review was turned off", o.name));
        }
        // More link names meet a rule.
        for (what, on, a, b) in [
            (
                "require_incoming",
                n.require_incoming.is_some(),
                &o.incoming_any_of,
                &n.incoming_any_of,
            ),
            (
                "require_outgoing",
                n.require_outgoing.is_some(),
                &o.outgoing_any_of,
                &n.outgoing_any_of,
            ),
        ] {
            let more: Vec<&str> = (b.iter())
                .filter(|l| !a.contains(l))
                .map(String::as_str)
                .collect();
            if on && !more.is_empty() {
                out.push(format!(
                    "links[{}].{what} is also met by {}",
                    o.name,
                    more.join(", ")
                ));
            }
        }
        // More items excepted: the rule asks for less, and `tyr events` too, also where
        // the link is not required (`severity: off`).
        for (what, incoming) in [("require_incoming", true), ("require_outgoing", false)] {
            let (a, b) = (o.exceptions(incoming), n.exceptions(incoming));
            for x in b.iter().filter(|x| !a.iter().any(|y| y.items == x.items)) {
                out.push(format!(
                    "links[{}].{what} no longer asks for the link where `{}`: {}",
                    o.name,
                    crate::model::query_line(&x.items),
                    x.reason
                ));
            }
        }
        // A rule over fewer types: the types dropped no longer need the link.
        let ruled = o.require_incoming.is_some() || o.require_outgoing.is_some() || o.review;
        for (end, a, b) in [("from", &o.from, &n.from), ("to", &o.to, &n.to)] {
            let dropped: Vec<&str> = (a.iter())
                .filter(|t| !b.contains(t))
                .map(String::as_str)
                .collect();
            if ruled && !dropped.is_empty() && !b.is_empty() {
                out.push(format!(
                    "links[{}].{end} no longer names {}",
                    o.name,
                    dropped.join(", ")
                ));
            }
        }
    }
    for t in &old.items {
        if new.item_type(&t.name).is_none() && t.fields.iter().any(|f| f.required) {
            out.push(format!(
                "item type '{}' was removed, with its required fields",
                t.name
            ));
            continue;
        }
        for f in &t.fields {
            let Some(n) = new.item_type(&t.name).and_then(|n| n.field(&f.name)) else {
                continue;
            };
            if f.unique && !n.unique {
                out.push(format!(
                    "items[{}].fields[{}] is no longer unique",
                    t.name, f.name
                ));
            }
            if f.suspect && !n.suspect {
                out.push(format!(
                    "items[{}].fields[{}].suspect was turned off: a change to it no longer makes links suspect",
                    t.name, f.name
                ));
            }
        }
        for f in t.fields.iter().filter(|f| f.required) {
            match new.item_type(&t.name).and_then(|n| n.field(&f.name)) {
                None if new.item_type(&t.name).is_some() => {
                    out.push(format!(
                        "items[{}].fields[{}], required, was removed",
                        t.name, f.name
                    ));
                }
                Some(n) if !n.required => {
                    out.push(format!(
                        "items[{}].fields[{}] is no longer required",
                        t.name, f.name
                    ));
                }
                _ => {}
            }
        }
    }
    // Files no longer read: their items are no longer checked.
    for f in &old.files {
        match new.files.iter().find(|n| n.name == f.name) {
            None => out.push(format!(
                "file type '{}' was removed: its files are no longer read",
                f.name
            )),
            Some(n) => {
                let dropped: Vec<&str> = (f.extensions.iter())
                    .filter(|e| !n.extensions.contains(e))
                    .map(String::as_str)
                    .collect();
                if !dropped.is_empty() {
                    out.push(format!(
                        "files[{}] no longer reads {}",
                        f.name,
                        dropped.join(", ")
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::model::Model;
    use std::path::Path;

    fn model(text: &str) -> Model {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml")).unwrap()
    }

    /// <tyr-item id="c8ae8e7f-e92a-4ea8-936c-685d4e7ad94c" type="unittest">
    /// Weakened names what makes a model weaker: a rule met by more link names, a field
    /// no longer unique, a field whose change no longer makes links suspect, and a file
    /// type or extension no longer read; a stricter model names nothing.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn weakened_names_what_makes_a_model_weaker() {
        let old = model(concat!(
            "files:\n",
            "  - {name: cpp, syntax: cpp, extensions: [.cpp, .h]}\n",
            "  - {name: vhdl, extensions: [.vhd], comments: {line: [\"--\"]}}\n",
            "items:\n",
            "  - name: sys\n",
            "    fields:\n",
            "      - {name: code, type: string, unique: true}\n",
            "  - name: sw\n",
            "    fields:\n",
            "      - {name: asil, type: string}\n",
            "links:\n",
            "  - {name: refines, from: sw, to: sys, review: true, require_incoming: true}\n",
            "  - {name: derives, from: sw, to: sys}\n",
        ));
        let new = model(concat!(
            "files:\n",
            "  - {name: cpp, syntax: cpp, extensions: [.cpp]}\n",
            "items:\n",
            "  - name: sys\n",
            "    fields:\n",
            "      - {name: code, type: string}\n",
            "  - name: sw\n",
            "    fields:\n",
            "      - {name: asil, type: string, suspect: false}\n",
            "links:\n",
            "  - {name: refines, from: sw, to: sys, review: true,",
            " require_incoming: {any_of: [refines, derives]}}\n",
            "  - {name: derives, from: sw, to: sys}\n",
        ));
        let w = super::weakened(&old, &new);
        let has = |s: &str| w.iter().any(|l| l.contains(s));
        assert!(
            has("links[refines].require_incoming is also met by derives"),
            "{w:?}"
        );
        assert!(has("items[sys].fields[code] is no longer unique"), "{w:?}");
        assert!(
            has("items[sw].fields[asil].suspect was turned off"),
            "{w:?}"
        );
        assert!(has("file type 'vhdl' was removed"), "{w:?}");
        assert!(has("files[cpp] no longer reads .h"), "{w:?}");
        assert_eq!(w.len(), 5, "{w:?}");
        assert!(super::weakened(&new, &old).is_empty());
    }

    /// <tyr-item id="7d6e578a-a42f-44bb-b5d4-316ebd688bc0" type="unittest">
    /// An exception added, one whose query changed and a requirement turned off are
    /// weakenings; an exception removed is none.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_exception_weakens() {
        let model = |require: &str| {
            model(&format!(
                "items:\n  - name: req\n    fields: [{{name: by, type: string}}]\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: {require}}}\n"
            ))
        };
        let with = |query: &str, severity: &str| {
            model(&format!(
                "{{except: [{{items: '{query}', reason: Why.}}], severity: {severity}}}"
            ))
        };
        let says = |w: &[String], s: &str| w.iter().any(|l| l.contains(s));
        let (none, one) = (model("true"), with("by == \"a\"", "error"));
        let w = super::weakened(&none, &one);
        assert!(
            w.len() == 1 && says(&w, "no longer asks for the link where `by == \"a\"`"),
            "{w:?}"
        );
        assert!(super::weakened(&one, &none).is_empty());
        let w = super::weakened(&one, &with("by == \"b\"", "error"));
        assert!(w.len() == 1 && says(&w, "`by == \"b\"`"), "{w:?}");
        // Two rules of one name and types: each is compared with its own.
        let two = |second: &str| {
            let first = "items:\n  - name: req\n    fields: [{name: by, type: string}]\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n";
            self::model(&format!(
                "{first}  - {{name: verifies, from: test, to: req, require_incoming: {second}}}\n"
            ))
        };
        let except = "{except: [{items: 'by == \"a\"', reason: Why.}]}";
        let w = super::weakened(&two("true"), &two(except));
        assert!(w.len() == 1 && says(&w, "no longer asks"), "{w:?}");
        let w = super::weakened(&with("by == \"a\"", "warn"), &with("by == \"a\"", "off"));
        assert!(w.len() == 1 && says(&w, "require_incoming"), "{w:?}");
    }
}
