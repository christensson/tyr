//! A read-only session, and an external the model marks `readonly: true`: no key opens a project's
//! file in an editor or writes it.

use super::chapter::{KETTLE, on, project};
use super::*;
use crate::tui::app::NonItem;
use tyr_core::api::Access;

fn files(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for p in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        match p.is_dir() {
            true => out.extend(files(&p)),
            false => out.push((p.clone(), std::fs::read(&p).unwrap())),
        }
    }
    out.sort();
    out
}

fn read_only(dir: &Path, item: Option<&str>) -> App {
    App::new(Workspace::open(dir, Access::ReadOnly).unwrap(), item).unwrap()
}

/// `e` on what the keys are on, by itself and in its menu, where it is dimmed: why not.
fn no_editor(app: &mut App) -> String {
    app.status.clear();
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), Action::None);
    let why = app.status.clone();
    press(app, KeyCode::Char(' '));
    let e = (menu(app).items.iter()).find(|i| i.key == 'e').unwrap();
    assert_eq!(e.blocked.as_deref(), Some(why.as_str()));
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), Action::None);
    assert_eq!(app.status, why);
    press(app, KeyCode::Esc);
    why
}

/// <tyr-item id="29b3f85e-e8bb-41eb-8714-0aec1bdce03f" type="unittest">
/// In a read-only session every key, in each perspective that needs no version control, on an
/// item, in the tree, in a document and on an external's item, by itself and in the actions menu, with
/// its first answers taken, opens no editor and leaves every file as it is. In a session that
/// writes `e` opens one.
/// <tyr-link type="verifies" target="1d0f7da4-f404-44d2-9a74-94f90d7cd78d"></tyr-link>
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn no_key_writes_in_a_read_only_session() {
    /// Whether `a` opens an editor, whose text or file is then written.
    fn edits(a: &Action) -> bool {
        match a {
            Action::None | Action::Quit | Action::Load => false,
            Action::Copy(_) | Action::Open(_) | Action::Mouse(_) => false,
            Action::Edit(..) | Action::EditField(_) | Action::WriteText(_) => true,
            Action::LikeText(_) | Action::SplitText(_) => true,
        }
    }
    fn press(app: &mut App, c: KeyCode) -> bool {
        let a = app.handle_key(key(c));
        if a == Action::Load {
            app.load();
        }
        edits(&a)
    }
    /// Every key from `start`, where Impact and Log (6 and 7) need version control.
    fn all_keys(start: &str) {
        let (d, _) = example();
        let before = files(d.root.parent().unwrap());
        let of_menu = ['1', '2', '5'].map(|p| (p, true));
        let alone = ['1', '2', '3', '4', '5', '8'].map(|p| (p, false));
        for (perspective, menu) in alone.into_iter().chain(of_menu) {
            let mut app = read_only(d.path(), Some("SW-BRK-1"));
            for c in ('!'..='~').map(KeyCode::Char).chain([KeyCode::Enter]) {
                // Out of what the last key opened, such as Search's line for a query.
                app.mode = Mode::Browse;
                for _ in 0..3 {
                    app.handle_key(key(KeyCode::Esc));
                }
                app.mode = Mode::Browse;
                let external = start == "external";
                app.focus_key_for_test(if external { "CUS-BRK-1" } else { "SW-BRK-1" });
                match start {
                    "document" => app.show_document(0, "requirements/overview.md"),
                    "external" => app.show_document(1, "requirements/customer.md"),
                    _ => {}
                }
                press(&mut app, KeyCode::Char(perspective));
                if start == "tree" {
                    app.pane = Pane::Tree;
                }
                app.status.clear();
                if menu {
                    press(&mut app, KeyCode::Char(' '));
                }
                for k in [c, KeyCode::Enter, KeyCode::Enter] {
                    let edits = press(&mut app, k);
                    let at = format!("{start} {perspective} {menu} {c:?} {k:?}: {}", app.status);
                    assert!(!edits, "{at}");
                    // The keys do arrive where they are read as such.
                    if k == KeyCode::Char('e') {
                        assert!(app.status.starts_with("read-only session"), "{at}");
                    }
                }
            }
        }
        assert!(
            files(d.root.parent().unwrap()) == before,
            "{start}: written"
        );
    }
    std::thread::scope(|s| {
        for start in ["item", "tree", "document", "external"] {
            s.spawn(move || all_keys(start));
        }
    });
    let (_d, mut writes) = example();
    writes.focus_key_for_test("SW-BRK-1");
    assert!(press(&mut writes, KeyCode::Char('e')));
}

/// <tyr-item id="acbbf27a-af87-43d3-a859-498dec94a881" type="unittest">
/// `e` in a read-only session opens no editor on an item, a heading, a document's row or a row of
/// Results, whose log is left alone too: it says that the session is read-only, and the actions
/// menu shows it dimmed with that reason. In a session that writes, `e` opens each.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// <tyr-link type="verifies" target="1d0f7da4-f404-44d2-9a74-94f90d7cd78d"></tyr-link>
/// </tyr-item>
#[test]
fn e_opens_no_editor_in_a_read_only_session() {
    const WHY: &str = "read-only session (started with --readonly)";
    let (d, mut app) = project("\n");
    let mut reads = read_only(d.path(), None);
    for (app, writes) in [(&mut app, true), (&mut reads, false)] {
        app.load();
        app.open_document(KETTLE);
        screen(app, 160, 40);
        on(app, "Lid", 0);
        assert!(matches!(app.selected_row(), Some(NonItem::Heading { .. })));
        if writes {
            assert!(matches!(
                app.handle_key(key(KeyCode::Char('e'))),
                Action::Edit(..)
            ));
        } else {
            assert_eq!(no_editor(app), WHY);
        }
    }

    let (d, mut app) = example();
    let mut reads = read_only(d.path(), Some("SW-BRK-1"));
    assert_eq!(no_editor(&mut reads), WHY);
    let args = tyr_core::api::events::results::ResultsArgs {
        paths: vec!["test-results/*".into()],
        head: None,
    };
    for (app, writes) in [(&mut app, true), (&mut reads, false)] {
        app.show_document(0, "requirements/overview.md");
        press(app, KeyCode::Char('2'));
        screen(app, 160, 40);
        app.pane = Pane::Tree;
        outline_row(app, |r| {
            matches!(r, super::document::OutlineRow::File { .. })
        });
        assert!(matches!(app.selected_row(), Some(NonItem::Document(0, _))));
        if writes {
            assert!(matches!(
                app.handle_key(key(KeyCode::Char('e'))),
                Action::Edit(..)
            ));
        } else {
            assert_eq!(no_editor(app), WHY);
        }

        app.name_results(args.clone());
        app.open_results();
        let mut opened = (0, 0);
        for _ in 0..6 {
            app.status.clear();
            match app.handle_key(key(KeyCode::Char('e'))) {
                Action::Edit(..) => opened.0 += 1,
                _ if app.status == WHY => opened.1 += 1,
                _ => assert!(app.status.contains("names no file"), "{}", app.status),
            }
            app.handle_key(key(KeyCode::Down));
        }
        let (edits, refused) = if writes { (true, false) } else { (false, true) };
        assert_eq!((opened.0 > 1, opened.1 > 1), (edits, refused), "{opened:?}");
    }
}

/// <tyr-item id="bbfd1ca7-2d76-4fd6-8d38-ca8c9159e6ba" type="unittest">
/// In a session that writes, `e` on an item and a document of an external the model marks
/// `readonly: true`, and on a log in its folder shown in Results, opens no editor and says to change it in its own directory, also dimmed in the
/// menu; on this project's own items it opens one, and so it does on an external without the mark.
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn e_opens_no_editor_on_a_marked_external() {
    let (d, mut app) = example();
    app.focus_key_for_test("CUS-BRK-1");
    assert!(matches!(
        app.handle_key(key(KeyCode::Char('e'))),
        Action::Edit(..)
    ));
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let path = "    path: ../brake-customer-reqs\n";
    std::fs::write(
        &model,
        text.replace(path, &format!("{path}    readonly: true\n")),
    )
    .unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("CUS-BRK-1");
    let why = no_editor(&mut app);
    assert!(
        why.contains("read-only from this one: change it in its own directory"),
        "{why}"
    );
    app.show_document(1, "requirements/customer.md");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    app.pane = Pane::Tree;
    outline_row(&mut app, |r| {
        matches!(r, super::document::OutlineRow::Heading { .. })
    });
    assert_eq!(no_editor(&mut app), why);
    // A log of its folder, in Results.
    let log = "test-results/run.log";
    let ext = d.path().parent().unwrap().join("brake-customer-reqs");
    let run = std::fs::read_to_string(d.path().join(log)).unwrap();
    let unknown = "<tyr-event type=\"nonsense\" item=\"SW-BRK-1\"/>\n";
    std::fs::write(ext.join("run.log"), run + unknown).unwrap();
    app.name_results(tyr_core::api::events::results::ResultsArgs {
        paths: vec!["../brake-customer-reqs/run.log".into()],
        head: None,
    });
    app.open_results();
    let mut refused = 0;
    for _ in 0..app.results.shown.rows.len() {
        app.status.clear();
        match app.handle_key(key(KeyCode::Char('e'))) {
            Action::Edit(path, ..) => {
                let real = path.canonicalize().unwrap();
                assert!(!real.starts_with(ext.canonicalize().unwrap()), "{path:?}");
            }
            _ => refused += usize::from(app.status == why),
        }
        app.handle_key(key(KeyCode::Down));
    }
    assert!(refused > 0);
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('1'));
    assert!(matches!(
        app.handle_key(key(KeyCode::Char('e'))),
        Action::Edit(..)
    ));
}
