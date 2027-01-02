//! A document or a place of it that goes while a dialog is open: nothing is written to a place
//! the user did not choose, and no document that is gone is made anew.

use super::many::{choose, look};
use super::questions::probes;
use super::*;

/// The documents of [`chapters`] by name.
fn reqs(d: &tempfile::TempDir, file: &str) -> std::path::PathBuf {
    d.path().join("reqs").join(file)
}

fn text_of(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// <tyr-item id="71220bae-664c-471c-a02d-140b4cdc49a4" type="unittest">
/// The items chosen in Search move to the end of a document that goes while what would move is
/// shown: the dialog closes, nothing is moved and the document is not made anew. A new file
/// typed is made, but not written to where another program made it meanwhile: its places are
/// listed with nothing chosen.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn chosen_items_make_no_document_anew() {
    let (d, mut app) = chapters();
    let (pedal, plain, pump) = (
        reqs(&d, "pedal.md"),
        reqs(&d, "plain.md"),
        reqs(&d, "pump.md"),
    );
    let before = text_of(&pedal);
    choose(&mut app, "type == \"sw_req\"");
    let start = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('m'));
        press(app, KeyCode::End);
        press(app, KeyCode::Enter);
    };
    start(&mut app);
    answer(&mut app, "plain");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(look(&app).1.as_deref(), Some("move 2 items"));
    std::fs::remove_file(&plain).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(!plain.exists(), "{}", app.status);
    assert!(matches!(app.mode, Mode::Browse));
    let said = "reqs/plain.md is gone: nothing moved";
    assert!(app.status.contains(said), "{}", app.status);
    assert_eq!(text_of(&pedal), before);

    for theirs in [Some("Their pump.\n"), None] {
        start(&mut app);
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
        answer(&mut app, "reqs/pump.md");
        press(&mut app, KeyCode::Enter);
        assert_eq!(look(&app).1.as_deref(), Some("move 2 items"));
        if let Some(theirs) = theirs {
            write_later(&pump, theirs);
        }
        press(&mut app, KeyCode::Enter);
        let Some(theirs) = theirs else {
            assert!(app.status.starts_with("moved 2 items"), "{}", app.status);
            break;
        };
        assert_eq!(text_of(&pump), theirs, "{}", app.status);
        let said = "reqs/pump.md is there by now: choose a place in it";
        assert_eq!(question(&app).2.as_deref(), Some(said));
        assert!(picker(&app).unchosen);
        press(&mut app, KeyCode::Esc);
        std::fs::remove_file(&pump).unwrap();
        app.rescan().unwrap();
    }
    assert_eq!(text_of(&pump).matches("<tyr-item").count(), 2);
}

/// <tyr-item id="27300181-a3ac-426d-8b55-0a9e329dca68" type="unittest">
/// A new item whose source file is refused when it is written, the model allowing it there no
/// more: the file is asked for again, and then the place in the one chosen, never the place
/// chosen in the first. The title typed is kept, and is not taken for the path of a new file.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_counts_only_in_its_file() {
    for new_file in [false, true] {
        let (d, mut app) = probes();
        let (probe, other) = (d.path().join("probe.c"), d.path().join("other.c"));
        let before = text_of(&probe);
        app.focus_key_for_test("1aaaaaaa");
        press(&mut app, KeyCode::Char('c'));
        press(&mut app, KeyCode::Enter);
        answer(&mut app, "probe");
        assert_eq!(rows(&app)[1], "▶ above void test_b");
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "Hot.");
        let model = d.path().join("tyr-model.yaml");
        let open = text_of(&model);
        write_later(&model, &open.replace("'*.c'", "'o*.c'"));
        press(&mut app, KeyCode::Enter);
        let (title, _, error) = question(&app);
        assert_eq!(title, "New test: file");
        assert!(error.is_some());
        // Allowed there again: still not where the item goes.
        write_later(&model, &open);
        if new_file {
            press(&mut app, KeyCode::End);
            press(&mut app, KeyCode::Enter);
            assert_eq!(question(&app).0, "New test: another file");
            answer(&mut app, "t/new.c");
        } else {
            answer(&mut app, "other");
            assert_eq!(text_of(&probe), before, "{}", app.status);
            assert_eq!(question(&app).0, "New test: place in other.c");
            assert_eq!(rows(&app)[0], "▶ above void test_d");
            press(&mut app, KeyCode::Enter);
        }
        assert!(app.status.starts_with("created "), "{}", app.status);
        assert_eq!(text_of(&probe), before);
        let now = match new_file {
            true => text_of(&d.path().join("t").join("new.c")),
            false => text_of(&other),
        };
        assert!(now.contains("// Hot.\n"), "{now}");
        assert!(
            new_file || now.contains("// </tyr-item>\nvoid test_d(void)"),
            "{now}"
        );
    }
}

/// <tyr-item id="b863d6ae-4e9b-4770-b9ba-d127152936d3" type="unittest">
/// A new item for a document that goes while its questions are open does not make it anew: at
/// the end of the document and after an item of it the dialog closes, and downstream the file
/// is asked for again with what was typed kept.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_item_makes_no_document_anew() {
    let closed = |app: &App, file: &str| {
        assert!(matches!(app.mode, Mode::Browse), "{:?}", question(app));
        let said = format!("{file} is gone: nothing written");
        assert!(app.status.contains(&said), "{}", app.status);
    };
    // At its end.
    let (d, mut app) = chapters();
    let plain = reqs(&d, "plain.md");
    app.start_under(super::super::app::NonItem::Document(
        0,
        "reqs/plain.md".into(),
    ));
    answer(&mut app, "Glow");
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "A");
    press(&mut app, KeyCode::Down);
    std::fs::remove_file(&plain).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(!plain.exists(), "{}", app.status);
    closed(&app, "reqs/plain.md");

    // After an item of it.
    let (d, mut app) = chapters();
    let pedal = reqs(&d, "pedal.md");
    app.focus_key_for_test("SW-PED-1");
    press(&mut app, KeyCode::Char('n'));
    answer(&mut app, "Glow");
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "A");
    std::fs::remove_file(&pedal).unwrap();
    for _ in 0..4 {
        if matches!(app.mode, Mode::Wizard(_)) {
            press(&mut app, KeyCode::Down);
            press(&mut app, KeyCode::Enter);
        }
    }
    assert!(!pedal.exists(), "{}", app.status);
    closed(&app, "reqs/pedal.md");

    // Downstream, in a file of the list.
    let (d, mut app) = chapters();
    let plain = reqs(&d, "plain.md");
    app.focus_key_for_test("SYS-1");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "plain");
    answer(&mut app, "Glow");
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "A");
    std::fs::remove_file(&plain).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(!plain.exists(), "{}", app.status);
    let (title, _, error) = question(&app);
    assert_eq!(title, "New sw_req: file");
    assert_eq!(
        error.as_deref(),
        Some("reqs/plain.md is gone: choose another")
    );
    answer(&mut app, "pedal");
    assert!(app.status.starts_with("created "), "{}", app.status);
    assert!(text_of(&reqs(&d, "pedal.md")).contains("Glow"));
}

/// <tyr-item id="4e578617-a2b0-42ae-babb-b3096fd7e141" type="unittest">
/// A document chosen from the list for a move of a chapter, or of one item, that is gone by
/// then is not taken for a new file: another is asked for.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn a_listed_document_that_is_gone_is_no_new_file() {
    for chapter in [true, false] {
        let (d, mut app) = chapters();
        if chapter {
            select_heading(&mut app, "Prose chapter", 0);
        }
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('m'));
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
        std::fs::remove_file(reqs(&d, "plain.md")).unwrap();
        answer(&mut app, "plain");
        let (title, _, error) = question(&app);
        assert!(title.ends_with(": which document"), "{title}");
        let gone = "reqs/plain.md is gone: choose another";
        assert_eq!(error.as_deref(), Some(gone));
    }
}

/// <tyr-item id="f27131fe-ccf6-41b5-9077-792a5fecee2c" type="unittest">
/// A file typed for a new item downstream is made, also where no file is listed. One that
/// another program made meanwhile is written into only after one more Enter, which says so,
/// and one that was there when it was typed is not made anew.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn a_typed_file_is_what_it_was_when_typed() {
    // No file may hold a test: the path is asked for at once.
    let (d, mut app) = probes();
    let model = d.path().join("tyr-model.yaml");
    let only_t = text_of(&model).replace("'*.c', ", "");
    for f in ["probe.c", "other.c"] {
        std::fs::remove_file(d.path().join(f)).unwrap();
    }
    write_later(&model, &only_t);
    app.rescan().unwrap();
    app.focus_key_for_test("1aaaaaaa");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).0, "New test: another file");
    answer(&mut app, "t/new.c");
    answer(&mut app, "Hot.");
    assert!(app.status.starts_with("created "), "{}", app.status);

    let typed_file = |app: &mut App, file: &str| {
        app.focus_key_for_test("SYS-1");
        press(app, KeyCode::Char('c'));
        press(app, KeyCode::Enter);
        press(app, KeyCode::End);
        press(app, KeyCode::Enter);
        answer(app, file);
        answer(app, "Glow");
        press(app, KeyCode::Enter);
        typed(app, "A");
    };
    let (d, mut app) = chapters();
    let pump = reqs(&d, "pump.md");
    typed_file(&mut app, "reqs/pump.md");
    let theirs = "Their pump.\n";
    write_later(&pump, theirs);
    press(&mut app, KeyCode::Enter);
    assert_eq!(text_of(&pump), theirs, "{}", app.status);
    let (title, value, error) = question(&app);
    assert_eq!(title, "New sw_req: another file");
    assert_eq!(value, "reqs/pump.md");
    let said = "reqs/pump.md is there by now: enter writes into it";
    assert_eq!(error.as_deref(), Some(said));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("created "), "{}", app.status);
    assert!(text_of(&pump).starts_with(theirs));

    typed_file(&mut app, "reqs/plain.md");
    std::fs::remove_file(reqs(&d, "plain.md")).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(!reqs(&d, "plain.md").exists(), "{}", app.status);
    let gone = "reqs/plain.md is gone: choose another";
    assert_eq!(question(&app).2.as_deref(), Some(gone));
}

/// <tyr-item id="f8063bf1-f6b7-4e1d-988f-eabad9627806" type="unittest">
/// A move refused at a document gone through on the way to another asks for a document again;
/// "another document" in the places of the next one asks too, and moves nothing to the place
/// chosen before.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn another_document_never_moves_to_the_place_before() {
    let (d, mut app) = chapters();
    let (pedal, system) = (reqs(&d, "pedal.md"), reqs(&d, "system.md"));
    write_later(&reqs(&d, "pump.md"), "# Pump\n\nWords.\n");
    app.rescan().unwrap();
    app.focus_key_for_test("SW-PED-1");
    let before = (text_of(&pedal), text_of(&system));
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    let other = |app: &mut App| {
        press(app, KeyCode::End);
        press(app, KeyCode::Enter);
    };
    other(&mut app);
    answer(&mut app, "plain");
    other(&mut app);
    answer(&mut app, "system");
    typed(&mut app, "after SYS-1");
    std::fs::remove_file(reqs(&d, "plain.md")).unwrap();
    app.lock_wait = std::time::Duration::from_millis(50);
    let held = tyr_core::lock::WriteLock::acquire(d.path()).unwrap();
    press(&mut app, KeyCode::Enter);
    drop(held);
    assert_eq!(question(&app).0, "Move SW-PED-1: which document");
    answer(&mut app, "pump");
    other(&mut app);
    assert_eq!(question(&app).0, "Move SW-PED-1: which document");
    assert_eq!((text_of(&pedal), text_of(&system)), before);
}
