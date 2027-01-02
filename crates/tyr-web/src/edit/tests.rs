//! The tests of `edit.rs`.

use super::*;

/// <tyr-item id="a6e560b0-36a6-40f6-9371-37d6f83fee8e" type="unittest">
/// Only a refusal because the item changed goes with the choice between the two texts: a
/// merge left unresolved in the file, a conflict too, and any other reason stay said.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_choice_answers_only_a_changed_item() {
    let e = |kind: &str, message: &str| ApiError {
        kind: kind.into(),
        message: message.into(),
    };
    let changed = "P-1 changed since it was read (its hash is a, not b); read it again";
    let unresolved = "a.md:3 holds an unresolved merge conflict; resolve it first";
    assert!(item_changed(&e("conflict", changed)));
    assert!(!item_changed(&e("conflict", unresolved)));
    assert!(!item_changed(&e("invalid", "field 'owner': not a name")));
    assert_eq!(refusal(&[], &e("conflict", changed)).2, CHANGED);
    assert_eq!(refusal(&[], &e("conflict", unresolved)).2, unresolved);
}

/// <tyr-item id="8903919e-70b3-4320-9c0c-d4a5cbde7392" type="unittest">
/// The form of the fields offers the title as it is written, where its Markdown makes it
/// differ from the title shown, so that saving another word keeps `\*all\*`.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn a_title_is_offered_as_written() {
    let v = json!({"title": "Keep *all*", "title_source": r"Keep \*all\*"});
    assert_eq!(title_written(&v), r"Keep \*all\*");
    assert_eq!(title_written(&json!({"title": "Range [°C]"})), "Range [°C]");
}

/// <tyr-item id="def6592b-cbf3-409d-b15b-089687cb9a29" type="unittest">
/// The notice after a link was written says that it waits for a review and why, and that Review
/// has it, in place of the check's line that says the same; so for the links of a new item, the
/// first of several with how many more. A link that counts as reviewed is told as before.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_waits_is_said_with_the_reason() {
    let link = |why: Value| {
        let v = json!({"from": {"key": "SW-1"}, "to": {"key": "SYS-2"}, "link_types": ["refines"],
            "changed": true, "to_review": why,
            "findings": ["[unreviewed-link] SW-1 refines SYS-2", "[other] x"]});
        told(&v, "Linked", None)
    };
    assert_eq!(
        link(json!("to be reviewed: it changed since you chose it")),
        ("Linked: SW-1 refines SYS-2, to be reviewed: it changed since you chose it (see Review) — check: [other] x".to_string(), true)
    );
    let (t, _) = link(Value::Null);
    assert!(
        t.starts_with("Linked: SW-1 refines SYS-2 — check: [unreviewed-link]"),
        "{t}"
    );
    let new = |all: Value| {
        told(
            &json!({"key": "SW-9", "file": "a.md", "line": 3, "to_review": all}),
            "Created",
            None,
        )
    };
    let why = "refines SYS-2, to be reviewed: it changed since you chose it";
    assert_eq!(
        new(json!([why])),
        (format!("Created SW-9 at a.md:3; {why} (see Review)"), true)
    );
    let (t, _) = new(json!([why, "tests SYS-3, x", "tests SYS-4, x"]));
    assert!(
        t.ends_with(&format!("; {why} (and 2 more) (see Review)")),
        "{t}"
    );
    assert_eq!(
        new(json!([])),
        ("Created SW-9 at a.md:3".to_string(), false)
    );
}

/// <tyr-item id="24a70b55-34f0-47a3-81a4-751381ea41e3" type="unittest">
/// A link is offered for removal when it is written here: an outgoing one (into another
/// project too) and an incoming one from this project, not one whose item is another
/// project's.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn only_links_written_here_are_removable() {
    let out = json!({"outgoing": true, "item": {"id": "A"}});
    let out_ext =
        json!({"outgoing": true, "project": "lib", "item": {"id": "L", "project": "lib"}});
    let dangling = json!({"outgoing": true, "item": null, "target": "gone"});
    let inc = json!({"outgoing": false, "item": {"id": "B"}});
    let inc_ext = json!({"outgoing": false, "item": {"id": "C", "project": "customer"}});
    assert!(removable(&out));
    assert!(removable(&out_ext));
    assert!(removable(&dangling));
    assert!(removable(&inc));
    assert!(!removable(&inc_ext));
}

/// <tyr-item id="0f4fc61c-deb0-48fc-be5e-0a2b5c520e44" type="unittest">
/// A writable project, an external too, has no read-only reason; an external the model
/// marks `readonly: true` says so with the commands in its own directory, for a link
/// the exact `tyr -C DIR review` command, and one the model no longer lists says that; a
/// `--readonly` server names `--readonly`, for an external too.
/// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
/// </tyr-item>
#[test]
fn read_only_says_why_in_each_case() {
    assert_eq!(
        read_only_reason(true, false, false, "home", None, None),
        None
    );
    // An external is written like the opened project.
    assert_eq!(
        read_only_reason(false, false, false, "ext", None, Some(("A", "B"))),
        None
    );
    let dir = Some("/src/lib");
    let ext = read_only_reason(
        false,
        true,
        false,
        "lib/ext",
        dir,
        Some(("CUS-1", "home:SYS-1")),
    );
    assert_eq!(
        ext.as_deref(),
        Some(concat!(
            "Read-only here: this project's model marks 'lib/ext' `readonly: true` under ",
            "externals; mark the link reviewed with `tyr -C /src/lib review CUS-1 --to ",
            "home:SYS-1`, or change it in its own directory with `tyr -C /src/lib webui`."
        ))
    );
    let ext = read_only_reason(false, true, false, "lib/ext", dir, None).unwrap();
    assert!(
        ext.ends_with("with `tyr -C /src/lib webui`.") && !ext.contains("review"),
        "{ext}"
    );
    assert_eq!(
        read_only_reason(false, true, false, "lib/ext", None, None).as_deref(),
        Some("Read-only here: this project's model no longer lists 'lib/ext' under externals.")
    );
    for (home, server) in [(true, true), (false, true)] {
        assert_eq!(
            read_only_reason(home, true, server, "p", dir, Some(("A", "B"))).as_deref(),
            Some("Read-only: started with --readonly.")
        );
    }
}

/// <tyr-item id="8e65d9c4-aede-4aeb-a87b-6267564bff78" type="unittest">
/// Review's card, the item pane's actions and the keys `e` and `R` say why through the
/// one read-only helper, and Review's intro names (R) only where it can be pressed.
/// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
/// </tyr-item>
#[test]
fn write_controls_say_why_when_read_only() {
    let views = crate::views::SOURCE;
    let card = &views[views
        .find("<section class=\"rcard changed-card\" aria-label")
        .unwrap()..];
    let card = &card[..card.find("rcard-body").unwrap()];
    assert!(card.contains("crate::edit::read_only_why(Some((&item, &target)))"));
    assert!(card.contains("format!(\"{p}:{}\", name(&l[\"target\"]))"));
    assert!(card.contains("read_only_note(why, \"mark-reviewed-note\")"));
    assert!(card.contains("(!writable).then(crate::edit::read_only_badge)"));
    let shell = crate::shell::SOURCE;
    let keys = &shell[shell.find("fn edit_focused() {").unwrap()..];
    let keys = &keys[..keys.find("fn keys() {").unwrap()];
    assert!(keys.contains("crate::edit::say_read_only(None)"), "e");
    assert!(
        keys.contains("crate::edit::say_read_only(Some(\"mark-reviewed-note\"))"),
        "R"
    );
    let edit = include_str!("../edit.rs");
    let actions = &edit[edit.find("pub fn item_actions(").unwrap()..];
    assert!(actions[..400].contains("read_only_note(why, \"actions-note\")"));
    assert!(crate::views::review_intro(true).contains("(R)"));
    assert!(!crate::views::review_intro(false).contains("(R)"));
}

/// <tyr-item id="32dcc139-9bbd-4fed-9b98-e2e78bb0b2ef" type="unittest">
/// An item of another project shown in the item pane offers no write: its actions say
/// where it is with a link to edit it there (to view it, for an external the model marks
/// `readonly: true`), and neither Edit, Add link nor a link's remove are offered.
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[test]
fn another_projects_item_is_edited_there() {
    assert_eq!(
        elsewhere_words("CUS-1", "Customer", Some(false)),
        ("CUS-1 is in Customer: ".to_string(), "edit it there")
    );
    assert_eq!(
        elsewhere_words("CUS-1", "Customer", Some(true)),
        (
            "CUS-1 is in Customer, read-only from here: ".to_string(),
            "view it there"
        )
    );
    assert_eq!(elsewhere_words("CUS-1", "c/x", None).1, "");
    let edit = include_str!("../edit.rs");
    let body = |name: &str| {
        let at = edit.find(name).unwrap();
        &edit[at..at + 300]
    };
    assert!(body("pub fn item_actions(").contains("return elsewhere_note(v, p);"));
    assert!(body("pub fn add_link(").contains("v[\"project\"].is_string()"));
    assert!(body("pub fn unlink_button(").contains("this[\"project\"].is_string()"));
    assert!(edit.contains("(ours && writable() && !editing.get())"));
}

/// <tyr-item id="927ffa73-52bb-42e1-a61b-c4e635240fff" type="unittest">
/// Edit text in the item pane and `e` open the focused item's text from every
/// perspective: where it is in Browse, Document and Search, else in Browse on the item
/// named by its key (Review, Impact, Log, Check, Model), and the help says so.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn edit_text_opens_from_every_perspective() {
    for p in Persp::ALL {
        let r = Route {
            project: "p".into(),
            persp: p,
            item: Some("REQ-2".into()),
            file: Some("specs/below.md".into()),
            q: None,
            view: None,
            sort: None,
            base: None,
        };
        match editor_route(&r, "REQ-2", true) {
            None => assert!(matches!(p, Persp::Browse | Persp::Document | Persp::Search)),
            Some(to) => {
                assert_eq!(to.persp, Persp::Browse, "{p:?}");
                assert_eq!(to.item.as_deref(), Some("REQ-2"), "{p:?}");
                assert_eq!(to.file, None, "{p:?}");
            }
        }
    }
    let (_, help) = (crate::shell::KEYS.iter())
        .find(|(k, _)| *k == "e")
        .expect("e in the help");
    assert!(
        help.contains("Browse, Document and Search, else in Browse"),
        "{help}"
    );
}

/// <tyr-item id="5dff4b9b-6b7f-4c02-9648-1eb13aabb5e5" type="unittest">
/// Browse, Document and Search edit an item's text and fields where they show it, the
/// search and its address kept; the other perspectives, or an item they do not show
/// (in Search, focused but not chosen), open the editor in Browse on the item.
/// <tyr-link type="verifies" target="cfcae4ef-91bc-4c34-a123-8003d1dfecdf"></tyr-link>
/// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
/// </tyr-item>
#[test]
fn editors_open_where_the_item_is() {
    let here = [Persp::Browse, Persp::Document, Persp::Search];
    for p in Persp::ALL {
        assert_eq!(edits_in_place(p), here.contains(&p), "{p:?}");
    }
    let search = Route {
        project: "p".into(),
        persp: Persp::Search,
        item: Some("REQ-1".into()),
        file: None,
        q: Some("widget".into()),
        view: None,
        sort: None,
        base: None,
    };
    assert_eq!(editor_route(&search, "REQ-1", true), None);
    // Focused but not chosen: Browse, on the item.
    let to = editor_route(&search, "REQ-1", false).unwrap();
    assert_eq!(
        (to.persp, to.item.as_deref(), to.q),
        (Persp::Browse, Some("REQ-1"), None)
    );
    let review = Route {
        persp: Persp::Review,
        item: Some("REQ-2".into()),
        ..search.clone()
    };
    let to = editor_route(&review, "REQ-2", true).unwrap();
    assert_eq!(to.persp, Persp::Browse);
    assert_eq!(to.item.as_deref(), Some("REQ-2"));
    assert_eq!(to.project, "p");
}

/// <tyr-item id="7ea6cbc3-6c21-41db-85f9-6eb4c5a4441b" type="unittest">
/// When the item changes while its text is edited, the editor takes theirs if nothing
/// was typed, only moves the hash if theirs left the text as it was, merges a change of
/// other lines (their title with my body), and asks on the same lines, of a field too, or for
/// a restored draft; Keep mine counts the lines of theirs it drops.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_meanwhile_is_merged_when_it_can_be() {
    let orig = "### Title\n\nBody.\n";
    let mine = "### Title\n\nBody, mine.\n";
    let title = "### Their title\n\nBody.\n";
    let body = "### Title\n\nBody, theirs.\n";
    assert_eq!(
        on_change(orig, orig, Some(orig), title, false),
        Follow::Take
    );
    assert_eq!(
        on_change(mine, orig, Some(orig), orig, false),
        Follow::Rebase
    );
    let Follow::Merged(m) = on_change(mine, orig, Some(orig), title, false) else {
        panic!("not merged")
    };
    assert_eq!(m.text, "### Their title\n\nBody, mine.\n");
    assert_eq!(m.theirs_lines, 1);
    assert_eq!(on_change(mine, orig, Some(orig), body, false), Follow::Ask);
    assert_eq!(on_change("mine", "a", Some("a"), "b", true), Follow::Ask);
    // A restored draft: where it started is not known.
    assert_eq!(on_change(mine, orig, None, title, false), Follow::Ask);
    assert_eq!(on_change(mine, orig, None, orig, false), Follow::Ask);
    assert_eq!(on_change(mine, orig, None, orig, true), Follow::Rebase);
    // Saved after the editor was closed and opened again.
    assert_eq!(on_change(mine, orig, None, mine, false), Follow::Take);
    assert_eq!(dropped(Some(orig), mine, body), 1);
    assert_eq!(dropped(None, mine, title), 2);
}

/// <tyr-item id="0b37839a-a3e6-4a36-bb66-377010207a48" type="unittest">
/// A save sends what was typed with the hash of the text it was typed over or merged with, the
/// same for an item's text and a field's value: the server refuses it where somebody else has
/// changed the item since.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_save_names_the_hash_it_was_typed_over() {
    assert_eq!(
        save_args("id-1", None, "Mine.\n", "h1"),
        json!({"item": "id-1", "text": "Mine.\n", "expected": "h1"})
    );
    assert_eq!(
        save_args("id-1", Some("note"), "a=b", "h1"),
        json!({"item": "id-1", "fields": ["note=a=b"], "expected": "h1"})
    );
    // The editor's own: the hash that a merge, too, moves on, as it is when Save is pressed;
    // and the draft it sends is the one of then, not of when the answer comes.
    let edit = include_str!("../edit.rs");
    let save = &edit[edit.find("let do_save = move || {").unwrap()..];
    let save = &save[..save.find("write_text(").unwrap()];
    assert!(save.ends_with(concat!(
        "        let args = fd.with_value(|f| {\n",
        "            base.with_untracked(|base| save_args(&item2, f.as_deref(), &written, base))\n",
        "        });\n        "
    )));
    assert_eq!(save.matches("base").count(), 3);
    assert!(save.contains("drafts::mine(&p, &of)"));
    let merge = &edit[edit.find("merged.set(Some(m.theirs_lines));").unwrap()..];
    assert!(merge[..merge.find("Follow::Rebase").unwrap()].contains("base.set(r.hash.clone());"));
}

/// <tyr-item id="4a2a888c-1047-487c-bbc4-41575a267488" type="unittest">
/// A project served read-only does not count as writable, the opened one or another, nor does
/// any before the server has said which it serves.
/// <tyr-link type="verifies" target="1d0eaa33-09e6-4148-9eb4-6c26a5956964"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_served_read_only_is_not_written() {
    for (home, readonly) in [(true, true), (true, false), (false, true), (false, false)] {
        let p = json!({"id": "_", "name": "P", "home": home, "readonly": readonly,
            "revision": 1, "vcs": false, "review": false, "events": false});
        let p: ServedProject = serde_json::from_value(p).unwrap();
        assert_eq!(may_write(Some(&p)), !readonly, "home: {home}");
    }
    assert!(!may_write(None));
    let edit = include_str!("../edit.rs");
    assert!(
        edit.contains("pub fn writable() -> bool {\n    may_write(store().served().as_ref())\n}\n")
    );
}

/// <tyr-item id="adc395e0-0cc3-4588-8093-35f5f9961f64" type="unittest">
/// With two rules of one link type name (one for coverage), "New downstream" offers
/// each type once and "Add link" the link type once, reaching the types of both.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn create_offers_each_choice_once() {
    let m = json!({"links": [
        {"name": "refines", "from": ["sw"], "to": ["stk"]},
        {"name": "refines", "from": ["sw"], "to": ["stk", "sys"]},
        {"name": "verifies", "from": ["test"], "to": ["sw"], "direction": "down"}
    ]});
    assert_eq!(
        downstream_choices(&m, "stk"),
        [("sw".to_string(), "refines".to_string())]
    );
    assert_eq!(
        link_types_in(&m, "sw"),
        [(
            "refines".to_string(),
            vec!["stk".to_string(), "sys".to_string()]
        )]
    );
}

/// <tyr-item id="c7a91e3d-4b25-4f86-9d10-2e8b5f6a7c04" type="unittest">
/// "Add link" offers the link types the model allows from the item's type (a link
/// type without `from` allows every type), and a write's notice names the item, the
/// link with its type and target, or where a new item went, the project when it is an
/// external, and the first line of what the check now finds about it, with how many
/// more, for every write; a move says where the item is now, a write of many items how
/// many, and a link that was there before that nothing was written.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
/// </tyr-item>
#[test]
fn links_offered_and_writes_told() {
    let m = json!({"links": [
        {"name": "refines", "from": ["sw_req"], "to": ["sys_req"]},
        {"name": "verifies", "from": ["test"], "to": ["sw_req"]},
        {"name": "relates", "from": [], "to": []}
    ]});
    let names: Vec<String> = link_types_in(&m, "sw_req")
        .into_iter()
        .map(|l| l.0)
        .collect();
    assert_eq!(names, ["refines", "relates"]);
    assert_eq!(link_types_in(&m, "test")[0].1, ["sw_req"]);
    let set = json!({"item": {"key": "SW-1"}, "findings": ["SW-1 lacks a link"]});
    assert_eq!(
        told(&set, "Saved", None),
        ("Saved: SW-1 — check: SW-1 lacks a link".to_string(), true)
    );
    // Decided as before with another text: said last, and no warning by itself.
    let mut still = json!({"item": {"key": "SW-1"}, "still": {"count": 1, "items": ["SW-1"],
        "values": ["agreed"], "parts": ["text"], "back": "tyr set SW-1 status=draft"}});
    let stays = "SW-1 stays agreed, now with another text";
    assert_eq!(
        told(&still, "Saved", None),
        (format!("Saved: SW-1 · {stays}"), false)
    );
    still["findings"] = json!(["A"]);
    let (said, warn) = told(&still, "Saved", None);
    assert!(
        warn && said.ends_with(&format!("check: A · {stays}")),
        "{said}"
    );
    let cut = json!({"items": 2, "changed": [], "note": "warning: cut off: a.md",
        "findings": [{"code": "stale-ref", "message": "…", "count": 1}]});
    assert_eq!(
        told(&cut, "Changed", None).0,
        "Changed 2 items — check: warning: cut off: a.md (+1 more: Check)"
    );
    // Every write the same way: the first finding, and how many more.
    let deleted = json!({"deleted": [{"key": "SW-2"}],
        "findings": ["error[dangling-ref]: …", "warning[stale-ref]: …"]});
    assert_eq!(
        told(&deleted, "Deleted", None),
        (
            "Deleted: SW-2 — check: error[dangling-ref]: … (+1 more: Check)".to_string(),
            true
        )
    );
    let of_a_test = json!({"deleted": [{"short_id": "1cb97a70"}],
        "code_left": [{"name": "fn too_hot"}]});
    assert_eq!(
        told(&of_a_test, "Deleted", None).0,
        "Deleted: 1cb97a70; fn too_hot stays, without a test item"
    );
    let reviewed = json!({"links": [{"item": {"short_id": "1cb97a70"}, "type": "verifies",
        "target": {"key": "SW-1", "short_id": "8b8e"}}], "reviewed": true});
    assert_eq!(
        told(&reviewed, "Marked reviewed", None),
        ("Marked reviewed: 1cb97a70 verifies SW-1".to_string(), false)
    );
    // In an external project: named after what changed, before the findings.
    let there = json!({"links": [{"item": {"key": "CUS-1"}, "type": "allocated_to",
        "target": {"key": "SYS-1"}}], "findings": ["warning[suspect-link]: …"]});
    assert_eq!(
        told(&there, "Marked reviewed", Some("Customer requirements")),
        (
            "Marked reviewed: CUS-1 allocated_to SYS-1 in Customer requirements — check: \
                 warning[suspect-link]: …"
                .to_string(),
            true
        )
    );
    let linked = json!({"from": {"key": "TEST-1"}, "link_types": ["verifies"],
        "to": {"key": "SW-1"}, "changed": true});
    let there = json!({"from": {"key": "SW-1"}, "link_types": ["refines"],
        "to": {"key": "SYS-1"}, "changed": false});
    assert_eq!(
        told(&there, "Linked", None).0,
        "SW-1 refines SYS-1 is there already"
    );
    let many = json!({"items": 30, "changed": [], "findings": [
        {"code": "suspect-link", "count": 9, "message": "m"}]});
    assert_eq!(
        told(&many, "Changed", None).0,
        "Changed 30 items — check: m (+8 more: Check)"
    );
    let two = json!({"moved": [{"file": "a.md"}, {"file": "a.md"}]});
    assert_eq!(told(&two, "Moved", None).0, "Moved 2 items to a.md");
    assert_eq!(
        told(&linked, "Linked", None),
        ("Linked: TEST-1 verifies SW-1".to_string(), false)
    );
    let created = json!({"id": "7bb0", "file": "src/lib.rs", "line": 12});
    assert_eq!(
        told(&created, "Created", None),
        ("Created at src/lib.rs:12".to_string(), false)
    );
    let keyed = json!({"id": "7bb0", "key": "SW-3", "file": "a.md", "line": 4});
    assert_eq!(
        told(&keyed, "Created", None),
        ("Created SW-3 at a.md:4".to_string(), false)
    );
    // In a document: where, and a title level unlike the item's beside it.
    let placed = json!({"id": "7bb0", "key": "SW-3", "file": "a.md", "line": 4, "place": {
        "text": "under Limits, after SW-2",
        "note": "its title is level 2; SW-2 beside it is level 3"}});
    assert_eq!(
        told(&placed, "Created", None).0,
        "Created SW-3 under Limits, after SW-2, a.md:4; its title is level 2; SW-2 beside it is level 3"
    );
    let moved = json!({"moved": [placed], "findings": []});
    assert_eq!(
        told(&moved, "Moved", None).0,
        "Moved SW-3 under Limits, after SW-2, a.md:4; its title is level 2; SW-2 beside it is level 3"
    );
}

/// <tyr-item id="a5ab7d37-5e72-4c51-a11c-ef606e7ce368" type="unittest">
/// Mark obsolete asks only when active items link to the item: it names each once, the first
/// five of many with how many more; links from obsolete items and the item's own ask nothing.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn mark_obsolete_names_who_links_here() {
    let from = |names: &[&str]| -> Vec<Value> {
        (names.iter())
            .map(|n| json!({"outgoing": false, "item": {"key": n}}))
            .collect()
    };
    let ask = |names: &[&str]| obsolete_question(&json!({"links_in": from(names)}));
    assert_eq!(ask(&[]), None);
    let own = json!({"links_out": from(&["R-1"]), "links_in": [
        {"item": {"key": "R-2", "obsolete": true}}
    ]});
    assert_eq!(obsolete_question(&own), None);
    assert_eq!(
        ask(&["R-2", "R-2"]).as_deref(),
        Some("Mark it obsolete? R-2 still links to it.")
    );
    assert_eq!(
        ask(&["R-2", "R-3", "R-4"]).as_deref(),
        Some("Mark it obsolete? R-2, R-3 and R-4 still link to it.")
    );
    assert_eq!(
        ask(&["1", "2", "3", "4", "5", "6", "7"]).as_deref(),
        Some("Mark it obsolete? 1, 2, 3, 4, 5 and 2 more still link to it.")
    );
}

/// <tyr-item id="a6ff38f8-1545-4814-8caf-2186b0ea9f56" type="unittest">
/// The delete confirm asks in the core's sentences, one after the other: what goes, what
/// stays without an item, and what is then missing or dangles.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn delete_confirm_says_what_goes() {
    let look = json!({"hash": "x", "named": [], "says": [
        {"text": "Its comment goes from t.c:3-6.", "warns": false},
        {"text": "No other item verifies SW-1.", "warns": true}
    ]});
    assert_eq!(
        delete_question(&look),
        "Delete it? Its comment goes from t.c:3-6. No other item verifies SW-1."
    );
}

/// <tyr-item id="04277171-dfca-4061-aed5-7bb1f533aaeb" type="unittest">
/// The item pane knows a derived field by its template and a field of several lines by
/// its kind; a derived field without a value names the item's fields it needs (not its
/// document's).
/// <tyr-link type="verifies" target="cfcae4ef-91bc-4c34-a123-8003d1dfecdf"></tyr-link>
/// </tyr-item>
#[test]
fn derived_and_long_fields_in_the_item_pane() {
    let m = json!({"items": [{"name": "req", "fields": [
        {"name": "sequence", "type": "int"},
        {"name": "weight", "type": "float"},
        {"name": "ref", "derive": "BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}"},
        {"name": "rationale", "type": "markdown"},
        {"name": "notes", "type": "text"}
    ]}], "documents": {"fields": [{"name": "domain", "type": "string"}]}});
    let f = type_fields_in(&m, "req");
    assert_eq!(f.len(), 5);
    assert_eq!(
        f[2].derive.as_deref(),
        Some("BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}")
    );
    assert!(f[3].long() && f[4].long() && !f[0].long());
    assert_eq!(type_fields_in(&m, DOC_TYPE)[0].name, "domain");
    let src = f[2].derive.clone().unwrap();
    let none = serde_json::Map::new();
    assert_eq!(needs(&src, &f, &none), ["sequence", "weight"]);
    let mut some = serde_json::Map::new();
    some.insert("sequence".into(), json!(7));
    assert_eq!(needs(&src, &f, &some), ["weight"]);
    // `BRK` and `domain` outside a hole or after `doc.` are not fields of the item.
    assert!(needs("{doc.sequence}", &f, &none).is_empty());
    // The Model perspective shows how a derived field is computed.
    use crate::model::rows::{FieldValue, field_rows};
    let rows = field_rows(&m["items"][0]["fields"], &Default::default());
    assert_eq!(
        rows[2].value,
        FieldValue::Derived("BRK-{doc.domain}-{pad(sequence, 3)}-{weight * 2}".into())
    );
    assert_eq!(rows[3].value, FieldValue::Kind("markdown".into()));
}

/// <tyr-item id="97ce5a30-8e08-4477-96dd-f328c73f403a" type="unittest">
/// An empty field's input says in words what it takes, never a bare type name that
/// reads as a value (`float`).
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn empty_fields_say_what_they_take() {
    assert_eq!(placeholder("float"), "a number, such as 2.5");
    assert_eq!(placeholder("int"), "a whole number");
    assert_eq!(placeholder("string"), "");
    assert_eq!(placeholder("sw_key"), "a sw_key value");
}

/// <tyr-item id="78f36e1b-cb02-4dd8-8486-f0610f2990ca" type="unittest">
/// A web link field is edited as `title <address>`, the form `tyr set` takes, and a
/// list as its values joined by commas; never as JSON.
/// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
/// </tyr-item>
#[test]
fn values_are_written_as_tyr_set_takes_them() {
    let link = json!({"title": "ISO 26262", "url": "https://example.org/iso"});
    assert_eq!(value_text(&link), "ISO 26262 <https://example.org/iso>");
    assert_eq!(value_text(&json!(["a", "b"])), "a,b");
    assert_eq!(value_text(&Value::Null), "");
    assert_eq!(value_text(&json!("D")), "D");
}

/// <tyr-item id="c8e9ed21-71da-4bc3-b91d-f2a04d4d51de" type="unittest">
/// A save and the text tyr writes after it make one notice: it says what is left, not the
/// command that has just been run, and what the second write had to leave. Without the
/// check it does not say that nothing is left. A second write that is refused is an error
/// of its own, beside the first one's answer as it was.
/// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
/// </tyr-item>
#[test]
fn a_save_and_its_references_are_told_once() {
    let said = |v: &Value| told(v, "Saved", None);
    let suspect = "warning[suspect-link]: the link from SW-1 is suspect now";
    let set = json!({"item": {"key": "R-1"}, "findings": [
        "warning[stale-ref]: reference to R-2 has no text; `tyr check --fix` writes it",
        suspect,
    ]});
    let none = || Ok(Vec::new());
    let mut v = set.clone();
    filled_in(&mut v, &json!({}), "a.md", &[], none());
    assert_eq!(said(&v), (format!("Saved: R-1 — check: {suspect}"), true));
    let mut clean = json!({"item": {"key": "R-1"}, "findings": [set["findings"][0]]});
    let notes = json!({"notes": ["left b.md: it is read-only"]});
    let mut noted = clean.clone();
    filled_in(&mut clean, &json!({}), "a.md", &[], none());
    assert_eq!(said(&clean), ("Saved: R-1".into(), false));
    filled_in(&mut noted, &notes, "a.md", &[], none());
    assert!(said(&noted).1 && said(&noted).0.contains("left b.md"));
    // Still so by the check.
    let still = |file: &str| Diag {
        file: file.into(),
        code: "stale-ref".into(),
        message: "reference to R-2 has no text; `tyr check --fix` writes it".into(),
        ..Diag::default()
    };
    for (file, warns) in [("a.md", true), ("b.md", false)] {
        let mut v = json!({"item": {"key": "R-1"}, "findings": [set["findings"][0]]});
        filled_in(&mut v, &json!({}), "a.md", &[], Ok(vec![still(file)]));
        assert_eq!(said(&v).1, warns, "{file}");
    }
    let mut v = json!({"item": {"key": "R-1"}});
    let offline = ApiError {
        kind: "io".into(),
        message: "no answer".into(),
    };
    filled_in(&mut v, &json!({}), "a.md", &[], Err(offline));
    assert!(said(&v).1 && said(&v).0.contains("could not be read: no answer"));
    // Refused: nothing is filled in, both are told; the form has gone on by then.
    let code = include_str!("../edit.rs");
    let write = &code[code.find("pub fn write_boxed(").unwrap()..];
    let write = &write[..write.find("\n}\n").unwrap()];
    let at = |t: &str| write.find(t).unwrap_or_else(|| panic!("{t}"));
    assert!(at("then(r);\n        let mut refused") < at("\"assign_ids\""));
    assert!(at("filled_in(&mut v") < at("Err(e) => refused = Some(e.message)"));
    assert!(at("told(&v, &done") < at("{NOT_FILLED}: {why}\"), true"));
}

/// <tyr-item id="d9f3b92e-e8d1-411f-a1cd-702af41cb581" type="unittest">
/// **Fix what tyr can** says when there was nothing to write, and warns of the files it
/// had to leave.
/// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
/// </tyr-item>
#[test]
fn a_fix_says_what_it_did() {
    let done = "Fixed what tyr can fix";
    let mut v = json!({"files_scanned": 3, "items": 9, "diagnostics": []});
    let nothing = "Nothing tyr can fix".to_string();
    assert_eq!(told(&v, done, None), (nothing.clone(), false));
    v["notes"] = json!(["left b.md: it is read-only"]);
    let left = format!("{nothing} — check: left b.md: it is read-only");
    assert_eq!(told(&v, done, None), (left, true));
    v["fixed"] = json!([{"file": "a.md", "refs": 1}]);
    assert!(told(&v, done, None).0.starts_with(done));
}

/// <tyr-item id="64640141-f042-4c79-8938-b9bf567588d8" type="unittest">
/// A save is followed by `assign_ids` on the file when the text gained a reference
/// without its text, a list, a query or a table, never when it holds the same tags
/// or lost one; the rich editor puts the builder's block at the caret, and the item
/// editor no longer calls `ref` for it.
/// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
/// </tyr-item>
#[test]
fn needs_fix_after_new_tags() {
    let table = "<tyr-table columns=\"key, title\">\n<tyr-query q='true'/>\n</tyr-table>";
    let base = "One.\n\nTwo.";
    assert!(needs_fix(
        base,
        "One.\n\nSee <tyr-ref target=\"a\"/>.\n\nTwo."
    ));
    assert!(needs_fix(base, &format!("One.\n\n{table}\n\nTwo.")));
    assert!(needs_fix(
        base,
        "One.\n\n<tyr-list>\n\n- <tyr-ref target=\"a\"/>\n\n</tyr-list>"
    ));
    let with = format!("One.\n\n{table}\n\nTwo.");
    // One table in place of another, the count the same.
    assert!(needs_fix(
        &with,
        &with.replace("q='true'", "q='type == \"req\"'")
    ));
    // A filled block moved, or a written reference: nothing to fill.
    assert!(!needs_fix(&with, &format!("Two.\n\n{table}\n\nOne.")));
    assert!(!needs_fix(&with, &with.replace("Two.", "Two, edited.")));
    assert!(!needs_fix(&with, base));
    assert!(!needs_fix(
        "<tyr-ref target=\"a\">A-1</tyr-ref>",
        "Now <tyr-ref target=\"a\">A-1</tyr-ref>."
    ));
    let w = include_str!("../wysiwyg.rs");
    assert!(w.contains("inserting.set(Some(kind));"));
    assert!(
        w.contains(r#"&atom_html(&format!(" data-src=\"{}\"", escape(&src)), &atom_view(&src)),"#)
    );
    assert!(!w.contains("Save the text first"));
    let src = include_str!("../edit.rs");
    let editor = &src[src.find("pub fn text_editor(").unwrap()..];
    assert!(!editor[..editor.find("pub fn mark_reviewed(").unwrap()].contains("refer_form"));
}

/// <tyr-item id="25ff581a-cdc3-449c-a2f3-02952c0db776" type="unittest">
/// An open field form follows its item field by field: a value nobody typed over is
/// taken as it is now, what is typed stands where the field did not change or changed to
/// the same, and where both changed it the user chooses. A list's values compare
/// without their spaces.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_form_follows_its_item() {
    use FieldFollow::*;
    for (start, mine, now, how) in [
        ("a", "a", "a", Stand),
        ("a", "a", "b", Take),
        ("a", "a", "", Take),
        ("a", "x", "a", Stand),
        ("a", "b", "b", Stand),
        ("a", "x", "b", Choose),
        ("a", "", "b", Choose),
        ("a", " a", "b", Choose),
    ] {
        assert_eq!(
            follow_field(start, mine, now, false),
            how,
            "{start} {mine} {now}"
        );
    }
    assert_eq!(follow_field("a,b", "a, b", "a,b,c", true), Take);
    assert_eq!(follow_field("a", "a,b", "a, b", true), Stand);
    assert_eq!(follow_field("a", "a,b", "a, c", true), Choose);
    // Save waits for the choice, and both answers are there.
    let edit = include_str!("../edit.rs");
    let form = &edit[edit.find("pub fn fields_editor(").unwrap()..];
    let form = &form[..form.find("\n}\n").unwrap()];
    assert!(form.contains("|| untrack(waiting)"));
    assert!(form.contains("drafts::keep(") && form.contains("drafts::drop("));
    let clash = &edit[edit.find("fn clash_row(").unwrap()..];
    let clash = &clash[..clash.find("\n}\n").unwrap()];
    assert!(clash.contains("\"Keep mine\"") && clash.contains("\"Use theirs\""));
}

/// <tyr-item id="5d2b8f0e-93c4-4a17-8e6d-71c05ab3f2c8" type="unittest">
/// The writes that make a file that is missing say with the write what the form saw of it: a
/// move, a new item, and a chapter or a text. A refusal because it is gone, or is there by now,
/// is kept for a path that was typed: the same write again then is for that; any other refusal
/// says nothing of the file.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_says_what_was_seen_of_its_file() {
    let file = || Some("reqs/a b.md".to_string());
    let plus = |f: &str| f.replace(' ', "%20");
    let (there, new) = (
        Saw {
            there: file(),
            new: None,
        },
        Saw {
            there: None,
            new: file(),
        },
    );
    assert_eq!(address("move", &there, &plus), "move?there=reqs/a%20b.md");
    assert_eq!(address("create", &new, &plus), "create?new=reqs/a%20b.md");
    assert_eq!(address("set", &Saw::default(), &plus), "set");
    let e = |kind: &str, message: String| ApiError {
        kind: kind.into(),
        message,
    };
    let gone = e("not-found", "reqs/a b.md is gone: nothing moved".into());
    let came = e("conflict", format!("reqs/a b.md{THERE_BY_NOW}"));
    let other = e("not-found", "no item 'P-1'".into());
    let said = |there| file().map(|f| (f, there));
    assert_eq!(said_of_file(&there, &gone), said(false));
    assert_eq!(said_of_file(&new, &came), said(true));
    for saw in [&there, &new, &Saw::default()] {
        assert_eq!(said_of_file(saw, &other), None);
    }
    for (code, op) in [
        (include_str!("../moving.rs"), "\"move\", a"),
        (include_str!("../itemize/form.rs"), "\"create\", a"),
        (include_str!("../chapters/form.rs"), "\"edit_doc\", args"),
    ] {
        assert!(code.contains(&format!("write_boxed({op}, to, ")), "{op}");
    }
}
