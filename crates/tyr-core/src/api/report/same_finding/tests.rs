//! Which findings of two versions are told as one.

use super::*;
use crate::api::report::closed::tests::{Files, id, item, model, over, req, types};

const LINKS: &str = "  - {name: refines, from: req, to: sys, require_outgoing: true}\n  - {name: explains, from: note, to: req, review: true}\n";

/// Per finding of a missing, suspect or obsolete link and of a key: `CODE ITEM`, introduced
/// (`+`) or closed (`-`), and how many there are unchanged.
fn compared(base: Files, head: Files) -> Option<(Vec<String>, usize)> {
    let f = over(base, head, &[])?.findings.unwrap();
    let said = |sign: &str, rows: &[Diagnostic]| -> Vec<String> {
        (rows.iter())
            .map(|d| {
                let of = d.item.as_deref().unwrap_or_default();
                format!("{sign} {} {of}", d.code.as_str())
            })
            .collect()
    };
    let mut all = said("+", &f.introduced.rows);
    all.extend(said("-", &f.closed.rows));
    all.extend((f.no_longer_asked.rows.iter()).map(|n| format!("? {}", n.reason)));
    all.sort();
    Some((all, f.unchanged))
}

fn named(text: String, n: usize, key: &str) -> String {
    text.replace(&format!("key=\"R-{n}\""), &format!("key=\"{key}\""))
}

/// An obsolete `sys`, and a note whose review of the link to `R-to` is of another text.
fn old(n: usize) -> String {
    item(n, "sys", " obsolete=\"true\"", "Old.", &[])
}

fn suspect(n: usize, to: usize) -> String {
    let print = format!("reviewed=\"v2:sha256:{}\" target=", "0".repeat(64));
    item(n, "note", "", "Says.", &[&format!("explains {to}")]).replace("target=", &print)
}

/// <tyr-item id="0b6d9c52-6c0e-4b43-9f0c-5a4f6f9b7d21" type="unittest">
/// Where items only got another key, no finding is introduced or closed: of a missing link,
/// whose message names its item in a command; of a link that waits for a review and one to an
/// obsolete item, which name both ends; also where two items swap their keys, and a key gets
/// longer. A link to an obsolete item added beside leaves the missing link as it was.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_key_alone_changes_no_finding() {
    let m = || ("tyr-model.yaml", model(&types(), LINKS));
    let to_old = item(2, "req", "", "It shall hold.", &["refines 5"]);
    let all = [req(1), to_old.clone(), old(5), suspect(11, 1)].concat();
    let base = [m(), ("r.md", all.clone())];
    // R-1 and R-2 lack their link, R-2's leads to an obsolete item, and R-11's is suspect.
    let Some(same) = compared(&base, &[]) else {
        return;
    };
    assert_eq!(same, (vec![], 4));
    let keys = |keys: &[(usize, &str)]| {
        // `*` until all are given: a new key may be another item's old one.
        let new = |text, (n, key): &(usize, &str)| named(text, *n, &format!("*{key}"));
        (keys.iter()).fold(all.clone(), new).replace("\"*", "\"")
    };
    for head in [
        keys(&[(1, "R-1x")]),
        keys(&[(1, "Hold the car"), (2, "b"), (5, "R-50"), (11, "R-111")]),
        keys(&[(1, "R-2"), (2, "R-1"), (11, "R-5"), (5, "R-11")]),
    ] {
        let got = compared(&base, &[("r.md", head.clone())]).unwrap();
        assert_eq!(got, (vec![], 4), "{head}");
    }
    let linked = [req(1), old(5)].concat();
    let base = [m(), ("r.md", linked)];
    let more = [
        named(item(1, "req", "", "It shall hold.", &["refines 5"]), 1, "A"),
        old(5),
    ];
    let got = compared(&base, &[("r.md", more.concat())]).unwrap();
    assert_eq!(got, (vec!["+ link-to-obsolete A".to_string()], 1));
}

/// <tyr-item id="5c7e1f0a-93b8-4d5e-8a27-1d1f0e3c6b84" type="unittest">
/// A finding is another one where another item has the key now: two items that swapped their
/// keys, one repaired and one broken; an item removed, and a new one with its key and its
/// fault; a link to an obsolete item that leads to another one of the same name. So is one on
/// an item that shares its id with another, by its key, and one on a new value of the key
/// that the model does not take either.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_finding_of_the_item_that_has_the_key_now_is_new() {
    let m = || ("tyr-model.yaml", model(&types(), LINKS));
    let sys = || item(4, "sys", "", "Good.", &[]);
    let linked = |n, to: &str| item(n, "req", "", "It shall hold.", &[to]);
    let one = |base: &[String], head: &[String], said: &[&str], same: usize| {
        let base = [m(), ("r.md", base.concat())];
        let Some((all, unchanged)) = compared(&base, &[("r.md", head.concat())]) else {
            return;
        };
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        assert_eq!((all.as_slice(), unchanged), (said, same), "{head:?}");
    };
    // R-1 lacks its link at both: another item each time.
    one(
        &[sys(), req(1), linked(2, "refines 4")],
        &[
            sys(),
            named(linked(1, "refines 4"), 1, "R-2"),
            named(req(2), 2, "R-1"),
        ],
        &["+ missing-outgoing-link R-1", "- missing-outgoing-link R-1"],
        0,
    );
    one(
        &[req(1)],
        &[named(req(3), 3, "R-1")],
        &["+ missing-outgoing-link R-1", "? it was removed"],
        0,
    );
    // Both lead to an obsolete R-5: the other missing link is the same one.
    one(
        &[old(5), old(6), linked(1, "refines 5")],
        &[
            named(old(5), 5, "R-6"),
            named(old(6), 6, "R-5"),
            linked(1, "refines 6"),
        ],
        &["+ link-to-obsolete R-1", "- link-to-obsolete R-1"],
        1,
    );
    // Two items with one id, of which the first is asked for its link: R-1, then R-2.
    let twin = |text: String| text.replace(&id(2), &id(1));
    one(
        &[sys(), req(1), twin(linked(2, "refines 4"))],
        &[sys(), twin(req(2)), linked(1, "refines 4")],
        &[
            "+ duplicate-id R-1",
            "+ missing-outgoing-link R-2",
            "- duplicate-id R-2",
            "- missing-outgoing-link R-1",
        ],
        0,
    );
    // One of them gone: what is left is the same.
    one(
        &[sys(), req(1), twin(linked(2, "refines 4"))],
        &[sys(), req(1)],
        &["- duplicate-id R-2"],
        1,
    );
    let strict = types().replace("type: string", "type: {type: enum, values: [\"1\"]}");
    let base = [
        ("tyr-model.yaml", model(&strict, LINKS)),
        ("r.md", named(req(1), 1, "x1")),
    ];
    let Some((all, _)) = compared(&base, &[("r.md", named(req(1), 1, "x2"))]) else {
        return;
    };
    assert_eq!(
        all,
        ["+ invalid-field-value x2", "- invalid-field-value x1"]
    );
}

/// <tyr-item id="8d3f6a12-5b7e-4c90-a1d4-2e9c0b7f4a36" type="unittest">
/// An item of another project that a link or a reference leads to is told by its id too: where
/// it, or an item here of the same key, only got another key, nothing is introduced or closed;
/// where two swap their keys and the link leads to the other, the finding is another one.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_finding_at_a_link_to_another_project_is_of_its_item() {
    let links = "  - {name: explains, from: note, to: 'p/lib:req', review: true}\n";
    let own = format!(
        "id: p/own\nexternals: [{{id: p/lib, path: lib}}]\n{}",
        model(&types(), links)
    );
    let lib = format!("id: p/lib\nitems:\n{}", types());
    // Items 1 and 2 of the other project, both obsolete, and one here that is called R-1.
    let there = |one: &str, two: &str| {
        let old = |n| item(n, "req", " obsolete=\"true\"", "Old.", &[]);
        [named(old(1), 1, one), named(old(2), 2, two)].concat()
    };
    let here = |key: &str, to: usize| {
        let see = format!(
            "See <tyr-ref target=\"{}\" project=\"p/lib\"></tyr-ref>.",
            id(to)
        );
        let note = suspect(11, 1)
            .replace("type=\"explains\"", "project=\"p/lib\" type=\"explains\"")
            .replace(&id(1), &id(to))
            .replace("Says.", &see);
        [named(item(7, "sys", "", "Own.", &[]), 7, key), note].concat()
    };
    let base = [
        ("tyr-model.yaml", own),
        ("lib/tyr-model.yaml", lib),
        ("lib/l.md", there("R-1", "R-2")),
        ("r.md", here("R-1", 1)),
    ];
    let Some((all, same)) = compared(&base, &[]) else {
        return;
    };
    assert!(all.is_empty() && same == 3, "{all:?} {same}");
    for head in [
        [("r.md", here("R-7", 1)), ("lib/l.md", there("R-1", "R-2"))],
        [("r.md", here("R-1", 1)), ("lib/l.md", there("R-9", "R-2"))],
        [("r.md", here("R-1", 1)), ("lib/l.md", there("R-2", "R-1"))],
    ] {
        // What the reference should read changed with the key: that one is another one.
        let (mut all, _) = compared(&base, &head).unwrap();
        all.retain(|f| !f.contains("stale-ref"));
        assert!(all.is_empty(), "{all:?} {head:?}");
    }
    let other = [("r.md", here("R-1", 2)), ("lib/l.md", there("R-2", "R-1"))];
    let (all, _) = compared(&base, &other).unwrap();
    for code in ["link-to-obsolete", "ref-to-obsolete"] {
        for sign in ["+", "-"] {
            let want = format!("{sign} {code} R-11");
            assert!(all.contains(&want), "{want}: {all:?}");
        }
    }
}

/// <tyr-item id="e2a4b7d9-0f5c-4c1b-b8e6-7a3d2c1f9e05" type="unittest">
/// Findings that read the same are counted: where a link stood twice in an item and stands there
/// five times now, three are introduced, and the other way round three are closed.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn findings_that_read_the_same_are_counted() {
    let m = || ("tyr-model.yaml", model(&types(), LINKS));
    let times = |n: usize| {
        let links = vec!["explains 1"; n];
        [req(1), item(11, "note", "", "Says.", &links)].concat()
    };
    for (from, to, sign) in [(2, 5, "+"), (5, 2, "-")] {
        let base = [m(), ("r.md", times(from))];
        let Some((all, _)) = compared(&base, &[("r.md", times(to))]) else {
            return;
        };
        assert_eq!(all, vec![format!("{sign} duplicate-link R-11"); 3]);
    }
}

/// Two different faults of `code` are told as two, one in `base` and one in `head`; and that of
/// the base as one where all of `file` only moved down.
fn told_apart(code: &str, base: Files, file: &str, head: &str) {
    let Some((mut all, _)) = compared(base, &[(file, head.to_string())]) else {
        return;
    };
    all.retain(|f| f.contains(&format!(" {code} ")));
    assert_eq!(all.len(), 2, "{code}: {all:?}\n{head}");
    assert!(all[0].starts_with('+'), "{all:?}");
    let was = &base.iter().find(|(f, _)| *f == file).unwrap().1;
    let moved = match file.ends_with(".yaml") {
        true => format!("# More.\n\n{was}"),
        false => format!("Intro.\n\n{was}"),
    };
    let (all, same) = compared(base, &[(file, moved)]).unwrap();
    assert!(all.is_empty() && same > 0, "{code}: {all:?} {same}");
}

/// <tyr-item id="3b0d7f52-9a4e-4c61-8f27-d5e1a6c09b34" type="unittest">
/// A fault repaired and another of the same words made at the same item, document or file are two
/// findings, whatever it stands at: another link not allowed, of an unknown type or project, or with a
/// mistyped review; another field or value; another reference, query or unknown tag; another closing tag
/// without an opening one; another item without an id; another merge conflict; another document with the same
/// value of a unique field; another known gap without a reason. Where the lines only moved, nothing is
/// introduced or closed.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn another_fault_of_the_same_words_is_new() {
    let links = "  - {name: refines, from: req, to: sys}\n  - {name: explains, from: note, to: req, review: true}\n";
    let fields =
        "fields: [{name: size, type: int}, {name: a, type: string}, {name: b, type: string}, ";
    let types = types().replace("fields: [", fields);
    let model = || {
        let docs = "documents:\n  fields: [{name: part, type: string, unique: true}]\n";
        ("tyr-model.yaml", model(&types, links) + docs)
    };
    let apart = |code: &str, base: &str, head: &str| {
        let base = [model(), ("r.md", base.to_string())];
        told_apart(code, &base, "r.md", head);
    };
    let note =
        |text: &str, links: &[&str]| [req(1), req(2), item(9, "note", "", text, links)].concat();
    for (code, one, two) in [
        ("link-not-allowed", "refines 1", "refines 2"),
        ("unknown-link-type", "covers 1", "covers 2"),
        ("unknown-project", "explains p/x:1", "explains p/x:2"),
        ("dangling-link", "explains 7", "explains 8"),
    ] {
        apart(code, &note("Says.", &[one]), &note("Says.", &[two]));
    }
    let both = note("Says.", &["explains 1", "explains 2"]);
    let yes = |n| {
        let to = format!("target=\"{}\"", id(n));
        both.replace(&to, &format!("{to} reviewed=\"yes\""))
    };
    apart("malformed-tag", &yes(1), &yes(2));
    for (code, one, two) in [
        (
            "malformed-tag",
            "<tyr-field name=\"a\" value=\"1\">2</tyr-field>",
            "<tyr-field name=\"b\" value=\"1\">2</tyr-field>",
        ),
        (
            "invalid-field-value",
            "<tyr-field name=\"size\" value=\"1, 2\"/>",
            "<tyr-field name=\"size\" value=\"3, 4\"/>",
        ),
        (
            "unterminated-node",
            "See <tyr-ref target=\"R-1\">.",
            "See <tyr-ref target=\"R-2\">.",
        ),
        (
            "unknown-tag",
            "See <tyr-note of=\"R-1\"/>.",
            "See <tyr-note of=\"R-2\"/>.",
        ),
        (
            "unknown-tag",
            "<tyr-note>\nalpha\n</tyr-note>",
            "<tyr-note>\nbeta\n</tyr-note>",
        ),
        (
            "malformed-tag",
            "<tyr-link\n  type=\"explains\"\n  traget=\"1\"/>",
            "<tyr-link\n  type=\"explains\"\n  traget=\"2\"/>",
        ),
        (
            "malformed-tag",
            "See <tyr-ref>alpha</tyr-ref>.",
            "See <tyr-ref>beta</tyr-ref>.",
        ),
        (
            "unknown-attribute",
            "See <tyr-ref traget=\"R-1\"/>.",
            "See <tyr-ref traget=\"R-2\"/>.",
        ),
        (
            "malformed-tag",
            "<tyr-list><tyr-query q='false' show=\"a\"/></tyr-list>",
            "<tyr-list><tyr-query q='true' show=\"a\"/></tyr-list>",
        ),
        (
            "misplaced-ref",
            "<tyr-query q='key == \"R-1\"'/>",
            "<tyr-query q='key == \"R-2\"'/>",
        ),
        (
            "stale-query",
            "<tyr-list><tyr-query q='key == \"R-1\"'/></tyr-list>",
            "<tyr-list><tyr-query q='key == \"R-2\"'/></tyr-list>",
        ),
        (
            "stale-table",
            "<tyr-table columns=\"key\"><tyr-ref target=\"R-1\"/></tyr-table>",
            "<tyr-table columns=\"key\"><tyr-ref target=\"R-2\"/></tyr-table>",
        ),
        (
            "stray-close",
            "One.\n</tyr-ref>\n\nTwo.",
            "One.\n\nTwo.\n</tyr-ref>",
        ),
    ] {
        apart(code, &note(one, &[]), &note(two, &[]));
    }
    // Each without an id in its turn.
    let without = |n: usize| {
        let text = [1, 2]
            .map(|k| item(k, "req", "", &format!("It is.\n\nNumber {k}."), &[]))
            .concat();
        let text = text.replace(&format!("id=\"{}\" ", id(n)), "");
        text.replace(" key=\"R-1\"", "").replace(" key=\"R-2\"", "")
    };
    apart("missing-id", &without(1), &without(2));
    // One closing tag too many, behind the one item or the other, which read the same.
    let twice = |n: usize| {
        let close = |k| if k == n { "</tyr-item>\n" } else { "" };
        [req(1), close(1).into(), req(2), close(2).into()].concat()
    };
    apart("stray-close", &twice(1), &twice(2));
    // Without an id both times, with another link.
    let tbd = |to: &str| {
        let own = item(3, "note", "", "TBD", &[to]).replace(&format!("id=\"{}\" ", id(3)), "");
        [req(1), req(2), own.replace(" key=\"R-3\"", "")].concat()
    };
    apart("missing-id", &tbd("explains 1"), &tbd("explains 2"));
    let conflict = |a: &str, b: &str| {
        let sides = |t: &str| format!("<<<<<<< HEAD\n{t}\n=======\nNo.\n>>>>>>> x\n\n");
        [sides(a), req(1), b.to_string()].concat()
    };
    apart(
        "conflict-marker",
        &conflict("One.", ""),
        &conflict("Two.", "\n"),
    );

    let doc = |part: &str| format!("<tyr-doc part=\"{part}\"/>\n\nText.\n");
    let base = [
        model(),
        ("a.md", doc("x")),
        ("b.md", doc("y")),
        ("c.md", doc("x")),
    ];
    let head = [("a.md", doc("z")), ("b.md", doc("x"))];
    if let Some((all, _)) = compared(&base, &head) {
        assert_eq!(all.len(), 2, "{all:?}");
        assert!(
            all.iter().all(|f| f.contains("duplicate-unique-value")),
            "{all:?}"
        );
    }

    // A copy of an item in an earlier file has its fault now.
    let size = |v: &str| item(1, "req", &format!(" size=\"{v}\""), "It is.", &[]);
    let base = [model(), ("b.md", size("x"))];
    let head = [("a.md", size("x")), ("b.md", size("1"))];
    if let Some((mut all, _)) = compared(&base, &head) {
        all.retain(|f| f.contains("invalid-field-value"));
        assert_eq!(all.len(), 2, "{all:?}");
    }

    let gaps = |one: &str, two: &str| {
        let of = |n, why: &str| {
            format!(
                "  - missing: field a\n    reason: {why}\n    items:\n      - {}\n",
                id(n)
            )
        };
        format!("gaps:\n{}{}", of(1, one), of(2, two))
    };
    let base = [
        model(),
        ("r.md", [req(1), req(2)].concat()),
        ("tyr-known-gaps.yaml", gaps("", "Later.")),
    ];
    told_apart(
        "invalid-known-gaps",
        &base,
        "tyr-known-gaps.yaml",
        &gaps("Later.", ""),
    );
}

/// <tyr-item id="a7e25c18-4d3f-4b90-9c6a-f10b82d7e345" type="unittest">
/// Two cycles of links that one item closes are told apart by their items, also where a key reads as
/// a line of a file (`R:1`).
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn cycles_are_told_by_their_items() {
    let links = "  - {name: refines, from: req, to: req}\n";
    let with = |n: usize| {
        let one =
            |k: usize, to: &[&str]| named(item(k, "req", "", "Is.", to), k, &format!("R:{k}"));
        let back = |k: usize| if k == n { vec!["refines 1"] } else { vec![] };
        [
            one(2, &back(2)),
            one(3, &back(3)),
            one(1, &[&format!("refines {n}")]),
        ]
        .concat()
    };
    let base = [
        ("tyr-model.yaml", model(&types(), links)),
        ("r.md", with(2)),
    ];
    told_apart("link-cycle", &base, "r.md", &with(3));
    // An item in an earlier file leads into it: it starts elsewhere, and is the same.
    let into = item(4, "req", "", "Is.", &["refines 1"]);
    if let Some(got) = compared(&base, &[("a.md", into)]) {
        assert_eq!(got, (vec![], 1));
    }
}

/// <tyr-item id="c4f81b6d-2e57-4a0c-b3d9-61a7e5f0c928" type="unittest">
/// A link to an item here is the same one whether it names this project or not.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_names_its_own_project_is_the_same() {
    let text = [req(1), item(9, "note", "", "Says.", &["explains 1"])].concat();
    let m = format!("id: p/own\n{}", model(&types(), LINKS));
    let base = [("tyr-model.yaml", m), ("r.md", text.clone())];
    let head = text.replace("<tyr-link ", "<tyr-link project=\"p/own\" ");
    if let Some(got) = compared(&base, &[("r.md", head)]) {
        // R-1's missing link, and the review.
        assert_eq!(got, (vec![], 2));
    }
}

/// <tyr-item id="e9c03a74-7b1d-4f58-a2e6-385dc4b1f067" type="unittest">
/// Of two items of another project with one key, each has its own finding, named by its short id;
/// and a place there that is not read is another one than one that is read now.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn findings_of_another_project_are_told_apart() {
    let links = "  - {name: explains, from: note, to: 'p/lib:req', require_incoming: true}\n";
    let own = format!(
        "id: p/own\nexternals: [{{id: p/lib, path: lib}}]\n{}",
        model(&types(), links)
    );
    let there = |bad: &str| [req(1), named(req(2), 2, "R-1"), bad.to_string()].concat();
    let here = |n: usize| item(9, "note", "", "Says.", &[&format!("explains p/lib:{n}")]);
    let base = [
        ("tyr-model.yaml", own),
        (
            "lib/tyr-model.yaml",
            format!("id: p/lib\nitems:\n{}", types()),
        ),
        ("lib/l.md", there("<tyr-itm a=\"1\"/>\n")),
        ("r.md", here(2)),
    ];
    let Some((all, _)) = compared(&base, &[("r.md", here(1))]) else {
        return;
    };
    let gap = |sign: &str, n| format!("{sign} missing-incoming-link p/lib:{}", &id(n)[..8]);
    assert_eq!(all, [gap("+", 2), gap("-", 1)]);
    let (all, _) = compared(&base, &[("lib/l.md", there("<tyr-itm a=\"2\"/>\n"))]).unwrap();
    assert_eq!(all, ["+ items-not-read ", "- items-not-read "]);

    // One id of this project's there, then another: as many.
    let copy = |n: usize| [req(1), req(2), item(n, "note", "", "Theirs.", &[])].concat();
    let base = [
        base[0].clone(),
        base[1].clone(),
        ("lib/l.md", copy(11)),
        ("r.md", [req(11), req(12), here(1), here(2)].concat()),
    ];
    let (all, _) = compared(&base, &[("lib/l.md", copy(12))]).unwrap();
    assert_eq!(all, ["+ shared-ids ", "- shared-ids "]);
    let more = copy(11) + &item(13, "note", "", "More.", &[]);
    let (all, _) = compared(&base, &[("lib/l.md", more)]).unwrap();
    assert!(all.is_empty(), "{all:?}");
}

/// <tyr-item id="5d92e7b0-c816-4a3f-97d4-0b6f3e2a8c15" type="unittest">
/// What a message loses for the comparison: the line of a place in a file of the project, `line N` and a
/// link's `#L4`; not the number of a key that reads as one, nor that of a fingerprint.
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_message_loses_its_lines() {
    let files = ["a.md", "b c.md", "d.cpp"].map(|f| path_end(f).unwrap());
    let wp = |m: &str| without_places(m, |end| files.contains(&end));
    assert_eq!(
        wp("a.md:12:3 and 'b c.md:4'"),
        "a.md:LINE and 'b c.md:LINE'"
    );
    assert_eq!(wp("on line 7, lines 3-9"), "on line N, line N");
    assert_eq!(
        wp("(../t.cpp#L4) and (b.md#L4-L9)"),
        "(../t.cpp#LN) and (b.md#LN)"
    );
    for kept in ["R:1 → R:2 → R:1", "reviewed=\"v2:sha256:32a23fb8\""] {
        assert_eq!(wp(kept), kept);
    }
}
