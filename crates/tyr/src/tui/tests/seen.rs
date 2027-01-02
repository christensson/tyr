//! A write made only over what its question showed: what another program changes while the
//! dialog is open is shown first, and never lost.

use super::*;
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

const SW: &str = "requirements/software/brake-sw.md";
const SYS: &str = "requirements/system/brake.md";

fn act(app: &mut App, c: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(c));
}

fn read(d: &Example, file: &str) -> String {
    std::fs::read_to_string(d.path().join(file)).unwrap()
}

/// The question that sets field `name` of the item or document selected.
fn ask_field(app: &mut App, name: &str) {
    act(app, 's');
    typed(app, name);
    press(app, KeyCode::Enter);
}

/// <tyr-item id="46759a72-2daa-4242-9c0d-e6f5d7f9cbd6" type="unittest">
/// A field changed on disk while its question is open is not written over: a value chosen
/// from a list, one typed and one ticked each stay in the question, which shows the new
/// value, also at 70 columns, and a second Enter writes; one removed meanwhile is said to
/// be. An item gone meanwhile closes the dialog with nothing written.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_is_set_only_over_the_value_seen() {
    let (d, mut app) = example();
    let model = read(&d, "tyr-model.yaml");
    let more = model.replace(
        "      - {name: latency_ms,",
        "      - {name: modes, type: status, multiple: true}\n      - {name: latency_ms,",
    );
    std::fs::write(d.path().join("tyr-model.yaml"), more).unwrap();
    edit_later(
        &d,
        SW,
        r#"latency_ms="10""#,
        r#"latency_ms="10" modes="draft""#,
    );
    app.reload().unwrap();

    // From a list.
    app.focus_key_for_test("SW-BRK-1");
    ask_field(&mut app, "status");
    typed(&mut app, "rev");
    edit_later(
        &d,
        SW,
        r#"asil="D" status="approved""#,
        r#"asil="D" status="draft""#,
    );
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert_eq!(value, "review");
    assert!(title.contains("draft → ?"), "{title}");
    let said = "its Status was changed meanwhile, to draft: nothing written";
    assert_eq!(error.as_deref(), Some(said));
    assert_eq!(read(&d, SW), theirs);
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains("was changed meanwhile"), "{w}: {s}");
    }
    press_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
    );
    assert!(screen(&app, 70, 40).contains("(now)"));
    typed(&mut app, "rev");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("status: draft → review"),
        "{}",
        app.status
    );
    let mine = theirs.replacen(r#"status="draft""#, r#"status="review""#, 1);
    assert_eq!(read(&d, SW), mine);

    // Typed.
    ask_field(&mut app, "latency_ms");
    press(&mut app, KeyCode::Backspace);
    typed(&mut app, "2");
    edit_later(&d, SW, r#"latency_ms="10""#, r#"latency_ms="15""#);
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let (title, value, error) = question(&app);
    assert!(
        title.contains(": 15 → ?") && value == "12",
        "{title} {value}"
    );
    assert!(error.unwrap().contains("changed meanwhile, to 15"));
    assert_eq!(read(&d, SW), theirs);
    // Changed once more, removed this time: said again.
    edit_later(&d, SW, r#" latency_ms="15""#, "");
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let error = question(&app).2.unwrap();
    assert!(error.contains("was removed meanwhile"), "{error}");
    assert_eq!(read(&d, SW), theirs);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("(not set) → 12"), "{}", app.status);

    // Ticked: exactly what was ticked stays so, whatever the new value holds.
    ask_field(&mut app, "modes");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    edit_later(&d, SW, r#"modes="draft""#, r#"modes="review,approved""#);
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    assert!(question(&app).2.unwrap().contains("changed meanwhile"));
    assert_eq!(picker(&app).answer().as_deref(), Some("draft,review"));
    assert_eq!(read(&d, SW), theirs);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("→ draft"), "{}", app.status);
    let modes = app.ws.item_ref(app.focus.unwrap()).fields["modes"].clone();
    assert_eq!(modes, serde_json::json!(["draft", "review"]));

    // Gone.
    ask_field(&mut app, "latency_ms");
    typed(&mut app, "9");
    write_later(&d.path().join(SW), "# Empty\n");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    let gone = "SW-BRK-1 is gone: nothing written";
    assert!(app.status.contains(gone), "{}", app.status);
    assert_eq!(read(&d, SW), "# Empty\n");
}

/// <tyr-item id="48b4ee88-a417-4b6a-b89c-a589f35c96d0" type="unittest">
/// Another field and the text of the item changed while a field's question is open do not
/// stop its write, and stay.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_is_set_beside_a_change_of_another() {
    let (d, mut app) = example();
    app.focus_key_for_test("SW-BRK-1");
    ask_field(&mut app, "status");
    typed(&mut app, "rev");
    edit_later(&d, SW, r#"latency_ms="10""#, r#"latency_ms="15""#);
    edit_later(&d, SW, "command the actuator", "tell the actuator");
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let said = "SW-BRK-1 status: approved → review";
    assert!(app.status.starts_with(said), "{}", app.status);
    let both = theirs.replacen(r#"status="approved""#, r#"status="review""#, 1);
    assert_eq!(read(&d, SW), both);
}

/// <tyr-item id="81a63496-0eb0-4fde-9add-b0bf38bcd64b" type="unittest">
/// A document's field changed on disk while its question is open is not written over; a
/// second Enter writes; a document gone meanwhile closes the dialog with nothing written.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_field_is_set_only_over_the_value_seen() {
    let (d, mut app) = example();
    app.focus_key_for_test("SYS-BRK-1");
    select_file(&mut app, SYS);
    ask_field(&mut app, "owner");
    typed(&mut app, "s");
    edit_later(&d, SYS, r#"owner="Brake team""#, r#"owner="Safety""#);
    let theirs = read(&d, SYS);
    press(&mut app, KeyCode::Enter);
    let (_, value, error) = question(&app);
    assert_eq!(value, "Brake teams");
    let said = "its Owner was changed meanwhile, to Safety: nothing written";
    assert_eq!(error.as_deref(), Some(said));
    assert_eq!(read(&d, SYS), theirs);
    press(&mut app, KeyCode::Enter);
    let mine = theirs.replacen(r#"owner="Safety""#, r#"owner="Brake teams""#, 1);
    assert_eq!(read(&d, SYS), mine, "{}", app.status);

    select_file(&mut app, SYS);
    ask_field(&mut app, "owner");
    typed(&mut app, "x");
    std::fs::remove_file(d.path().join(SYS)).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    let gone = format!("{SYS} is gone: nothing written");
    assert!(app.status.contains(&gone), "{}", app.status);
    assert!(!d.path().join(SYS).exists());
}

/// <tyr-item id="f772e77a-650e-4aeb-a014-7f916750349f" type="unittest">
/// "Mark obsolete?" and "Bring back?" do what they ask, never the opposite: when another
/// program did it while the question was open, nothing is written and the status line says
/// that the item is so already.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn obsolete_never_turns_round() {
    let (d, mut app) = example();
    app.focus_key_for_test("SW-BRK-1");
    let (active, retired) = (r#"latency_ms="10">"#, r#"latency_ms="10" obsolete="true">"#);
    act(&mut app, 'o');
    assert_eq!(question(&app).0, "Mark SW-BRK-1 obsolete?");
    edit_later(&d, SW, active, retired);
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let said = "SW-BRK-1 is already obsolete: nothing written";
    assert!(app.status.starts_with(said), "{}", app.status);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(read(&d, SW), theirs);

    app.focus_key_for_test("SW-BRK-1");
    act(&mut app, 'o');
    assert_eq!(question(&app).0, "Bring SW-BRK-1 back?");
    edit_later(&d, SW, retired, active);
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    let said = "SW-BRK-1 is already active: nothing written";
    assert!(app.status.starts_with(said), "{}", app.status);
    assert_eq!(read(&d, SW), theirs);
    act(&mut app, 'o');
    press(&mut app, KeyCode::Enter);
    let done = "SW-BRK-1 is obsolete";
    assert!(app.status.starts_with(done), "{}", app.status);
}

/// <tyr-item id="82769ba7-a980-4d8c-a28b-75a4b49c5c63" type="unittest">
/// `space` `d` removes only the list it was asked about: one that another program changed
/// meanwhile stays, the question coming again with what it holds now; one that only moved
/// down is found on its new line, among two that read the same the one meant; an entry whose
/// list changed is not taken out, nor its list removed because a query finds the item too.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn only_the_list_shown_is_removed() {
    const DOC: &str = "requirements/overview.md";
    let (d, mut app) = example();
    press(&mut app, KeyCode::Char('2'));
    app.show_document(0, DOC);
    // Changed: asked again.
    app.focus_key_for_test("SYS-BRK-2");
    act(&mut app, 'd');
    assert!(
        question(&app).0.starts_with("Remove the list on line 25"),
        "{}",
        question(&app).0
    );
    let query = r#"<tyr-query q='has(fields.status) && status != "approved"' sort="key">"#;
    let entry = format!("- <tyr-ref target=\"{SYS_1}\"/>\n\n{query}");
    edit_later(&d, DOC, query, &entry);
    let theirs = read(&d, DOC);
    press(&mut app, KeyCode::Enter);
    let error = question(&app).2.unwrap();
    let said = format!("the list on line 25 of {DOC} was changed meanwhile: nothing written");
    assert_eq!(error, said);
    let s = screen(&app, 160, 40);
    assert!(s.contains("and its 1 written reference"), "{s}");
    assert_eq!(read(&d, DOC), theirs);
    // Text written in it meanwhile is not removed with it.
    edit_later(&d, DOC, &entry, &format!("Their note.\n\n{entry}"));
    let noted = read(&d, DOC);
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).2.unwrap(), said);
    assert_eq!(read(&d, DOC), noted);
    // Moved down meanwhile, below another that reads the same: still the one meant.
    let start = theirs.find("## Not yet approved").unwrap();
    let end = theirs.find("## Safety levels").unwrap();
    let twice = format!(
        "{}{}{}",
        &theirs[..end],
        &theirs[start..end],
        &theirs[end..]
    );
    press(&mut app, KeyCode::Esc);
    write_later(&d.path().join(DOC), &twice);
    app.reload().unwrap();
    app.focus_key_for_test("SYS-BRK-2");
    act(&mut app, 'd');
    let more = twice.replacen(
        "# Brake controller: overview\n",
        "# Overview\n\nMore.\n\nText.\n",
        1,
    );
    write_later(&d.path().join(DOC), &more);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("removed a list"), "{}", app.status);
    let left = read(&d, DOC);
    let (first, second) = (more.find(&entry).unwrap(), more.rfind(&entry).unwrap());
    assert!(first < second && left.matches(&entry).count() == 1);
    assert!(
        left.find(&entry).unwrap() > first,
        "the first one went: {left}"
    );

    // An entry: its list is another by then, and nothing is asked or written.
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    let named = r#"- <tyr-ref target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8""#;
    let line = left.lines().find(|l| l.starts_with(named)).unwrap();
    let theirs = left.replacen(line, r#"<tyr-query q='key == "SW-BRK-1"'/>"#, 1);
    write_later(&d.path().join(DOC), &theirs);
    press(&mut app, KeyCode::Char('d'));
    assert!(
        app.status
            .contains("was changed meanwhile: nothing written"),
        "{}",
        app.status
    );
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(read(&d, DOC), theirs);
}

/// <tyr-item id="eb83b579-e913-4007-8fb6-1dc27ffe9c58" type="unittest">
/// Of two lists that read the same, `space` `d` asks about the one whose row is selected in
/// the outline, or clicked in the text, and removes that one; after a walk to the item it is
/// the first again.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn of_two_lists_alike_the_selected_one_goes() {
    use crate::tui::document::places_of;
    const DOC: &str = "requirements/overview.md";
    let (d, mut app) = example();
    let text = read(&d, DOC);
    let start = text.find("## Not yet approved").unwrap();
    let end = text.find("## Safety levels").unwrap();
    let (list, head) = (&text[start..end], &text[..start]);
    let twice = format!("{head}{list}{list}{}", &text[end..]);
    write_later(&d.path().join(DOC), &twice);
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('2'));
    app.show_document(0, DOC);
    app.focus_key_for_test("SYS-BRK-2");
    let f = app.focus.unwrap();
    let lines = |n: usize| twice.match_indices("<tyr-list>").nth(n).unwrap().0;
    let line = |at: usize| twice[..at].matches('\n').count() + 1;
    let first = (0..).find(|&n| lines(n) > start).unwrap();
    let asks = |app: &crate::tui::app::App, n: usize| {
        let said = format!("Remove the list on line {} ", line(lines(first + n)));
        assert!(question(app).0.starts_with(&said), "{}", question(app).0);
    };
    let places: Vec<usize> = places_of(&app.outline(), f).collect();
    act(&mut app, 'd');
    asks(&app, 0);
    press(&mut app, KeyCode::Esc);
    // By the keys of the outline, row by row past the first list.
    app.pane = crate::tui::app::Pane::Tree;
    while app.doc.as_ref().unwrap().outline_sel < places[1] {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(app.focus, Some(f));
    act(&mut app, 'd');
    asks(&app, 1);
    press(&mut app, KeyCode::Esc);
    // Walked to in the text: its first place.
    app.focus_key_for_test("SW-BRK-1");
    app.sync_doc();
    app.focus_key_for_test("SYS-BRK-2");
    app.sync_doc();
    act(&mut app, 'd');
    asks(&app, 0);
    press(&mut app, KeyCode::Esc);
    // A click on the second in the text.
    app.doc.as_mut().unwrap().scroll = 0;
    screen(&app, 160, 200);
    let hit = {
        let hits = app.hits.borrow();
        let (area, top) = hits.doc.unwrap();
        let (_, a, _) = *hits
            .doc_items
            .iter()
            .filter(|(r, ..)| *r == f)
            .nth(1)
            .unwrap();
        (area.x + 2, area.y + (a - top) as u16)
    };
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.0,
        row: hit.1,
        modifiers: KeyModifiers::NONE,
    });
    act(&mut app, 'd');
    asks(&app, 1);
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("removed a list"), "{}", app.status);
    let left = read(&d, DOC);
    assert!(left.starts_with(&format!("{head}{list}")), "{left}");
    let query = list.lines().find(|l| l.starts_with("<tyr-query")).unwrap();
    assert_eq!(left.matches(query).count(), 1, "{left}");
}

/// <tyr-item id="29fb72fc-e029-4ebd-8a23-8231d7296e71" type="unittest">
/// Items made of a document's text are made of the text the last question listed: when it
/// changes on disk while that question is open, nothing is written, the question lists the
/// items of the new text, and Enter then makes those; when it is read again before, the last
/// question lists the new text at once.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn items_are_made_only_of_the_text_listed() {
    let file = "requirements/software/legacy.md";
    let until = |app: &mut App, title: &str| {
        for _ in 0..10 {
            if question(app).0.starts_with(title) {
                return;
            }
            if question(app).0.starts_with("refines") {
                typed(app, "SYS-BRK-1");
            }
            press(app, KeyCode::Enter);
        }
        panic!("no question {title}: {:?}", question(app));
    };
    for early in [false, true] {
        let (d, mut app) = example();
        write_later(&d.path().join(file), "# Legacy\n\nThe lamp shall light.\n");
        app.reload().unwrap();
        app.open_document(file);
        screen(&app, 120, 40);
        press(&mut app, KeyCode::Char('V'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('c'));
        until(&mut app, "Key");
        answer(&mut app, "SW-BRK-8");
        typed(&mut app, "C");
        let theirs = "# Legacy\n\nThe horn shall never sound.\n";
        if early {
            // Read again before the last question, which lists the new text at once.
            write_later(&d.path().join(file), theirs);
            app.reload().unwrap();
            until(&mut app, "Make 1 item");
        } else {
            until(&mut app, "Make 1 item");
            assert!(screen(&app, 120, 40).contains("The lamp shall light"));
            write_later(&d.path().join(file), theirs);
            press(&mut app, KeyCode::Enter);
            let (title, _, error) = question(&app);
            assert!(title.starts_with("Make 1 item"), "{title}");
            let error = error.unwrap();
            assert!(error.contains("changed since it was read"), "{error}");
        }
        assert_eq!(read(&d, file), theirs);
        let s = screen(&app, 120, 40);
        assert!(s.contains("The horn shall never sound"), "{early} {s}");
        press(&mut app, KeyCode::Enter);
        assert!(
            matches!(app.mode, Mode::Browse),
            "{early} {:?}",
            question(&app)
        );
        assert!(app.status.contains("SW-BRK-8"), "{}", app.status);
        let now = read(&d, file);
        assert!(now.contains("SW-BRK-8") && now.contains("The horn shall never sound."));
    }
}

/// <tyr-item id="7cb5147c-029a-4f44-b6ad-1306eef15d14" type="unittest">
/// The dialogs of one item say what the user saw once their last question is open: a value,
/// the hash of what was read, that the targets of new links are compared, or why nothing is compared; and nothing before it is shown.
/// (That no kind of dialog is left out is checked by the compiler.)
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn every_dialog_says_what_was_seen() {
    use super::app::WizardKind as K;
    use super::app::seen::Seen;
    let (_d, mut app) = example();
    app.focus_key_for_test("SW-BRK-1");
    let hash = app.ws.item_ref(app.focus.unwrap()).hash();
    let seen = |app: &App| match &app.mode {
        Mode::Wizard(w) => w.seen.clone(),
        _ => panic!("no dialog: {}", app.status),
    };
    for (key, kind) in [('T', K::Title), ('o', K::Obsolete)] {
        act(&mut app, key);
        assert!(matches!(seen(&app), Some(Seen::Value(_))), "{kind:?}");
        press(&mut app, KeyCode::Esc);
    }
    act(&mut app, 's');
    assert_eq!(seen(&app), None);
    typed(&mut app, "status");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(seen(&app), Some(Seen::Value(_))));
    press(&mut app, KeyCode::Esc);
    for key in ['a', 'c', 'n'] {
        act(&mut app, key);
        assert_eq!(seen(&app), Some(Seen::Linked), "{key}");
        press(&mut app, KeyCode::Esc);
    }
    for key in ['x', 'l', 'w', 't', 'm'] {
        act(&mut app, key);
        assert!(matches!(seen(&app), Some(Seen::NotAsked(_))), "{key}");
        press(&mut app, KeyCode::Esc);
    }
    // Deleting shows the item first.
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Hill hold");
    answer(&mut app, "SW-BRK-8");
    answer(&mut app, "B");
    take_first(&mut app);
    assert!(app.status.starts_with("created SW-BRK-8"), "{}", app.status);
    let new = app.ws.item_ref(app.focus.unwrap()).hash();
    assert_ne!(new, hash);
    act(&mut app, 'D');
    assert_eq!(seen(&app), Some(Seen::Hash(vec![new.clone()])));
    press(&mut app, KeyCode::Esc);
    act(&mut app, 'b');
    assert_eq!(seen(&app), Some(Seen::Hash(vec![new])));
}

/// <tyr-item id="ae56f956-c1bc-465a-8137-5f1a3c16dead" type="unittest">
/// The place chosen for a new chapter is gone when its heading is written: the places are
/// listed again with nothing chosen, so that the next Enter does not write it at another.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_that_is_gone_is_not_replaced() {
    let file = "requirements/plain.md";
    let (d, mut app) = example();
    let text = "# Plain\n\n## Alpha\n\nA.\n\n## Beta\n\nB.\n\n## Gamma\n\nC.\n";
    write_later(&d.path().join(file), text);
    app.reload().unwrap();
    app.open_document(file);
    screen(&app, 120, 40);
    app.choose_heading(3);
    act(&mut app, 'h');
    typed(&mut app, "before Alpha");
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "Fresh");
    let theirs = text.replace("## Alpha\n\nA.\n\n", "");
    write_later(&d.path().join(file), &theirs);
    press(&mut app, KeyCode::Enter);
    let (title, _, error) = question(&app);
    assert!(title.starts_with("New chapter in"), "{title} {error:?}");
    assert!(error.is_some());
    assert!(picker(&app).unchosen);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Wizard(_)), "{}", app.status);
    assert_eq!(read(&d, file), theirs);
}

/// Select the row of `file` in the tree by files.
fn select_file(app: &mut App, file: &str) {
    app.tree.visible = true;
    app.pane = super::app::Pane::Tree;
    while app.tree.mode != super::tree::TreeMode::Files {
        view(app, 'm');
    }
    press(app, KeyCode::Home);
    while app.tree.selected().and_then(|r| r.document()).map(|d| d.1) != Some(file) {
        let at = app.tree.sel;
        press(app, KeyCode::Down);
        assert_ne!(at, app.tree.sel, "no row of {file}");
    }
}
