//! The questions of a change of one item: what they offer, and that an answer refused, a step
//! back or a change on disk keeps what was answered.

use super::*;

/// The file questions and items of `examples/brake`.
const SW: &str = "requirements/software/brake-sw.md";

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

fn act(app: &mut App, c: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(c));
}

/// <tyr-item id="51ba9f2c-66c8-469c-8605-710ab577562c" type="unittest">
/// The question for a title says that an empty one is written as a placeholder, and
/// Backspace, where nothing is typed, goes back to the question before with its answer,
/// also for a required choice; where something is typed it only deletes, and the keys do not
/// name it. Nothing is written on the way.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn backspace_goes_back_a_question() {
    let (d, mut app) = example();
    let before = std::fs::read_to_string(d.path().join(SW)).unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('c'));
    answer(&mut app, "sw_req refines");
    assert_eq!(question(&app).1, SW);
    press(&mut app, KeyCode::Enter);
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains("empty: written as \"TODO: title\""), "{w}: {s}");
        assert!(s.contains("backspace: back"), "{w}: {s}");
    }
    typed(&mut app, "D");
    assert!(!screen(&app, 160, 40).contains("backspace: back"));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).0, "New sw_req: title");
    press(&mut app, KeyCode::Backspace);
    let file = ("New sw_req: file".to_string(), SW.to_string(), None);
    assert_eq!(question(&app), file);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).0, "New item downstream of SYS-BRK-2");
    // The first question has none before it.
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).0, "New item downstream of SYS-BRK-2");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "Dimmed light");
    // A key refused, then back from the emptied question: the title is still there.
    answer(&mut app, "SW-BRK-1");
    assert!(question(&app).2.is_some());
    press_key(&mut app, ctrl('u'));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, "Dimmed light");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "B");
    assert_eq!(std::fs::read_to_string(d.path().join(SW)).unwrap(), before);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-3"), "{}", app.status);
}

/// <tyr-item id="cec94839-325d-4806-a011-12ee6f4aec27" type="unittest">
/// The file for a new child is chosen from those its type may be in, each with its number of
/// items, the one suggested chosen; a path typed that is none of them leads to the question
/// for another file with it filled in, which names the paths the model allows, and is refused
/// there with them; Backspace leads back to the list.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_childs_file_is_chosen_from_a_list() {
    let (d, mut app) = example();
    let more = "requirements/software/lamp.md";
    std::fs::write(d.path().join(more), "# Lamp\n").unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('c'));
    answer(&mut app, "sw_req refines");
    let labels: Vec<String> = (picker(&app).options.iter())
        .map(|o| format!("{} {}", o.label, o.aside))
        .collect();
    let brake = format!("{SW} 3 items");
    let lamp = format!("{more} no items");
    assert_eq!(labels, [brake.as_str(), &lamp, "another file… "]);
    assert_eq!(question(&app).1, SW);
    // Scattered letters choose none.
    answer(&mut app, "requirements/brake.md");
    let hint = "its path in the project (allowed: requirements/software/**)";
    assert!(screen(&app, 160, 40).contains(hint));
    assert_eq!(
        question(&app),
        (
            "New sw_req: another file".into(),
            "requirements/brake.md".into(),
            None
        )
    );
    press(&mut app, KeyCode::Enter);
    let error = question(&app).2.unwrap();
    assert_eq!(
        error,
        "sw_req items may not be in requirements/brake.md (allowed: requirements/software/**)"
    );
    press_key(&mut app, ctrl('u'));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).0, "New sw_req: file");
    typed(&mut app, "lamp");
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 100, 40);
    assert!(s.contains("at the end of lamp.md"), "{s}");
}

/// <tyr-item id="ecf358a7-ff12-4616-b26c-c3f7df2da670" type="unittest">
/// A list or table by a query keeps its questions when an answer is refused: an unknown
/// column, a project that is not there, a query that fails and a limit that is no number are
/// each refused at their own question, with what was typed, before the next is asked, and nothing is written. The order
/// and the limit chosen are written; the questions say how many items the query finds.
/// <tyr-link type="verifies" target="8253e961-a1c9-41a1-b6ce-8d28bc137833"></tyr-link>
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn a_refused_query_is_asked_again() {
    let (d, mut app) = example();
    let before = std::fs::read_to_string(d.path().join(SW)).unwrap();
    app.focus_key_for_test("SW-BRK-2");
    act(&mut app, 't');
    assert_eq!(question(&app).0, "Items of");
    let all: Vec<_> = (picker(&app).options.iter())
        .map(|o| (o.label.clone(), o.value.clone()))
        .collect();
    let other = "tyr/brake-customer-reqs";
    let want = [("this project tyr/brake-example", ""), (other, other)];
    assert_eq!(all, want.map(|(l, v)| (l.to_string(), v.to_string())));
    // This project is offered first.
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "key, titel");
    let (title, value, error) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("Table columns", "key, titel")
    );
    assert!(error.is_some_and(|e| e.contains("titel")));
    answer(&mut app, "key, title");
    for q in ["type == \"sys_req", "statsu == \"draft\"", ""] {
        answer(&mut app, q);
        let (title, value, error) = question(&app);
        assert_eq!((title.as_str(), value.as_str()), ("Items where", q));
        assert!(error.is_some(), "{q}");
    }
    assert!(!screen(&app, 70, 40).contains("Order of"));
    answer(&mut app, "type == \"sys_req\"");
    assert_eq!(question(&app).0, "Order of the 2 items it finds");
    answer(&mut app, "key");
    for n in ["two", "0", "-1"] {
        answer(&mut app, n);
        let (title, value, error) = question(&app);
        assert_eq!(
            (title.as_str(), value.as_str()),
            ("Limit of the 2 items it finds", n)
        );
        let why = "the limit is a number of items, 1 or more";
        assert_eq!(error.as_deref(), Some(why));
    }
    assert_eq!(std::fs::read_to_string(d.path().join(SW)).unwrap(), before);
    answer(&mut app, "1");
    assert!(
        app.status
            .starts_with("wrote a table of the first 1 item the query finds at "),
        "{}",
        app.status
    );
    let text = std::fs::read_to_string(d.path().join(SW)).unwrap();
    let query = "<tyr-query q='type == \"sys_req\"' sort=\"key\" limit=\"1\"/>";
    assert!(text.contains(query), "{text}");
}

/// <tyr-item id="8106b07f-2307-4f6d-a293-7c82a1db5ffa" type="unittest">
/// A table by a query can ask another project of the model: its name stands in the question for
/// the query, whose example names a type of it; a query it cannot answer is refused; what is
/// found and written is that project's. It is offered first for the next one, as every query of
/// the item asks it then. One that is not available is refused where it is chosen.
/// <tyr-link type="verifies" target="8253e961-a1c9-41a1-b6ce-8d28bc137833"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_asks_the_project_chosen() {
    let (d, mut app) = example();
    let other = "tyr/brake-customer-reqs";
    app.focus_key_for_test("SW-BRK-2");
    act(&mut app, 't');
    answer(&mut app, other);
    assert_eq!(
        question(&app).0,
        format!("Table columns for items of {other}")
    );
    answer(&mut app, "key, title");
    assert_eq!(question(&app).0, format!("Items of {other} where"));
    let s = screen(&app, 160, 40);
    assert!(s.contains("type == \"customer_req\""), "{s}");
    // A type of this project, which that one does not have.
    answer(&mut app, "type == \"sys_req\"");
    assert_eq!(question(&app).0, format!("Items of {other} where"));
    assert!(question(&app).2.is_some());
    answer(&mut app, "type == \"customer_req\"");
    let n = app.ws.snapshot().world().members[1]
        .unwrap()
        .project
        .items
        .len();
    assert_eq!(question(&app).0, format!("Order of the {n} items it finds"));
    answer(&mut app, "file");
    answer(&mut app, "");
    let wrote = format!("wrote a table of the {n} items the query finds");
    assert!(app.status.starts_with(&wrote), "{}", app.status);
    let text = std::fs::read_to_string(d.path().join(SW)).unwrap();
    let query = format!("<tyr-query q='type == \"customer_req\"' project=\"{other}\"/>");
    assert!(text.contains(&query), "{text}");

    act(&mut app, 'w');
    assert_eq!(question(&app).0, "Items of");
    assert_eq!(question(&app).1, other);
    press(&mut app, KeyCode::Esc);
    // Gone: refused where it is chosen, and this project still answers.
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("../brake-customer-reqs", "../gone")).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    act(&mut app, 'w');
    answer(&mut app, other);
    let (title, _, error) = question(&app);
    assert_eq!(title, "Items of");
    assert!(error.is_some_and(|e| e.contains("is not available")));
    press_key(&mut app, ctrl('u'));
    answer(&mut app, "this project");
    assert_eq!(question(&app).0, "Items where");
}

/// <tyr-item id="f5869187-d783-479b-a754-de059b3e73b4" type="unittest">
/// The form for a table asks whose items first, so that a column that only that project has is
/// taken and written; its fields are named as an example. One that this project alone has is
/// refused at its own question, with what was typed, and nothing is written.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// <tyr-link type="verifies" target="8253e961-a1c9-41a1-b6ce-8d28bc137833"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_takes_the_columns_of_the_project_chosen() {
    let (d, mut app) = example();
    let other = "tyr/brake-customer-reqs";
    let model = d.path().join("../brake-customer-reqs/tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let field = "    fields:\n";
    assert!(text.contains(field), "{text}");
    let more = format!("{field}      - {{name: market, label: Sold in, type: string}}\n");
    std::fs::write(&model, text.replacen(field, &more, 1)).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-2");
    let before = std::fs::read_to_string(d.path().join(SW)).unwrap();
    act(&mut app, 't');
    answer(&mut app, other);
    let s = screen(&app, 160, 40);
    assert!(s.contains("separated by commas: fields (market"), "{s}");
    answer(&mut app, "key, asil");
    let (title, value, error) = question(&app);
    assert_eq!(title, format!("Table columns for items of {other}"));
    assert_eq!(value, "key, asil");
    let error = error.unwrap();
    assert!(error.contains("this project has it"), "{error}");
    assert_eq!(std::fs::read_to_string(d.path().join(SW)).unwrap(), before);
    answer(&mut app, "key, market");
    answer(&mut app, "type == \"customer_req\"");
    answer(&mut app, "file");
    answer(&mut app, "");
    assert!(app.status.starts_with("wrote a table"), "{}", app.status);
    let text = std::fs::read_to_string(d.path().join(SW)).unwrap();
    assert!(text.contains("| Sold in |"), "{text}");
}

/// <tyr-item id="aa4cdbf5-3dcc-4319-89c3-7aa802685c14" type="unittest">
/// A new item whose neighbour was deleted while its questions were open says so and names the
/// place it goes to instead, the end of the neighbour's chapter; Enter there writes it, with
/// what was answered and the link chosen, the neighbour's still offered first. A new child whose upstream item is gone
/// writes nothing and says that.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_item_survives_its_neighbour() {
    let (d, mut app) = example();
    let file = d.path().join(SW);
    let whole = std::fs::read_to_string(&file).unwrap();
    let without = |name: &str| {
        let at = whole.find(name).unwrap();
        let start = whole[..at].rfind("```xml tyr\n<tyr-item").unwrap();
        let end = whole[at..].find("</tyr-item>\n```\n").unwrap() + at + 16;
        format!("{}{}", &whole[..start], &whole[end..])
    };
    let gone = without("SW-BRK-2</tyr-field>");
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Hill hold");
    answer(&mut app, "SW-BRK-7");
    answer(&mut app, "B");
    // First what the neighbour links to.
    press(&mut app, KeyCode::Down);
    let first = question(&app).1;
    write_later(&file, &gone);
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("New sw_req: refines link", first.as_str())
    );
    let error = error.unwrap();
    assert!(
        error.starts_with("SW-BRK-2, after which it was to go, is gone: enter puts it "),
        "{error}"
    );
    let place = error.rsplit("puts it ").next().unwrap().to_string();
    assert!(!place.contains("SW-BRK-2"), "{place}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), gone);
    press(&mut app, KeyCode::Enter);
    let done = format!("created SW-BRK-7 {place}");
    assert!(app.status.starts_with(&done), "{done}: {}", app.status);
    assert_eq!(app.ws.item_ref(app.focus.unwrap()).title, "Hill hold");
    assert!(app.up.iter().any(|e| e.link == "refines"), "{:?}", app.up);

    app.focus_key_for_test("SW-BRK-7");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "A test");
    write_later(&file, &gone);
    while matches!(app.mode, Mode::Wizard(_)) {
        press(&mut app, KeyCode::Enter);
    }
    assert!(
        app.status.contains("SW-BRK-7 is gone: nothing written"),
        "{}",
        app.status
    );
}

/// <tyr-item id="58096aec-1991-46ea-a819-707582f8c281" type="unittest">
/// The actions menu changes the title of the item in focus, its title filled in, an empty
/// one refused at the question; an item without a title of its own shows why it cannot.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn the_title_is_changed_from_the_actions_menu() {
    let (d, mut app) = example();
    app.focus_key_for_test("SW-BRK-2");
    act(&mut app, 'T');
    assert_eq!(
        question(&app),
        (
            "Title of SW-BRK-2".into(),
            "Brake light output".into(),
            None
        )
    );
    answer(&mut app, "");
    assert_eq!(question(&app).2.as_deref(), Some("a title cannot be empty"));
    answer(&mut app, "Brake lamp output");
    assert!(
        app.status
            .starts_with("SW-BRK-2 title: Brake light output → Brake lamp output"),
        "{}",
        app.status
    );
    let text = std::fs::read_to_string(d.path().join(SW)).unwrap();
    assert!(text.contains("### Brake lamp output\n"), "{text}");
    act(&mut app, 'T');
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "title unchanged");
    // Changed by another program while the question is open: not written over unseen.
    act(&mut app, 'T');
    let other = text.replace("### Brake lamp output", "### Stop lamp output");
    write_later(&d.path().join(SW), &other);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        question(&app).2.as_deref(),
        Some("its title was changed meanwhile, to Stop lamp output: nothing written")
    );
    let s = screen(&app, 160, 40);
    assert!(s.contains("now: Stop lamp output"), "{s}");
    assert_eq!(std::fs::read_to_string(d.path().join(SW)).unwrap(), other);
    press(&mut app, KeyCode::Enter);
    let said = "SW-BRK-2 title: Stop lamp output → Brake lamp output";
    assert!(app.status.starts_with(said), "{}", app.status);
}

/// <tyr-item id="1f6bbb51-5cbe-435f-99cf-a3da3dad1a7b" type="unittest">
/// The question for a new title offers it as written, so that a word changed in it leaves
/// `\*all\*` and `[°C]` as they are.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn a_title_is_offered_as_written() {
    let (d, mut app) = example();
    let file = d.path().join(SW);
    let text = std::fs::read_to_string(&file).unwrap();
    let written = r"### Keep \*all\* in [°C]";
    write_later(&file, &text.replace("### Brake light output", written));
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-2");
    act(&mut app, 'T');
    assert_eq!(question(&app).1, r"Keep \*all\* in [°C]");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "title unchanged");
    act(&mut app, 'T');
    answer(&mut app, r"Hold \*all\* in [°C]");
    let said = "SW-BRK-2 title: Keep *all* in [°C] → Hold *all* in [°C]";
    assert!(app.status.starts_with(said), "{}", app.status);
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.contains("### Hold \\*all\\* in [°C]\n"), "{now}");
}

/// <tyr-item id="9b1e8037-b927-490c-8965-afff7a9f685d" type="unittest">
/// The actions menu deletes the item in focus after showing its title, where it is named and
/// what then dangles, and the lists by a query that leave it out; Esc deletes nothing, a
/// reference added meanwhile is shown before it is deleted, and the next item of the document
/// is then in focus. An item that others link to, or one whose comment holds code, says why it is
/// not deleted. Of a test the lines of its comment are shown, the function that stays and the
/// requirement that loses its last test; then only the comment goes.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_is_deleted_from_the_actions_menu() {
    let (d, mut app) = example();
    let blocked = |app: &mut App, c: char| {
        press(app, KeyCode::Char(' '));
        let why = (menu(app).items.iter().find(|i| i.key == c)).and_then(|i| i.blocked.clone());
        press(app, KeyCode::Esc);
        why
    };
    app.focus_key_for_test("SW-BRK-2");
    assert_eq!(
        blocked(&mut app, 'D').as_deref(),
        Some("4a31d54d links to it")
    );
    let lib = d.path().join("src/lib.rs");
    let code = std::fs::read_to_string(&lib).unwrap();
    let end = "    /// </tyr-item>";
    write_later(
        &lib,
        &code.replacen(end, "    const A: u8 = 1; /// </tyr-item>", 1),
    );
    app.reload().unwrap();
    app.focus_key_for_test("a40ea637");
    let why = blocked(&mut app, 'D').unwrap();
    assert!(
        why.contains("code stands between its tags, on line 13; edit"),
        "{why}"
    );
    write_later(&lib, &code);
    app.reload().unwrap();
    app.focus_key_for_test("a40ea637");
    act(&mut app, 'D');
    for width in [160, 70] {
        let s = screen(&app, width, 40);
        for said in [
            "Its comment goes from src/lib.rs:10-13.",
            "fn light_on_while_braking stays, without a test item.",
            "No other item verifies SYS-BRK-2.",
        ] {
            assert!(s.contains(said), "{said}: {s}");
        }
    }
    press(&mut app, KeyCode::Enter);
    let done =
        "deleted a40ea637 from src/lib.rs · fn light_on_while_braking stays, without a test item";
    assert!(app.status.starts_with(done), "{}", app.status);
    let kept: Vec<&str> = code
        .lines()
        .filter(|l| !l.starts_with("    /// "))
        .collect();
    let now = std::fs::read_to_string(&lib).unwrap();
    assert_eq!(now.lines().collect::<Vec<_>>(), kept);
    // A new requirement that nothing links to.
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Hill hold");
    answer(&mut app, "SW-BRK-7");
    answer(&mut app, "B");
    take_first(&mut app);
    let file = d.path().join(SW);
    let written = std::fs::read_to_string(&file).unwrap();
    act(&mut app, 'D');
    let s = screen(&app, 160, 40);
    for said in [
        "Delete SW-BRK-7?",
        "Hill hold",
        &format!("Its text, fields and links go from {SW}."),
        "enter: delete  esc: cancel",
    ] {
        assert!(s.contains(said), "{said}: {s}");
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);

    act(&mut app, 'D');
    let id = app.ws.item_ref(app.focus.unwrap()).id.clone();
    let notes = d.path().join("requirements/notes.md");
    let text = format!("# Notes\n\nSee <tyr-ref target=\"{id}\">[SW-BRK-7](x)</tyr-ref>.\n");
    write_later(&notes, &text);
    press(&mut app, KeyCode::Enter);
    let named = "Named at requirements/notes.md:3; that reference would then dangle.";
    let s = screen(&app, 160, 40);
    assert!(s.contains(named) && s.contains("is named at"), "{s}");
    let s = screen(&app, 70, 40);
    assert!(s.contains("then dangle"), "{s}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    // Another one is shown too before the item is deleted.
    write_later(&d.path().join("requirements/other.md"), &text);
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("requirements/other.md:3") && s.contains("those references"),
        "{s}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    press(&mut app, KeyCode::Enter);
    let done = format!("deleted SW-BRK-7 from {SW}");
    assert!(app.status.starts_with(&done), "{}", app.status);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("Hill hold")
    );
    assert_eq!(focused_key(&app), "SW-BRK-2");
}

/// <tyr-item id="5fd73f2f-d749-43af-b08c-916d2b6075da" type="unittest">
/// The question before a delete names the release that holds the item, and Enter then deletes
/// it; one tagged only after the question was shown stays, and the question names the tag then.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn a_released_item_is_named_before_it_is_deleted() {
    let (d, _) = example();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), format!("vcs: git\n{model}")).unwrap();
    let file = p.join("requirements/new.md");
    std::fs::write(
        &file,
        "<tyr-item id=\"00000007-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-BRK-7\" asil=\"B\">\n\nHill hold.\n\n</tyr-item>\n",
    )
    .unwrap();
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.focus_key_for_test("SW-BRK-7");
    act(&mut app, 'D');
    assert!(!screen(&app, 160, 40).contains("It is in"));
    assert!(git(p, &["tag", "v1.0"]));
    press(&mut app, KeyCode::Enter);
    assert!(file.exists(), "{}", app.status);
    for width in [160, 70] {
        let s = screen(&app, width, 40);
        assert!(s.contains("It is in v1.0: mark it obsolete instead"), "{s}");
    }
    press(&mut app, KeyCode::Enter);
    assert!(!file.exists(), "{}", app.status);
}

/// <tyr-item id="94ad70de-948a-4d3c-83a5-8e0936aadb30" type="unittest">
/// A new item gets no link that nobody chose. After another item (`n`) each link its type
/// must have, or that item has, is asked for with nothing chosen: what that item links to
/// first and named as its, Enter alone writing nothing, the last row leaving the link for
/// later; each answer stays with its link when another is no longer asked for by the time
/// the item is written. For items made of a document's text the nearest item's target is likewise only
/// first.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn no_link_is_written_that_nobody_chose() {
    let make = |app: &mut App, key: &str| {
        app.focus_key_for_test("SW-BRK-2");
        press(app, KeyCode::Char('n'));
        answer(app, "Hill hold");
        answer(app, key);
        answer(app, "B");
        assert_eq!(question(app).0, "New sw_req: refines link");
    };
    let (d, mut app) = example();
    let first = |app: &App| {
        let p = picker(app);
        let o = &p.options[p.filtered[0]];
        (o.label.clone(), o.aside.clone(), p.unchosen)
    };
    make(&mut app, "SW-BRK-7");
    let (label, aside, unchosen) = first(&app);
    assert!(label.starts_with("SYS-BRK-2 "), "{label}");
    assert!(aside == "as SW-BRK-2" && unchosen, "{aside}");
    let before = std::fs::read_to_string(d.path().join(SW)).unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    assert_eq!(std::fs::read_to_string(d.path().join(SW)).unwrap(), before);
    press(&mut app, KeyCode::End);
    let last = picker(&app).current().unwrap().label.clone();
    assert_eq!(last, "no link yet: tyr check reports it");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-7"), "{}", app.status);
    assert!(app.up.is_empty(), "{:?}", app.up);
    // The link it may do without, which the neighbour has.
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let must = "    direction: up\n    require_outgoing: true      # every software";
    assert!(text.contains(must));
    write_later(
        &model,
        &text.replace(must, "    direction: up\n    # every software"),
    );
    app.reload().unwrap();
    make(&mut app, "SW-BRK-8");
    press(&mut app, KeyCode::End);
    assert_eq!(picker(&app).current().unwrap().label, "no link");
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-8"), "{}", app.status);
    assert!(
        app.up
            .iter()
            .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-2")
    );
    // Two asked for; the model drops the first before the item is written.
    let one = "  - name: refines\n";
    assert!(text.contains(one));
    let asks =
        "  - {name: asks, from: [sw_req], to: [note], direction: up, require_outgoing: true}\n";
    write_later(&model, &text.replacen(one, &format!("{asks}{one}"), 1));
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char('n'));
    for a in ["Hill start", "SW-BRK-9", "B"] {
        answer(&mut app, a);
    }
    assert_eq!(question(&app).0, "New sw_req: asks link");
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).0, "New sw_req: refines link");
    write_later(&model, &text);
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created SW-BRK-9"), "{}", app.status);
    let up: Vec<String> = (app.up.iter().map(|e| focused_key_of(&app, e.item))).collect();
    assert!(up.contains(&"SYS-BRK-2".to_string()), "{up:?}");

    let (d, mut app) = example();
    let file = d.path().join(SW);
    let text = std::fs::read_to_string(&file).unwrap();
    write_later(&file, &format!("{text}\nThe lamp shall light.\n"));
    app.reload().unwrap();
    app.open_document(SW);
    screen(&app, 120, 40);
    press(&mut app, KeyCode::Char('V'));
    press(&mut app, KeyCode::Char('G'));
    press(&mut app, KeyCode::Char('c'));
    for _ in 0..8 {
        let title = question(&app).0;
        if title.starts_with("refines") {
            break;
        }
        match title.as_str() {
            "Make items of type" => answer(&mut app, "sw_req"),
            t if t.contains("Asil") => answer(&mut app, "B"),
            _ => press(&mut app, KeyCode::Enter),
        }
    }
    let (label, aside, unchosen) = first(&app);
    assert!(label.starts_with("SYS-BRK-2 "), "{label}");
    assert!(aside == "as SW-BRK-2" && unchosen, "{aside}");
}

/// <tyr-item id="b78c3fc9-f3b4-4b02-b756-6a590b1d1414" type="unittest">
/// `c` lists the types a new item may have with the one whose required link the item lacks
/// first, then the one most such items have below them; nothing is chosen by that: Esc
/// leaves without a word written.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
/// </tyr-item>
#[test]
fn the_type_an_item_lacks_is_offered_first() {
    let labels = |app: &App| -> Vec<String> {
        (picker(app).options.iter())
            .map(|o| o.search.clone())
            .collect()
    };
    let (d, mut app) = example();
    // Nothing verifies SYS-BRK-2 now; a test verifies SYS-BRK-1.
    let rust = d.path().join("src/lib.rs");
    let text = std::fs::read_to_string(&rust).unwrap();
    let left: Vec<&str> = (text.lines())
        .filter(|l| !l.contains("90d90628-8b5a-426d-8caf-9f707e50f4ff"))
        .collect();
    std::fs::write(&rust, left.join("\n")).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(labels(&app), ["test verifies", "sw_req refines"]);
    press(&mut app, KeyCode::Esc);
    app.focus_key_for_test("SYS-BRK-1");
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(labels(&app), ["sw_req refines", "test verifies"]);
}

/// <tyr-item id="8947d891-45be-4b97-831d-0920ea356490" type="unittest">
/// The file for a new child opens on the one that holds its type, listed first, then the
/// others that hold it, most items first, though the focused item's own file, or one before
/// it by name, may hold the type too; without any the focused item's own is chosen.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_childs_file_starts_where_its_type_is() {
    let (d, _app) = example();
    let root = d.path().join("needs");
    let model = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: need}\n  - {name: sys}\n  - {name: note}\nlinks:\n  - {name: satisfies, from: sys, to: need}\n  - {name: about, from: note, to: need}\n";
    let item = |id: &str, ty: &str, link: &str| {
        format!(
            "<tyr-item id=\"{id}-0000-4000-8000-000000000001\" type=\"{ty}\">\nItem {id}\n{link}</tyr-item>\n\n"
        )
    };
    std::fs::create_dir_all(root.join("reqs")).unwrap();
    std::fs::write(root.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(root.join("reqs/a.md"), "# A\n").unwrap();
    let needs = item("aaaaaaa1", "need", "") + &item("aaaaaaa2", "need", "");
    std::fs::write(root.join("reqs/needs.md"), needs).unwrap();
    std::fs::write(root.join("reqs/other.md"), item("bbbbbbb1", "sys", "")).unwrap();
    let two = item("bbbbbbb2", "sys", "") + &item("bbbbbbb3", "sys", "");
    std::fs::write(root.join("reqs/system.md"), two).unwrap();
    let ws = Workspace::open(&root, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.focus_key_for_test("aaaaaaa2");
    press(&mut app, KeyCode::Char('c'));
    answer(&mut app, "sys satisfies");
    let files: Vec<String> = (picker(&app).options.iter())
        .map(|o| o.label.clone())
        .collect();
    assert_eq!(
        files,
        [
            "reqs/system.md",
            "reqs/other.md",
            "reqs/a.md",
            "reqs/needs.md",
            "another file…"
        ]
    );
    assert_eq!(question(&app).1, "reqs/system.md");
    press(&mut app, KeyCode::Backspace);
    answer(&mut app, "note about");
    assert_eq!(question(&app).1, "reqs/needs.md");
}

/// A project of a requirement and the C tests of `probe.c`, `test_b` alone without an item.
pub(super) fn probes() -> (tempfile::TempDir, App) {
    let model = concat!(
        "items:\n  - {name: req, files: [markdown]}\n",
        "  - {name: test, paths: ['*.c', 't/**']}\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
    );
    let tag = |n: u8, link: &str| {
        format!(
            "// <tyr-item id=\"{n}aaaaaaa-0000-4000-8000-000000000001\" type=\"test\">\n// Test {n}.\n{link}// </tyr-item>\n"
        )
    };
    let link = "// <tyr-link type=\"verifies\" target=\"1aaaaaaa-0000-4000-8000-000000000001\"/>\n";
    let code = format!(
        "{}void test_a(void) {{\n}}\n\nvoid test_b(void) {{\n}}\n\n{}void test_c(void) {{\n}}\n",
        tag(2, link),
        tag(3, "")
    );
    let (d, _) = small(model, "probe.c", &code);
    let req =
        "<tyr-item id=\"1aaaaaaa-0000-4000-8000-000000000001\" type=\"req\">\nR\n</tyr-item>\n";
    std::fs::write(d.path().join("r.md"), req).unwrap();
    std::fs::write(d.path().join("other.c"), "void test_d(void) {\n}\n").unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    (d, app)
}

/// <tyr-item id="54fd5355-4116-4fa7-94f7-cf222aba816f" type="unittest">
/// A new item in a source file is asked for its place first: after another item, downstream of
/// one and on the file the list opens above the next test without an item, with every other
/// place there, and Enter puts it there; another chosen is taken, and Backspace leads back to
/// it. Files without items are offered last, and one that is not there yet is named so at
/// every question.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_test_is_asked_for_its_place() {
    let places = [
        "after 2aaaaaaa",
        "▶ above void test_b",
        "after 3aaaaaaa",
        "at the end of probe.c",
    ];
    let title = "New test: place in probe.c";
    let text = |d: &tempfile::TempDir| std::fs::read_to_string(d.path().join("probe.c")).unwrap();
    let above_b = |text: &str| text.contains("// Hot.\n// </tyr-item>\nvoid test_b(void)");

    // After another test.
    let (d, mut app) = probes();
    app.focus_key_for_test("2aaaaaaa");
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        (question(&app).0.as_str(), rows(&app)),
        (title, places.map(String::from).to_vec())
    );
    for w in [160, 100, 70] {
        let s = screen(&app, w, 30);
        assert!(
            s.contains(title) && s.contains("above void test_b"),
            "{w}: {s}"
        );
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).0, "New test: title");
    assert!(screen(&app, 70, 30).contains("above void test_b"));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(rows(&app)[1], places[1]);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app, 70, 30).contains("after 3aaaaaaa"));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(rows(&app)[2], "▶ after 3aaaaaaa");
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "Hot.");
    take_first(&mut app);
    assert!(app.status.starts_with("created "), "{}", app.status);
    assert!(
        above_b(&text(&d).replace(
            "// <tyr-link type=\"verifies\" target=\"1aaaaaaa-0000-4000-8000-000000000001\"/>\n",
            ""
        )),
        "{}",
        text(&d)
    );

    // Downstream of the requirement.
    let (d, mut app) = probes();
    app.focus_key_for_test("1aaaaaaa");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    let files: Vec<String> = (picker(&app).options.iter())
        .map(|o| format!("{} {}", o.label, o.aside))
        .collect();
    assert_eq!(
        files,
        ["probe.c 2 items", "other.c no items", "another file… "]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        (question(&app).0.as_str(), rows(&app)),
        (title, places.map(String::from).to_vec())
    );
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app, 100, 30).contains("above void test_b in probe.c"));
    answer(&mut app, "Hot.");
    assert!(app.status.starts_with("created "), "{}", app.status);
    assert!(
        text(&d).contains("// </tyr-item>\nvoid test_b(void)"),
        "{}",
        text(&d)
    );
    // A file without items, then one that is not there.
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Esc);
    app.focus_key_for_test("1aaaaaaa");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "other");
    assert_eq!(rows(&app), ["▶ above void test_d", "at the end of other.c"]);
    press(&mut app, KeyCode::Backspace);
    answer(&mut app, "t/new.c");
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).0, "New test: title");
    assert!(screen(&app, 70, 30).contains("in t/new.c, a new file"));

    // On the file.
    let (d, mut app) = probes();
    app.start_under(super::super::app::NonItem::Document(0, "probe.c".into()));
    assert_eq!(
        (question(&app).0.as_str(), rows(&app)),
        (title, places.map(String::from).to_vec())
    );
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "Hot.");
    assert!(above_b(&text(&d)), "{}", text(&d));
}

/// <tyr-item id="7f31210e-0d2e-4db5-810a-4018f7016c3c" type="unittest">
/// A new item goes above the function its question showed or nowhere: with the file changed
/// while the list or the title is open the place follows the function; one that is gone, or has
/// an item by now, is asked for again with nothing chosen and what was typed kept, and nothing
/// is written.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_test_goes_above_no_other_function() {
    let b = "void test_b(void) {\n}\n";
    let gone = |code: &str| code.replace(b, "void test_x(void) {\n}\n");
    let moved = |code: &str| {
        code.replace(b, "").replace(
            "void test_c(void) {\n}\n",
            &format!("void test_c(void) {{\n}}\n\n{b}"),
        )
    };
    let taken = |code: &str| {
        let id = "4aaaaaaa-0000-4000-8000-000000000001";
        code.replace(
            b,
            &format!("// <tyr-item id=\"{id}\" type=\"test\">T</tyr-item>\n{b}"),
        )
    };
    // While the title is asked for, and while the list is open.
    for titled in [true, false] {
        let run = |change: &dyn Fn(&str) -> String| {
            let (d, mut app) = probes();
            let file = d.path().join("probe.c");
            app.focus_key_for_test("3aaaaaaa");
            press(&mut app, KeyCode::Char('n'));
            assert_eq!(rows(&app)[1], "▶ above void test_b");
            if titled {
                press(&mut app, KeyCode::Enter);
                typed(&mut app, "Hot.");
            }
            let now = change(&std::fs::read_to_string(&file).unwrap());
            write_later(&file, &now);
            if !titled {
                assert!(app.files_changed_by(true));
            }
            (d, app, now)
        };
        let read =
            |d: &tempfile::TempDir| std::fs::read_to_string(d.path().join("probe.c")).unwrap();
        let (d, mut app, _) = run(&moved);
        if !titled {
            assert_eq!(rows(&app)[2], "▶ above void test_b");
            press(&mut app, KeyCode::Enter);
            typed(&mut app, "Hot.");
        }
        press(&mut app, KeyCode::Enter);
        assert!(
            read(&d).contains("// Hot.\n// </tyr-item>\nvoid test_b(void)"),
            "{}",
            read(&d)
        );

        for (change, why) in [
            (&gone as &dyn Fn(&str) -> String, "gone from probe.c"),
            (&taken, "an item stands above void test_b by now"),
        ] {
            let (d, mut app, now) = run(change);
            press(&mut app, KeyCode::Enter);
            let (title, value, error) = question(&app);
            assert_eq!(
                (title.as_str(), value.as_str()),
                ("New test: place in probe.c", "")
            );
            let why = if titled {
                why
            } else {
                "the place chosen is gone: choose another"
            };
            assert!(error.as_ref().is_some_and(|e| e.contains(why)), "{error:?}");
            assert!(
                !rows(&app).iter().any(|r| r.starts_with('▶')),
                "{:?}",
                rows(&app)
            );
            assert_eq!(read(&d), now);
            press(&mut app, KeyCode::End);
            press(&mut app, KeyCode::Enter);
            if titled {
                // What was typed is given again.
                assert!(app.status.starts_with("created "), "{}", app.status);
                assert!(
                    read(&d).trim_end().ends_with("// Hot.\n// </tyr-item>"),
                    "{}",
                    read(&d)
                );
            }
        }
    }
}

/// <tyr-item id="3f906b67-c2fd-429e-b84a-3855a2842f99" type="unittest">
/// Of two functions that read the same, in two classes, a new item goes above the one its
/// question showed, also when they change places while the title is typed; when one more
/// reads so, the place is asked for again and nothing is written.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_test_goes_above_the_right_one_of_equal_functions() {
    let model = "items:\n  - {name: test}\n";
    let class = |n: &str| format!("class Test{n}:\n    def test_o(self):\n        pass\n\n");
    let (a, b) = (class("A"), class("B"));
    for (now, right) in [(format!("{b}{a}"), true), (format!("{a}{b}{b}"), false)] {
        let (d, mut app) = small(model, "t.py", &format!("{a}{b}"));
        let file = d.path().join("t.py");
        app.start_under(super::super::app::NonItem::Document(0, "t.py".into()));
        press(&mut app, KeyCode::Down);
        assert_eq!(rows(&app)[1], "▶ above def test_o (line 6)");
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "Opens.");
        write_later(&file, &now);
        press(&mut app, KeyCode::Enter);
        let text = std::fs::read_to_string(&file).unwrap();
        if right {
            assert!(text.contains("class TestB:\n    # <tyr-item"), "{text}");
            assert!(text.contains("</tyr-item>\n    def test_o"), "{text}");
        } else {
            assert_eq!(text, now);
            assert_eq!(question(&app).0, "New test: place in t.py");
        }
    }
}

/// Open the places of `file` for a move of the item in focus.
fn move_into(app: &mut App, file: &str) {
    act(app, 'm');
    press(app, KeyCode::End);
    press(app, KeyCode::Enter);
    answer(app, file);
    assert!(question(app).0.ends_with(file), "{}", question(app).0);
}

/// <tyr-item id="2caf32ee-a7e1-48f0-a5fc-14315a6c3680" type="unittest">
/// A move refused at the write, the lock held by another, stays in its question with the
/// reason, what was typed and the place chosen; Esc leaves with nothing written, and Enter
/// once the lock is free moves that item under the heading chosen, one of two equal ones, on
/// whatever line it stands by then.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// <tyr-link type="verifies" target="cfc525ad-4883-449c-91a3-991c91e3f31b"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_refused_at_the_write_is_asked_again() {
    let (d, mut app) = chapters();
    let file = d.path().join("reqs").join("pedal.md");
    let before = std::fs::read_to_string(&file).unwrap();
    app.lock_wait = std::time::Duration::from_millis(50);
    let refused = |app: &mut App| {
        app.focus_key_for_test("SW-PED-1");
        act(app, 'm');
        typed(app, "tests");
        press(app, KeyCode::Down);
        let chosen = picker(app).selected;
        let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
        press(app, KeyCode::Enter);
        drop(held);
        let (title, _, error) = question(app);
        assert_eq!(title, "Move SW-PED-1 to: reqs/pedal.md");
        assert!(error.is_some_and(|e| e.contains("write lock")));
        assert_eq!(picker(app).input, "tests");
        assert_eq!(
            (picker(app).selected, picker(app).unchosen),
            (chosen, false)
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    };
    refused(&mut app);
    assert!(screen(&app, 160, 40).contains("write lock"));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    refused(&mut app);
    let theirs = before.replace("# Pedal\n", "# Pedal\n\nTheir words.\n\nAnd more.\n");
    write_later(&file, &theirs);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("moved SW-PED-1 under Tests"),
        "{}",
        app.status
    );
    assert_eq!(focused_key(&app), "SW-PED-1");
    let now = std::fs::read_to_string(&file).unwrap();
    let (one, two) = (now.find("SW-PED-1").unwrap(), now.find("SW-PED-2").unwrap());
    let tests = now.rfind("### Tests").unwrap();
    assert!(two < tests && tests < one, "{now}");
    assert!(now.contains("Their words."));
}

/// <tyr-item id="15598ef2-4922-4dc2-834c-c656194685f6" type="unittest">
/// A move whose files changed before Enter writes to no place that was not chosen: with the
/// item gone to another document under an equal heading, nothing is chosen there; where the
/// document chosen may not hold it any more, another one is asked for, and then its place; a
/// document that is gone closes the question and is not made anew, and another is asked for
/// where the lock was held meanwhile. A new file typed stays chosen until it is there.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_never_goes_where_nobody_chose() {
    // To another document, whose heading reads the same, while the question stays open.
    let (d, mut app) = chapters();
    let path = |f: &str| d.path().join("reqs").join(f);
    let read = |f: &str| std::fs::read_to_string(path(f)).unwrap();
    app.lock_wait = std::time::Duration::from_millis(50);
    act(&mut app, 'm');
    typed(&mut app, "prose");
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    press(&mut app, KeyCode::Enter);
    drop(held);
    assert!(picker(&app).current().is_some());
    let whole = read("pedal.md");
    let from = whole.find("<tyr-item").unwrap();
    let to = whole.find("</tyr-item>").unwrap() + "</tyr-item>\n".len();
    let other = format!(
        "# Pedal\n\n{}\n## Prose chapter\n\nOnly words.\n",
        &whole[from..to]
    );
    write_later(&path("other.md"), &other);
    write_later(
        &path("pedal.md"),
        &format!("{}{}", &whole[..from], &whole[to..]),
    );
    assert!(app.files_changed());
    assert_eq!(question(&app).0, "Move SW-PED-1 to: reqs/other.md");
    assert!(picker(&app).current().is_none());
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    assert_eq!(read("other.md"), other);

    // The model lets no such item into the document chosen any more.
    let (d, mut app) = chapters();
    let path = |f: &str| d.path().join("reqs").join(f);
    let read = |f: &str| std::fs::read_to_string(path(f)).unwrap();
    let (system, pedal) = (read("system.md"), read("pedal.md"));
    move_into(&mut app, "reqs/system.md");
    typed(&mut app, "after SYS-1");
    let model = d.path().join("tyr-model.yaml");
    let open = std::fs::read_to_string(&model).unwrap();
    write_later(&model, &open.replace("['reqs/*.md']", "['reqs/p*.md']"));
    press(&mut app, KeyCode::Enter);
    let (title, _, error) = question(&app);
    assert_eq!(title, "Move SW-PED-1: which document");
    assert!(error.is_some());
    // Allowed again meanwhile: the place chosen there first is still not taken.
    write_later(&model, &open);
    answer(&mut app, "plain");
    assert_eq!(question(&app).0, "Move SW-PED-1 to: reqs/plain.md");
    assert!(picker(&app).unchosen);
    assert_eq!((read("system.md"), read("pedal.md")), (system, pedal));
    press(&mut app, KeyCode::Esc);

    // A document that is gone, its one place the end.
    move_into(&mut app, "reqs/plain.md");
    press(&mut app, KeyCode::Down);
    assert!(picker(&app).current().is_some());
    std::fs::remove_file(path("plain.md")).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    assert!(
        app.status.contains("reqs/plain.md is gone: nothing moved"),
        "{}",
        app.status
    );
    assert!(!path("plain.md").exists());

    // Gone while the lock was held: the file it would be made anew as is not chosen.
    write_later(&path("plain.md"), "The lamp glows.\n");
    app.rescan().unwrap();
    move_into(&mut app, "reqs/plain.md");
    press(&mut app, KeyCode::Down);
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    std::fs::remove_file(path("plain.md")).unwrap();
    press(&mut app, KeyCode::Enter);
    drop(held);
    let (title, _, error) = question(&app);
    assert_eq!(title, "Move SW-PED-1: which document");
    let gone = "reqs/plain.md is gone: choose another";
    assert_eq!(error.as_deref(), Some(gone));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    assert!(!path("plain.md").exists());
    press(&mut app, KeyCode::Esc);

    // A new file, which others change files beside, and then make.
    act(&mut app, 'm');
    for _ in 0..2 {
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
    }
    answer(&mut app, "reqs/pump.md");
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    press(&mut app, KeyCode::Enter);
    drop(held);
    write_later(
        &path("system.md"),
        &format!("{}\nMore.\n", read("system.md")),
    );
    assert!(app.files_changed());
    let into = "into reqs/pump.md, a new file";
    assert_eq!(picker(&app).current().unwrap().label, into);
    let theirs = "Their pump.\n";
    write_later(&path("pump.md"), theirs);
    press(&mut app, KeyCode::Enter);
    let said = "reqs/pump.md is there by now: choose a place in it";
    assert_eq!(question(&app).2.as_deref(), Some(said));
    assert!(picker(&app).unchosen);
    assert_eq!(read("pump.md"), theirs);
}
