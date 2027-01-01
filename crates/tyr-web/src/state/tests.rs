//! The tests of `state.rs`.

use super::*;

fn row(id: &str, key: &str, links: &[(&str, &str)]) -> Row {
    let mut r = Row::test(id, key, "a.md", 1, links);
    r.ty = "t".into();
    r.title = None;
    r
}

/// <tyr-item id="5de2d9b7-0e2c-44fd-89a3-a53bbe6a8155" type="unittest">
/// A change by another is told once, after the items it added are read: not when it comes,
/// not with what was asked for before it came, and after a read that failed with the next.
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_is_told_once_it_is_read() {
    let row = |n| Activity {
        n,
        ..Activity::from_delta(0, By::Disk, "", "p", &Delta::default(), &[], |_| {
            String::new()
        })
    };
    let mut q = Queue {
        busy: true,
        told: vec![row(1)],
        ..Queue::default()
    };
    let (full, _, told) = q.take();
    assert!(!full && q.busy && q.told.is_empty());
    q.told.push(row(2));
    q.failed(told);
    let (full, _, told) = q.take();
    assert!(full && q.take().2.is_empty());
    assert_eq!(told.iter().map(|a| a.n).collect::<Vec<_>>(), [1, 2]);
    let code = include_str!("../state.rs");
    let of = |f: &str| {
        let at = &code[code.find(f).unwrap()..];
        &at[..at.find("\n    }\n").unwrap()]
    };
    let pump = of("    fn pump(");
    let at = |t: &str| pump.find(t).unwrap();
    assert!(at("read_all(") < at("tell_others(&told)"));
    assert_eq!(pump.matches("tell_others(&told)").count(), 2);
    assert!(of("    pub fn on_event(").contains("q.told.push(row.clone())"));
}

/// <tyr-item id="ad05e5b5-4bc1-4f98-b90b-ff8e1c5656d6" type="unittest">
/// Items read of a project count while it is the one shown and none newer are held: not
/// those of another, nor an older revision; the same or a newer one do, and any where
/// none of the project are held.
/// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
/// </tyr-item>
#[test]
fn items_read_count_while_none_newer_are_held() {
    assert!(!take("a", "b", 9, None));
    assert!(!take("a", "a", 3, Some(4)));
    assert!(take("a", "a", 4, Some(4)));
    assert!(take("a", "a", 5, Some(4)));
    assert!(take("a", "a", 1, None));
}

/// <tyr-item id="f9a92c26-6b32-46e8-9d75-aeb07b05b951" type="unittest">
/// An item whose key changed is still found by the key it had: what the address named
/// takes the new one, also after a second change, when the item has no key any more, and
/// when another item took the old key (which then names that one). A text's reference by
/// the old key is not shown as one that holds.
/// <tyr-link type="verifies" target="4fbc1aad-ac08-4b9d-b31b-002678b3fe08"></tyr-link>
/// </tyr-item>
#[test]
fn an_old_key_finds_its_item() {
    let (a, b) = ("aaaaaaaa-1", "bbbbbbbb-1");
    let index = |rows: Vec<Row>| Index::new(rows, HashSet::new(), 1);
    let next = |old: &Index, rows: Vec<Row>| {
        let mut i = index(rows);
        i.remember_keys(old);
        i
    };
    let one = index(vec![row(a, "K-1", &[]), row(b, "K-2", &[])]);
    assert_eq!(one.renamed_to("K-1"), None);
    assert_eq!(
        one.renamed_from(&Index::default(), a).as_deref(),
        Some("K-1")
    );
    let two = next(&one, vec![row(a, "K-7", &[]), row(b, "K-2", &[])]);
    assert_eq!(two.renamed_from(&one, "K-1").as_deref(), Some("K-7"));
    assert_eq!(two.renamed_from(&one, "K-2"), None);
    assert_eq!(two.find("K-1").map(|r| r.id.as_str()), Some(a));
    assert!(two.named("K-1").is_none());
    // The other item takes the key it had; and a second change.
    let three = next(&two, vec![row(a, "K-8", &[]), row(b, "K-1", &[])]);
    assert_eq!(three.find("K-1").map(|r| r.id.as_str()), Some(b));
    assert_eq!(three.renamed_from(&two, "K-1").as_deref(), Some("K-8"));
    assert_eq!(three.renamed_to("K-7").as_deref(), Some("K-8"));
    let mut none = row(a, "", &[]);
    none.key = None;
    let four = next(&three, vec![none]);
    assert_eq!(four.renamed_to("K-8").as_deref(), Some(a));
    assert_eq!(four.renamed_from(&three, "K-8").as_deref(), Some(a));
    assert!(four.find("K-2").is_none());
}

fn diag(item: &str, severity: &str) -> Diag {
    Diag {
        file: "a.md".into(),
        line: 1,
        col: 1,
        severity: severity.into(),
        code: "link-to-obsolete".into(),
        message: String::new(),
        item: Some(Value::String(item.into())),
    }
}

/// <tyr-item id="4f1572cb-ceaf-4c90-9e2d-6ab71220b2e0" type="unittest">
/// The check names an item by its key (else its short id), not its id: the marks of
/// the tree, Pinned, Current and the item pane find it so, by id, an error winning
/// over a warning of the same item; a name of no item marks nothing.
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn marks_find_items_named_by_key() {
    let idx = Index::new(
        vec![
            row("aaaaaaaa-1111", "SW-1", &[]),
            row("bbbbbbbb-2222", "SW-2", &[]),
        ],
        Default::default(),
        1,
    );
    let d = [
        diag("SW-2", "warning"),
        diag("SW-2", "error"),
        diag("SW-1", "warning"),
        diag("SW-9", "error"),
    ];
    let p = problem_map(&idx, &d);
    assert_eq!(p.len(), 2);
    assert_eq!(p.get("bbbbbbbb-2222"), Some(&true));
    assert_eq!(p.get("aaaaaaaa-1111"), Some(&false));
    assert!(d[0].is_about(&idx.rows[1]));
    assert!(!d[0].is_about(&idx.rows[0]));
}

/// <tyr-item id="17bf87a0-652a-4e8a-9e0e-e694631c3374" type="unittest">
/// An item without a key is named by its short id, a unique prefix of its id: the
/// marks find it by that prefix; a prefix of two items marks neither.
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn problems_map_resolves_short_ids() {
    let mut a = row("0123abcd-1111-2222", "", &[]);
    a.key = None;
    let mut b = row("0123abcd-1112-3333", "", &[]);
    b.key = None;
    let idx = Index::new(vec![a, b], Default::default(), 1);
    let d = [diag("0123abcd-1111", "warning"), diag("0123abcd", "error")];
    let p = problem_map(&idx, &d);
    assert_eq!(p.len(), 1);
    assert_eq!(p.get("0123abcd-1111-2222"), Some(&false));
    assert!(d[0].is_about(&idx.rows[0]));
    assert!(!d[0].is_about(&idx.rows[1]));
}

/// <tyr-item id="11995fbe-281c-47e1-ab23-0461679c55ab" type="unittest">
/// The queries that fail are known by the item they stand in, named by key or short id,
/// and stay equal when only their lines move, so that no text is drawn again for it.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn failing_queries_by_item() {
    let mut b = row("0123abcd-1112-3333", "", &[]);
    b.key = None;
    let idx = Index::new(
        vec![row("aaaaaaaa-1", "A-1", &[]), b],
        Default::default(),
        1,
    );
    let fails = |name: &str, line: usize| Diag {
        code: "invalid-query".into(),
        message: "<tyr-query q='x'>: unknown variable 'x'".into(),
        line,
        ..diag(name, "error")
    };
    let at = |line| {
        let diags = [
            fails("A-1", line),
            diag("A-1", "error"),
            fails("0123abcd", line),
        ];
        failing_queries(&idx, &diags)
    };
    let ids: Vec<String> = at(1).into_iter().map(|f| f.0).collect();
    assert_eq!(ids, ["aaaaaaaa-1", "0123abcd-1112-3333"]);
    assert_eq!(at(1), at(7));
}

/// <tyr-item id="5b0a57ee-c468-4148-aa37-b76a0bdaf504" type="unittest">
/// The model read again says what it turns on: Review with a `review: true` link type,
/// Impact and Log with version control.
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[test]
fn the_model_turns_perspectives_on() {
    let m = serde_json::json!({"vcs": "none", "links": [{"name": "refines"}]});
    assert_eq!(flags_of(&m), (false, false));
    let m =
        serde_json::json!({"vcs": "git", "links": [{"name": "a"}, {"name": "b", "review": true}]});
    assert_eq!(flags_of(&m), (true, true));
}

/// <tyr-item id="4f73e2cf-0c1f-4cf0-9d15-4191db83fd64" type="unittest">
/// A model says whether it defines event types; a read of it updates the hello's `events`
/// with Review and VCS only while its project is shown and was not asked again, so the
/// project selector knows the target supports Results, and Check offers Results only for a
/// served model with events, sending an address that names Results back to Problems.
/// <tyr-link type="verifies" target="738e17a1-bcb8-42ce-a40b-a96577cbc1fa"></tyr-link>
/// </tyr-item>
#[test]
fn the_model_says_when_it_has_events() {
    for m in [
        serde_json::json!({}),
        serde_json::json!({"events": []}),
        serde_json::json!({"events": null}),
    ] {
        assert!(!has_events(&m), "{m}");
    }
    assert!(has_events(
        &serde_json::json!({"events": [{"name": "run"}]})
    ));
    let state = include_str!("../state.rs");
    let model = &state[state.find("async fn model_for").unwrap()..];
    let model = &model[..model.find("\n    }\n").unwrap()];
    assert!(model.contains("let events = has_events(&m);"));
    assert!(model.contains("(p.review, p.vcs, p.events) != (review, vcs, events)"));
    assert!(model.contains("p.events = events;"));
    let guard = model.find("&& self.project() == project").unwrap();
    assert!(
        guard
            < model
                .find("&& self.model_asked.get_value() == asked")
                .unwrap()
    );
    assert!(guard < model.find("self.hello.update").unwrap());
    assert!(guard < model.find("self.model.set(m)").unwrap());
    let check = include_str!("../views/check.rs");
    assert!(check.contains("s.served().is_some_and(|p| p.events)"));
    assert!(!check.contains("s.model.with(|m| crate::state::has_events(m))"));
    assert!(!check.contains("on_results.get() ||"));
    assert!(check.contains("on_results.get() && has_events.get()"));
    assert!(check.contains("on_results.get() && !has_events.get()"));
    assert!(check.contains("r.view = None;\n            s.go_replace(r);"));
}

/// <tyr-item id="25aeee98-0b8a-44a1-8d64-ae44f3c91a05" type="unittest">
/// A window whose stream comes back, whose server was started again, or that missed a
/// revision reads the history, the model and the whole project again, not the items
/// alone, and so does one whose model can be read again or whose project is served from
/// another folder; the model only shows again when it is another. A window whose session
/// the server no longer knows is told so.
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[test]
fn a_window_that_was_away_reads_all_again() {
    // In the code, not this test.
    let state = include_str!("../state.rs");
    let state = &state[..state.find("mod tests").unwrap()];
    let part = |from: &str, to: &str| {
        let at = &state[state.find(from).unwrap()..];
        at[..at.find(to).unwrap()].to_string()
    };
    let hello = part("Event::Hello(h) =>", "Event::Changed");
    assert!(hello.contains("if new_instance || missed {\n                    self.read_anew()"));
    let anew = part("pub fn read_anew", "\n    }\n");
    assert!(anew.contains("self.vcs_rev.update") && anew.contains("self.model_changed()"));
    assert!(include_str!("../main.rs").contains("s.read_anew();"));
    // A page opened while the model could not be read lacks what the model says.
    let mended = part("Event::Projects { projects } =>", "Event::Vcs");
    assert!(mended.contains("self.read_anew()"));
    // One served from another folder now has a revision no `changed` told of.
    assert!(mended.contains("moved = of(&h.projects) != of(&projects);"));
    assert!(mended.contains("if moved || "));
    // One that the server does not know any more says so.
    assert!(include_str!("../main.rs").contains("s.signed_out.set(true);"));
    // The same model draws no open form again.
    let model = part("async fn model_for", "\n    }\n");
    assert!(model.contains("if self.model.with_untracked(|old| *old != m)"));
}

/// <tyr-item id="e0a4c9d2-3f7b-4c1e-9a65-2b8d7f10c364" type="unittest">
/// What the server answers for Check is read whole: what check finds, what only the strict
/// check does and what a write cut off left, each in its place, so that nothing of the last
/// two is taken for a problem; without a write cut off there is no such line. An event that
/// says so reads the check of the project shown again.
/// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[test]
fn what_check_shows_is_read() {
    use tyr_core::api::{Access, Workspace, check::shown};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let case = root.join("../../validation/cases/wording");
    let ws = Workspace::open(&case, Access::ReadOnly).unwrap();
    let read = |left: Option<&str>| -> Checked {
        let v = shown::shown(&ws, left.map(str::to_string).into_iter().collect()).unwrap();
        serde_json::from_value(serde_json::to_value(v).unwrap()).unwrap()
    };
    let c = read(Some("warning: the last write was cut off"));
    assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
    assert!(c.only_strict.iter().any(|d| d.code == "forbidden-word"));
    assert!(c.only_strict.iter().all(|d| d.item_name().is_some()));
    assert_eq!(c.beside, ["warning: the last write was cut off"]);
    assert!(read(None).beside.is_empty());
    let state = include_str!("../state.rs");
    let event = &state[state.find("Event::Check { project } =>").unwrap()..];
    assert!(event[..200].contains("self.read_check(&project)"));
}

/// <tyr-item id="25918946-bac6-4034-a2aa-60d49744c9b3" type="unittest">
/// The known gaps the server sends for Check are read by entry, as many as `tyr check`
/// counts, apart from the problems: none counts as one or marks an item. A project without
/// the list sends none, and that is read as none.
/// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
/// </tyr-item>
#[test]
fn known_gaps_are_read_apart() {
    use tyr_core::api::{Access, Workspace, check, check::shown};
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    for (case, n) in [
        ("known-gaps-strict", 1),
        ("known-gaps-field", 2),
        ("wording", 0),
    ] {
        let mut ws = Workspace::open(&cases.join(case), Access::ReadOnly).unwrap();
        let v = serde_json::to_value(shown::shown(&ws, Vec::new()).unwrap()).unwrap();
        assert_eq!(v.get("known_gaps").is_none(), n == 0, "{case}");
        let c: Checked = serde_json::from_value(v).unwrap();
        let r = check::run(&mut ws, &Default::default()).unwrap();
        assert_eq!(c.diagnostics.len(), r.errors + r.warnings, "{case}");
        let lines: Vec<String> = r.known_gaps.iter().map(|g| g.line()).collect();
        let read = c
            .known_gaps
            .iter()
            .map(|g| format!("{} {}", g.count, g.said()));
        assert_eq!(read.collect::<Vec<_>>(), lines, "{case}");
        assert_eq!(known_count(&c.known_gaps), n, "{case}");
    }
}

/// <tyr-item id="37861156-42c8-4098-a703-1c6ac87438c2" type="unittest">
/// An item deleted in the web UI gives the focus to the item before it in its file,
/// else the one after, else to none.
/// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
/// </tyr-item>
#[test]
fn a_deleted_item_leaves_the_focus_beside_it() {
    let mut b = row("bbbbbbbb-2222", "SW-2", &[]);
    b.file = "b.md".into();
    let idx = Index::new(
        vec![
            row("aaaaaaaa-1111", "SW-1", &[]),
            b,
            row("cccccccc-3333", "", &[]),
        ],
        Default::default(),
        1,
    );
    assert_eq!(idx.beside("cccccccc-3333").as_deref(), Some("SW-1"));
    assert_eq!(
        idx.beside("aaaaaaaa-1111").as_deref(),
        Some("cccccccc-3333")
    );
    assert_eq!(idx.beside("bbbbbbbb-2222"), None);
}

/// <tyr-item id="0df23686-dfb6-478c-ae19-81bebe6f4944" type="unittest">
/// Going to a place of an agent's request: an item in Browse (or Document, in its
/// file), a file at the item holding its line, a link chosen in Review, an item's
/// changes in Impact, the problems of a file in Check; a link without a reviewed link
/// type and a change without version control show the item in Browse and say why.
/// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
/// </tyr-item>
#[test]
fn places_go_to_their_views() {
    let mut b = row("bbbbbbbb-2222", "SW-2", &[("refines", "aaaaaaaa-1111")]);
    b.file = "b.md".into();
    b.line = 10;
    let mut c = row("cccccccc-3333", "SW-3", &[]);
    c.file = "b.md".into();
    c.line = 30;
    let idx = Index::new(
        vec![row("aaaaaaaa-1111", "SYS-1", &[]), b, c],
        Default::default(),
        1,
    );
    let go = |p: Place, vcs, review| place_route(&p, "_", &idx, vcs, review);
    let (r, pick, note) = go(
        Place::Item {
            item: "bbbbbbbb".into(),
            perspective: Some("doc".into()),
        },
        true,
        true,
    );
    assert_eq!(
        (r.persp, r.item.as_deref(), r.file.as_deref()),
        (Persp::Document, Some("SW-2"), Some("b.md"))
    );
    assert!(pick.is_none() && note.is_none());
    let (r, _, _) = go(
        Place::Document {
            file: "b.md".into(),
            line: Some(31),
        },
        true,
        true,
    );
    assert_eq!(
        (r.persp, r.item.as_deref()),
        (Persp::Document, Some("SW-3"))
    );
    let (r, _, _) = go(
        Place::Document {
            file: "b.md".into(),
            line: Some(20),
        },
        true,
        true,
    );
    assert_eq!(r.item.as_deref(), Some("SW-2"));
    let link = Place::Link {
        item: "SW-2".into(),
        link_type: "refines".into(),
        target: "SYS-1".into(),
    };
    let (r, pick, _) = go(link.clone(), true, true);
    assert_eq!(r.persp, Persp::Review);
    assert!(matches!(pick, Some(Pick::Link { .. })));
    let (r, pick, note) = go(link, true, false);
    assert_eq!((r.persp, r.item.as_deref()), (Persp::Browse, Some("SW-2")));
    assert!(pick.is_none() && note.unwrap().contains("review: true"));
    let change = Place::Change {
        item: "SW-3".into(),
        base: Some("main".into()),
    };
    let (r, pick, _) = go(change.clone(), true, true);
    assert_eq!(r.persp, Persp::Impact);
    assert_eq!(
        pick,
        Some(Pick::Change {
            item: "cccccccc-3333".into(),
            base: Some("main".into())
        })
    );
    let (r, _, note) = go(change, false, true);
    assert_eq!(r.persp, Persp::Browse);
    assert!(note.unwrap().contains("vcs: git"));
    let (r, pick, _) = go(
        Place::Problems {
            item: None,
            file: Some("b.md".into()),
        },
        true,
        true,
    );
    assert_eq!(r.persp, Persp::Check);
    assert_eq!(
        pick,
        Some(Pick::Problems {
            item: None,
            file: Some("b.md".into()),
            label: "b.md".into()
        })
    );
    let (_, _, note) = go(Place::Unknown, true, true);
    assert!(note.is_some());
}

/// <tyr-item id="bdf22bdd-92d5-4bc2-b89c-aa745dd93da7" type="unittest">
/// An item of a request that names another served project is found there by its name; one of
/// the request's own project, of a project not served, or a key that only looks so is not.
/// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_in_another_project_opens_there() {
    let served = ["demo/a".to_string(), "demo/lib".to_string()];
    let at = |item: &str| {
        let place = Place::Item {
            item: item.into(),
            perspective: Some("doc".into()),
        };
        let (p, place) = in_its_project(&place, "demo/a", &served);
        (p, place.items()[0].to_string())
    };
    let is = |p: &str, i: &str| (p.to_string(), i.to_string());
    assert_eq!(at("demo/lib:L-7"), is("demo/lib", "L-7"));
    assert_eq!(at("demo/a:R-1"), is("demo/a", "demo/a:R-1"));
    assert_eq!(at("demo/library:L-7"), is("demo/a", "demo/library:L-7"));
    assert_eq!(at("R-1"), is("demo/a", "R-1"));
    // Its perspective stays asked for; the file is known once that project is read.
    let doc = Place::Item {
        item: "L-7".into(),
        perspective: Some("doc".into()),
    };
    let (r, _, _) = place_route(&doc, "demo/lib", &Index::default(), false, false);
    assert_eq!((r.persp, r.file), (Persp::Document, None));
    let problems = Place::Problems {
        item: Some("demo/lib:L-8".into()),
        file: None,
    };
    let (p, place) = in_its_project(&problems, "demo/a", &served);
    assert_eq!((p.as_str(), place.items()), ("demo/lib", vec!["L-8"]));
}

/// <tyr-item id="0b6f3a51-9d2e-4c47-8e15-6a3c2f7d9e01" type="unittest">
/// Every view has its own address: an address names the project (whose id holds `/`),
/// the perspective, a document's file and the focused item, and is read back the
/// same; `item/KEY` (as `tyr webui KEY` opens it) is Browse on the item. The trace
/// tree puts an item under the item it refines and above one that a `direction:
/// down` link reaches, by link type and then in file order (SW-10 before SW-2 when
/// the file has it so).
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn addresses_and_the_trace_tree() {
    let ids = vec!["tyr/brake".to_string(), "tyr/brake-customer".to_string()];
    let r = Route::parse(
        "/p/tyr/brake-customer/doc/req/a%20b.md",
        "?item=SW-1",
        &ids,
        "tyr/brake",
    );
    assert_eq!(r.project, "tyr/brake-customer");
    assert_eq!(r.persp, Persp::Document);
    assert_eq!(r.file.as_deref(), Some("req/a b.md"));
    assert_eq!(r.item.as_deref(), Some("SW-1"));
    let back = r.url();
    let (path, search) = back.split_once('?').unwrap();
    assert_eq!(
        Route::parse(path, search, &ids, "x"),
        Route {
            file: Some("req/a b.md".into()),
            ..r
        }
    );
    let i = Route::parse("/p/tyr/brake/item/SW-9", "", &ids, "x");
    assert_eq!(
        (i.persp, i.item.as_deref(), i.project.as_str()),
        (Persp::Browse, Some("SW-9"), "tyr/brake")
    );
    assert_eq!(
        Route::parse("/", "", &ids, "tyr/brake").project,
        "tyr/brake"
    );

    let idx = Index::new(
        vec![
            row("s1", "SYS-1", &[]),
            row("w10", "SW-10", &[("refines", "s1")]),
            row("w2", "SW-2", &[("refines", "s1")]),
            row("n", "NOTE-1", &[("relates", "w2")]),
        ],
        ["relates".to_string()].into_iter().collect(),
        1,
    );
    let ch = idx.children();
    let names = |v: &[usize]| v.iter().map(|&i| idx.rows[i].name()).collect::<Vec<_>>();
    // In file order, as the TUI and `tyr list` give them: not sorted by name.
    assert_eq!(names(&ch[0]), ["SW-10", "SW-2"]);
    assert_eq!(names(&ch[3]), ["SW-2"]);
    assert_eq!(names(&idx.up(&idx.rows[2])), ["SYS-1", "NOTE-1"]);
    assert!(idx.up(&idx.rows[0]).is_empty());
    // The roots, kept with the index, are the items with nothing above them.
    for i in 0..idx.rows.len() {
        assert_eq!(idx.is_root(i), idx.up(&idx.rows[i]).is_empty(), "{i}");
    }
    assert_eq!(idx.find("SW-10").map(Row::name).as_deref(), Some("SW-10"));
}

/// <tyr-item id="55364596-8e24-4ce5-b5e8-7490c4e668e0" type="unittest">
/// The index reads `list --select` rows (a key that is the short id is no key, links
/// as `type ID` with another project's before `:`), asks for the status only where the
/// model has it, as its types spell it, and follows a change: the removed items and every item of the files
/// named left out, those files' items now put in, the roots found again; a change that
/// skips a revision is not followed.
/// <tyr-link type="verifies" target="8633f4ef-283a-49ea-aa8e-af513237c834"></tyr-link>
/// </tyr-item>
#[test]
fn index_reads_rows_and_follows_changes() {
    let sel: Selected = serde_json::from_value(json!({
        "columns": ["id", "key", "type", "title", "file", "line", "end_line", "obsolete", "hash", "link_ids", "status"],
        "rows": [
            ["aaaaaaaa-1111", "SYS-1", "sys", "Top", "a.md", 3, 5, false, "h1", [], "approved"],
            ["bbbbbbbb-2222", "bbbbbbbb", "sw", "", "b.md", 1, 2, true, "h2",
                ["refines aaaaaaaa-1111", "complies_with regs/lib:cccccccc-3333"], null],
        ],
    }))
    .unwrap();
    let rows = sel.into_rows();
    assert_eq!(rows[0].key.as_deref(), Some("SYS-1"));
    assert_eq!(rows[0].status.as_deref(), Some("approved"));
    assert_eq!((rows[0].line, rows[0].end_line), (3, Some(5)));
    assert_eq!(rows[1].key, None);
    assert_eq!(rows[1].title, None);
    assert!(rows[1].obsolete);
    assert_eq!(rows[1].hash, "h2");
    assert_eq!(
        rows[1].links,
        [
            RowLink {
                ty: "refines".into(),
                target: "aaaaaaaa-1111".into(),
                project: None
            },
            RowLink {
                ty: "complies_with".into(),
                target: "cccccccc-3333".into(),
                project: Some("regs/lib".into())
            },
        ]
    );
    let without = json!({"items": [{"name": "sw", "fields": [{"name": "asil"}]}]});
    assert!(!index_select(&without).contains(&"status".to_string()));
    let with = json!({"items": [{"name": "sw", "fields": [{"name": "status"}]}]});
    assert_eq!(
        index_select(&with).last().map(String::as_str),
        Some("status")
    );
    // In any case, by each spelling the types have, and never as another name.
    let any = json!({"items": [
        {"name": "sw", "fields": [{"name": "Status", "unique": true}, {"name": "ref", "unique": true}]},
        {"name": "sys", "fields": [{"name": "status"}, {"name": "ref", "unique": true}]},
        {"name": "stk", "fields": [{"name": "Status"}]},
    ]});
    assert_eq!(
        index_select(&any)[INDEX_COLUMNS.len()..],
        ["Status", "status", "ref"]
    );
    let sel: Selected = serde_json::from_value(json!({
        "columns": ["id", "Status", "status", "ref"],
        "rows": [["a", "draft", null, "R1"], ["b", null, "open", "R2"], ["c", null, null, null]],
    }))
    .unwrap();
    let read: Vec<_> = (sel.into_rows().into_iter())
        .map(|r| {
            // Search's column `status` is the field so spelled, as in `tyr list`.
            assert_eq!(
                r.listed_status(),
                r.status.as_deref().filter(|s| *s == "open")
            );
            (r.status.unwrap_or_default(), r.names.concat())
        })
        .collect();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        read,
        [pair("draft", "R1"), pair("open", "R2"), pair("", "")]
    );

    let mut idx = Index::new(rows, Default::default(), 4);
    idx.docs = vec!["a.md".into(), "b.md".into()];
    assert!(!idx.is_root(1) && idx.is_root(0));
    // b.md now holds a new item, without the link; SYS-1 was removed.
    let new = Row::test(
        "dddddddd-4444",
        "SW-2",
        "b.md",
        7,
        &[("refines", "aaaaaaaa-1111")],
    );
    let next = idx.apply(&["aaaaaaaa-1111".into()], &["b.md".into()], vec![new], 5);
    let names: Vec<String> = next.rows.iter().map(Row::name).collect();
    assert_eq!(names, ["SW-2"]);
    assert_eq!(next.revision, 5);
    assert_eq!(next.docs, idx.docs);
    assert!(next.is_root(0), "its target is gone");
    let d = Delta::default();
    let c = |revision| Change {
        revision,
        delta: d.clone(),
        files: Vec::new(),
        elsewhere: false,
    };
    assert!(consecutive(4, &[c(5), c(6)]));
    assert!(!consecutive(4, &[c(6)]));
    assert!(!consecutive(4, &[c(5), c(7)]));
}

/// <tyr-item id="072f5a20-c698-4376-9653-32d52d11c9d8" type="unittest">
/// A document is read again when a change names its file, or touches items while it
/// lists or tabulates some, or when a project used here changed, whose items it may
/// show; a document of its own items only stays as read when other files change.
/// <tyr-link type="verifies" target="3e4e7733-905e-47d0-85b7-97109207041d"></tyr-link>
/// </tyr-item>
#[test]
fn documents_are_read_again_when_a_change_concerns_them() {
    let own = json!({"parts": [{"line": 1, "text": "# A"}, {"line": 3, "item": {"item": "SW-1"}}]});
    let lists = json!({"parts": [{"line": 3, "item": {"item": "SW-9"}, "listed": true}]});
    let table = json!({"parts": [{"line": 3, "table": {"columns": ["key"], "rows": []}}]});
    let other = ["b.md".to_string()];
    assert!(concerns(&own, "a.md", &["a.md".to_string()], false, false));
    assert!(!concerns(&own, "a.md", &other, true, false));
    assert!(concerns(&lists, "a.md", &other, true, false));
    assert!(
        !concerns(&lists, "a.md", &other, false, false),
        "only a document changed"
    );
    assert!(concerns(&table, "a.md", &other, true, false));
    assert!(
        concerns(&own, "a.md", &[], false, true),
        "a project used here"
    );
}

/// <tyr-item id="f0119c3f-64a9-4ec4-909f-2a41a9877ad6" type="unittest">
/// Removed items lose their mark of a change: those a change names, and those a
/// project read again no longer has.
/// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
/// </tyr-item>
#[test]
fn removed_items_lose_their_mark() {
    let mut feed = Feed::default();
    feed.fresh.extend(["a".to_string(), "b".to_string()]);
    assert!(feed.forget(&["a".to_string(), "x".to_string()]));
    assert_eq!(feed.fresh, ["b".to_string()].into());
    assert!(!feed.forget(&["x".to_string()]));
    let old = Index::new(
        vec![
            row("a", "SW-1", &[]),
            row("b", "SW-2", &[]),
            row("c", "", &[]),
        ],
        Default::default(),
        1,
    );
    let new = Index::new(vec![row("c", "", &[])], Default::default(), 2);
    assert_eq!(gone(&old, &new), ["a", "b"]);
    assert!(feed.forget(&gone(&old, &new)));
    assert!(feed.fresh.is_empty());
}

/// <tyr-item id="cdd316cc-5601-47de-9ceb-8e1106fca538" type="unittest">
/// Texts are drawn again when the items come and when one is called otherwise, moved to another
/// file, added or removed, not when only its lines, links or status change; each way to read a
/// text follows that.
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn texts_follow_what_the_items_are_called() {
    let of = |rows: Vec<Row>| {
        let mut i = Index::default();
        i.rows = rows;
        i
    };
    let rows = || vec![row("a", "SW-1", &[]), row("b", "SW-2", &[("refines", "a")])];
    let old = of(rows());
    assert!(called_otherwise(&Index::default(), &old));
    assert!(!called_otherwise(&old, &of(rows())));
    let changed = |f: fn(&mut Row)| {
        let mut r = rows();
        f(&mut r[0]);
        called_otherwise(&old, &of(r))
    };
    assert!(changed(|r| r.key = Some("SW-9".into())));
    assert!(changed(|r| r.title = Some("Other".into())));
    assert!(changed(|r| r.file = "b.md".into()));
    assert!(changed(|r| r.ty = "u".into()));
    assert!(!changed(|r| r.line = 7));
    assert!(!changed(|r| r.status = Some("done".into())));
    assert!(!changed(|r| r.links.clear()));
    assert!(called_otherwise(&old, &of(rows()[..1].to_vec())));
    let shell = include_str!("../shell.rs");
    for f in [
        "markdown_read",
        "markdown_part",
        "markdown_leaves",
        "plain_read",
        "item_chip",
    ] {
        let at = shell.find(&format!("fn {f}(")).expect(f);
        let body = &shell[at..at + shell[at..].find("\n}\n").unwrap()];
        assert!(body.contains("track_names()"), "{f}");
    }
}

/// <tyr-item id="c86f3bf4-3b63-4dc9-9ff5-110e4f097586" type="unittest">
/// Going to an item in Document before the items are read names no document, least of all the
/// one shown, and is asked for again once they are; elsewhere, or with the document named, there
/// is nothing to wait for.
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn an_items_document_waits_for_the_items() {
    let mut r = Route {
        persp: Persp::Document,
        file: Some("a.md".into()),
        ..Route::default()
    };
    assert!(!waits_for_file(&r, false));
    r.item = Some("SW-1".into());
    assert!(!waits_for_file(&r, false));
    let to = unread_route(r.clone(), "SW-2");
    assert_eq!(
        (to.item.as_deref(), to.file.as_deref()),
        (Some("SW-2"), None)
    );
    assert!(waits_for_file(&to, false) && !waits_for_file(&to, true));
    r.persp = Persp::Browse;
    let to = unread_route(r, "SW-2");
    assert_eq!(to.item.as_deref(), Some("SW-2"));
    assert!(!waits_for_file(&to, false));
}

/// <tyr-item id="367610aa-bb8a-40d8-9c00-399ddf62323d" type="unittest">
/// A write is known as this window's by the items it names with what was seen of them: one, many,
/// or those a link is written in; not by the file of a reference, nor without what was seen.
/// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_names_its_items() {
    let of = |op: &str, args: Value| -> Vec<String> {
        named(op, &args).iter().map(|n| n.to_string()).collect()
    };
    assert_eq!(of("edit", json!({"item": "a", "expected": "h"})), ["a"]);
    let many = json!({"items": ["a", "b"], "expected": ["h", "k"]});
    assert_eq!(of("set", many), ["a", "b"]);
    for op in ["link", "unlink"] {
        let one = json!({"from": "a", "to": "t", "expected": "h"});
        assert_eq!(of(op, one), ["a"]);
        let many = json!({"from": ["a", "b"], "to": ["t"], "expected": ["h", "k"]});
        assert_eq!(of(op, many), ["a", "b"]);
    }
    assert!(of("ref", json!({"from": "a.md", "to": "t", "expected": "h"})).is_empty());
    assert!(of("link", json!({"from": "a", "to": "t"})).is_empty());
}
