//! What a change of the model makes weaker, in words, for the tool owner to read in
//! `tyr report` (ADR 0041).

use crate::diagnostic::Severity;
use crate::graph::World;
use crate::model::{Exception, LinkRule, Model};

/// Each link rule of `old` with the same rule in `new`, when it is still there.
fn pairs<'a>(old: &'a Model, new: &'a Model) -> Vec<(&'a LinkRule, Option<&'a LinkRule>)> {
    let same_key =
        |a: &LinkRule, b: &LinkRule| a.name == b.name && a.from == b.from && a.to == b.to;
    let find = |(at, o): (usize, &'a LinkRule)| {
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
        (o, same)
    };
    old.links.iter().enumerate().map(find).collect()
}

/// The exceptions of `list` whose query `other` does not have.
fn not_in<'a>(list: &'a [Exception], other: &[Exception]) -> Vec<&'a Exception> {
    (list.iter())
        .filter(|x| !other.iter().any(|y| y.items == x.items))
        .collect()
}

/// `text` in a code span: a backtick inside would end it.
fn code(text: &str) -> String {
    format!("`{}`", crate::model::query_line(text).replace('`', "'"))
}

/// The exceptions of link rules that `new` changed both ways, some added and some dropped
/// (a changed query is one of each), in words: neither weaker nor stricter by itself, so
/// that the items of `w`, the project with the model `new`, are counted.
pub(super) fn exceptions_changed(old: &Model, new: &Model, w: &World) -> Vec<String> {
    let mut out = Vec::new();
    for (o, n) in pairs(old, new) {
        let Some(n) = n else { continue };
        for (what, incoming) in [("require_incoming", true), ("require_outgoing", false)] {
            let (a, b) = (o.exceptions(incoming), n.exceptions(incoming));
            let added = not_in(b, a);
            if added.is_empty() || not_in(a, b).is_empty() {
                continue;
            }
            let items = |n: usize| format!("{n} more item{}", if n == 1 { "" } else { "s" });
            let counts = match crate::exceptions::moved(w, n, incoming, a) {
                Some((more, fewer)) => format!("excuses {} and {fewer} fewer", items(more)),
                None => "its exceptions changed (items not counted: a query cannot be answered \
                         over them)"
                    .to_string(),
            };
            let now: Vec<String> = (added.iter())
                .map(|x| format!("{}: {}", code(&x.items), x.reason))
                .collect();
            out.push(format!(
                "links[{}].{what}: {counts}, now where {}",
                o.name,
                now.join("; and where ")
            ));
        }
    }
    out
}

/// What `new` no longer asks of a run's events that `old` did: an event type that judges
/// removed, or its outcome, a value more that passes or one that no longer fails, a link no
/// longer followed, a result no longer expected.
fn events_weakened(old: &Model, new: &Model, out: &mut Vec<String>) {
    for o in &old.events {
        let Some(was) = &o.outcome else { continue };
        let name = &o.name;
        let Some(n) = new.event_type(name) else {
            out.push(format!("event type '{name}' was removed, with its outcome"));
            continue;
        };
        let Some(is) = &n.outcome else {
            out.push(format!(
                "events[{name}].outcome was removed: its events are only listed"
            ));
            continue;
        };
        for (list, other, says) in [
            (&is.pass, &was.pass, "pass also takes"),
            (&was.fail, &is.fail, "fail no longer takes"),
            (&was.through, &is.through, "through no longer follows"),
        ] {
            let these: Vec<&str> = (list.iter())
                .filter(|v| !other.contains(v))
                .map(String::as_str)
                .collect();
            if !these.is_empty() {
                out.push(format!(
                    "events[{name}].outcome.{says} {}",
                    these.join(", ")
                ));
            }
        }
        let same = |r: &&crate::model::ScopeRule| {
            (o.out_of_scope.iter()).any(|x| x.items == r.items && x.sources == r.sources)
        };
        for r in n.out_of_scope.iter().filter(|r| !same(r)) {
            out.push(format!(
                "events[{name}] no longer expects a result of {} in {}: {}",
                code(&r.items),
                match &r.sources {
                    Some(s) => format!("runs where {}", code(s)),
                    None => "every run".to_string(),
                },
                r.reason
            ));
        }
    }
}

/// The rules of `new` weaker than in `old`, in words: a required link no longer required
/// or only warned about, a reviewed link type no longer reviewed, a required field no
/// longer required or gone, a link type with a rule removed, a run's events that need to
/// show less.
pub(super) fn weakened(old: &Model, new: &Model) -> Vec<String> {
    let mut out = Vec::new();
    for (o, n) in pairs(old, new) {
        let Some(n) = n else {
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
        // the link is not required (`severity: off`). With some dropped too, it is no
        // weakening by itself ([`exceptions_changed`]).
        for (what, incoming) in [("require_incoming", true), ("require_outgoing", false)] {
            let (a, b) = (o.exceptions(incoming), n.exceptions(incoming));
            if !not_in(a, b).is_empty() {
                continue;
            }
            for x in not_in(b, a) {
                out.push(format!(
                    "links[{}].{what} no longer asks for the link where {}: {}",
                    o.name,
                    code(&x.items),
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
    events_weakened(old, new, &mut out);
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
    /// An exception added and a requirement turned off are weakenings; an exception
    /// removed is none, nor by itself one whose query changed.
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
        assert!(super::weakened(&one, &with("by == \"b\"", "error")).is_empty());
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
    /// <tyr-item id="a8e19338-3c0f-4089-bcc8-253aa775128a" type="unittest">
    /// A changed query of an exception is named with how many more and fewer items it
    /// excuses, obsolete ones left out, also on a requirement of outgoing links; a query
    /// that fails on an item, before or after, counts nothing and says so. An exception
    /// only added, only dropped or only given another reason is not named.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn exceptions_changed_both_ways_are_counted() {
        use crate::api::Workspace;
        let text = |except: &str| {
            format!(
                "items:\n  - name: req\n    fields: [{{name: by, type: string}}]\n  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: {{except: [{except}]}}}}\n  - {{name: parent, from: req, to: req, require_outgoing: {{except: [{except}]}}}}\n"
            )
        };
        let x = |query: &str| format!("{{items: '{query}', reason: Why.}}");
        let d = tempfile::tempdir().unwrap();
        let item = |k: usize, attrs: &str| {
            format!(
                "<tyr-item id=\"0000000{k}-0000-4000-8000-000000000000\" type=\"req\" {attrs}>\nText {k}.\n</tyr-item>\n\n"
            )
        };
        let items = [
            item(1, "by=\"a\""),
            item(2, "by=\"b\""),
            item(3, "by=\"b\""),
            item(4, "by=\"b\" obsolete=\"true\""),
        ];
        std::fs::write(d.path().join("r.md"), items.concat()).unwrap();
        let changed = |old: &str, new: &str| {
            std::fs::write(d.path().join("tyr-model.yaml"), text(new)).unwrap();
            let ws = Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
            let snapshot = ws.snapshot();
            super::exceptions_changed(
                &model(&text(old)),
                &snapshot.project.model,
                &snapshot.world(),
            )
        };
        let (a, b, fails) = (x("by == \"a\""), x("by == \"b\""), x("int(by) > 3"));
        assert_eq!(
            changed(&a, &b),
            [
                "links[verifies].require_incoming: excuses 2 more items and 1 fewer, now where `by == \"b\"`: Why.",
                "links[parent].require_outgoing: excuses 2 more items and 1 fewer, now where `by == \"b\"`: Why.",
            ]
        );
        for (old, new) in [(&a, &fails), (&fails, &b)] {
            let w = changed(old, new);
            assert!(w.len() == 2 && w[0].contains("items not counted"), "{w:?}");
        }
        let both = format!("{a}, {b}");
        let reworded = a.replace("Why", "Because");
        for (old, new) in [(&a, &both), (&both, &a), (&a, &reworded)] {
            assert!(changed(old, new).is_empty(), "{old} -> {new}");
        }
    }

    /// <tyr-item id="4393a0f2-32c0-4d7f-9391-6ede9e6cc874" type="unittest">
    /// Weaker rules for a run's events are named: a value more that passes, one that no
    /// longer fails, a link no longer followed, a new rule of what is out of scope, an
    /// outcome or its event type gone; the stricter way round, a reworded reason and an
    /// event type without an outcome name nothing.
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn weakened_names_weaker_event_rules() {
        let types = "items:\n  - name: req\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req}\nevent_sources:\n  - name: run\n    default_event: note\n    fields: [{name: rig, type: string}]\nevents:\n  - {name: note, sources: [run], targets: [test]}\n";
        let run = |rest: &str| {
            model(&format!(
                "{types}  - name: testrun\n    sources: [run]\n    targets: [test]\n    fields: [{{name: status, type: string, required: true}}]\n{rest}"
            ))
        };
        let old = run(
            "    outcome: {field: status, pass: [passed], fail: [failed, error], through: [verifies]}\n    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'rig == \"b\"', reason: Why.}\n",
        );
        let new = run(
            "    outcome: {field: status, pass: [passed, skipped], fail: [failed]}\n    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'rig == \"b\"', reason: Because.}\n      - {items: 'type == \"test\"', reason: Everything.}\n      - {items: 'type == \"test\"', sources: 'rig == \"a\"', reason: No valve.}\n",
        );
        assert_eq!(
            super::weakened(&old, &new),
            [
                "events[testrun].outcome.pass also takes skipped",
                "events[testrun].outcome.fail no longer takes error",
                "events[testrun].outcome.through no longer follows verifies",
                "events[testrun] no longer expects a result of `type == \"test\"` in every run: Everything.",
                "events[testrun] no longer expects a result of `type == \"test\"` in runs where `rig == \"a\"`: No valve.",
            ]
        );
        assert!(super::weakened(&new, &old).is_empty());
        let listed = super::weakened(&old, &run(""));
        assert_eq!(
            listed,
            ["events[testrun].outcome was removed: its events are only listed"]
        );
        let gone = super::weakened(&old, &model(types));
        assert_eq!(gone, ["event type 'testrun' was removed, with its outcome"]);
    }
}
