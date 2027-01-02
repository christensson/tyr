//! The tests of `form.rs`.

use super::*;

/// <tyr-item id="bb15fc5a-0eaf-4ed6-83dd-b5cc1c894ca2" type="unittest">
/// The commands shown are for the shells of the computer the server runs on: each greeting
/// says whether that is Windows, before anything is drawn from it. For any other a word is
/// quoted as it was, `#` being no reason to.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn commands_are_for_the_servers_shells() {
    for code in [
        include_str!("../../main.rs"),
        include_str!("../../state.rs"),
    ] {
        let set = code
            .find("tyr_core::shell::set_windows(h.windows);")
            .unwrap();
        let after = code[set..].lines().nth(1).unwrap();
        assert!(after.contains("hello.set(Some(h));"), "{after}");
    }
    if !cfg!(windows) {
        assert_eq!(shell_word("a#b,c=%"), "a#b,c=%");
        assert_eq!(shell_word("it's $5"), "'it'\\''s $5'");
        assert_eq!(shell_word(""), "''");
    }
}

/// <tyr-item id="4885274c-fde3-4459-8f13-e1c7b2e20f79" type="unittest">
/// The other fields of a new item have the controls their kinds need: a choice that
/// starts on none and may go back to it, a box per value of several, an area for text of
/// several lines, which keeps an empty first line, and a line that says what it takes;
/// a required one starts on a choice to make. A value held that the model has no longer is
/// shown as such, chosen or ticked, never another in its place. They come after everything asked for, a
/// refusal about one unfolds them, and a click in one is none on a reference.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn other_fields_have_their_controls() {
    let m = json!({"items": [{"name": "req", "fields": [
        {"name": "asil", "type": "enum", "values": ["qm", "a"], "required": true},
        {"name": "status", "type": "enum", "values": ["draft", "ok"]},
        {"name": "markets", "type": "enum", "values": ["eu", "us"], "multiple": true},
        {"name": "why", "type": "markdown"},
        {"name": "speed", "type": "float"},
        {"name": "tags", "type": "string", "multiple": true},
        {"name": "part", "type": "pattern", "regex": "P-\\d+"}
    ]}]});
    let f = asked(&m, "req");
    let row = |k: usize, now: &str| field_row_in(&f[k], "Name", &|v| v.to_uppercase(), now);
    assert!(row(0, "").contains("<select required class=\"unchosen\""));
    assert!(row(0, "").contains("selected disabled>Choose…"));
    let one = row(1, "ok");
    assert!(one.contains("<option value=\"\">None</option>"), "{one}");
    assert!(one.contains("<option value=\"ok\" selected>OK</option>"));
    assert!(!row(1, "").contains("unchosen") && !row(1, "").contains("required"));
    let several = row(2, "us");
    assert_eq!(several.matches("type=\"checkbox\"").count(), 2);
    assert!(several.contains("value=\"us\" checked>US"), "{several}");
    // The browser shows the first choice where none is selected.
    let gone = row(0, "d<");
    assert!(gone.contains("class=\"unchosen\" aria-invalid=\"true\""));
    assert!(
        gone.contains("value=\"d&lt;\" selected disabled>d&lt;: no longer in the model<"),
        "{gone}"
    );
    assert_eq!(gone.matches(" selected").count(), 1);
    let gone = row(1, "final");
    assert!(gone.contains(">None</option><option value=\"final\" selected disabled>final: no"));
    let gone = row(2, "eu,cn");
    assert_eq!(gone.matches(" checked>").count(), 2, "{gone}");
    assert!(gone.contains("value=\"cn\" checked>cn: no longer in the model<"));
    assert!(row(3, "\nA <b>").contains(">\n\nA &lt;b&gt;</textarea>"));
    assert!(row(4, "").contains("placeholder=\"a number, such as 2.5\""));
    assert!(row(5, "").contains("several, separated by commas"));
    assert!(row(6, "P-1").contains("placeholder=\"as P-\\d+\" value=\"P-1\""));

    let code = include_str!("../form.rs");
    let at = |what: &str| code.find(what).unwrap_or_else(|| panic!("no {what}"));
    // The document reads a click on that attribute as one on a reference to an item.
    assert!(!code.contains(concat!("data-", "item=")));
    assert!(at("{crate::effects::part(far_rows)}\n") < at("inner_html=more>"));
    let show = &code[at("fn show_answer(")..];
    assert!(show.find("closest(\"details\")") < show.find("keyboard::give(&e)"));
}

/// <tyr-item id="a75f8563-29ea-4a4d-b38b-ffae663bf283" type="unittest">
/// The form sends the links chosen once for several new items as not reviewed, and those of
/// one item as reviewed.
/// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
/// </tyr-item>
#[test]
fn links_for_several_items_wait() {
    let code = include_str!("../form.rs");
    let sends = concat!(r#""link": link, "unrev"#, r#"iewed": n > 1}"#);
    assert_eq!(code.matches(sends).count(), 1);
}

/// <tyr-item id="feed68f6-1526-4d5d-96ea-72ffb35b5c9e" type="unittest">
/// Each link sent with a new item names the version its target was chosen at, in the order of
/// the links, also of an item of another project; one whose version is not known, as in a draft
/// of an earlier tyr, names none.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn each_link_names_the_version_chosen() {
    let mut seen = crate::finder::Seen::default();
    seen.chosen("lib:2", "h2");
    seen.chosen("1", "h1");
    let a = json!({"link": ["refines=1", "tests=3", "refines=lib:2"]});
    assert_eq!(links_read(&a, &seen), json!(["h1", "", "h2"]));
    assert_eq!(links_read(&json!({"items": []}), &seen), json!([]));
    let code = include_str!("../form.rs");
    // Last: what the item is like takes links of its own out.
    let at = |s: &str| code.find(s).unwrap();
    assert!(at("like::args(l, f, beside") < at("links_read(&a, s)"));
}

/// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c837" type="unittest">
/// The target of the item a new one is like stands first; several of one type are one
/// choice, also of another project's items. A form that is like none is unchanged by it.
/// <tyr-link type="verifies" target="3c4fdbd8-6ae7-41e6-b349-ac5a48d8411d"></tyr-link>
/// </tyr-item>
#[test]
fn links_as_the_original_are_offered() {
    let choice = |far: bool| LinkChoice {
        name: "refines".into(),
        targets: match far {
            true => Vec::new(),
            false => vec![("a".into(), "A".into()), ("b".into(), "B".into())],
        },
        near: None,
        start: None,
        to: vec!["sys".into()],
        far,
        optional: None,
    };
    let mut one = choice(false);
    one.own("b".into(), "B".into());
    assert!(one.reaches("a") && one.reaches("b"));
    let row = link_row(&one, Some("b"));
    assert!(row.contains("Choose…</option><option value=\"b\" selected>B<"));
    let mut two = choice(false);
    two.own("a,b".into(), "A, B".into());
    let row = link_row(&two, Some("a,b"));
    assert!(row.contains("<option value=\"a,b\" selected>A, B<") && two.reaches("a"));
    let mut far = choice(true);
    far.own("p/q:a".into(), "p/q:A".into());
    assert!(far.far && far.targets.is_empty());
    far.own("p/q:a,p/q:b".into(), "p/q:A, p/q:B".into());
    assert!(!far.far && far.reaches("p/q:a,p/q:b"));
}

/// <tyr-item id="37c39d0c-733a-4038-ac7e-9270ebefa4a7" type="unittest">
/// A required link starts on nothing chosen, the target that the nearest item of the type
/// in the document has first, once and named as that item's; without such an item, or none
/// with that link, the targets as they are, never an obsolete one. Asked for downstream it
/// starts on that item. One with nothing to link to says so instead of asking.
/// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn a_required_link_is_suggested_or_asked() {
    use crate::state::{Index, Row, RowLink};
    let row = |id: &str, ty: &str, to: Option<&str>| Row {
        id: id.into(),
        key: Some(id.to_uppercase()),
        ty: ty.into(),
        title: Some("T".into()),
        file: "a.md".into(),
        line: 1,
        end_line: None,
        status: None,
        status_otherwise: false,
        links: (to.into_iter())
            .map(|t| RowLink {
                ty: "refines".into(),
                target: t.into(),
                project: None,
            })
            .collect(),
        hash: String::new(),
        obsolete: false,
        names: Vec::new(),
    };
    let rows = vec![
        row("s1", "sys", None),
        row("s2", "sys", None),
        row("r1", "req", Some("s1")),
        row("r2", "req", Some("s2")),
        row("r3", "req", None),
        row("r4", "req", Some("s3")),
        Row {
            obsolete: true,
            ..row("s3", "sys", None)
        },
    ];
    let idx = Index::new(rows, Default::default(), 1);
    let m = json!({"links": [
        {"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true},
        {"name": "about", "from": ["req"], "to": ["plan"], "require_outgoing": true},
        {"name": "relates", "from": [], "to": []}
    ]});
    assert!(link_rules(&m, "sys").is_empty());
    let near = |ids: &[(&str, &str)]| -> LinkChoice {
        let near: Vec<(String, String)> = ids
            .iter()
            .map(|(i, t)| (i.to_string(), t.to_string()))
            .collect();
        let mut c = link_choices_in(&idx, &near, "req", link_rules(&m, "req"));
        assert_eq!((c.len(), c[1].targets.len()), (2, 0));
        assert!(link_row(&c[1], None).contains("no item to link to yet"));
        c.remove(0)
    };
    let c = near(&[("s1", "sys"), ("r3", "req"), ("r2", "req"), ("r1", "req")]);
    let as_r2 = Near {
        target: "s2".into(),
        of: "R2".into(),
    };
    assert_eq!((c.near.as_ref(), &c.start), (Some(&as_r2), &None));
    let ids =
        |c: &LinkChoice| -> Vec<String> { c.targets.iter().map(|(id, _)| id.clone()).collect() };
    assert_eq!(ids(&c), ["s2", "s1"]);
    let row = link_row(&c, c.start.as_deref());
    assert!(
        row.contains("selected disabled>Choose…</option><option value=\"s2\">S2 T (as R2)<"),
        "{row}"
    );
    assert_eq!(row.matches("(as ").count(), 1);
    // Downstream: the item it was asked for from, chosen; the neighbour's after it.
    let mut down = near(&[("r2", "req")]);
    down.prefer("s1");
    assert_eq!(
        (down.start.as_deref(), ids(&down)[0].as_str()),
        (Some("s1"), "s1")
    );
    let row = link_row(&down, down.start.as_deref());
    assert!(!row.contains("unchosen") && row.contains("value=\"s1\" selected>S1 T<"));
    // One the link may not reach is not chosen.
    down.prefer("s3");
    assert_eq!(down.start.as_deref(), Some("s1"));
    // Only that is ever chosen for the user.
    let code = include_str!("../form.rs");
    let code = &code[..code.find("#[cfg(test)]").unwrap()];
    assert!(code.contains("kept.map(|(_, x)| x.clone()).or(l.start)?;"));
    let ids = [("r3", "req"), ("s1", "sys"), ("r4", "req")];
    for none in [
        near(&[]),
        near(&ids[..1]),
        near(&ids[1..2]),
        near(&ids[2..]),
    ] {
        assert_eq!((none.near.as_ref(), none.targets.len()), (None, 2));
        let row = link_row(&none, None);
        assert!(
            row.contains("unchosen") && row.contains("selected disabled>Choose…"),
            "{row}"
        );
    }
    // Above first, the last one of them nearest; then below.
    let items = [("a", 0), ("b", 1), ("c", 2)].map(|(i, k)| (i.to_string(), "req".to_string(), k));
    let (n, above) = nearest(&items, 1);
    let ids: Vec<&str> = n.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!((ids, above), (vec!["b", "a", "c"], true));
    assert!(!nearest(&items[2..], 0).1);
}

/// <tyr-item id="d8e13b12-7a16-48a1-93c8-50692d371f50" type="unittest">
/// A required link whose rule reaches another project's types is asked for with a box
/// that finds its items there, what the nearest item of the type links to first, its
/// project kept, and nothing chosen; a rule that excuses some items is offered and may stay empty. A
/// target in another project is not taken for a deleted one, and where none can be
/// found the form says why.
/// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_into_another_project_is_asked() {
    use crate::state::{Index, Row, RowLink};
    let mut r1 = Row::test("r1", "R-1", "a.md", 1, &[]);
    r1.links = vec![RowLink {
        ty: "satisfies".into(),
        target: "p1".into(),
        project: Some("demo/pump".into()),
    }];
    let mut r2 = Row::test("r2", "R-2", "a.md", 9, &[("mixed", "r1")]);
    r2.links.push(RowLink {
        ty: "mixed".into(),
        target: "p2".into(),
        project: Some("demo/pump".into()),
    });
    let idx = Index::new(vec![r1, r2], Default::default(), 1);
    let except = json!({"severity": "error", "except": [{"items": "x", "reason": "y"}]});
    let m = json!({"links": [
        {"name": "satisfies", "from": ["req"], "to": ["demo/pump:prd"], "require_outgoing": true},
        {"name": "mixed", "from": ["req"], "to": ["req", "demo/pump:*"], "require_outgoing": except},
        {"name": "refines", "from": ["req"], "to": ["req"], "require_outgoing": except},
        {"name": "wanted", "from": ["req"], "to": ["demo/pump:prd"], "require_outgoing": "warn"},
        {"name": "asked", "from": ["req"], "to": ["demo/pump:prd"],
          "require_outgoing": {"severity": "warn", "except": []}}
    ]});
    let near = [("r1", "req"), ("r2", "req")].map(|(i, t)| (i.to_string(), t.to_string()));
    let c = link_choices_in(&idx, &near, "req", link_rules(&m, "req"));
    let short: Vec<(&str, bool, bool, Option<&str>)> = (c.iter())
        .map(|l| {
            let near = l.near.as_ref().map(|n| n.target.as_str());
            (l.name.as_str(), l.far, l.optional.is_some(), near)
        })
        .collect();
    assert!(c.iter().all(|l| l.start.is_none()));
    assert_eq!(
        short,
        [
            ("satisfies", true, false, Some("demo/pump:p1")),
            ("mixed", true, true, Some("r1")),
            ("refines", false, true, None),
        ]
    );
    let row = link_row(&c[2], None);
    assert!(row.contains("<option value=\"\">None</option>") && row.contains(NOT_NEEDED));
    // One that another link can stand in for is needed, that or the other.
    let rule = |v: Value| beside_optional("verifies", &v);
    let any = json!(["verifies", "verifies_part"]);
    assert_eq!(
        rule(json!({"severity": "error", "any_of": any})).unwrap(),
        "this or verifies_part is needed"
    );
    assert_eq!(
        rule(json!({"any_of": any, "except": [{"items": "x", "reason": "y"}]})).unwrap(),
        "this or verifies_part; not every item needs one"
    );
    assert_eq!(rule(except.clone()).unwrap(), NOT_NEEDED);
    assert!(rule(json!(true)).is_none());
    assert!(
        !row.contains("required") && !row.contains("unchosen"),
        "{row}"
    );
    assert_eq!(none_to_link(&[]), "no item to link to yet: link it later");
    assert_eq!(
        none_to_link(&["demo/pump".into()]),
        "not available: demo/pump; link it later"
    );
    let code = include_str!("../form.rs");
    assert!(code.contains("!t.contains(':') && i.find(t).is_none_or("));
}

/// <tyr-item id="3372fb46-1385-45ee-a341-b7c1dbe914f2" type="unittest">
/// Nothing typed in the form goes without a word: Escape and Cancel both close through
/// one question, another form or editor of the text asks first whether the form is in the
/// way, the document is not read again while it is open, and a refused write is said in
/// the form, the keyboard at the field it names. In Browse the form is drawn once, before what a change to the project
/// draws again, and another item looked at meanwhile offers to continue it.
/// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_typed_is_kept() {
    let code = include_str!("../form.rs");
    let code = &code[..code.find("#[cfg(test)]").unwrap()];
    let choosing = include_str!("../../itemize.rs");
    let close = &code[code.find("let close = move || {").unwrap()..];
    let close = &close[..close.find("};").unwrap()];
    assert!(
        close.contains("typed() && !armed.get_untracked()"),
        "{close}"
    );
    assert_eq!(code.matches("close();").count(), 1);
    assert!(code.contains("Some(\"cancel\") => close(),"));
    let choose = &choosing[choosing.find("fn choose(").unwrap()..];
    assert!(choose[..choose.find("\n}\n").unwrap()].contains("if in_the_way()"));
    assert!(code.contains("write_boxed(\"create\""));
    // Leaving a field is no new answer: it neither takes the question back nor the reason.
    let given = &code[code.find("let given = move").unwrap()..];
    assert!(
        given.find("ev.type_() == \"change\"").unwrap() < given.find("armed.set(false)").unwrap()
    );
    // The keyboard goes to the field a refusal names.
    let about = |m: &str| super::about(m, "d/new.xyz");
    let key = about("field 'key' does not match 'SW-[0-9]+'");
    assert_eq!(key, "[data-value=\"key\"], [data-own=\"key\"]");
    assert_eq!(about("the title is given twice: …"), "[data-title]");
    assert_eq!(
        about("d/new.xyz is not a file type the model knows"),
        "[data-file]"
    );
    assert_eq!(
        about("'../a.md' is a link to a file outside the project"),
        "[data-file]"
    );
    // Other code stands where the item was to go: where is asked again.
    let moved = "line 9 of d/new.xyz changed since it was read: it holds `a` now, not `b`";
    assert_eq!(about(moved), "[data-place]");
    let refused = &code[code.find("other_code_there(&e.kind").unwrap()..];
    assert!(refused.find("n.at = None;").unwrap() < refused.find("show_answer(").unwrap());
    // About nothing it asks for: the keyboard stays where it is.
    assert_eq!(about("no item has the title"), "");
    // Closed, a form leaves nothing for the next: neither Make items' title.
    let new = include_str!("../new_item.rs");
    let close = &new[new.find("fn close_form()").unwrap()..];
    assert!(close.contains("state.form.set(false);\n        forget();"));
    let document = crate::views::SOURCE;
    let busy = &document[document.find("fn busy(&self)").unwrap()..];
    assert!(busy[..busy.find("\n    }").unwrap()].contains("crate::itemize::open()"));
    assert!(document.contains("on:click=move |_| if !crate::itemize::in_the_way() {"));
    let browse = &document[document.find("pub(super) fn browse()").unwrap()..];
    let page = browse.find("return new_item_page();").unwrap();
    assert!(page < browse.find("x.find(&i).cloned())) else {\n").unwrap());
    for view in ["pub(super) fn browse()", "pub(super) fn document()"] {
        let v = &document[document.find(view).unwrap()..];
        let v = &v[..v.find("\n}\n").unwrap()];
        assert!(v.contains("{crate::itemize::unfinished()}"), "{view}");
    }
}

/// <tyr-item id="e0bd15d6-a054-4a1d-8131-1f65e8edcc8a" type="unittest">
/// The model changed on disk draws the form again and nothing else, saying so where it
/// asks for something else; the keyboard stays at its letter, also where a part of the
/// form is drawn again, and only a form that opens, or comes back, is given it.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
/// </tyr-item>
#[test]
fn the_form_follows_the_model() {
    let model = |part: &str, other: &str| {
        json!({
            "items": [
                {"name": "req", "fields": [
                    {"name": "part", "type": "enum", "values": [part], "required": true}
                ]},
                {"name": "sys", "fields": [{"name": other, "type": "string"}]}
            ],
            "links": [{"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true}]
        })
    };
    let asks = |m: &Value| questions(m, "reqs/a.md", "req");
    let was = asks(&model("ccc", "note"));
    assert_eq!(
        (was.1[0].name.as_str(), was.2[0].name.as_str()),
        ("part", "refines")
    );
    assert_ne!(was, asks(&model("ddd", "note")));
    // Another type's field is nothing to say.
    assert_eq!(was, asks(&model("ccc", "remark")));

    let code = include_str!("../form.rs");
    let code = &code[..code.find("#[cfg(test)]").unwrap()];
    let form = &code[code.find("pub fn form_body()").unwrap()..];
    let form = &form[..form.find("\n}\n").unwrap()];
    let at = |s: &str| form.find(s).unwrap_or_else(|| panic!("{s}"));
    assert!(at("store().model.get();") < at("untrack(|| {"));
    assert!(at("crate::keyboard::keep(FORM, true);") < at("let body = body();"));
    assert!(form.contains("if !again {\n                show_form(true);"));
    assert_eq!(code.matches("show_form(true)").count(), 1);
    // Each part set again as HTML that holds a field.
    for part in [
        "let place = move",
        "let controls = move",
        "let more = move",
        "let preview = move",
    ] {
        let c = &code[code.find(part).unwrap_or_else(|| panic!("{part}"))..];
        assert!(
            c[..c.find("\n    };").unwrap()].contains("keyboard::keep(FORM, true);"),
            "{part}"
        );
    }
}

/// <tyr-item id="f72c34a7-1e9e-4442-980b-3a2de20d090a" type="unittest">
/// One form asks for every new item, in the order file, place, type, title, text, then
/// the key, the required fields and the links; its text has the editor of an item's
/// text, in Rich text or Markdown, and offers no heading on the first line; the other
/// fields come last, folded. The item pane has no form of its own.
/// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
/// </tyr-item>
#[test]
fn one_form_for_every_new_item() {
    let code = include_str!("../form.rs");
    let code = &code[..code.find("#[cfg(test)]").unwrap()];
    let head = &code[code.find("let head = is_new.then(").unwrap()..];
    let at = |what: &str| head.find(what).unwrap_or_else(|| panic!("no {what}"));
    let order = [
        "{file_row}",
        "inner_html=place>",
        "inner_html=html>",
        "{text_row(",
        "let controls = move",
        "for n in f.iter().filter(|n| !n.optional)",
        "link_row(&l",
        "let more = move",
    ];
    assert!(order.map(at).is_sorted());
    assert!(at("{type_row}<label") < at("data-title"));
    let text = &code[code.find("fn text_row(").unwrap()..];
    assert!(text.contains("crate::edit::mode_switch("));
    assert!(text.contains("Headings::Below"));
    let edit = include_str!("../../edit.rs");
    let pane = &edit[edit.find("pub fn item_actions(").unwrap()..];
    assert!(pane.contains("crate::itemize::open_beside("));
    assert!(!edit.contains("fn new_item_form("));
}

/// <tyr-item id="755985b3-e185-461b-94f0-26a1e7761fa9" type="unittest">
/// The form's items are the core's plan of the chosen text: each with the lines of its row,
/// at its line of the file, its title and the number its text starts with; what is joined
/// or left out keeps its row between them. The items are sent with the keys shown, and a
/// key that was typed and refused stays in its field.
/// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
/// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn the_form_makes_what_its_rows_show() {
    let text = "It can.\n\nR-5 It can.\nMore.  \n\nA note.\n\nR-6 It shall.\n";
    let part = Part {
        text: text.into(),
        line: 11,
        hash: None,
        blocks: Vec::new(),
    };
    let blocks = tyr_core::markdown::blocks(text);
    let look = Look::new(text, &blocks, &["shall".into()], &|x| {
        x.strip_prefix("R-")
            .is_some_and(|n| n.parse::<u32>().is_ok())
    });
    let rows = look.rows(look.first(&look.splits()));
    let made: Vec<_> = (planned(&part, &rows).into_iter())
        .map(|p| (p.line, p.prose, p.number.unwrap()))
        .collect();
    assert_eq!(
        made,
        [
            (
                13,
                "R-5 It can.\nMore.  \n\nA note.".to_string(),
                "R-5".to_string()
            ),
            (18, "R-6 It shall.".into(), "R-6".into()),
        ]
    );
    let said: Vec<_> = rows.iter().map(|r| r.said().is_none()).collect();
    assert_eq!(said, [false, true, false, true]);

    let code = include_str!("../form.rs");
    let code = code.split("mod tests").next().unwrap();
    let args = code.split("let args = move").nth(1).unwrap();
    assert!(
        args.split("let ")
            .take(12)
            .any(|l| l.contains("item_keys()"))
    );
    let refused = code.split("refused.set((v, e.message))").next().unwrap();
    let kept = "if is_new {\n                            values.update(|x| x.retain(";
    assert!(refused[refused.len() - 200..].contains(kept));
    // Why it was refused stands right below the field, where typing takes it away.
    let label = code
        .split("# counts up{none}</span></label>")
        .nth(1)
        .unwrap();
    assert!(label.find("why_refused(r, &n.name)") < label.find("FromText::No(why)"));
    // Make asks for the keys shown, not for one typed.
    let missing = code.split("filter_map(|x| x.missing").count();
    assert_eq!(
        (
            missing,
            code.matches("item_keys().into_iter().next()").count()
        ),
        (1, 1)
    );
}
