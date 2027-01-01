//! Tests of a new item like the focused one (`app/like.rs`).

use super::many::look;
use super::*;

const SW: &str = "requirements/software/brake-sw.md";

fn read(d: &Example, file: &str) -> String {
    std::fs::read_to_string(d.path().join(file)).unwrap()
}

/// Ask for an item like `key`, up to its title.
fn like(app: &mut App, key: &str) {
    app.focus_key_for_test(key);
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char('N'));
}

/// `e` on the last page, with `change` made to the text in the editor.
fn write(app: &mut App, change: impl Fn(&str) -> String) {
    let app::Action::LikeText(e) = app.handle_key(super::key(KeyCode::Char('e'))) else {
        panic!("{}", app.status);
    };
    let t = crate::tui::typed_in_editor(&e.name, &e.kept, &e.start, |p| {
        std::fs::write(p, change(&std::fs::read_to_string(p)?))?;
        Ok(())
    });
    app.status = app.like_text(&e, t.unwrap());
}

/// <tyr-item id="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f01" type="unittest">
/// An item like the focused one is asked for its title and key only, not for the level and the
/// parent that it takes. The last page names what it takes and that the link needs a review,
/// what not and why, that nothing will link to it, and that its text is the template's; so it
/// does at 80 columns. Backspace goes back a question. Enter writes it right after that item,
/// without the status and with the link unreviewed, and says so; Escape writes nothing.
/// <tyr-link type="verifies" target="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f00"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_like_this_one() {
    let (d, mut app) = example();
    let before = read(&d, SW);
    like(&mut app, "SW-BRK-1");
    assert_eq!(question(&app).0, "New item like SW-BRK-1: title");
    typed(&mut app, "Release latency");
    press(&mut app, KeyCode::Enter);
    let (title, key, _) = question(&app);
    assert!(title.ends_with("Key"), "{title}");
    press(&mut app, KeyCode::Enter);
    let page = [
        format!("{key}  Release latency"),
        format!("after SW-BRK-1, {SW}"),
        "as SW-BRK-1: Asil D, Latency ms 10.0, refines → SYS-BRK-1 (to review)".into(),
        "not taken: Status (a status is never taken), Key (unique)".into(),
        "text: the template's. e: write it now, starting from that of SW-BRK-1".into(),
        format!("2 items link to SW-BRK-1, none will link to {key}."),
    ];
    assert_eq!(look(&app), (page.to_vec(), Some("create".into())));
    for w in [160, 80] {
        let s = screen(&app, w, 40);
        for part in [
            "New item like SW-BRK-1",
            "(to review)",
            "enter: create  e: text",
        ] {
            assert!(s.contains(part), "{w} {part}: {s}");
        }
    }
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, key);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(read(&d, SW), before);

    like(&mut app, "SW-BRK-1");
    typed(&mut app, "Release latency");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let said = format!(
        "{key} is new, like SW-BRK-1. refines → SYS-BRK-1 to review; nothing links to it yet"
    );
    assert!(app.status.starts_with(&said), "{}", app.status);
    assert_eq!(focused_key(&app), key);
    let i = app.focus.unwrap().item;
    let it = app.ws.item(i).clone();
    assert_eq!(it.fields.get("status"), None);
    assert_eq!(it.fields.get("asil").and_then(|v| v.as_str()), Some("D"));
    assert!(it.links.iter().all(|l| l.reviewed.is_none()) && it.links.len() == 1);
    assert!(it.data.contains("When [trigger]"), "{}", it.data);
}

/// <tyr-item id="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f02" type="unittest">
/// `e` on the last page writes the text in the editor, from the text of the item it is like;
/// Enter writes it with the item, in one. Still that item's, the page says so; Escape keeps the
/// file and names it. When that item changes on disk meanwhile, nothing is written: the page is
/// shown again with why and what is taken now, and the text typed is still in it.
/// <tyr-link type="verifies" target="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f00"></tyr-link>
/// </tyr-item>
#[test]
fn its_text_is_written_first() {
    let (d, mut app) = example();
    like(&mut app, "SW-BRK-1");
    typed(&mut app, "Release latency");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    write(&mut app, |t| {
        assert!(t.starts_with("When the pedal sensor"), "{t}");
        t.to_string()
    });
    let text = |app: &App| look(app).0[4].clone();
    assert_eq!(
        text(&app),
        "text: the template's. e: write it now, starting from that of SW-BRK-1",
        "{}",
        app.status
    );
    write(&mut app, |t| {
        t.replace("reports a press", "reports a release")
    });
    let t = text(&app);
    assert!(t.starts_with("text: When the pedal sensor"), "{t}");

    edit_later(
        &d,
        SW,
        r#"asil="D" status="approved""#,
        r#"asil="B" status="approved""#,
    );
    let theirs = read(&d, SW);
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d, SW), theirs);
    let (lines, _) = look(&app);
    assert!(lines[2].contains("Asil B"), "{lines:?}");
    assert_eq!(lines[4], t);
    let s = screen(&app, 160, 40);
    assert!(s.contains("nothing written"), "{s}");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains(" is new, like SW-BRK-1"),
        "{}",
        app.status
    );
    assert!(!app.status.contains("e writes its text"), "{}", app.status);
    let now = read(&d, SW);
    assert_eq!(now.matches("reports a release").count(), 1);
    assert_eq!(now.matches("reports a press").count(), 1);

    like(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    write(&mut app, |_| "Else.".into());
    write(&mut app, |t| {
        assert_eq!(t, "Else.");
        tyr_core::api::create::like::look::look(&app_ws(&d), "SW-BRK-1")
            .unwrap()
            .text
    });
    assert_eq!(
        text(&app),
        "The text is still that of SW-BRK-1. e: change it"
    );
    press(&mut app, KeyCode::Esc);
    let kept = app
        .status
        .strip_prefix("cancelled: nothing written; your text is kept in ");
    let kept = kept.unwrap_or_else(|| panic!("{}", app.status));
    assert!(std::fs::read_to_string(kept).unwrap().contains("a press"));
    std::fs::remove_file(kept).unwrap();
    assert_eq!(read(&d, SW), now);
}

/// The text `text` saved in an editor that then fails.
fn fails(app: &mut App, text: &str) -> std::path::PathBuf {
    let app::Action::LikeText(e) = app.handle_key(super::key(KeyCode::Char('e'))) else {
        panic!("{}", app.status);
    };
    let t = crate::tui::typed_in_editor(&e.name, &e.kept, &e.start, |p| {
        std::fs::write(p, text)?;
        anyhow::bail!("it ended with 1")
    });
    let t = t.unwrap();
    let path = t.path.clone();
    app.status = app.like_text(&e, t);
    path
}

/// <tyr-item id="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f04" type="unittest">
/// A text saved in an editor that then failed is not lost: its file stays, and is named, when
/// the dialog is left, when the item is made without it, and when the item it is like is gone.
/// One left as it was leaves no file.
/// <tyr-link type="verifies" target="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f00"></tyr-link>
/// </tyr-item>
#[test]
fn a_text_not_written_is_kept() {
    let (d, mut app) = example();
    let ask = |app: &mut App| {
        like(app, "SW-BRK-1");
        press(app, KeyCode::Enter);
        press(app, KeyCode::Enter);
    };
    let kept = |app: &App, path: &Path| {
        let said = format!("your text is kept in {}", path.display());
        assert!(app.status.contains(&said), "{}", app.status);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "Mine.");
        std::fs::remove_file(path).unwrap();
    };
    ask(&mut app);
    let path = fails(&mut app, "Mine.");
    press(&mut app, KeyCode::Esc);
    kept(&app, &path);

    ask(&mut app);
    let path = fails(&mut app, "Mine.");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("is new"), "{}", app.status);
    kept(&app, &path);

    ask(&mut app);
    let start = tyr_core::api::create::like::look::look(&app_ws(&d), "SW-BRK-1").unwrap();
    let path = fails(&mut app, &start.text);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert!(!path.exists());

    ask(&mut app);
    write(&mut app, |_| "Mine.".into());
    let Mode::Wizard(w) = &app.mode else { panic!() };
    let path = app.like_edit(w).unwrap().kept.unwrap();
    let id = app.ws.item(app.focus.unwrap().item).id.clone();
    edit_later(&d, SW, &id, "8b8e724f-0000-4000-8000-000000000000");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.contains("is gone: nothing written"));
    kept(&app, &path);
}

fn app_ws(d: &Example) -> Workspace {
    Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap()
}

/// <tyr-item id="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f03" type="unittest">
/// In a source file the place is asked for first, as by `n`, and a test's links to what it
/// verifies are taken, unreviewed. What the type requires and the item does not take is asked
/// for: a required link that it has none of. An item gone meanwhile makes nothing.
/// <tyr-link type="verifies" target="5b1e7c42-9d3a-4f60-8a17-c2e94d0b6f00"></tyr-link>
/// </tyr-item>
#[test]
fn like_a_test_and_like_one_without_a_parent() {
    let (d, mut app) = example();
    let test = "tests/test_latency.cpp";
    let old = read(&d, test);
    let i = (app.ws.project().items.iter())
        .position(|i| i.file == test)
        .unwrap();
    app.focus_key_for_test(&app.ws.item(i).id.clone());
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('N'));
    assert!(picker(&app).title.contains("place in test_latency.cpp"));
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "Measures it again.");
    press(&mut app, KeyCode::Enter);
    let (lines, _) = look(&app);
    let taken = lines.iter().find(|l| l.starts_with("as ")).unwrap();
    assert!(taken.contains("verifies → SW-BRK-1 (to review)"), "{taken}");
    press(&mut app, KeyCode::Enter);
    let new = read(&d, test);
    let of = |t: &str, what: &str| t.matches(what).count();
    assert_eq!(
        of(&new, "type=\"verifies\""),
        2 * of(&old, "type=\"verifies\"")
    );
    assert_eq!(of(&new, "reviewed="), of(&old, "reviewed="));

    // One that lacks its required link: asked for.
    let sw = read(&d, SW);
    let at = sw.find("<tyr-link type=\"refines\"").unwrap();
    let end = at + sw[at..].find("/>").unwrap() + 2;
    edit_later(&d, SW, &sw[at..end], "");
    app.reload().unwrap();
    like(&mut app, "SW-BRK-1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        picker(&app).title.contains("refines link"),
        "{}",
        picker(&app).title
    );
    answer(&mut app, "SYS-BRK-2");
    let (lines, _) = look(&app);
    assert!(lines[2].starts_with("refines → SYS-BRK-2"), "{lines:?}");
    // The item goes away.
    let text = read(&d, SW);
    let id = app.ws.item(app.focus.unwrap().item).id.clone();
    edit_later(&d, SW, &id, "8b8e724f-0000-4000-8000-000000000000");
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d, SW).len(), text.len());
    assert!(!matches!(app.mode, Mode::Wizard(_)));
    let said = "error: SW-BRK-1 is gone: nothing written";
    assert!(app.status.starts_with(said), "{}", app.status);
}
