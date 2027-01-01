//! Tests of the items chosen in Search changed together (`app/many.rs`).

use super::*;

/// Run `query` in Search and choose every match.
pub(super) fn choose(app: &mut App, query: &str) {
    press(app, KeyCode::Char('3'));
    app.search.clear_choice();
    app.search.part = search::Part::Input;
    app.search.text = query.into();
    press(app, KeyCode::Enter);
    press(app, KeyCode::Char('*'));
}

/// What a change would do, as shown: the lines, and what Enter does.
pub(super) fn look(app: &App) -> (Vec<String>, Option<String>) {
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            app::Prompt::Look(l) => (
                l.lines.iter().map(|(_, t)| t.clone()).collect(),
                l.go.clone(),
            ),
            _ => panic!("a question: {:?}", question(app)),
        },
        _ => panic!("no wizard: {}", app.status),
    }
}

fn labels(m: &app::ActionsMenu) -> Vec<String> {
    (m.items.iter())
        .map(|i| format!("{} {}", i.key, i.label))
        .collect()
}

fn chosen(app: &App) -> Vec<String> {
    (app.search.reading().iter())
        .map(|r| focused_key_of(app, *r))
        .collect()
}

/// <tyr-item id="7fd983a3-75fa-4b03-a8db-a0230ed7d22f" type="unittest">
/// Words found by a field alone: the row says in which, by the name the model shows, the box
/// how many such matches there are, and the menu that changes the chosen items how many of
/// those are. Words that only a listed project has are said to be there.
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn matches_in_fields_are_said() {
    let d = tempfile::tempdir().unwrap();
    let top = tyr_core::store::canonical(d.path()).unwrap();
    let write = |p: &str, text: String| {
        std::fs::create_dir_all(top.join(p).parent().unwrap()).unwrap();
        std::fs::write(top.join(p), text).unwrap();
    };
    let model = |rest: &str| {
        format!(
            "{rest}\nfiles: [{{name: markdown, tags: hidden}}]\nitems:\n  - {{name: req, fields: [{{name: acceptance, type: text, label: Accepted when}}]}}\n"
        )
    };
    let item = |n: u8, title: &str, accepted: &str| {
        format!(
            "<tyr-item id=\"1000000{n}-0000-4000-8000-000000000000\" type=\"req\">\n{title}\n<tyr-field name=\"acceptance\">{accepted}</tyr-field>\n</tyr-item>\n\n"
        )
    };
    write(
        "app/tyr-model.yaml",
        model("id: demo/app\nexternals: [{id: probe-kit, path: ../kit}]"),
    );
    write("kit/tyr-model.yaml", model("id: probe-kit"));
    write(
        "app/a.md",
        item(1, "Warm up", "seen at 20 °C") + &item(2, "At 20 °C", "seen"),
    );
    write("kit/k.md", item(3, "Accuracy", "0.1"));
    let ws = Workspace::open(&top.join("app"), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();

    choose(&mut app, "°C");
    let s = screen(&app, 160, 40);
    assert!(s.contains(" 2 items, 1 in fields only · 2 chosen "), "{s}");
    let lines: Vec<&str> = s
        .lines()
        .filter(|l| l.contains("in Accepted when"))
        .collect();
    assert_eq!(lines.len(), 1, "{s}");
    assert!(lines[0].contains("Warm up"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(menu(&app).title, "2 chosen items, 1 in fields only");
    press(&mut app, KeyCode::Esc);

    app.search.part = search::Part::Input;
    app.search.text = String::new();
    typed(&mut app, "accuracy");
    let s = screen(&app, 160, 40);
    assert!(s.contains("probe-kit has 1 item with these words."), "{s}");
}

/// <tyr-item id="ca71be41-4380-4bd5-8c6a-aa77ef7d5000" type="unittest">
/// Space in Search is for the item in focus with no or one row chosen; with two it opens the
/// actions for the chosen items, whose last one leads to those of the item in focus. In a
/// read-only session each says why it cannot be used.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn the_menu_of_the_chosen_items() {
    let (d, mut app) = example();
    choose(&mut app, "type == \"sw_req\"");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    assert!(menu(&app).title.starts_with("Actions for SW-BRK-"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.search.chosen.len(), 1);
    press(&mut app, KeyCode::Char(' '));
    assert!(menu(&app).title.starts_with("Actions for SW-BRK-"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('*'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("space 2 chosen items"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(menu(&app).title, "2 chosen items");
    let focused = focused_key(&app);
    assert_eq!(
        labels(menu(&app)),
        [
            "s set a field",
            "a add a link",
            "p point links at another item",
            "x remove a link",
            "m move",
            &format!("i only {focused}, the focused item…")
        ]
    );
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(menu(&app).title, format!("Actions for {focused}"));

    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, None).unwrap();
    choose(&mut app, "type == \"sw_req\"");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    assert!(app.status.contains("read-only"), "{}", app.status);
}

/// <tyr-item id="ec26d5f0-e79c-4721-b33b-d5f2ce10aabe" type="unittest">
/// Setting a field of the chosen items: a field that only some types have is offered with
/// how many have it, a key typed says why it is not; each value says how many have it now.
/// What would change is shown before anything is written, by old and new value, with the items that have it
/// already, those left out and why, and the reviewed links that turn suspect. Backspace goes
/// back to each question with its answer, Escape writes nothing and keeps the choice. Enter
/// writes, says what it did, and the items stay chosen though the query no longer finds
/// them.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn set_a_field_of_the_chosen_items() {
    let (d, mut app) = example();
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    choose(
        &mut app,
        "type in [\"sw_req\", \"sys_req\"] && asil != \"C\"",
    );
    assert_eq!(app.search.chosen.len(), 4);
    let all = chosen(&app);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(question(&app).0, "Set a field of 4 items");
    let fields = rows(&app);
    assert!(
        fields[0].contains("B (2)") && fields[0].contains("D (2)"),
        "{fields:?}"
    );
    assert!(
        fields.iter().any(|f| f.contains("2 of 4 items have it: ")),
        "{fields:?}"
    );
    typed(&mut app, "key");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("set it for one item at a time"),
        "{}",
        app.status
    );
    for _ in 0..3 {
        press(&mut app, KeyCode::Backspace);
    }
    answer(&mut app, "asil");
    let (title, value, _) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("Set Asil of 4 items", "")
    );
    let s = screen(&app, 100, 40);
    assert!(s.contains("(2 now)"), "{s}");
    typed(&mut app, "D");
    press(&mut app, KeyCode::Enter);
    let (lines, go) = look(&app);
    assert_eq!(go.as_deref(), Some("set 2 items"));
    assert_eq!(lines[0], "2 items change in 2 files.");
    assert!(lines[1].starts_with("B → D  2: S"), "{lines:?}");
    assert_eq!(lines[2], "2 have it already.");
    assert!(lines[3].ends_with("turn suspect."), "{lines:?}");
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
    let s = screen(&app, 70, 24);
    assert!(
        s.contains("enter: set 2 items  backspace: back  esc: cancel"),
        "{s}"
    );

    // Back, question by question, each with what was answered.
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, "D");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, "asil");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(app.search.chosen.len(), 4);

    // A field two of them have.
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "latency");
    typed(&mut app, "7");
    press(&mut app, KeyCode::Enter);
    let (lines, _) = look(&app);
    assert!(
        lines.contains(&"2 items are left out: no field Latency ms (2 sys_req).".to_string()),
        "{lines:?}"
    );
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "asil");
    answer(&mut app, "C");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("set Asil of 4 items in 2 files · "),
        "{}",
        app.status
    );
    assert!(app.status.contains("turned suspect"), "{}", app.status);
    let stays = app.status.rsplit(" · ").next().unwrap();
    assert!(
        stays.ends_with("approved, now with another asil"),
        "{stays}"
    );
    assert!(app.search.matches.is_empty());
    let mut still = chosen(&app);
    still.sort();
    let mut all = all;
    all.sort();
    assert_eq!(still, all);
    // The next change of them, then a new search lets them go.
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(menu(&app).title, "4 chosen items");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Enter);
    assert!(app.search.chosen.is_empty());
}

/// <tyr-item id="8fde6e4c-3030-4e02-bd5c-e6350d21a4fe" type="unittest">
/// A value one of the chosen items cannot take is refused at its question, with the items in
/// the way named, what was typed kept, and nothing written. An item changed by another
/// program after what would change was shown refuses the write too: it is shown anew with
/// why, and Enter there writes.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_of_many_refused_keeps_the_answers() {
    let (d, mut app) = example();
    let sw = d.path().join("requirements/software/brake-sw.md");
    let before = std::fs::read_to_string(&sw).unwrap();
    choose(&mut app, "type == \"sw_req\"");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "latency");
    typed(&mut app, "-3");
    press(&mut app, KeyCode::Enter);
    let (_, value, error) = question(&app);
    let error = error.unwrap();
    assert_eq!(value, "-3");
    assert!(
        error.contains("SW-BRK-1") && error.contains("SW-BRK-2"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);

    for _ in 0..2 {
        press(&mut app, KeyCode::Backspace);
    }
    typed(&mut app, "8");
    press(&mut app, KeyCode::Enter);
    assert_eq!(look(&app).1.as_deref(), Some("set 2 items"));
    // Another program rewrites one of them.
    let other = before.replace("Brake light output", "Brake light output signal");
    std::fs::write(&sw, &other).unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), other);
    assert_eq!(look(&app).1.as_deref(), Some("set 2 items"));
    let s = screen(&app, 100, 40);
    assert!(s.contains("SW-BRK-2 changed"), "{s}");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("set Latency ms of 2 items"),
        "{}",
        app.status
    );
    let now = std::fs::read_to_string(&sw).unwrap();
    assert_eq!(now.matches("latency_ms=\"8\"").count(), 2);
}

/// <tyr-item id="c4a42764-cc30-4767-b72d-fd044ae7decb" type="unittest">
/// A field of several values is set, added to or taken from for the chosen items; taking away
/// a value leaves the others, and an item without it is counted as such.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn values_added_and_taken_away() {
    let model = concat!(
        "items:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: carts, type: {type: enum, values: [mini, midi, maxi]}, multiple: true}\n",
    );
    let text = concat!(
        "<tyr-item id=\"a1a1a1a1-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\" carts=\"mini\">\nBell.\n</tyr-item>\n\n",
        "<tyr-item id=\"a2a2a2a2-0000-4000-8000-000000000002\" type=\"req\" key=\"R-2\">\nHorn.\n</tyr-item>\n",
    );
    let (d, mut app) = small(model, "a.md", text);
    let read = || std::fs::read_to_string(d.path().join("a.md")).unwrap();
    choose(&mut app, "type != \"\"");
    let go = |app: &mut App, how: &str, value: &str| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('s'));
        answer(app, "carts");
        answer(app, how);
        // Nothing ticked: refused.
        press(app, KeyCode::Enter);
        assert_eq!(
            question(app).2.as_deref(),
            Some("give at least one value"),
            "{how}"
        );
        typed(app, value);
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Enter);
    };
    go(&mut app, "add", "maxi");
    assert!(
        look(&app)
            .0
            .contains(&"mini → mini, maxi  1: R-1".to_string())
            || look(&app)
                .0
                .contains(&"Mini → Mini, Maxi  1: R-1".to_string()),
        "{:?}",
        look(&app)
    );
    press(&mut app, KeyCode::Enter);
    assert!(read().contains("carts=\"mini, maxi\"") && read().contains("carts=\"maxi\""));
    go(&mut app, "take", "mini");
    let (lines, does) = look(&app);
    assert_eq!(does.as_deref(), Some("set 1 item"));
    assert!(
        lines.contains(&"1 does not have it.".to_string()),
        "{lines:?}"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(read().matches("carts=\"maxi\"").count(), 2);
}

/// <tyr-item id="42c5cdc7-2cd9-41c0-9fb9-81503356bc0a" type="unittest">
/// Linking the chosen items: only what each of them may link to is offered, a chosen item typed
/// says why not; the links that would be added are shown with those there already, and
/// written together. With nothing to add, Enter writes nothing.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn link_the_chosen_items() {
    let (d, mut app) = chapters();
    let file = d.path().join("reqs/pedal.md");
    choose(&mut app, "type == \"sw_req\"");
    let link = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('a'));
    };
    link(&mut app);
    assert_eq!(question(&app).0, "Link 2 items to");
    assert_eq!(rows(&app).len(), 2);
    typed(&mut app, "SW-PED-1");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "SW-PED-1 is one of the chosen items");
    press(&mut app, KeyCode::Esc);
    link(&mut app);
    answer(&mut app, "SYS-1");
    assert_eq!(
        look(&app),
        (
            vec![
                "1 item gets a link in 1 file.".to_string(),
                "refines → SYS-1  1: SW-PED-2".to_string(),
                "1 has it already.".to_string(),
            ],
            Some("add 1 link".to_string())
        )
    );
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("added 1 link in 1 file"),
        "{}",
        app.status
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.matches("target=\"1aaaaaaa").count(), 2);
    link(&mut app);
    answer(&mut app, "SYS-1");
    assert_eq!(look(&app).1, None);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "nothing to write: backspace goes back");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    // Types no item can be linked from together.
    press(&mut app, KeyCode::Esc);
    choose(&mut app, "type != \"\"");
    link(&mut app);
    assert!(
        app.status.contains("choose items of one type"),
        "{}",
        app.status
    );
}

/// <tyr-item id="6d1a84fa-9e96-49f7-8aaf-2b1777b714cf" type="unittest">
/// Links of a reviewed type from the chosen items wait for a review, as is said before they are
/// written; the link of the focused item alone counts as reviewed.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn links_of_the_chosen_items_wait_for_a_review() {
    let (d, mut app) = two_types();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let text = text.replace("{name: relates}", "{name: relates, review: true}");
    std::fs::write(&model, text).unwrap();
    app.rescan().unwrap();
    let reviewed = |n: u32| {
        let text = std::fs::read_to_string(d.path().join(format!("part{n}.md"))).unwrap();
        assert!(text.contains("<tyr-link type=\"relates\""), "{text}");
        text.contains("reviewed=")
    };
    choose(&mut app, "type == \"b\"");
    action(&mut app, 'a');
    answer(&mut app, "S-1");
    assert!(reviewed(3), "{}", app.status);
    choose(&mut app, "type != \"s\"");
    action(&mut app, 'a');
    answer(&mut app, "S-1");
    let said = "Each new link needs a review.".to_string();
    assert_eq!(look(&app).0.last(), Some(&said));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("[unreviewed-link]"), "{}", app.status);
    assert_eq!(
        (reviewed(1), reviewed(2), reviewed(3)),
        (false, false, true)
    );
}

/// <tyr-item id="86bb2ed0-f25e-4a02-9c23-649adc4c19db" type="unittest">
/// Moving the chosen items: the places are those left without them, with none chosen; what
/// would move, from where and in which order is shown, Backspace goes back to the place,
/// and Enter moves them together. "a new file…" in the list of documents, for one item too, takes a path, refuses one the items'
/// types may not be in with the path kept, and moves them into a file made for them.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn move_the_chosen_items() {
    let (d, mut app) = chapters();
    let file = d.path().join("reqs/pedal.md");
    choose(&mut app, "type == \"sw_req\"");
    let start = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('m'));
    };
    start(&mut app);
    assert_eq!(question(&app).0, "Move 2 items to: reqs/pedal.md");
    assert!(picker(&app).unchosen);
    assert!(
        !rows(&app).iter().any(|r| r.contains("SW-PED")),
        "{:?}",
        rows(&app)
    );
    typed(&mut app, "empty");
    press(&mut app, KeyCode::Enter);
    let (lines, go) = look(&app);
    assert_eq!(
        lines,
        [
            "2 items go under Empty chapter, in the order of the matches.",
            "in reqs/pedal.md",
            "SW-PED-1, SW-PED-2",
        ]
    );
    assert_eq!(go.as_deref(), Some("move 2 items"));
    press(&mut app, KeyCode::Backspace);
    let p = picker(&app);
    assert_eq!(p.current().unwrap().label, "under Empty chapter");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("moved 2 items under Empty chapter · reqs/pedal.md"),
        "{}",
        app.status
    );
    let text = std::fs::read_to_string(&file).unwrap();
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(at("## Empty") < at("SW-PED-1") && at("SW-PED-1") < at("SW-PED-2"));
    assert!(at("SW-PED-2") < at("## Prose"));

    // There already: nothing to write.
    start(&mut app);
    typed(&mut app, "empty");
    press(&mut app, KeyCode::Enter);
    assert_eq!(look(&app).1, None);
    press(&mut app, KeyCode::Backspace);

    // Into a new file.
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    assert_eq!(rows(&app).last().unwrap(), "a new file…");
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "notes/lamp.md");
    let (_, value, error) = question(&app);
    assert_eq!(value, "notes/lamp.md");
    assert!(error.unwrap().contains("may not be in"));
    answer(&mut app, "reqs/lamp.md");
    assert_eq!(rows(&app)[0], "▶ into reqs/lamp.md, a new file");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let said = "moved 2 items into reqs/lamp.md, a new file";
    assert!(app.status.starts_with(said), "{}", app.status);
    let new = std::fs::read_to_string(d.path().join("reqs/lamp.md")).unwrap();
    assert_eq!(new.matches("<tyr-item").count(), 2);

    // One item, its own way.
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Enter);
    start(&mut app);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "reqs/one.txt");
    assert!(question(&app).2.is_some());
    answer(&mut app, "reqs/one.md");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("moved SW-PED-1 "), "{}", app.status);
    assert!(d.path().join("reqs/one.md").exists());
}

/// <tyr-item id="97dda67e-2b1f-452d-bc1e-e54fc352ab75" type="unittest">
/// An item that cannot be written, one in a blockquote, is named with the reason before a
/// field is set or the items move, and nothing is written; let go, the others change.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_in_the_way_is_named() {
    let model = concat!(
        "items:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: {type: enum, values: [draft, approved]}}\n",
    );
    let text = concat!(
        "# Horn\n\n",
        "<tyr-item id=\"a1a1a1a1-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\nBell.\n</tyr-item>\n\n",
        "> <tyr-item id=\"a2a2a2a2-0000-4000-8000-000000000002\" type=\"req\" key=\"R-2\">\n> Horn.\n> </tyr-item>\n\n",
        "<tyr-item id=\"a3a3a3a3-0000-4000-8000-000000000003\" type=\"req\" key=\"R-3\">\nSiren.\n</tyr-item>\n\n",
        "# Lamp\n",
    );
    let (d, mut app) = small(model, "a.md", text);
    let read = || std::fs::read_to_string(d.path().join("a.md")).unwrap();
    choose(&mut app, "type != \"\"");
    let named = |app: &App| {
        let error = question(app).2.unwrap_or_default();
        assert!(error.contains("1 of 3 items cannot be: R-2: "), "{error}");
        assert!(error.contains("blockquote"), "{error}");
    };
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "status");
    answer(&mut app, "approved");
    named(&app);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    typed(&mut app, "lamp");
    press(&mut app, KeyCode::Enter);
    named(&app);
    assert_eq!(read(), text);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(chosen(&app), ["R-1", "R-3"]);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    typed(&mut app, "lamp");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let now = read();
    let at = |s: &str| now.find(s).unwrap();
    assert!(at("# Lamp") < at("R-1") && at("R-1") < at("R-3") && at("R-2") < at("# Lamp"));
}

/// <tyr-item id="215c0784-4f55-4459-877b-83ebde742dbe" type="unittest">
/// Chosen items whose types share no document cannot be moved together: the terminal UI says
/// so, with their types, instead of asking for a place.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn types_without_a_common_document_do_not_move() {
    let (_d, mut app) = example();
    choose(&mut app, "type in [\"sw_req\", \"sys_req\"]");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    assert!(
        app.status.contains("no document may hold all") && app.status.contains("sw_req, sys_req"),
        "{}",
        app.status
    );
    assert_eq!(app.search.chosen.len(), 4);
}

/// Two types that may both be linked by `relates`, one of them by `refines` and `covers`
/// too, in documents of their own.
fn two_types() -> (tempfile::TempDir, App) {
    let model = concat!(
        "items:\n",
        "  - name: a\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: ref, type: string}\n",
        "  - name: b\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: ref, type: string, unique: true}\n",
        "  - name: s\n    fields:\n      - {name: key, type: string, unique: true}\n",
        "links:\n  - {name: refines, from: a, to: s}\n  - {name: covers, from: a, to: s}\n  - {name: relates}\n",
    );
    let (d, mut app) = small(model, "need.md", &item(9, "s", "S-1"));
    for (n, ty) in [(1, "a"), (2, "a"), (3, "b")] {
        let key = format!("{}-{n}", ty.to_uppercase());
        let text = format!("# Part {n}\n\n{}", item(n, ty, &key));
        std::fs::write(d.path().join(format!("part{n}.md")), text).unwrap();
    }
    app.rescan().unwrap();
    (d, app)
}

fn item(n: u32, ty: &str, key: &str) -> String {
    format!(
        "<tyr-item id=\"{n}{n}{n}{n}{n}{n}{n}{n}-0000-4000-8000-000000000000\" type=\"{ty}\" key=\"{key}\">\nThe bell rings {n} times.\n</tyr-item>\n"
    )
}

fn action(app: &mut App, key: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(key));
}

/// <tyr-item id="6bc7f070-da8a-4044-b6f3-69db7f75411d" type="unittest">
/// The link type is one that every chosen item may use: the only one is taken, not the
/// default of each item's own type, and of several one is asked for. A target changed after
/// it was shown refuses the write, since that is what was chosen; so does a chosen
/// item deleted meanwhile, and the others are linked with the next Enter.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn one_link_type_for_all_of_them() {
    let (d, mut app) = two_types();
    let read = |n: u32| std::fs::read_to_string(d.path().join(format!("part{n}.md"))).unwrap();
    choose(&mut app, "type != \"s\"");
    action(&mut app, 'a');
    answer(&mut app, "S-1");
    assert_eq!(look(&app).0[1], "relates → S-1  3: A-1, A-2, B-3");
    press(&mut app, KeyCode::Esc);

    choose(&mut app, "type == \"a\"");
    action(&mut app, 'a');
    answer(&mut app, "S-1");
    assert_eq!(question(&app).0, "Link type");
    let types = rows(&app);
    assert_eq!(types.len(), 3, "{types:?}");
    answer(&mut app, "covers");
    assert_eq!(look(&app).0[1], "covers → S-1  2: A-1, A-2");
    let louder = item(9, "s", "S-1").replace("rings", "rings loudly");
    std::fs::write(d.path().join("need.md"), louder).unwrap();
    press(&mut app, KeyCode::Enter);
    let error = |app: &App| match &app.mode {
        Mode::Wizard(w) => w.error.clone().unwrap_or_default(),
        _ => panic!("no wizard: {}", app.status),
    };
    assert!(error(&app).contains("S-1 changed"), "{}", error(&app));
    std::fs::remove_file(d.path().join("part2.md")).unwrap();
    press(&mut app, KeyCode::Enter);
    let said = "1 of the items was deleted meanwhile";
    assert!(error(&app).contains(said), "{}", error(&app));
    assert!(!read(1).contains("covers"));
    assert_eq!(look(&app).0[1], "covers → S-1  1: A-1");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("added 1 link in 1 file"),
        "{}",
        app.status
    );
    assert!(read(1).contains("covers"));
}

/// <tyr-item id="fc8e3d5f-4e03-471f-a383-d6fc482b787c" type="unittest">
/// A field that is unique in one of the chosen types only is not offered, whichever comes
/// first. A chosen item without an id is refused before any question, with the command that
/// gives it one.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn what_cannot_be_changed_together_is_said_first() {
    let (d, mut app) = two_types();
    choose(&mut app, "type != \"s\"");
    action(&mut app, 's');
    assert!(
        app.status.contains("no field that several"),
        "{}",
        app.status
    );

    let bare = "\n<tyr-item type=\"a\" key=\"A-7\">\nThe horn.\n</tyr-item>\n";
    let file = d.path().join("part1.md");
    let text = std::fs::read_to_string(&file).unwrap() + bare;
    std::fs::write(&file, &text).unwrap();
    app.rescan().unwrap();
    choose(&mut app, "type == \"a\"");
    if chosen(&app).contains(&"A-7".to_string()) {
        action(&mut app, 's');
        let fix = "has no id: `tyr check --fix`";
        assert!(app.status.contains(fix), "{}", app.status);
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

/// <tyr-item id="6ade6861-fd6c-401a-9bec-4d9a7b4cb686" type="unittest">
/// Moving the chosen items says which files would be left empty and removed; Ctrl+T, for new
/// items, changes nothing there. The items stay chosen when a rescan finds that the search
/// no longer matches them, and when Search is left and opened again.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn moving_says_what_goes_and_the_choice_stays() {
    let (d, mut app) = two_types();
    let bare = std::fs::read_to_string(d.path().join("part2.md")).unwrap();
    let bare = bare.replace("# Part 2\n\n", "");
    std::fs::write(d.path().join("part2.md"), bare).unwrap();
    app.rescan().unwrap();
    choose(&mut app, "type == \"a\" && file != \"part3.md\"");
    let focused = focused_key(&app);
    action(&mut app, 'm');
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "part3");
    typed(&mut app, "under part 3");
    press(&mut app, KeyCode::Enter);
    let gone = "part2.md holds nothing else and is removed.".to_string();
    let shown = look(&app);
    assert!(shown.0.contains(&gone), "{shown:?}");
    press_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
    );
    assert_eq!(look(&app), shown);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("removed, now empty: part2.md"),
        "{}",
        app.status
    );
    assert_eq!(focused_key(&app), focused);
    let text = std::fs::read_to_string(d.path().join("part3.md")).unwrap();
    assert!(
        text.find("B-3").unwrap() < text.find("A-1").unwrap(),
        "{text}"
    );
    assert!(app.search.matches.is_empty());
    std::fs::write(d.path().join("other.md"), "# Other\n").unwrap();
    app.rescan().unwrap();
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(chosen(&app), ["A-1", "A-2"]);
}

/// <tyr-item id="51d82774-6093-4976-815c-31a26265eefc" type="unittest">
/// A field that the chosen items' key is computed of says, before and after, how many
/// references are rewritten with the new keys.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_that_makes_the_chosen_keys() {
    let (d, mut app) = example();
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let part = "\n  - name: part\n    fields:\n      - {name: no, type: string}\n      - {name: side, type: string}\n      - {name: ref, derive: '{side}-{no}', unique: true}\n";
    assert!(text.contains("\nitems:\n"));
    std::fs::write(
        &model,
        text.replacen("\nitems:", &format!("\nitems:{}", part.trim_end()), 1),
    )
    .unwrap();
    let parts: String = (1..=2)
        .map(|n| {
            format!(
                "<tyr-item id=\"0000000{n}-0000-4000-8000-0000000000aa\" type=\"part\" no=\"{n}\" side=\"L\">\n\n# Part {n}\n\n</tyr-item>\n\n"
            )
        })
        .collect();
    let file = d.path().join("requirements/parts.md");
    let refers = "See <tyr-ref target=\"00000001-0000-4000-8000-0000000000aa\"/>.\n";
    std::fs::write(&file, format!("# Parts\n\n{refers}\n{parts}")).unwrap();
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let fix = tyr_core::api::check::CheckArgs {
        fix: true,
        ..Default::default()
    };
    tyr_core::api::check::run(&mut ws, &fix).unwrap();
    press(&mut app, KeyCode::Char('r'));
    choose(&mut app, "type == \"part\"");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('s'));
    answer(&mut app, "side");
    answer(&mut app, "R");
    let (lines, _) = look(&app);
    let line = "The keys change: 1 reference in 1 file rewritten too.";
    assert!(lines.iter().any(|l| l == line), "{lines:?}");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("; 1 reference rewritten"),
        "{}",
        app.status
    );
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.contains(">[R-1]("), "{now}");
}
