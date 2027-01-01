//! What the panes, pickers and the help show of the project, and that they follow it.

use super::*;

/// <tyr-item id="cb0ce4fa-928f-4a44-b3af-50591e30c66c" type="unittest">
/// A link an item writes to an obsolete item that is not shown stays in its list, said to be
/// obsolete, there and in the picker that removes it; a link from an obsolete item stays
/// hidden until `z o`.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// </tyr-item>
#[test]
fn links_to_obsolete_items_stay_listed() {
    let (_d, mut app) = example();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("obsolete"), "{}", app.status);
    assert!(!app.tree.show_obsolete);
    app.focus_key_for_test("SW-BRK-2");
    let s = screen(&app, 200, 40);
    assert!(s.contains("Upstream (1)"), "{s}");
    assert!(s.contains("Brake light (obsolete)"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('x'));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("refines → SYS-BRK-2 Brake light (obsolete)"),
        "{s}"
    );
    press(&mut app, KeyCode::Esc);

    // The other way: the obsolete item writes the link.
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Enter);
    app.focus_key_for_test("SW-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Enter);
    let refines = |app: &App| {
        (app.down.iter())
            .filter(|e| app.ws.summary_ref(e.item).key.as_deref() == Some("SW-BRK-2"))
            .count()
    };
    app.focus_key_for_test("SYS-BRK-2");
    assert_eq!(refines(&app), 0);
    app.toggle_obsolete();
    assert_eq!(refines(&app), 1);
}

/// <tyr-item id="3792b5d0-6795-4c8b-8713-9401a9eeea1f" type="unittest">
/// Go to, where what is typed is in the title of obsolete items that are not shown, says
/// under the matches how many there are and the keys that show them, also with no other
/// match; with obsolete items shown they are offered instead, and called obsolete.
/// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"></tyr-link>
/// </tyr-item>
#[test]
fn go_to_counts_the_obsolete_items_it_leaves_out() {
    let (d, mut app) = example();
    app.focus_key_for_test("SYS-BRK-2");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Enter);
    let said = "1 obsolete item matches (z o shows obsolete items)";
    press(&mut app, KeyCode::Char('/'));
    assert!(!screen(&app, 160, 40).contains(said));
    typed(&mut app, "brake light");
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains(said) && s.contains("SW-BRK-2"), "{w}: {s}");
    }
    typed(&mut app, "zzz");
    assert!(!screen(&app, 160, 40).contains("obsolete item"));
    press(&mut app, KeyCode::Esc);
    app.toggle_obsolete();
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "brake light");
    let s = screen(&app, 160, 40);
    assert!(!s.contains(said), "{s}");
    assert!(s.contains("Brake light (obsolete)"), "{s}");
    press(&mut app, KeyCode::Esc);
    // No other item matches.
    app.toggle_obsolete();
    let file = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    write_later(&file, &text.replace("### Brake light\n", "### Zebra\n"));
    assert!(app.files_changed());
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "zebra");
    let s = screen(&app, 160, 40);
    assert!(s.contains("Go to (0/") && s.contains(said), "{s}");
}

/// `text` without the item whose key is `key`, its fences included.
fn without(text: &str, key: &str) -> String {
    let at = text.find(&format!(">{key}</tyr-field>")).unwrap();
    let start = text[..at].rfind("```xml tyr\n<tyr-item").unwrap();
    let end = text[at..].find("</tyr-item>\n```\n").unwrap() + at + 16;
    format!("{}{}", &text[..start], &text[end..])
}

/// <tyr-item id="4a0cb3a4-36d6-487e-801c-7e69995bfe79" type="unittest">
/// When the item in focus is gone from the disk, the next one of its document is in focus
/// and the status says so; when it comes back it is in focus again, also after the item in
/// its place went too, but not when the user moved on meanwhile.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn the_focus_stays_near_an_item_that_is_gone() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let whole = std::fs::read_to_string(&file).unwrap();
    app.focus_key_for_test("SW-BRK-1");
    let one = without(&whole, "SW-BRK-1");
    write_later(&file, &one);
    assert!(app.files_changed());
    assert_eq!(focused_key(&app), "SW-BRK-2");
    assert!(
        app.status
            .starts_with("SW-BRK-1 is gone: SW-BRK-2 is in focus · "),
        "{}",
        app.status
    );
    // A key that does not move the focus changes nothing of it.
    press(&mut app, KeyCode::Char('v'));
    write_later(&file, &without(&one, "SW-BRK-2"));
    assert!(app.files_changed());
    assert!(
        app.status.starts_with("SW-BRK-2 is gone: "),
        "{}",
        app.status
    );
    write_later(&file, &whole);
    assert!(app.files_changed());
    assert_eq!(focused_key(&app), "SW-BRK-1");
    assert!(app.status.starts_with("SW-BRK-1 is back"), "{}", app.status);

    write_later(&file, &one);
    assert!(app.files_changed());
    app.handle_key(key(KeyCode::Left));
    let on = focused_key(&app);
    assert_ne!(on, "SW-BRK-2");
    write_later(&file, &whole);
    assert!(app.files_changed());
    assert_eq!(focused_key(&app), on);
}

/// <tyr-item id="7b38e833-b81a-413e-8c55-c3250571177f" type="unittest">
/// The open list of Move follows the files: a new item gives a new place, what was typed and
/// the place chosen stay, a chosen place that is gone leaves nothing chosen and says so, and
/// the item itself gone closes the list with nothing written.
/// <tyr-link type="verifies" target="8505a3cf-c8ec-472c-8021-d6df8886b505"></tyr-link>
/// </tyr-item>
#[test]
fn an_open_move_follows_the_files() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let whole = std::fs::read_to_string(&file).unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    typed(&mut app, "brake light");
    let chosen = picker(&app).current().unwrap().label.clone();
    assert!(chosen.contains("SW-BRK-2"), "{chosen}");
    let count = picker(&app).counts().1;
    let more = format!(
        "# A line above\n\n{}",
        whole.replace(
            "```xml tyr\n<tyr-item id=\"224333b9",
            "```xml tyr\n<tyr-item id=\"224333b8-bdf5-41b8-bbc1-6192cb586315\" type=\"note\">\n```\n\n### Another note\n\nText.\n\n```xml tyr\n</tyr-item>\n```\n\n```xml tyr\n<tyr-item id=\"224333b9"
        )
    );
    write_later(&file, &more);
    assert!(app.files_changed());
    assert!(picker(&app).counts().1 > count);
    assert_eq!(picker(&app).input, "brake light");
    assert_eq!(picker(&app).current().unwrap().label, chosen);
    write_later(&file, &without(&whole, "SW-BRK-2"));
    assert!(app.files_changed());
    assert!(picker(&app).current().is_none());
    let error = question(&app).2;
    assert_eq!(
        error.as_deref(),
        Some("the place chosen is gone: choose another")
    );
    write_later(&file, &without(&whole, "SW-BRK-1"));
    assert!(app.files_changed());
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.status, "SW-BRK-1 is gone: nothing moved");
}

/// <tyr-item id="59be77c8-088d-40a0-bb37-0bdcb9812202" type="unittest">
/// The Log open on an item stays as it was read while the item is gone, and is read again
/// once it is back.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn the_log_of_an_item_that_is_gone_stays() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let file = d.path().join("requirements/system/brake.md");
    let whole = std::fs::read_to_string(&file).unwrap();
    app.focus_key_for_test("SYS-BRK-1");
    press(&mut app, KeyCode::Char('7'));
    app.load();
    let read = app.history().unwrap().log.rows.len();
    assert!(read > 1, "{read}");
    write_later(&file, &without(&whole, "SYS-BRK-1"));
    assert!(app.files_changed());
    assert!(!app.pending());
    assert_eq!(app.perspective, app::Perspective::Log);
    assert!(
        app.status.starts_with("SYS-BRK-1 is gone: SYS-BRK-2 "),
        "{}",
        app.status
    );
    // The log of all items, from which the one of the item cannot be read.
    view(&mut app, 'a');
    view(&mut app, 'a');
    assert_eq!(app.perspective, app::Perspective::Log);
    let said = "the item of this log is gone: this is the log of all items";
    assert_eq!(app.status, said);
    write_later(&file, &whole);
    assert!(app.files_changed());
    view(&mut app, 'a');
    app.load();
    assert_eq!(app.history().unwrap().log.rows.len(), read);
}

/// <tyr-item id="115210dd-d60c-4cbf-aba1-06c594680e2d" type="unittest">
/// `/` (and Ctrl+F) finds in the help: the matches are marked and counted, the first one
/// after the lines shown scrolled into view, Enter and ↓ go to the next and ↑ to the one
/// before, letters that act elsewhere are typed, Esc ends the finding and a second one the
/// help.
/// <tyr-link type="verifies" target="47ef61f4-655a-4953-9a68-5259639568ca"></tyr-link>
/// </tyr-item>
#[test]
fn finding_in_the_help() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('?'));
    for w in [160, 100, 70] {
        let s = screen(&app, w, 30);
        assert!(s.contains("/: find") && !s.contains("wasm"), "{w}: {s}");
    }
    let at = |app: &App| app.help_find.as_ref().map(|f| (f.query.clone(), f.current));
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "quick filter?q");
    assert!(screen(&app, 160, 30).contains("no match"));
    assert!(matches!(app.mode, Mode::Help));
    for _ in 0..14 {
        press(&mut app, KeyCode::Backspace);
    }
    typed(&mut app, "obsolete");
    let s = screen(&app, 160, 30);
    assert!(s.contains("show / hide obsolete items"), "{s}");
    assert!(s.contains("find: obsolete█  1/"), "{s}");
    press(&mut app, KeyCode::Up);
    let last = at(&app).unwrap().1;
    press(&mut app, KeyCode::Enter);
    assert_eq!(at(&app), Some(("obsolete".into(), 0)));
    press(&mut app, KeyCode::Down);
    assert_eq!(at(&app).unwrap().1, 1.min(last));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Help) && at(&app).is_none());
    assert!(app.help_scroll > 0);
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
}

/// <tyr-item id="c0483acf-8b78-44f2-b9fb-cd79413d71b5" type="unittest">
/// An item without an id stays in focus when its text changes on disk, and nothing is said
/// to be gone; when an item is gone, the next one that is shown is in focus, not an obsolete
/// one the tree hides.
/// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
/// </tyr-item>
#[test]
fn the_focus_stays_on_an_item_the_tree_shows() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/hold.md");
    let item = |key: &str, more: &str| {
        let id = format!("{:0>8}-0000-4000-8000-000000000000", key.len());
        format!(
            "```xml tyr\n<tyr-item id=\"{id}\" type=\"note\"{more}>\n```\n\n\
             ### Hold {key}\n\nText.\n\n```xml tyr\n</tyr-item>\n```\n\n"
        )
    };
    let bare = concat!(
        "```xml tyr\n<tyr-item type=\"note\">\n```\n\n### Loose\n\nWords.\n\n",
        "```xml tyr\n</tyr-item>\n```\n\n"
    );
    let rest = item("bb", " obsolete=\"true\"") + &item("ccc", "");
    write_later(&file, &format!("# Hold\n\n{bare}{}{rest}", item("a", "")));
    app.rescan().unwrap();
    let title = |app: &App| app.ws.item_ref(app.focus.unwrap()).title.clone();
    let at = (app
        .ws
        .project()
        .items
        .iter()
        .position(|i| i.title == "Loose"))
    .unwrap();
    app.set_focus_ref(tyr_core::graph::ItemRef::local(at), false);
    let changed = bare.replace("Words", "Other words");
    write_later(
        &file,
        &format!("# Hold\n\n{changed}{}{rest}", item("a", "")),
    );
    assert!(app.files_changed());
    assert_eq!(title(&app), "Loose");
    assert!(!app.status.contains("gone"), "{}", app.status);
    let at = (app
        .ws
        .project()
        .items
        .iter()
        .position(|i| i.title == "Hold a"))
    .unwrap();
    app.set_focus_ref(tyr_core::graph::ItemRef::local(at), false);
    write_later(&file, &format!("# Hold\n\n{changed}{rest}"));
    assert!(app.files_changed());
    assert_eq!(title(&app), "Hold ccc", "{}", app.status);
}

/// <tyr-item id="cd56854a-1046-44fc-bc8f-be31e6227c6b" type="unittest">
/// After your editor the status says what the edit did, as after every other write: the item
/// changed and the links to it that are suspect now, by the command that reviews them; an
/// error it caused elsewhere, naming where; text between items by its file; and "no
/// change" when nothing was saved. What the check said before, on another line or under
/// the item's old key too, is not said again; a link whose two ends changed is told once. Last
/// stands that an item is decided as before with another content.
/// <tyr-link type="verifies" target="14604f34-d425-4d96-bcc7-a04fc99494fa"></tyr-link>
/// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
/// </tyr-item>
#[test]
fn an_edit_in_the_editor_says_what_it_changed() {
    let (d, mut app) = example();
    let file = d.path().join("requirements/software/brake-sw.md");
    let edit = |app: &mut App, from: &str, to: &str| {
        let before = app.before_edit(&file);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(from));
        write_later(&file, &text.replacen(from, to, 1));
        app.edited(&before).unwrap()
    };
    app.focus_key_for_test("SW-BRK-1");
    assert_eq!(edit(&mut app, "10 ms", "10 ms"), "no change");
    assert_eq!(
        edit(&mut app, "10 ms", "12 ms"),
        "changed SW-BRK-1 · warning[suspect-link]: the link from 1cb97a70 to SW-BRK-1 is \
         suspect now (`tyr review 1cb97a70 --to SW-BRK-1` once it is checked) · \
         SW-BRK-1 stays approved, now with another text"
    );
    // The link is suspect as before.
    assert_eq!(
        edit(&mut app, "12 ms", "13 ms"),
        "changed SW-BRK-1 · SW-BRK-1 stays approved, now with another text"
    );
    let said = edit(&mut app, "# ", "Read this first.\n\n# ");
    assert_eq!(said, "changed requirements/software/brake-sw.md");
    // SW-BRK-2 is gone: what names it is left with nothing.
    let text = std::fs::read_to_string(&file).unwrap();
    let before = app.before_edit(&file);
    write_later(&file, &without(&text, "SW-BRK-2"));
    let said = app.edited(&before).unwrap();
    assert!(said.starts_with("removed SW-BRK-2 · "), "{said}");
    // The first of the errors names the document it is in, or the item.
    assert!(
        said.contains(" · requirements/overview.md: error[dangling-ref]: "),
        "{said}"
    );

    // Another key: what the check said of the item before is not said again.
    let (_d2, mut app) = example();
    let root = app.ws.project().model.root.clone();
    let file = root.join("requirements/software/brake-sw.md");
    let edit = |app: &mut App, changes: &[(&Path, &str, &str)]| {
        let before = app.before_edit(&file);
        for (file, from, to) in changes {
            let text = std::fs::read_to_string(file).unwrap();
            assert!(text.contains(from), "{from}");
            write_later(file, &text.replacen(from, to, 1));
        }
        app.edited(&before).unwrap()
    };
    let said = edit(&mut app, &[(&file, "asil=\"B\"", "asil=\"X\"")]);
    assert!(said.contains("error[invalid-field-value]"), "{said}");
    let said = edit(&mut app, &[(&file, ">SW-BRK-2<", ">SW-BRK-7<")]);
    assert!(said.starts_with("changed SW-BRK-7"), "{said}");
    assert!(!said.contains("invalid-field-value"), "{said}");
    // An item and the one it links to, both changed: the link between them is told once.
    let sys = root.join("requirements/system/brake.md");
    let before = app.before_edit(&file);
    edit(
        &mut app,
        &[
            (&file, "10 ms", "12 ms"),
            (&sys, "asil=\"D\"", "asil=\"C\""),
        ],
    );
    let e = tyr_core::api::edited::edited(&before.ws, &app.ws).unwrap();
    let suspect: Vec<&String> = (e.findings.iter())
        .filter(|l| l.contains("[suspect-link]"))
        .collect();
    assert_eq!(suspect.len(), 2, "{suspect:?}");
    assert!(
        suspect.iter().all(|l| l.contains("suspect now")),
        "{suspect:?}"
    );
}
