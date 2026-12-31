//! Tests of a project whose folder goes while the terminal UI shows it (SW-ARCH-13).

use super::*;

/// The example, in the folder of another project that has an item of the same key.
fn inside_another() -> (Example, App, std::path::PathBuf) {
    let (d, app) = example();
    let above = d.path().parent().unwrap().to_path_buf();
    std::fs::copy(
        d.path().join("tyr-model.yaml"),
        above.join("tyr-model.yaml"),
    )
    .unwrap();
    let text = std::fs::read_to_string(d.path().join("requirements/system/brake.md")).unwrap();
    std::fs::write(above.join("above.md"), text).unwrap();
    (d, app, above)
}

/// <tyr-item id="058e45c5-e29f-4e59-9130-2b1167c4e530" type="unittest">
/// When the project's folder goes, the terminal UI shows the project as it was, and the status
/// line says that the folder is gone, on 160 columns and on 70, at each look until it is back. A
/// title being typed stays, and is refused when it is written; `e` opens no file. The project above
/// is neither shown nor written. Once the folder is back, unchanged, the status line says so,
/// and the same title is written.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[test]
fn a_folder_that_goes_is_not_the_project_above() {
    let (d, mut app, above) = inside_another();
    let root = d.path().to_path_buf();
    let away = above.parent().unwrap().join(format!(
        "{}-away",
        above.file_name().unwrap().to_string_lossy()
    ));
    let was = std::fs::read(above.join("above.md")).unwrap();
    let items = app.ws.project().items.len();
    app.focus_key_for_test("SYS-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('T'));
    typed(&mut app, " now");
    let (_, title, _) = question(&app);
    std::fs::rename(&root, &away).unwrap();
    // Not looked at while a dialog is open.
    app.files_changed();
    assert_eq!(question(&app).1, title);
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).1, title);
    let gone = format!("the folder {} is gone", root.display());
    assert!(
        screen(&app, 160, 40).contains("is gone"),
        "{:?}",
        app.status
    );
    press(&mut app, KeyCode::Esc);
    for _ in 0..2 {
        app.status.clear();
        assert!(app.files_changed());
        assert!(app.status.starts_with(&gone), "{}", app.status);
        for w in [160, 70] {
            let shown = screen(&app, w, 40);
            assert!(shown.contains("the folder"), "{shown}");
            assert!(shown.contains("SYS-BRK-1"), "{shown}");
        }
    }
    assert_eq!(app.ws.project().items.len(), items);
    assert!(app.ws.still_there().is_err());
    press(&mut app, KeyCode::Char('r'));
    assert!(app.status.starts_with(&gone), "{}", app.status);

    std::fs::rename(&away, &root).unwrap();
    assert!(app.files_changed());
    assert_eq!(app.status, "the project is back");
    app.status.clear();
    app.files_changed();
    assert_eq!(app.status, "");
    app.focus_key_for_test("SYS-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('T'));
    typed(&mut app, " now");
    press(&mut app, KeyCode::Enter);
    let file = root.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains(&title), "{title}: {}", app.status);
    assert_eq!(std::fs::read(above.join("above.md")).unwrap(), was);
}

/// <tyr-item id="c035547a-2b36-4343-ad7b-51e1562136f5" type="unittest">
/// The status line still says that the project is back when the next look finds that the
/// history moved with it, as a `git switch` leaves it.
/// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
/// </tyr-item>
#[test]
fn back_is_still_said_after_the_history() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let model = d.path().join("tyr-model.yaml");
    let away = d.path().join("away");
    std::fs::rename(&model, &away).unwrap();
    assert!(app.files_changed());
    let gone = app.status.clone();
    assert!(gone.starts_with("tyr-model.yaml is gone from "), "{gone}");
    assert!(git(d.path(), &["commit", "-qm", "Third", "--allow-empty"]));
    std::fs::rename(&away, &model).unwrap();
    for _ in 0..3 {
        app.files_changed();
        assert!(
            app.status.starts_with("the project is back"),
            "{}",
            app.status
        );
    }
    assert!(git(d.path(), &["commit", "-qm", "Fourth", "--allow-empty"]));
    app.status.clear();
    assert!(app.files_changed());
    assert_eq!(app.status, "history changed: read again");
}

/// <tyr-item id="ecac94d0-292e-4782-b401-d139268712d7" type="unittest">
/// When the folder is back without some items, the status line says how many and names them, whole on
/// 80 columns, and again when some of them come; not when a file is edited in a folder that stayed.
/// <tyr-link type="verifies" target="69f2ad4c-6d08-4e66-a348-fcf98356d29f"></tyr-link>
/// </tyr-item>
#[test]
fn items_that_are_not_back_are_said() {
    let (d, mut app, above) = inside_another();
    let root = d.path().to_path_buf();
    let away = above.parent().unwrap().join(format!(
        "{}-away",
        above.file_name().unwrap().to_string_lossy()
    ));
    let file = root.join("requirements/system/brake.md");
    let whole = std::fs::read_to_string(&file).unwrap();
    // Its field's tag alone, not the links that name it.
    let less = whole.replacen(">SYS-BRK-1</tyr-field>", ">SYS-BRK-9</tyr-field>", 1);
    assert_ne!(less, whole);
    let lacks = "the project is back with 1 item changed: SYS-BRK-1";

    std::fs::write(&file, &less).unwrap();
    assert!(app.files_changed());
    assert!(!app.status.contains("is back"), "{}", app.status);
    std::fs::write(&file, &whole).unwrap();
    assert!(app.files_changed());

    std::fs::rename(&root, &away).unwrap();
    assert!(app.files_changed());
    std::fs::rename(&away, &root).unwrap();
    std::fs::write(&file, &less).unwrap();
    assert!(app.files_changed());
    assert_eq!(app.status, lacks);
    assert!(screen(&app, 80, 24).contains(lacks));
    app.status.clear();
    app.files_changed();
    assert_eq!(app.status, "");
}
