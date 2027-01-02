//! The tests of `new_item.rs`.

use super::*;
use tyr_core::api::place::Chapter;

/// A document of `chapters` (level, text, line, what stands under it: `t` text, else an
/// item of that name), nothing above its first heading.
fn outline(chapters: &[(usize, &str, usize, &[&str])]) -> Outline {
    let all: Vec<(usize, &str, usize)> = chapters.iter().map(|c| (c.0, c.1, c.2)).collect();
    let apart = told_apart(&all);
    let held = |names: &[&str]| -> Vec<Held> {
        (names.iter())
            .map(|n| match *n {
                "t" => Held::Text,
                n => Held::Item {
                    id: format!("id-{n}"),
                    name: n.to_string(),
                    level: Some(3),
                },
            })
            .collect()
    };
    let mut out = vec![Chapter {
        heading: None,
        code: None,
        parts: Vec::new(),
    }];
    out.extend(chapters.iter().zip(apart).map(|(c, apart)| Chapter {
        heading: Some(Heading {
            text: c.1.to_string(),
            level: c.0,
            line: c.2,
            whole: format!("{} {}", "#".repeat(c.0), c.1),
            apart,
        }),
        code: None,
        parts: held(c.3),
    }));
    Outline {
        file: "reqs/a.md".into(),
        source: false,
        start: None,
        chapters: out,
    }
}

fn file(o: Outline) -> Places {
    Places {
        file: o.file.clone(),
        outline: Some(o),
        ..Default::default()
    }
}

fn under(o: &Outline, line: usize) -> New {
    let h = o.headings().find(|h| h.line == line).cloned();
    New::open(file(o.clone()), Ask::Under(h.unwrap()))
}

/// The form follows the file as it is `now`, what it was opened from still there.
fn follow(n: &New, now: Outline) -> New {
    n.follow(file(now), None)
}

fn words(n: &New) -> Vec<String> {
    n.offered().into_iter().map(|(_, w)| w).collect()
}

/// <tyr-item id="f92d1d20-2ba9-4776-8194-f9933bcb4a3d" type="unittest">
/// A new item not finished is kept with every answer, and read back finds its place in
/// the document as that is now: the heading moved, the place chosen, or the heading
/// gone. The items under the headings are left out, which would make a draft as large
/// as its document. New item asked for at the same place goes on with it; elsewhere it
/// does not.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn an_unfinished_item_is_kept() {
    let was = outline(&[
        (1, "Water", 1, &["t", "R-1"]),
        (2, "Vents", 9, &["t", "R-2"]),
    ]);
    let mut new = under(&was, 9);
    new.at = Some(under_line(9, true));
    let kept = Kept {
        new: new.to_keep(),
        page: None,
        host: "reqs/a.md".into(),
        opener: ".x".into(),
        title: "Open the vents".into(),
        text: "At 25 °C.\n\n- \"slowly\"".into(),
        doc_title: "Cooling".into(),
        ty: "req".into(),
        answered: true,
        values: vec![("key".into(), "R-9".into())],
        per_item: vec![vec![("note".into(), "n".into())]],
        links: vec![("refines".into(), "demo/lib:1".into())],
        seen: {
            let mut seen = crate::finder::Seen::default();
            seen.chosen("demo/lib:1", "h1");
            seen
        },
        file_typed: false,
        far: Vec::new(),
    };
    let json = serde_json::to_string(&kept).unwrap();
    assert!(!json.contains("id-R-1"), "{json}");
    assert_eq!(serde_json::from_str::<Kept>(&json).unwrap(), kept);
    // Kept and put back with the versions chosen.
    let code = include_str!("../new_item.rs");
    assert!(code.contains("seen: s.seen.get(),") && code.contains("s.seen.set(self.seen);"));
    // Moved down meanwhile; gone meanwhile.
    let moved = outline(&[
        (1, "Water", 1, &["t", "R-1"]),
        (2, "Vents", 14, &["t", "R-2"]),
    ]);
    assert_eq!(
        follow(&kept.new, moved.clone()).at,
        Some(under_line(14, true))
    );
    let gone = follow(&kept.new, outline(&[(1, "Water", 1, &["t"])]));
    assert!(gone.gone.is_some() && gone.at.is_none());
    assert!(kept.new.same(&under(&moved, 14)));
    assert!(!kept.new.same(&under(&moved, 1)));
    assert!(!kept.new.same(&New::open(file(moved), Ask::End)));
    // Filled in from an item: kept, and another form than New after of that item.
    let id = "id-R-1".to_string();
    let after = Ask::After {
        id,
        name: "R-1".into(),
    };
    let after = New::open(file(was.clone()), after);
    let like = New {
        like: serde_json::from_value(json!({
            "item": {"id": "id-R-1", "key": "R-1", "type": "req", "title": "T", "file": "a", "line": 1},
            "hash": "h", "text": "x", "fields": [], "links": [], "left_out": [], "linked": 0
        }))
        .ok(),
        ..after.clone()
    };
    assert_eq!(like.title(), "New item like R-1");
    assert!(like.same(&like) && !like.same(&after) && !after.same(&like));
    let json = serde_json::to_string(&like).unwrap();
    assert_eq!(serde_json::from_str::<New>(&json).unwrap(), like);
    assert_eq!(follow(&like, was).like, like.like);
}

/// <tyr-item id="22fe402a-c858-4bdb-bc10-2680024d96d3" type="unittest">
/// The form keeps its draft while it is shown and drops it when the item is created or
/// the form cancelled; a form left in another document, or for a page of Browse, is
/// named over Browse and Document, with **Continue** and **Drop it**, and never closed
/// with what was typed.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn leaving_a_form_drops_nothing() {
    let form = include_str!("../form.rs");
    assert!(form.contains("new_item::keep_draft();"));
    assert!(form.contains("drafts::drop(&draft.0, &draft.1);"));
    let base = include_str!("../../itemize.rs");
    let part = |of: &'static str, from: &str| {
        let s = &of[of.find(from).unwrap_or_else(|| panic!("{from}"))..];
        &s[..s.find("\n}\n").unwrap()]
    };
    assert!(part(base, "pub fn let_go()").contains("drafts::drop("));
    assert!(!part(base, "fn put_aside()").contains("drafts::"));
    let drawing = part(base, "pub fn drawing(");
    assert!(drawing.contains("None if untrack(open) && typed() => put_aside(),"));
    let new = include_str!("../new_item.rs");
    let left = part(new, "pub fn unfinished()");
    for w in ["drafts::follow();", "\"Continue\"", "\"Really drop it\""] {
        assert!(left.contains(w), "{w}");
    }
}

/// <tyr-item id="4cf1ac37-2b40-4f7a-b5ad-2caae994cd28" type="unittest">
/// Every heading of the prose, of any level and underlined too, gets a New item button
/// named after it (equal headings told apart), always shown where no item stands in its
/// own text; the form stands where the item will be: before the next heading, within a
/// text or below an item, else at the document's end. Rows of a list are no items here.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn every_heading_gets_new_item() {
    let parts = [
        json!({"line": 1, "text": "# Doc\n\nIntro.\n\n## Limits\n\nText.\n"}),
        json!({"line": 9, "item": {"id": "i1", "type": "req"}}),
        json!({"line": 20, "text": "#### Tests\n\nOther\n---\n\n## Limits\n"}),
        json!({"line": 27, "listed": true, "item": {"id": "i2", "type": "req"}}),
        json!({"line": 27, "listed": true, "text": "# no heading: a note"}),
    ];
    let h = drawn_heads(&parts);
    let seen: Vec<(usize, &str, bool)> = h
        .iter()
        .map(|h| (h.line, h.label.as_str(), h.empty))
        .collect();
    assert_eq!(
        seen,
        [
            (1, "Doc", true),
            (5, "Limits (in Doc, line 5)", false),
            (20, "Tests", true),
            (22, "Other", true),
            (25, "Limits (in Doc, line 25)", true)
        ]
    );
    // Below the introduction, the item, the heading alone; the last at the end.
    assert_eq!(stand(&h, Some(1), 5), (0, Some(1)));
    assert_eq!(stand(&h, Some(5), 5), (1, None));
    assert_eq!(stand(&h, Some(20), 5), (2, Some(0)));
    assert_eq!(stand(&h, Some(25), 5), (4, None));
    assert_eq!(stand(&h, None, 5), (4, None));
    assert_eq!(stand(&[], None, 0), (0, None));

    let b = button(&h[1]);
    assert!(
        b.contains("aria-label=\"New item under Limits (in Doc, line 5)\""),
        "{b}"
    );
    assert!(
        b.contains("data-line=\"5\"") && !b.contains("always"),
        "{b}"
    );
    assert!(button(&h[2]).contains("new-item always"));
    // Beside the heading, not in it.
    let read = |t: &str| format!("<h2 class=\"md-h\">{}</h2>", escape(t));
    let drawn = prose_blocks(
        5,
        "## Limits\n\nText.\n",
        &read,
        &|l| (l == 5).then(|| button(&h[1])),
        None,
    );
    assert!(drawn[0].contains("</h2><button"), "{}", drawn[0]);
    assert!(!drawn[1].contains("new-item"));
    // In one column on a narrow window: that rule comes after the wide one's.
    let css = include_str!("../../../static/tyr.css");
    let wide = css
        .find("\n.form-slot, .nothing { grid-column: 2;")
        .unwrap();
    let narrow = css
        .find(".form-slot, .nothing { grid-column: 1; }")
        .unwrap();
    assert!(wide < narrow);
    // Reached by the keyboard, it shows; without a pointer that hovers, always.
    assert!(css.contains(".new-item:focus-visible { opacity: 1; }"));
    assert!(css.contains(
        "@media (hover: none) { .md[data-part] > :is(.new-item, .chapter-more) { opacity: 1; } }"
    ));
}

/// <tyr-item id="094d6a72-f5b5-44de-bbaf-ff20c74ec480" type="unittest">
/// The form offers, in the core's words, under the heading, first under it above its
/// text and before its first item, each once; the document's end where no heading was
/// chosen. What is sent names the heading, its line only for one of equal headings, and
/// the command shown says the same, items by their keys.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn places_offered_and_sent() {
    let o = outline(&[
        (1, "Doc", 1, &["t"]),
        (2, "Limits", 5, &["t", "R-1", "t", "R-2"]),
        (2, "Empty", 30, &[]),
        (2, "Items", 34, &["R-3"]),
        (3, "Tests", 40, &[]),
        (3, "Tests", 44, &["t"]),
    ]);
    let n = under(&o, 5);
    assert_eq!(n.title(), "New item under Limits");
    assert_eq!(
        words(&n),
        [
            "under Limits, after R-2",
            "first under Limits, above its text",
            "before R-1"
        ]
    );
    assert_eq!(n.args(), json!({"file": "reqs/a.md", "under": "Limits"}));
    let at = |n: &New, k: usize| New {
        at: n.offered().into_iter().nth(k).map(|(at, _)| at),
        ..n.clone()
    };
    assert_eq!(
        at(&n, 1).args(),
        json!({"file": "reqs/a.md", "under": "Limits", "first": true})
    );
    assert_eq!(at(&n, 2).args(), json!({"before": "id-R-1"}));
    assert_eq!(words(&under(&o, 30)), ["under Empty"]);
    assert_eq!(
        words(&under(&o, 34)),
        ["under Items, after R-3", "before R-3"]
    );
    // One of two: with its line, and what tells it apart.
    let t = under(&o, 44);
    assert_eq!(t.title(), "New item under Tests (in Items, line 44)");
    assert_eq!(t.args()["line"], 44);
    let end = New::open(file(o.clone()), Ask::End);
    assert_eq!(end.title(), "New item");
    assert_eq!(end.args(), json!({"file": "reqs/a.md"}));
    assert!(words(&end)[0].starts_with("at the end of a.md, under Tests"));
    // The items nearest to the place: those above, the last first, then those below.
    assert_eq!(
        under(&o, 30).near(),
        (
            vec!["id-R-2".into(), "id-R-1".into(), "id-R-3".into()],
            true
        )
    );
    assert!(!under(&o, 1).near().1);

    let mut a = at(&t, 1).args();
    a["type"] = json!("req");
    a["title"] = json!("Stay dry");
    a["text"] = json!("One.\nTwo.");
    a["fields"] = json!(["key=R-4", "why=One.\nTwo."]);
    a["link"] = json!(["refines=id-S-1"]);
    let name = |id: &str| id.trim_start_matches("id-").to_string();
    let command = |a: &Value, name: &dyn Fn(&str) -> String| command(a, name, &Value::Null);
    assert_eq!(
        command(&a, &name),
        "tyr create req reqs/a.md --under Tests --first --line 44 --title 'Stay dry' --text 'One.\nTwo.' -f key=R-4 -f 'why=One.\nTwo.' -l refines=S-1"
    );
    let p = json!({"type": "req", "file": "a.md", "prose": "One.", "line": 3});
    assert_eq!(
        command(&p, &name),
        "tyr create req a.md --prose One. --line 3"
    );
    // For Windows' shells the whole text or nothing: what runs saves no shortened one.
    let on_windows = |a: &Value| tyr_core::shell::as_on_windows(|| command(a, &name));
    assert_eq!(on_windows(&p), "tyr create req a.md --prose One. --line 3");
    assert_eq!(on_windows(&a).text(), None);
    let some = json!({"type": "req", "file": "a.md", "title": "(a) $5", "text": ""});
    assert_eq!(
        on_windows(&some),
        "tyr create req a.md --title=\"(a) \"$\"5\" --text="
    );
    let said = crate::effects::of_form(&on_windows(&a));
    assert!(said.starts_with(tyr_core::shell::WHY_NO_COMMAND), "{said}");
    // A heading chosen alone is one to put an item under.
    let b = choosable("Text.\n\n## Limits\n");
    assert_eq!(heading_alone(5, &b[1..]), Some(7));
    assert_eq!(heading_alone(5, &b), None);
    assert_eq!(heading_alone(5, &b[..1]), None);
}

/// <tyr-item id="1ccb12c6-5d41-4ffc-8ead-253c52f72a45" type="unittest">
/// A form open while the file changes stays with its heading wherever that went, also
/// one of equal headings and after the file was missing for a while, and with the
/// place chosen while it is offered; once the
/// heading is gone, no place is chosen and every heading is offered, or the document's end
/// where it has none; one of them chosen goes on with its heading.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn the_form_follows_its_heading() {
    let was = outline(&[
        (2, "Limits", 5, &["t", "R-1"]),
        (3, "Tests", 20, &[]),
        (2, "Other", 24, &[]),
        (3, "Tests", 28, &["t"]),
    ]);
    let mut n = under(&was, 5);
    n.at = Some(under_line(5, true));
    // Lines added above; its text still there, then gone.
    let moved = outline(&[(2, "Limits", 9, &["t", "R-1"]), (3, "Tests", 24, &[])]);
    let f = follow(&n, moved);
    assert_eq!((f.line(), f.at), (Some(9), Some(under_line(9, true))));
    let bare = outline(&[(2, "Limits", 9, &["R-1"])]);
    assert_eq!(follow(&n, bare).at, Some(under_line(9, false)));
    n.at = Some(Spot::Before("id-R-1".into()));
    let without = outline(&[(2, "Limits", 5, &["t"])]);
    assert_eq!(follow(&n, without).at, Some(under_line(5, false)));
    assert_eq!(follow(&n, was.clone()).at, n.at);
    // Equal headings: as many before it, or told apart alike.
    let tests = under(&was, 28);
    let shifted = outline(&[
        (2, "Limits", 5, &[]),
        (3, "Tests", 7, &[]),
        (2, "Other", 9, &[]),
        (3, "Tests", 11, &[]),
    ]);
    assert_eq!(follow(&tests, shifted).line(), Some(11));
    let one_more = outline(&[
        (2, "Limits", 5, &[]),
        (3, "Tests", 7, &[]),
        (2, "New", 8, &[]),
        (3, "Tests", 9, &[]),
        (2, "Other", 10, &[]),
        (3, "Tests", 12, &[]),
    ]);
    assert_eq!(follow(&tests, one_more).line(), Some(12));
    // The chapters around them change places: under the same one still.
    let swapped = outline(&[
        (2, "Other", 5, &[]),
        (3, "Tests", 7, &["t"]),
        (2, "Limits", 12, &[]),
        (3, "Tests", 15, &[]),
    ]);
    assert_eq!(follow(&tests, swapped).line(), Some(7));
    // Told apart by their lines alone: the one with as many before it.
    let twins = outline(&[(2, "Tests", 5, &[]), (2, "Tests", 9, &[])]);
    let moved = outline(&[(2, "Tests", 9, &[]), (2, "Tests", 13, &[])]);
    assert_eq!(follow(&under(&twins, 9), moved).line(), Some(13));
    // The file missing for a while, and back with other lines: the heading is found
    // again, not whatever stands on its old line.
    let missing = Places {
        file: "reqs/a.md".into(),
        fresh: true,
        ..Default::default()
    };
    let other = under(&was, 24).follow(missing, None);
    let back = outline(&[(2, "Limits", 24, &[]), (2, "Other", 30, &[])]);
    let back = follow(&other, back);
    assert_eq!(
        (back.line(), back.title()),
        (Some(30), "New item under Other".into())
    );
    assert_eq!(back.args()["under"], "Other");
    // One of two left: which one it is cannot be said.
    let lost = follow(&tests, outline(&[(3, "Tests", 7, &[])]));
    assert_eq!((lost.line(), lost.at.clone()), (None, None));
    assert_eq!(lost.gone.as_deref(), Some("The heading Tests (in Other)"));
    assert_eq!(lost.args(), json!({}));
    assert_eq!(words(&lost), ["under Tests"]);
    // Still said, and nothing chosen for the user, at the next change; the end of
    // a document without headings.
    let next = follow(&lost, was.clone());
    assert!(next.gone.is_some() && next.at.is_none());
    let bare = follow(&lost, outline(&[]));
    assert_eq!(words(&bare), ["at the end of a.md"]);
    // Another heading chosen: that one, wherever it goes; none once it is gone too.
    let other = New {
        at: Some(under_line(24, false)),
        ..follow(&lost, was)
    };
    let moved = follow(
        &other,
        outline(&[(2, "New", 3, &[]), (2, "Other", 30, &[])]),
    );
    assert_eq!(moved.at, Some(under_line(30, false)));
    assert_eq!(moved.args()["under"], "Other");
    assert_eq!(follow(&moved, outline(&[(2, "New", 3, &[])])).at, None);
}

/// <tyr-item id="db88ccd0-2a61-404e-a314-b54b5e3798c0" type="unittest">
/// New after offers, in the core's words, after the item, before it, and the end of the
/// text under its heading where that is elsewhere; it stays with the item and the place
/// chosen while the file changes, also into another file, and once the item is gone the
/// headings are offered and nothing chosen. A source file has the place after the item only.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn new_after_offers_the_places_by_the_item() {
    let o = outline(&[
        (2, "Limits", 5, &["t", "R-1", "R-2"]),
        (2, "Other", 24, &["t"]),
    ]);
    let after = |o: &Outline, n: &str| {
        let ask = Ask::After {
            id: format!("id-{n}"),
            name: n.to_string(),
        };
        New::open(file(o.clone()), ask)
    };
    let n = after(&o, "R-1");
    assert_eq!(n.title(), "New item after R-1");
    let first = ["after R-1", "before R-1"];
    assert_eq!(words(&n)[..2], first);
    assert!(
        words(&n)[2].starts_with("under Limits, after R-2"),
        "{:?}",
        words(&n)
    );
    assert_eq!(n.args(), json!({"after": "id-R-1"}));
    // After the last under its heading: that place once.
    assert!(
        !words(&after(&o, "R-2"))
            .iter()
            .any(|w| w.starts_with("under"))
    );
    assert_eq!(n.near().0[0], "id-R-1");

    // The place chosen under its heading goes with that.
    let chosen = New {
        at: Some(under_line(5, false)),
        ..n.clone()
    };
    let moved = outline(&[(2, "New", 3, &[]), (2, "Limits", 9, &["R-1", "R-2"])]);
    assert_eq!(
        follow(&chosen, moved.clone()).at,
        Some(under_line(9, false))
    );
    assert_eq!(follow(&n, moved).at, n.at);
    let gone = follow(&n, outline(&[(2, "Limits", 5, &["R-2"])]));
    assert_eq!((gone.gone.as_deref(), &gone.at), (Some("R-1"), &None));
    assert_eq!(words(&gone), ["under Limits, after R-2"]);
    assert_eq!(gone.args(), json!({}));
    // Another key: the form names it so.
    let renamed = n.follow(file(o.clone()), Some("R-9"));
    assert_eq!(renamed.title(), "New item after R-9");
    // Its undo brings the place back.
    assert_eq!(follow(&gone, o.clone()).gone, None);

    let code = Places {
        file: "src/a.rs".into(),
        ..Default::default()
    };
    let n = New::open(code.clone(), n.ask);
    assert_eq!(words(&n), ["after R-1"]);
    assert!(n.follow(code.clone(), Some("R-1")).at.is_some());
    assert_eq!(n.follow(code, None).gone.as_deref(), Some("R-1"));
}

/// <tyr-item id="fa7a14d0-4097-468b-8392-fbb5d63de3e1" type="unittest">
/// New downstream in a source file, with nothing said of its start, starts at its end and
/// offers every place there: after each item and above the code without one, asked for by its line, which follows the
/// code by its name while the file changes, and is sent with the code seen there; once
/// that is gone, or the write was refused, the place is asked for again. A
/// place that names an item has that one's
/// title behind it, a long one cut; a heading's words get none.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
/// </tyr-item>
#[test]
fn new_downstream_in_a_source_file() {
    let source = |line: usize| {
        let chapter = |name: &str, line: usize, item: Option<&str>| Chapter {
            heading: None,
            code: (line > 0).then(|| tyr_core::api::place::Code {
                name: name.to_string(),
                from: line,
                line,
                text: format!("{name}() {{"),
                twice: false,
                test: true,
                inside: false,
            }),
            parts: (item.into_iter())
                .map(|n| Held::Item {
                    id: format!("id-{n}"),
                    name: n.to_string(),
                    level: None,
                })
                .collect(),
        };
        file(Outline {
            file: "tests/a.rs".into(),
            source: true,
            start: None,
            chapters: vec![
                chapter("fn a", 4, Some("T-1")),
                chapter("fn b", line, None),
                chapter("", 0, None),
            ],
        })
    };
    let ask = Ask::Down {
        id: "id-R-1".into(),
        name: "R-1".into(),
        link: "verifies".into(),
        read: "h".into(),
    };
    let n = New::open(source(9), ask);
    assert_eq!(words(&n), ["after T-1", "above fn b", "at the end of a.rs"]);
    assert_eq!(n.args(), json!({"file": "tests/a.rs"}));
    let above = New {
        at: n.offered().into_iter().nth(1).map(|(at, _)| at),
        ..n
    };
    assert_eq!(
        above.args(),
        json!({"file": "tests/a.rs", "line": 9, "expected": "fn b() {"})
    );
    // Refused, or that code gone: asked for again, whatever else changes.
    let refused = New {
        at: None,
        ..above.clone()
    };
    assert_eq!(refused.follow(source(12), Some("R-1")).at, None);
    assert_eq!(above.follow(source(0), Some("R-1")).at, None);
    // Another file typed, which had no places until it was read: its end, as ever.
    let mut other = above.clone();
    other.file.outline = None;
    assert_eq!(other.follow(source(0), Some("R-1")).at, Some(Spot::End));
    let later = above.follow(source(12), Some("R-1"));
    assert_eq!(
        later.args(),
        json!({"file": "tests/a.rs", "line": 12, "expected": "fn b() {"})
    );

    let title = |n: &str| match n {
        "T-1" => Some("Too hot".to_string()),
        "T-2" => Some("x".repeat(70)),
        _ => None,
    };
    assert_eq!(with_title("after T-1", title), "after T-1 · Too hot");
    assert_eq!(
        with_title("under Limits, after T-1", title),
        "under Limits, after T-1 · Too hot"
    );
    assert_eq!(with_title("under T-1", title), "under T-1");
    assert_eq!(with_title("above fn b", title), "above fn b");
    let long = with_title("before T-2", title);
    assert!(long.ends_with("x…") && long.chars().count() == 73, "{long}");
}

/// <tyr-item id="74b444fa-5689-4679-ac2b-8c487a1058fb" type="unittest">
/// A new item in a document to be named starts in the folder its type's paths name, says
/// what is wrong with a file while it is typed (outside the project, not one its type may
/// be in, naming where that may be and which types may), and asks for the title of a
/// document it makes, also that of New downstream, sent in the same `create`; it can be started where every type has
/// `paths` too, and is offered on every page without a document; not of one that is there, nor of a source
/// file. Its draft goes on wherever it was asked for, one kept before it had a document's title too.
/// <tyr-link type="verifies" target="48b73bb8-2068-4f84-b378-bfb086bc5b08"></tyr-link>
/// </tyr-item>
#[test]
fn a_first_document_is_asked_for() {
    let m = json!({
        "files": [{"name": "markdown", "extensions": [".md"]}, {"name": "rust", "extensions": [".rs"]}],
        "items": [
            {"name": "need", "files": ["markdown"], "paths": ["reqs/system/**"]},
            {"name": "plan", "files": [], "paths": ["docs/plan.md"]},
            {"name": "spec", "files": [], "paths": ["reqs/*-spec.md"]},
            {"name": "note", "files": [], "paths": []},
            {"name": "test", "files": ["rust"], "paths": []}
        ]
    });
    assert_eq!(document_types(&m), ["need", "plan", "spec", "note"]);
    // Every type kept to a folder: none may be in just any document.
    let kept = json!({"files": m["files"], "items": [m["items"][0]]});
    assert!(types_for(&kept, DOCUMENT).is_empty());
    assert_eq!(document_types(&kept), ["need"]);
    let starts = include_str!("../new_item.rs");
    let starts = &starts[starts.find("fn starts()").unwrap()..];
    assert!(starts[..300].contains("document_types(m)"));
    for page in [
        include_str!("../../views/overview.rs"),
        include_str!("../../views/document.rs"),
        include_str!("../../shell/navigator.rs"),
    ] {
        assert!(page.contains("crate::itemize::start"));
    }
    assert_eq!(start_file_in(&m, "need"), "reqs/system/requirements.md");
    assert_eq!(start_file_in(&m, "plan"), "docs/plan.md");
    assert_eq!(start_file_in(&m, "spec"), "");
    assert_eq!(start_file_in(&m, "note"), "");
    let note = |ty: &str, f: &str| file_note(&m, ty, f);
    for ok in ["reqs/system/a.md", "./reqs/x/../system/A.MD", ""] {
        assert_eq!(note("need", ok), None, "{ok}");
    }
    assert_eq!(note("need", "reqs/system").map(|n| n.1), Some(false));
    assert_eq!(note("need", "reqs/v1.2/").map(|n| n.1), Some(false));
    for out in ["../a.md", "reqs/../../a.md"] {
        assert!(note("need", out).unwrap().0.contains("Outside the project"));
    }
    assert!(note("need", "/tmp/a.md").unwrap().0.contains("within"));
    assert_eq!(
        note("need", "a.md").unwrap().0,
        "No need may be in this file, only in markdown files at reqs/system/**; note may"
    );
    let unknown = "No note may be in this file: tyr reads no items from such a file";
    assert_eq!(note("note", "a.txt"), Some((unknown.to_string(), true)));

    let new = |file: &str, fresh| {
        let file = Places {
            file: file.into(),
            fresh,
            ..Default::default()
        };
        New::open(file, Ask::File)
    };
    let n = new("reqs/system/a.md", true);
    assert!(n.makes_document() && !n.reading());
    assert_eq!(n.args(), json!({"file": "reqs/system/a.md"}));
    assert_eq!(words(&n), ["in a.md, a new file"]);
    assert!(!new("src/a.rs", true).makes_document());
    // New downstream asks for the file too.
    let down = Ask::Down {
        id: "id-R-1".into(),
        name: "R-1".into(),
        link: "refines".into(),
        read: "h".into(),
    };
    assert!(New::open(n.file.clone(), down).makes_document());
    let unread = new("reqs/system/a.md", false);
    assert!(unread.reading() && !unread.makes_document());
    let there = New::open(file(outline(&[(1, "Needs", 1, &[])])), Ask::File);
    assert!(!there.reading() && !there.makes_document());
    // Gone meanwhile, it is not made anew, however often it is read; typed again, it is new.
    let none = |file: &str| Places {
        file: file.into(),
        fresh: true,
        ..Default::default()
    };
    let path = there.file.file.clone();
    let mut gone = there.follow(none(&path), None).follow(none(&path), None);
    assert!(!gone.reading() && !gone.makes_document());
    let why = format!("{path} is gone: choose another");
    assert_eq!(gone.file.refused, Some(why));
    assert!(
        there
            .follow(there.file.clone(), None)
            .file
            .refused
            .is_none()
    );
    gone.type_file("x.md");
    gone.type_file(&path);
    assert!(gone.follow(none(&path), None).file.fresh);
    assert!(n.same(&there));
    let a = json!({"type": "need", "file": "reqs/a.md", "doc_title": "Our needs", "title": "Dry"});
    assert_eq!(
        command(&a, &|id: &str| id.to_string(), &Value::Null),
        "tyr create need reqs/a.md --doc-title 'Our needs' --title Dry"
    );
    let old = json!({"new": n, "page": null, "host": "", "opener": "", "title": "", "text": "",
        "ty": "need", "answered": false, "values": [], "per_item": [], "links": [],
        "file_typed": false, "far": []});
    let old = serde_json::from_value::<Kept>(old).unwrap();
    assert_eq!((old.doc_title.as_str(), old.seen), ("", Default::default()));
    // One downstream of an item: the version it was asked for from is not known.
    let down = json!({"Down": {"id": "i", "name": "S-1", "link": "refines"}});
    let down = serde_json::from_value::<Ask>(down).unwrap();
    assert!(matches!(down, Ask::Down { read, .. } if read.is_empty()));
}

/// <tyr-item id="a79abb51-9d3f-459d-9a8d-b9a239db9f32" type="unittest">
/// New downstream goes to its file's end, named in the core's words, also when the
/// file is new or a source file, and sends that file.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn new_downstream_goes_to_the_end_of_its_file() {
    let ask = Ask::Down {
        id: "id-S-1".into(),
        name: "S-1".into(),
        link: "refines".into(),
        read: "h".into(),
    };
    let n = New::open(file(outline(&[(2, "Limits", 5, &["R-1"])])), ask.clone());
    assert_eq!(n.title(), "New item downstream of S-1");
    assert!(words(&n)[0].starts_with("at the end of a.md, under Limits"));
    assert_eq!(n.args(), json!({"file": "reqs/a.md"}));
    let new = Places {
        file: "reqs/new.md".into(),
        fresh: true,
        ..Default::default()
    };
    assert_eq!(
        words(&New::open(new.clone(), ask.clone())),
        ["in new.md, a new file"]
    );
    let code = Places {
        file: "src/a.rs".into(),
        ..Default::default()
    };
    let n = New::open(code, ask);
    assert_eq!(words(&n), ["at the end of a.rs"]);
    assert_eq!(n.follow(new, None).at, Some(Spot::End));
}

/// <tyr-item id="b4990909-d211-48e2-b79d-e08021015c31" type="unittest">
/// The form of a new item in a source file opens where the server says it starts, New after
/// as New downstream and New item in a file, with every place of the file to choose from;
/// the place sent is the function shown, with its line as read. It follows that function
/// when the file changes, wherever a new item would start by then, and is asked for again
/// once the function is gone or has an item. Another file, or another type, starts anew,
/// but a place the user chose stays with another type, and a draft keeps the one it had.
/// Of two that read the same, the one chosen is shown so also after they changed places.
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_test_starts_where_the_server_says() {
    use tyr_core::api::place::Code;
    // Functions with their line and item; where a new item starts, for which type.
    let source = |fns: &[(&str, usize, Option<&str>)], start: usize, ty: &str| {
        let mut chapters: Vec<Chapter> = (fns.iter())
            .map(|&(name, line, item)| Chapter {
                heading: None,
                code: Some(Code {
                    name: name.to_string(),
                    from: line,
                    line,
                    text: format!("{name}() {{"),
                    twice: false,
                    test: true,
                    inside: false,
                }),
                parts: (item.into_iter())
                    .map(|n| Held::Item {
                        id: format!("id-{n}"),
                        name: n.to_string(),
                        level: None,
                    })
                    .collect(),
            })
            .collect();
        chapters.push(Chapter {
            heading: None,
            code: None,
            parts: Vec::new(),
        });
        Places {
            ty: ty.into(),
            ..file(Outline {
                file: "tests/a.rs".into(),
                source: true,
                chapters,
                start: Some(match start {
                    0 => Spot::End,
                    l => Spot::Line(l),
                }),
            })
        }
    };
    let (id, name) = ("id-T-1".to_string(), "T-1".to_string());
    let link = "verifies".to_string();
    let after = Ask::After {
        id: id.clone(),
        name: name.clone(),
    };
    let read = String::new();
    let down = Ask::Down {
        id,
        name,
        link,
        read,
    };
    let was = [
        ("fn a", 4, Some("T-1")),
        ("fn b", 9, None),
        ("fn c", 14, None),
    ];
    for ask in [after.clone(), down.clone(), Ask::File] {
        let n = New::open(source(&was, 9, ""), ask.clone());
        assert_eq!(n.at, Some(Spot::Line(9)));
        let all = [
            "after T-1",
            "above fn b",
            "above fn c",
            "at the end of a.rs",
        ];
        assert_eq!(words(&n), all);
        let sent = json!({"file": "tests/a.rs", "line": 9, "expected": "fn b() {"});
        assert_eq!(n.args(), sent);
        // Another function would come first now.
        let more = [
            was[0],
            ("fn new", 7, None),
            ("fn b", 12, None),
            ("fn c", 17, None),
        ];
        let later = n.follow(source(&more, 7, ""), Some("T-1"));
        assert_eq!(later.args()["line"], 12);
        let taken = [was[0], ("fn b", 12, Some("T-2")), was[2]];
        for now in [&taken[..], &[was[0], was[2]][..]] {
            let asked = n.follow(source(now, 14, ""), Some("T-1"));
            assert_eq!(asked.at, None, "{ask:?}");
            assert_eq!(asked.follow(source(now, 14, ""), Some("T-1")).at, None);
        }
    }
    // The item it was asked for from gone: the function shown stays.
    let n = New::open(source(&was, 9, ""), after);
    let gone = n.follow(source(&[("fn a", 4, None), was[1], was[2]], 4, ""), None);
    assert_eq!(
        (gone.at, gone.gone.as_deref()),
        (Some(Spot::Line(9)), Some("T-1"))
    );
    // The file typed, not read yet; then another type.
    let mut typed = New::open(Places::default(), down);
    typed.go_to(Places {
        file: "tests/a.rs".into(),
        ..Default::default()
    });
    // Not written before its places are there: it would go to the end.
    assert!(typed.reading());
    let read = typed.follow(source(&was, 9, "test"), Some("T-1"));
    assert!(!read.reading());
    assert_eq!(read.at, Some(Spot::Line(9)));
    // The same name pasted over it: nobody would read it again. Another one is read.
    let mut pasted = read.clone();
    pasted.type_file(" tests/a.rs\n");
    assert_eq!(pasted, read);
    pasted.type_file("tests/b.rs");
    assert!(pasted.reading() && pasted.file.file == "tests/b.rs");
    assert_eq!(
        read.follow(source(&was, 0, "part"), Some("T-1")).at,
        Some(Spot::End)
    );
    let chosen = New {
        at: Some(Spot::Line(14)),
        ..read.clone()
    };
    let part = chosen.follow(source(&was, 0, "part"), Some("T-1"));
    assert_eq!(part.at, Some(Spot::Line(14)));
    // Two that read the same change places: the words stay, another of them is chosen.
    let equal = |a: usize, b: usize| {
        let mut now = source(
            &[("fn o", a.min(b), None), ("fn o", a.max(b), None)],
            4,
            "test",
        );
        let codes = now.outline.iter_mut().flat_map(|o| &mut o.chapters);
        for c in codes.filter_map(|c| c.code.as_mut()) {
            c.twice = true;
            c.text = format!("mod {} {{\nfn o() {{", if c.line == a { "a" } else { "b" });
        }
        now
    };
    let n = New {
        at: Some(Spot::Line(14)),
        ..New::open(equal(4, 14), Ask::File)
    };
    let swapped = n.follow(equal(14, 4), None);
    assert_eq!((n.shown().1, swapped.shown().1), (Some(1), Some(0)));
    assert_eq!(n.shown().0, swapped.shown().0);
    // A draft gone on with has the place it was left with: it is read for the same type.
    let left: New = serde_json::from_value(json!(read.to_keep())).unwrap();
    let on = left.follow(source(&was, 14, "test"), Some("T-1"));
    assert_eq!(on.at, Some(Spot::Line(9)));
    let code = include_str!("../new_item.rs");
    let go_on = &code[code.find("\nfn go_on(").unwrap()..];
    let go_on = &go_on[..go_on.find("\n}\n").unwrap()];
    assert!(go_on.contains("places_for(&file, k.new.wanted(&k.new.file.ty))"));
}

/// <tyr-item id="e620ae7e-31c7-46bd-a555-022c4a25663b" type="unittest">
/// New downstream offers the types in the order the server gave as the form was opened,
/// also after a change on disk, with those the model got since last; each type starts in
/// the file given for it, none without one.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
/// </tyr-item>
#[test]
fn new_downstream_offers_the_likeliest_first() {
    let ask = Ask::Down {
        id: "id-S-1".into(),
        name: "S-1".into(),
        link: "verifies".into(),
        read: "h".into(),
    };
    let way = |t: &str, l: &str, file: Option<&str>| Way {
        item_type: t.into(),
        link: l.into(),
        down: false,
        file: file.map(str::to_string),
    };
    let n = New {
        ways: vec![
            way("test", "verifies", Some("t.py")),
            way("sw", "refines", Some("sw.md")),
            way("record", "reviews", None),
        ],
        ..New::open(file(outline(&[])), ask)
    };
    let pair = |t: &str, l: &str| (t.to_string(), l.to_string());
    let may = vec![
        pair("record", "reviews"),
        pair("decision", "decides"),
        pair("sw", "refines"),
        pair("test", "verifies"),
    ];
    let n = n.follow(file(outline(&[(2, "Limits", 5, &["R-1"])])), None);
    let types: Vec<String> = n.in_order(may).into_iter().map(|(t, _)| t).collect();
    assert_eq!(types, ["test", "sw", "record", "decision"]);
    assert_eq!(n.down_file("sw"), "sw.md");
    assert_eq!(n.down_file("record"), "");
    assert_eq!(n.down_file("decision"), "");
}

/// <tyr-item id="d08c291f-e20e-453e-bd21-f03cf4664560" type="unittest">
/// The form of a new item, and that of several items of chosen texts, show the command that
/// `form_commands_do_what_the_forms_do` runs: every text whole, with its line breaks and quotes,
/// one that begins with `-` or is only that, a value that begins with `@`, and of several items
/// each. On Windows the latter names a file, as before.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn the_command_holds_every_text_whole() {
    let (forms, name) = crate::effects::form_commands("create");
    let shown = |a: &Value| match a["items"].as_array() {
        Some(items) => items_command("req", "reqs.md", items),
        None => command(a, &name, &crate::effects::form_model()),
    };
    for (a, shown_then) in &forms {
        assert_eq!(shown(a), *shown_then);
    }
    let (several, _) = forms.last().unwrap();
    assert_eq!(
        tyr_core::shell::as_on_windows(|| shown(several)),
        "tyr create req reqs.md --from items.json   (2 items)"
    );
}
