//! The tests of how far a project is, its lines and their numbers (ADR 0063).

use super::*;
use crate::api::{Access, info};

/// A project of the files `a.md`, `b/b.md` … with this model.
fn project(model: &str, files: &[(&str, String)]) -> (tempfile::TempDir, Workspace) {
    let d = tempfile::tempdir().unwrap();
    for (name, text) in std::iter::once(&("tyr-model.yaml", model.to_string())).chain(files) {
        let file = d.path().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    (d, ws)
}

/// An item with a number for its id, attributes and an inner text.
fn item(n: usize, attributes: &str, inner: &str) -> String {
    format!(
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-{n:012}\" {attributes}>\nText {n}.\n{inner}</tyr-item>\n\n"
    )
}

fn info_of(ws: &Workspace, paths: &[&str]) -> InfoResult {
    let args = info::InfoArgs {
        paths: paths.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    };
    info::run(ws, &args).unwrap()
}

/// The rows of a line as text; empty without the line.
fn rows(h: &HowFar, kind: Kind) -> Vec<String> {
    (h.lines.iter().filter(|l| l.kind == kind))
        .flat_map(|l| l.rows.iter().map(Row::text))
        .collect()
}

const TYPES: &str = concat!(
    "files: [{name: markdown, tags: hidden}]\n",
    "field_types:\n",
    "  - {name: status, type: enum, values: [draft, in_review, approved, built], done: [approved, built]}\n",
    "items:\n",
    "  - name: req\n",
    "    fields:\n",
    "      - {name: status, type: status}\n",
);

/// <tyr-item id="6b16e5df-38b6-46dc-89e9-e57597c027f6" type="unittest">
/// A value the type does not have, one in other letters, a blank one, none and an obsolete item
/// are never counted as done: the value counts, those without and those with an unknown value
/// add up to the total, the unknown is marked as wrong and nothing else is.
/// <tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"></tyr-link>
/// </tyr-item>
#[test]
fn only_a_value_that_means_done_is_done() {
    let items = [
        r#"type="req" status="approved""#,
        r#"type="req" status="built""#,
        r#"type="req" status="draft""#,
        r#"type="req" status="Approved""#,
        r#"type="req" status="approved, built""#,
        r#"type="req" status="""#,
        r#"type="req""#,
        r#"type="req" status="approved" obsolete="true""#,
        r#"type="other" status="approved""#,
    ];
    let mut text: String = (items.iter().enumerate())
        .map(|(n, a)| item(n, a, ""))
        .collect();
    // Given twice, which `check` refuses, the first counts, as for every reader.
    text += &item(
        9,
        r#"type="req" status="draft""#,
        "<tyr-field name=\"status\">approved</tyr-field>\n",
    );
    let (_d, ws) = project(TYPES, &[("a.md", text)]);
    let r = info_of(&ws, &[]);
    assert_eq!(
        json!(r.progress),
        json!([{"type": "req", "field": "status", "total": 8, "done": 2,
            "values": [
                {"value": "draft", "count": 2, "done": false},
                {"value": "in_review", "count": 0, "done": false},
                {"value": "approved", "count": 1, "done": true},
                {"value": "built", "count": 1, "done": true},
            ],
            "unset": 2, "invalid": 2}])
    );
    assert_eq!(
        rows(&r.how_far, Kind::Decided),
        [
            "req: 8, 2 draft, 1 approved, 1 built, 2 without a status, 2 with a value the model doesn't have"
        ]
    );
    let decided = r.how_far.lines.iter().find(|l| l.kind == Kind::Decided);
    let tones: Vec<Tone> = (decided.unwrap().rows[0].parts.iter())
        .map(|p| p.tone)
        .collect();
    let plain = [Tone::Plain; 5];
    assert_eq!(tones, [&plain[..], &[Tone::Failed]].concat());
}

/// <tyr-item id="9b4181c2-747c-4034-aa3d-5d32cd4e9b8e" type="unittest">
/// The Decided line says so when nothing is done, names the field where an item type is counted
/// by two, shows names and values as the model does but without a capital inside the line, and
/// leaves out an item type without items; without a counted field there is no line and no
/// `progress` in the JSON. The short form names each type with its done values.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// <tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"></tyr-link>
/// </tyr-item>
#[test]
fn the_words_of_what_is_decided() {
    let model = concat!(
        "files: [{name: markdown, tags: hidden}]\n",
        "display: {names: sentence, values: sentence}\n",
        "field_types:\n",
        "  - {name: status, type: enum, values: [draft, in_review, approved, built], done: [approved, built], labels: {built: Built (SW)}}\n",
        "items:\n",
        "  - name: req\n",
        "    fields:\n",
        "      - {name: review_state, type: status}\n",
        "      - {name: owner, type: {type: enum, values: [open, ok], done: [ok]}, label: Agreed by}\n",
        "  - name: need\n",
        "    fields: [{name: status, type: status}]\n",
        "  - name: unused\n",
        "    fields: [{name: status, type: status}]\n",
    );
    let text = [
        item(1, r#"type="req" review_state="in_review" owner="ok""#, ""),
        item(2, r#"type="req" review_state="draft""#, ""),
        item(3, r#"type="need" status="built""#, ""),
    ]
    .concat();
    let (_d, ws) = project(model, &[("a.md", text)]);
    let r = info_of(&ws, &[]);
    assert_eq!(
        rows(&r.how_far, Kind::Decided),
        [
            "req, review state: 2, 1 draft, 1 in review, 0 approved or Built (SW)",
            "req, Agreed by: 2, 1 ok, 1 without an Agreed by",
            "need: 1, 1 Built (SW)",
        ]
    );
    assert_eq!(
        decided_short(&ws.project().model, &r.progress),
        [
            "req (review state) 0 of 2 approved or Built (SW)",
            "req (Agreed by) 1 of 2 ok",
            "need 1 of 1 approved or Built (SW)",
        ]
    );
    let (_d, ws) = project(&TYPES.replace(", done: [approved, built]", ""), &[]);
    let r = info_of(&ws, &[]);
    assert!(rows(&r.how_far, Kind::Decided).is_empty());
    assert!(json!(r).get("progress").is_none());
}

/// <tyr-item id="4c01df9c-1ebf-4454-9be5-58bd37c0a4a2" type="unittest">
/// The query of each number is one that Search's builder reads back, also for a value with a
/// quote in it, a field with a name the queries use themselves, and limited to paths it finds as
/// many items as the number says.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn each_number_opens_its_items() {
    let model = concat!(
        "files: [{name: markdown, tags: hidden}]\n",
        "items:\n",
        "  - name: req-1\n",
        "    fields:\n",
        "      - {name: in, type: {type: enum, values: [\"it's \\\"so\\\"\", b\\c], done: [b\\c]}}\n",
    );
    let text = [
        item(1, r#"type="req-1" in="it's &quot;so&quot;""#, ""),
        item(2, r#"type="req-1" in="b\c""#, ""),
        item(3, r#"type="req-1" in="c""#, ""),
        item(4, r#"type="req-1""#, ""),
    ]
    .concat();
    let more = item(5, r#"type="req-1" in="b\c""#, "");
    let (_d, ws) = project(model, &[("a.md", text), ("sub/b.md", more)]);
    let catalog = Catalog::from_model(&ws.project().model, false);
    for (paths, want) in [(&[][..], [5, 1, 2, 1, 1]), (&["a.md"], [4, 1, 1, 1, 1])] {
        let r = info_of(&ws, paths);
        let row = &r.how_far.lines[0].rows[0];
        let found: Vec<usize> = (row.parts.iter())
            .map(|p| {
                let Some(Open::Search(q)) = &p.open else {
                    panic!("{p:?}")
                };
                assert!(crate::query_builder::from_cel(&catalog, q).is_some(), "{q}");
                let args = crate::api::list::ListArgs {
                    query: Some(q.clone()),
                    paths: paths.iter().map(|p| p.to_string()).collect(),
                    count: true,
                    ..Default::default()
                };
                crate::api::list::list(&ws, &args).unwrap().count.unwrap()
            })
            .collect();
        assert_eq!(found, want, "{}", row.text());
    }
}

/// A rule's numbers, as `coverage` gives them.
fn rule(from: &[&str], link: &str, to: &[&str], covered: usize, total: usize) -> RuleCoverage {
    let names = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    RuleCoverage {
        rule: String::new(),
        sentence: String::new(),
        link: link.to_string(),
        any_of: Vec::new(),
        direction: "incoming",
        severity: Severity::Error,
        item_types: names(from),
        other_types: names(to),
        covered,
        total,
        percent: None,
        uncovered: Vec::new(),
        known_gaps: Vec::new(),
        unavailable: Vec::new(),
        unchecked: 0,
        may_be_in: Vec::new(),
        other_version: Vec::new(),
        test_gone: 0,
        test_gone_items: Vec::new(),
        copies: 0,
        copies_items: Vec::new(),
        copies_at: Vec::new(),
        covered_from: Vec::new(),
        not_needed: Vec::new(),
        uncovered_query: None,
    }
}

/// <tyr-item id="819835d1-9cc5-4ef1-a3e1-5c174c233b26" type="unittest">
/// The Linked line says what each coverage rule asks for: the types at the other end, or the
/// link where it goes out or any type will do, with the article; two rules that would read the
/// same name their link; excused items, a project not available and links it may hold stand
/// beside it. A missing link has the rule's severity, a full count is plain. A rule without
/// items is left out, and of more than four rules those that every item meets share a row, never
/// one that was not checked.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn the_words_of_what_is_linked() {
    let text = |rules: &[RuleCoverage]| -> Vec<String> {
        let all = linked(rules);
        assert!(
            all.iter()
                .flat_map(|r| &r.parts)
                .all(|p| p.open == Some(Open::Coverage))
        );
        all.iter().map(Row::text).collect()
    };
    let not_needed = |count: usize| {
        vec![crate::api::coverage::NotNeeded {
            items: "true".into(),
            reason: "a review".into(),
            count,
            linked: 0,
            linked_items: Vec::new(),
        }]
    };
    let mut out = rule(&["sw_req"], "refines", &["sys_req"], 1, 1);
    out.direction = "outgoing";
    let mut excused = rule(&["req"], "verifies", &["unittest", "integrationtest"], 2, 3);
    excused.not_needed = not_needed(1);
    excused.may_be_in = vec!["demo/away".into()];
    let mut away = rule(&["need"], "satisfies", &["ab:req"], 1, 1);
    away.unavailable = vec!["demo/x".into()];
    away.unchecked = 2;
    let rules = [out, excused, away];
    assert_eq!(
        text(&rules),
        [
            "1 of 1 sw_req has a refines link to sys_req",
            "2 of 3 req have a unittest or integrationtest, 1 needs none, missing links may be in demo/away (not available)",
            "1 of 1 need has an ab:req, 2 not checked, demo/x not available",
        ]
    );
    let tones = |r: &RuleCoverage| -> Vec<Tone> {
        let rows = linked(std::slice::from_ref(r));
        rows[0].parts.iter().map(|p| p.tone).collect()
    };
    assert_eq!(tones(&rules[0]), [Tone::Plain]);
    assert_eq!(tones(&rules[1]), [Tone::Failed, Tone::Plain, Tone::Warn]);
    assert_eq!(tones(&rules[2]), [Tone::Plain, Tone::Warn, Tone::Warn]);
    let mut wanted = rule(&["any"], "relates", &[], 0, 2);
    wanted.severity = Severity::Warning;
    assert_eq!(tones(&wanted), [Tone::Warn]);
    let mut all_excused = rule(&["req"], "verifies", &["test"], 0, 0);
    all_excused.not_needed = not_needed(3);
    let mut unseen = rule(&["req"], "allocates", &["up:part"], 0, 0);
    unseen.unavailable = vec!["up".into()];
    assert_eq!(
        text(&[
            wanted,
            all_excused,
            unseen,
            rule(&["req"], "x", &["y"], 0, 0)
        ]),
        [
            "0 of 2 items have a relates link",
            "3 req need no test",
            "req: not checked for an up:part, up not available",
        ]
    );
    let same = [
        rule(&["req"], "verifies", &["test"], 1, 2),
        rule(&["req"], "checks", &["test"], 2, 2),
    ];
    assert_eq!(
        text(&same),
        [
            "1 of 2 req has a test (verifies)",
            "2 of 2 req have a test (checks)"
        ]
    );
    let met = |n: usize| (0..n).map(|k| rule(&[&format!("t{k}")], "l", &["u"], 1, 1));
    let mut unchecked = rule(&["part"], "l", &["u"], 1, 1);
    unchecked.unavailable = vec!["up".into()];
    // Nor is one counted by a copy that is another version met, however full.
    let mut doubted = rule(&["cap"], "l", &["u"], 1, 1);
    let other = |n: usize| crate::api::coverage::OtherVersion {
        project: format!("lib{n}"),
        version: "v1".into(),
        copy: crate::api::version::named::CopyIs::Lacks,
    };
    doubted.other_version = vec![other(1)];
    assert_eq!(tones(&doubted), [Tone::Plain, Tone::Warn]);
    let mut many = doubted.clone();
    many.other_version = (1..=20).map(other).collect();
    assert_eq!(
        text(&[many]),
        [
            "1 of 1 cap has an u, the copies of lib1, lib2, lib3 and 17 more here are not the versions the model names, or not known to be"
        ]
    );
    // Nor is one that a test which isn't there covers; both reasons are told.
    let mut gone = rule(&["cap"], "l", &["u"], 2, 2);
    gone.test_gone = 1;
    assert_eq!(tones(&gone), [Tone::Plain, Tone::Warn]);
    gone.other_version = vec![other(1)];
    let row = &text(&[gone])[0];
    let both = [
        "the copy of lib1 here",
        "1 of these counts only through a test that isn't there",
    ];
    assert!(both.iter().all(|b| row.contains(b)), "{row}");
    let more: Vec<RuleCoverage> = (met(3).chain([same[0].clone(), unchecked, doubted])).collect();
    assert_eq!(
        text(&more),
        [
            "1 of 2 req has a test",
            "1 of 1 part has an u, up not available",
            "1 of 1 cap has an u, the copy of lib1 here is without version v1, which the model names",
            "3 more rules met by every item"
        ]
    );
    assert_eq!(
        text(&met(5).collect::<Vec<_>>()),
        ["5 rules met by every item"]
    );
    assert_eq!(text(&met(4).collect::<Vec<_>>()).len(), 4);
}

/// <tyr-item id="0f9b5ef3-3290-45c6-8c04-900e75a2c7e4" type="unittest">
/// The lines come in their order, To repair also with nothing to repair and To review only
/// where the model reviews a link type; no line calls anything covered or marks it as good;
/// they are read back from their JSON as they were, and anything else is refused.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn the_lines_and_their_json() {
    let model = format!(
        "{TYPES}  - name: test\nlinks:\n  - {{name: verifies, from: test, to: req, require_incoming: true, review: true}}\n"
    );
    let link = "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"/>\n";
    let text = [
        item(1, r#"type="req" status="odd""#, ""),
        item(2, r#"type="req" status="draft""#, ""),
        item(3, r#"type="test""#, link),
    ]
    .concat();
    let (_d, ws) = project(&model, &[("a.md", text)]);
    let h = info_of(&ws, &[]).how_far;
    let all: Vec<String> = (h.lines.iter())
        .flat_map(|l| {
            l.rows
                .iter()
                .map(|r| format!("{}: {}", l.kind.name(), r.text()))
        })
        .collect();
    assert_eq!(
        all,
        [
            "Decided: req: 2, 1 draft, 0 approved or built, 1 with a value the model doesn't have",
            "Linked: 1 of 2 req has a test",
            "To review: 0 links changed since their review, 1 with no review recorded",
            "To repair: 2 errors, 1 warning",
        ]
    );
    let v = h.to_json();
    assert_eq!(HowFar::read(&v), Some(h));
    assert!(all.iter().all(|t| !t.contains("cover")), "{all:?}");
    for wrong in [
        json!({}),
        json!([{"name": "Else", "rows": []}]),
        json!([{"name": "Linked", "rows": [[{"text": "x", "tone": "good"}]]}]),
        json!([{"name": "Linked", "rows": [[{"text": "x", "open": "search"}]]}]),
    ] {
        assert_eq!(HowFar::read(&wrong), None, "{wrong}");
    }
    let (_d, ws) = project(
        TYPES,
        &[("a.md", item(1, r#"type="req" status="draft""#, ""))],
    );
    let h = info_of(&ws, &[]).how_far;
    let kinds: Vec<Kind> = h.lines.iter().map(|l| l.kind).collect();
    assert_eq!(kinds, [Kind::Decided, Kind::ToRepair]);
    assert_eq!(rows(&h, Kind::ToRepair), ["0 errors, 0 warnings"]);
}

/// <tyr-item id="357e1c99-a665-47d7-bfce-3f2d14531c2a" type="unittest">
/// The items are counted in one pass, also with a hundred item types: the steps grow with the
/// items, not with items times types.
/// <tyr-link type="verifies" target="d88f9bd1-d18d-49e6-b86b-3d81f88ff1c6"></tyr-link>
/// </tyr-item>
#[test]
fn counting_what_is_decided_is_linear() {
    let mut model = TYPES.to_string();
    for n in 0..100 {
        model += &format!("  - {{name: t{n}, fields: [{{name: status, type: status}}]}}\n");
    }
    let of = |n: usize| {
        let text = (0..n)
            .map(|k| item(k, &format!(r#"type="t{}" status="draft""#, k % 100), ""))
            .collect();
        project(&model, &[("a.md", text)])
    };
    let (small, large) = (of(100), of(1600));
    let count = |ws: &Workspace| assert_eq!(progress(ws.project(), &Scope::default()).len(), 101);
    let grown = crate::growth::growth(100, || count(&small.1), || count(&large.1));
    assert!(grown.ratio() < crate::growth::LIMIT, "{grown}");
}
