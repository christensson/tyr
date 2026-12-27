//! A new chapter, a heading's new name and text under a heading.

use super::chapter::{KETTLE, PUMP, heading, kettle, offered, on, project, read, shown};
use super::*;
use crate::tui::document::OutlineRow;

/// `c` in the menu of what the keys are on.
fn choose(app: &mut App, c: char) -> app::Action {
    press(app, KeyCode::Char(' '));
    app.handle_key(key(KeyCode::Char(c)))
}

/// The keys on the row of the document `file`.
fn on_document(app: &mut App, file: &str) {
    app.pane = Pane::Tree;
    let is = |r: &OutlineRow| matches!(r, OutlineRow::File { path, .. } if path == file);
    let at = app.outline().iter().position(is).unwrap();
    app.doc.as_mut().unwrap().outline_sel = at;
}

/// The text `text` typed in the editor that `action` opens, which then ends as `end` says.
fn typed_in_editor(
    app: &mut App,
    action: app::Action,
    text: &str,
    end: Result<(), &str>,
) -> String {
    let app::Action::WriteText(e) = action else {
        panic!("{action:?}: {}", app.status);
    };
    let open = |p: &std::path::Path| -> anyhow::Result<()> {
        std::fs::write(p, text)?;
        end.map_err(|e| anyhow::anyhow!("{e}"))
    };
    let t = crate::tui::text_in_editor(&e, open).unwrap();
    app.status = app.typed_text(&e, t);
    app.status.clone()
}

fn write(app: &mut App, action: app::Action, text: &str) -> String {
    typed_in_editor(app, action, text, Ok(()))
}

/// The file a text is kept in, that `action` goes on with.
fn kept(action: &app::Action) -> Option<std::path::PathBuf> {
    match action {
        app::Action::WriteText(e) => e.kept.clone(),
        _ => panic!("{action:?}"),
    }
}

/// The document of the outline's row that has the keys.
fn document(app: &App) -> String {
    match app.selected_row() {
        Some(app::place::NonItem::Document(0, file)) => file,
        other => panic!("{other:?}"),
    }
}

/// <tyr-item id="a8d5375e-7be6-49a9-9790-3bfa566c357d" type="unittest">
/// `h` on a heading lists the places of a new chapter, opened on the one after it, those that
/// would take an item from its heading left out and said. Its heading gets the level of the
/// place, is refused at its question when it is empty or no heading, with what was typed kept,
/// and has the keys then. Esc writes nothing, Backspace goes back to the place.
/// <tyr-link type="verifies" target="1d551e17-7eb6-459b-b716-acd3dc599b17"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_chapter_is_added() {
    let (d, mut app) = project("\n");
    on(&mut app, "Heating", 0);
    choose(&mut app, 'h');
    let all = offered(&app);
    assert_eq!(all[..2], ["before Safety", "  under Safety"], "{all:?}");
    assert!(all.contains(&"after Heating *".into()), "{all:?}");
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        assert!(s.contains("New chapter in reqs/kettle.md"), "{w}: {s}");
    }
    typed(&mut app, "limits");
    press(&mut app, KeyCode::Enter);
    let hint = |app: &App| match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            app::Prompt::Input(i) => i.hint.clone(),
            _ => panic!("no input"),
        },
        _ => panic!("no wizard: {}", app.status),
    };
    assert_eq!(hint(&app), "without #; it gets level 3");
    assert!(screen(&app, 70, 30).contains("before Limits"));
    for (text, why) in [
        ("", "a heading needs a text"),
        ("<tyr-item>", "would not read as this heading"),
        ("Lid #", "would not read as this heading"),
    ] {
        answer(&mut app, text);
        let (title, kept, error) = question(&app);
        assert_eq!(
            (title.as_str(), kept.as_str()),
            ("Heading of the new chapter", text)
        );
        assert!(error.is_some_and(|e| e.contains(why)), "{text}");
    }
    answer(&mut app, "");
    press(&mut app, KeyCode::Backspace);
    assert!(
        offered(&app).contains(&"  before Limits *".into()),
        "{:?}",
        offered(&app)
    );
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "Doors *wide*");
    let want = kettle().replace("### Limits", "### Doors *wide*\n\n### Limits");
    assert_eq!(read(&d, KETTLE), want);
    assert!(
        app.status
            .starts_with("new chapter Doors *wide* before Limits, reqs/kettle.md:"),
        "{}",
        app.status
    );
    assert_eq!(heading(&app).0, "Doors *wide*");
    choose(&mut app, 'h');
    press(&mut app, KeyCode::Esc);
    assert_eq!(read(&d, KETTLE), want);

    // Beside a heading that reads like an item's key, and one of two equal ones.
    let (d, mut app) = project("\n");
    write_later(&d.path().join(KETTLE), &(kettle() + "\n## K-1\n\nWords.\n"));
    app.reload().unwrap();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "K-1", 0);
    choose(&mut app, 'h');
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "End");
    assert!(
        read(&d, KETTLE).ends_with("## K-1\n\nWords.\n\n## End\n"),
        "{}",
        app.status
    );
    on(&mut app, "Tests", 1);
    choose(&mut app, 'h');
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "More");
    let text = read(&d, KETTLE);
    assert!(text.contains("Lid tests.\n\n### More\n\n## K-1"), "{text}");
}

/// <tyr-item id="1d0b2c4f-c2e9-4a97-89d5-47e6655a68a2" type="unittest">
/// From a document's row a new chapter goes to its end unless another place is chosen; a
/// document without headings or an empty one gets its title, one without a last line break or
/// with CRLF keeps its line ends.
/// <tyr-link type="verifies" target="1d551e17-7eb6-459b-b716-acd3dc599b17"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_chapter_in_any_document() {
    for (text, place, want) in [
        ("", "at the end of notes.md", "# Lamp\n"),
        (
            "---\nowner: x\n---\n",
            "at the end of notes.md",
            "---\nowner: x\n---\n\n# Lamp\n",
        ),
        (
            "Only text.",
            "at the end of notes.md",
            "Only text.\n\n# Lamp\n",
        ),
        (
            "# Notes\n\nWords.",
            "under Notes",
            "# Notes\n\nWords.\n\n## Lamp\n",
        ),
        (
            "# Notes\r\n\r\n## A\r\n",
            "after A",
            "# Notes\r\n\r\n## A\r\n\r\n## Lamp\r\n",
        ),
        ("## A\n\nWords.\n", "after A", "## A\n\nWords.\n\n## Lamp\n"),
    ] {
        let (d, mut app) = project("\n");
        std::fs::write(d.path().join("notes.md"), text).unwrap();
        app.reload().unwrap();
        app.open_document("notes.md");
        screen(&app, 160, 40);
        on_document(&mut app, "notes.md");
        choose(&mut app, 'h');
        assert!(
            offered(&app)
                .last()
                .unwrap()
                .contains(&format!("{place} *")),
            "{text:?}: {:?}",
            offered(&app)
        );
        press(&mut app, KeyCode::Enter);
        answer(&mut app, "Lamp");
        assert_eq!(read(&d, "notes.md"), want, "{}", app.status);
        assert_eq!(heading(&app).0, "Lamp", "{text:?}");
    }
    // From Browse's tree by files: its document is shown.
    let (d, mut app) = project("\n");
    press(&mut app, KeyCode::Char('1'));
    view(&mut app, 'm');
    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Home);
    while app.tree_doc().is_none_or(|(_, f)| f != PUMP) {
        press(&mut app, KeyCode::Down);
    }
    choose(&mut app, 'h');
    press(&mut app, KeyCode::Enter);
    answer(&mut app, "Lamp");
    assert!(read(&d, PUMP).ends_with("\n\n## Lamp\n"), "{}", app.status);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, PUMP);
    assert_eq!(heading(&app).0, "Lamp");
}

/// <tyr-item id="f76aa6b2-a5f0-4acd-acea-84766ed22f35" type="unittest">
/// The place of a new chapter follows the document while it is asked for, and one that is gone
/// when the heading is typed is asked for again, the heading kept.
/// <tyr-link type="verifies" target="1d551e17-7eb6-459b-b716-acd3dc599b17"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_chapters_place_follows_the_document() {
    let (d, mut app) = project("\n");
    let file = d.path().join(KETTLE);
    on(&mut app, "Lid", 0);
    choose(&mut app, 'h');
    let more = kettle().replace("## Safety", "## Doors\n\nShut.\n\n## Safety");
    write_later(&file, &more);
    assert!(app.files_changed());
    assert!(
        offered(&app).contains(&"after Lid *".into()),
        "{:?}",
        offered(&app)
    );
    press(&mut app, KeyCode::Enter);
    write_later(&file, &more.replace("## Lid", "## Cover"));
    answer(&mut app, "Lamp");
    let (title, _, why) = question(&app);
    assert_eq!(title, "New chapter in reqs/kettle.md");
    assert!(why.is_some_and(|w| w.contains("Lid")));
    typed(&mut app, "after cover");
    press(&mut app, KeyCode::Enter);
    assert!(read(&d, KETTLE).ends_with("## Lamp\n"), "{}", app.status);
}

/// <tyr-item id="db5dd11a-97f7-407f-af6c-e12fbd39b689" type="unittest">
/// `T` on a heading asks for its new name with the old one in it; links that would lose the
/// heading are shown before it is written and named after, and none is changed. Without such
/// links Enter writes. Of equal headings the one chosen is renamed, and one refused stays with
/// the reason. On a document's row it is the title.
/// <tyr-link type="verifies" target="1d551e17-7eb6-459b-b716-acd3dc599b17"></tyr-link>
/// </tyr-item>
#[test]
fn a_heading_is_renamed() {
    let (d, mut app) = project("\r\n");
    let was = read(&d, KETTLE);
    on(&mut app, "Tests", 1);
    choose(&mut app, 'T');
    let (title, value, _) = question(&app);
    assert_eq!(
        (title.as_str(), value.as_str()),
        ("Rename the heading Tests (in Lid)", "Tests")
    );
    for (text, why) in [
        ("", "a heading needs a text"),
        ("<tyr-field>", "would not read as this heading"),
    ] {
        answer(&mut app, text);
        let (_, kept, error) = question(&app);
        assert_eq!(kept, text);
        assert!(error.is_some_and(|e| e.contains(why)), "{text}");
    }
    answer(&mut app, "Checks");
    let want = was.replace("### Tests\r\n\r\nLid", "### Checks\r\n\r\nLid");
    assert_eq!(read(&d, KETTLE), want);
    assert!(
        app.status
            .starts_with("renamed the heading Tests to Checks, reqs/kettle.md:"),
        "{}",
        app.status
    );
    assert_eq!(heading(&app).0, "Checks");
    choose(&mut app, 'T');
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "Checks has that name already; nothing written");

    // Links to it: before, after, and one added while they are shown.
    on(&mut app, "Heating", 0);
    choose(&mut app, 'T');
    answer(&mut app, "Warmth");
    let lines = shown(&app).0;
    assert_eq!(
        lines[..3],
        [
            "Heating → Warmth",
            "in reqs/kettle.md",
            "1 link is not rewritten:"
        ]
    );
    assert!(lines[3].starts_with("reqs/pump.md:5: "), "{lines:?}");
    assert!(screen(&app, 70, 30).contains("enter: rename  backspace: back  esc: cancel"));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, "Warmth");
    press(&mut app, KeyCode::Enter);
    write_later(
        &d.path().join("notes.md"),
        "See [it](reqs/kettle.md#heating).\n",
    );
    press(&mut app, KeyCode::Enter);
    let (lines, why) = shown(&app);
    assert_eq!(lines[2], "2 links are not rewritten:");
    assert!(why.is_some_and(|w| w.contains("changed meanwhile")));
    assert_eq!(read(&d, KETTLE), want);
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d, KETTLE), want.replace("## Heating", "## Warmth"));
    assert!(
        app.status
            .contains("2 links lead nowhere or to another heading now: notes.md:1, reqs/pump.md:5"),
        "{}",
        app.status
    );
    assert!(read(&d, PUMP).contains("kettle.md#heating"));

    // The title by the document's row; and the heading gone meanwhile.
    on_document(&mut app, KETTLE);
    choose(&mut app, 'T');
    answer(&mut app, "Boiler");
    assert!(
        read(&d, KETTLE).starts_with("# Boiler\r\n"),
        "{}",
        app.status
    );
    on(&mut app, "Warmth", 0);
    choose(&mut app, 'T');
    write_later(&d.path().join(KETTLE), "# Boiler\n");
    answer(&mut app, "Heat");
    assert!(
        app.status
            .contains("the heading Warmth is gone from reqs/kettle.md: nothing written"),
        "{}",
        app.status
    );
    assert_eq!(read(&d, KETTLE), "# Boiler\n");
}

/// <tyr-item id="670db5aa-3eba-499f-968e-005d4c4b488d" type="unittest">
/// `i` writes a text typed in your editor last under the heading, before its subchapters, or at
/// the end of the document; a tyr tag in it stays text. A text refused is kept in its file,
/// which the status names and the next `i` there opens.
/// <tyr-link type="verifies" target="1ff38e6d-96c3-4b8e-a040-31fbbed9ab39"></tyr-link>
/// </tyr-item>
#[test]
fn text_is_written_under_a_heading() {
    let (d, mut app) = project("\r\n");
    let was = read(&d, KETTLE);
    on(&mut app, "Lid", 0);
    let a = choose(&mut app, 'i');
    let said = write(&mut app, a, "Shuts <tyr-item> well.\n\n- `<tyr-doc>`");
    assert!(said.starts_with("wrote the text under Lid, "), "{said}");
    let want = was.replace(
        "## Lid\r\n\r\n",
        "## Lid\r\n\r\nShuts &lt;tyr-item> well.\r\n\r\n- `<tyr-doc>`\r\n\r\n",
    );
    assert_eq!(read(&d, KETTLE), want);
    assert_eq!(heading(&app).0, "Lid");
    assert!(app.ws.project().diagnostics.is_empty());

    // Refused: the heading was renamed while it was typed.
    on(&mut app, "Tests", 1);
    let a = choose(&mut app, 'i');
    let renamed = want.replace("### Tests\r\n\r\nLid", "### Checks\r\n\r\nLid");
    write_later(&d.path().join(KETTLE), &renamed);
    let said = write(&mut app, a, "Kept words.");
    assert!(
        said.starts_with("error: ") && said.contains("goes on with it, kept in "),
        "{said}"
    );
    assert_eq!(read(&d, KETTLE), renamed);
    write_later(&d.path().join(KETTLE), &want);
    app.reload().unwrap();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Tests", 1);
    let a = choose(&mut app, 'i');
    let path = kept(&a).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Kept words.");
    write(&mut app, a, "Kept words.");
    assert!(
        read(&d, KETTLE).ends_with("Lid tests.\r\n\r\nKept words.\r\n"),
        "{}",
        app.status
    );

    app.open_document("notes.md");
    screen(&app, 160, 40);
    on_document(&mut app, "notes.md");
    let a = choose(&mut app, 'i');
    write(&mut app, a, "More.");
    assert_eq!(
        read(&d, "notes.md"),
        "# Notes\r\n\r\nWords.\r\n\r\nMore.\r\n"
    );
    assert!(!path.exists());
    assert_eq!(document(&app), "notes.md");
}

/// <tyr-item id="339e46ae-b5c7-4528-baf5-f6bbb04354e7" type="unittest">
/// A text is written as it was saved: blank lines and indentation within it stay. After one at
/// the end of a document the keys stay on that document. One with a heading that would end the
/// chapter, or with a comment it does not close, is refused and kept, as is one saved in an
/// editor that then fails; one for a heading renamed meanwhile is gone on with at another
/// heading of the document. Each text has a file of its own.
/// <tyr-link type="verifies" target="1ff38e6d-96c3-4b8e-a040-31fbbed9ab39"></tyr-link>
/// </tyr-item>
#[test]
fn a_typed_text_is_not_lost() {
    let (d, mut app) = project("\n");
    app.open_document(PUMP);
    screen(&app, 160, 40);
    on_document(&mut app, PUMP);
    let a = choose(&mut app, 'i');
    let said = write(&mut app, a, "\n\n    code\n\n\n    more  \n\n");
    assert!(
        read(&d, PUMP).ends_with("```\n\n    code\n\n\n    more\n"),
        "{said}"
    );
    assert_eq!(document(&app), PUMP);
    let a = choose(&mut app, 'i');
    assert_eq!(write(&mut app, a, " \n"), "no text typed: nothing written");

    app.open_document(KETTLE);
    screen(&app, 160, 40);
    let mut paths = Vec::new();
    for (text, end, why) in [
        ("Low.\n\n## More", Ok(()), "would end the chapter Heating"),
        (
            "Low.\n\n<!-- later",
            Ok(()),
            "would hide the heading 'Limits' below it",
        ),
        (
            "```\ncode",
            Ok(()),
            "would hide the heading 'Limits' below it",
        ),
        (
            "Saved.",
            Err("editor exited with 1"),
            "editor exited with 1",
        ),
    ] {
        on(&mut app, "Heating", 0);
        let a = choose(&mut app, 'i');
        let said = typed_in_editor(&mut app, a, text, end);
        assert!(said.starts_with("error: ") && said.contains(why), "{said}");
        assert!(
            said.contains("space i at Heating goes on with it"),
            "{said}"
        );
        assert_eq!(read(&d, KETTLE), kettle());
        assert_eq!(heading(&app).0, "Heating");
        let a = choose(&mut app, 'i');
        let path = kept(&a).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        paths.push(path);
        app.status = write(&mut app, a, "");
    }
    // One of two kept texts by its own heading, the other when its heading is gone.
    for (name, text) in [("Lid", "Of the lid."), ("Safety", "Of safety.")] {
        on(&mut app, name, 0);
        let a = choose(&mut app, 'i');
        typed_in_editor(&mut app, a, text, Err("failed"));
    }
    on(&mut app, "Heating", 0);
    assert_eq!(kept(&choose(&mut app, 'i')), None);
    write_later(
        &d.path().join(KETTLE),
        &kettle().replace("## Lid", "## Cover"),
    );
    assert!(app.files_changed());
    assert_eq!(heading(&app).0, "Heating");
    on(&mut app, "Safety", 0);
    let of = |a: &app::Action| std::fs::read_to_string(kept(a).unwrap()).unwrap();
    assert_eq!(of(&choose(&mut app, 'i')), "Of safety.");
    on(&mut app, "Cover", 0);
    let a = choose(&mut app, 'i');
    assert_eq!(of(&a), "Of the lid.");
    write(&mut app, a, "Of the lid.");
    assert!(
        read(&d, KETTLE).contains("## Cover\n\nOf the lid.\n\n### Tests"),
        "{}",
        app.status
    );

    // In words of any script, however long, never over another's file.
    let long = "Ä ö/日".repeat(60);
    let new = |s: &str| crate::tui::own_file(&[s, "text"], "md", s).unwrap();
    let (a, b) = (new(&long), new(&long));
    assert_ne!(a, b);
    let name = a.file_name().unwrap().to_str().unwrap().to_string();
    assert!(name.starts_with("Ä_ö_日") && name.len() < 200, "{name}");
    for p in [a, b] {
        assert_eq!(std::fs::read_to_string(&p).unwrap(), long);
        std::fs::remove_file(p).unwrap();
    }
}

/// <tyr-item id="cfcfe7b5-175c-449a-8bec-4fd151c59bfb" type="unittest">
/// Where the document's file is read-only, the menu says so and `i` opens no editor. A file made so
/// while a text or a field's value is typed is not changed, the status line names it, and what
/// was typed is kept: with the file writable again, `i` goes on with the text and writes it.
/// <tyr-link type="verifies" target="1ff38e6d-96c3-4b8e-a040-31fbbed9ab39"></tyr-link>
/// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
/// </tyr-item>
#[test]
fn a_text_for_a_read_only_file_is_kept() {
    let (d, mut app) = project("\n");
    let file = d.path().join(KETTLE);
    let was = std::fs::metadata(&file).unwrap().permissions();
    let locked = || {
        let mut now = was.clone();
        now.set_readonly(true);
        std::fs::set_permissions(&file, now).unwrap();
    };
    let why = format!("'{KETTLE}' is read-only (its file permissions)");
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Heating", 0);
    locked();
    let a = choose(&mut app, 'i');
    assert!(matches!(a, app::Action::None), "{a:?}");
    assert!(app.status.contains(&why), "{}", app.status);
    press(&mut app, KeyCode::Esc);

    std::fs::set_permissions(&file, was.clone()).unwrap();
    let a = choose(&mut app, 'i');
    locked();
    let said = write(&mut app, a, "Of the heating.");
    assert!(said.starts_with(&format!("error: {why}")), "{said}");
    assert!(
        said.contains("space i at Heating goes on with it"),
        "{said}"
    );
    assert_eq!(read(&d, KETTLE), kettle());

    let it = (app.ws.project().items.iter()).find(|it| it.file == KETTLE);
    let it = it.unwrap();
    let e = app::FieldEdit {
        item: it.id.clone(),
        name: "It".into(),
        field: "key".into(),
        markdown: false,
        value: String::new(),
        hash: it.hash().to_string(),
    };
    let said = app.write_field(&e, "typed", Some(std::path::Path::new("kept.txt")));
    assert!(
        said.contains(&why) && said.contains("your text is kept in kept.txt"),
        "{said}"
    );

    std::fs::set_permissions(&file, was).unwrap();
    let a = choose(&mut app, 'i');
    assert_eq!(
        std::fs::read_to_string(kept(&a).unwrap()).unwrap(),
        "Of the heating."
    );
    let said = write(&mut app, a, "Of the heating.");
    assert!(read(&d, KETTLE).contains("Of the heating."), "{said}");
}

/// <tyr-item id="b03d169f-dfc9-4cb1-a25b-7388bbf626b3" type="unittest">
/// The entries for headings and text stay in the menu where they cannot be used, saying why: a
/// document without a title, a read-only session, another project's document.
/// <tyr-link type="verifies" target="1d551e17-7eb6-459b-b716-acd3dc599b17"></tyr-link>
/// <tyr-link type="verifies" target="1ff38e6d-96c3-4b8e-a040-31fbbed9ab39"></tyr-link>
/// </tyr-item>
#[test]
fn why_headings_are_not_changed() {
    let blocked = |app: &mut App| -> Vec<Option<String>> {
        press(app, KeyCode::Char(' '));
        let of = |c| {
            menu(app)
                .items
                .iter()
                .find(|i| i.key == c)
                .unwrap()
                .blocked
                .clone()
        };
        let out = ['h', 'T', 'i'].map(of).to_vec();
        press(app, KeyCode::Esc);
        out
    };
    let (d, mut app) = project("\n");
    on(&mut app, "Kettle", 0);
    assert_eq!(blocked(&mut app), [None, None, None]);
    std::fs::write(d.path().join("notes.md"), "## A\n\n## B\n").unwrap();
    app.reload().unwrap();
    app.open_document("notes.md");
    screen(&app, 160, 40);
    on_document(&mut app, "notes.md");
    let why = blocked(&mut app);
    assert_eq!(
        why[1].as_deref(),
        Some("it has no title, a single heading of level 1")
    );
    assert_eq!((&why[0], &why[2]), (&None, &None));

    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Lid", 0);
    let all = blocked(&mut app);
    assert!(
        all.iter()
            .all(|w| w.as_ref().is_some_and(|w| w.contains("read-only"))),
        "{all:?}"
    );

    let (_e, mut app) = example();
    app.show_document(1, "requirements/customer.md");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    outline_row(&mut app, |r| matches!(r, OutlineRow::Heading { .. }));
    let all = blocked(&mut app);
    assert!(
        all.iter()
            .all(|w| w.as_ref().is_some_and(|w| w.contains("belongs to project"))),
        "{all:?}"
    );
}
