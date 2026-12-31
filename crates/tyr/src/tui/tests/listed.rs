//! Tests of another project's items in the terminal UI: read by their own project's model.

use super::*;

#[path = "../../../../tyr-core/tests/common/contradicting.rs"]
mod contradicting;
use contradicting::{BAY, PRD, contradicting};

fn open(dir: &Path, item: &str) -> App {
    let ws = Workspace::open(dir, tyr_core::api::Access::ReadWrite).unwrap();
    App::new(ws, Some(item)).unwrap()
}

/// <tyr-item id="6b13b8a2-fee9-4115-8d02-355b1cb3aae0" type="unittest">
/// The Document perspective heads a listed item of another project by its own project's key,
/// and names its fields and values as that project does, with its Markdown fields rendered and
/// its text fields as written; an own item of the same type name beside it reads by the opened
/// project's model. In both directions, and in a document of the other project, whose layout
/// places them.
/// <tyr-link type="verifies" target="bddbb086-978a-4e8f-9e4b-274d2abc0ee1"></tyr-link>
/// </tyr-item>
#[test]
fn document_reads_listed_items_by_their_own_model() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    for dir in ["vehicle", "platform"] {
        let mut app = open(
            &d.path().join(dir),
            if dir == "vehicle" { BAY } else { PRD },
        );
        app.set_perspective(app::Perspective::Document);
        assert!(app.open_doc(0, "list.md"), "{}", app.status);
        let s = screen(&app, 200, 60);
        let line = |has: &[&str]| {
            assert!(
                s.lines().any(|l| has.iter().all(|h| l.contains(h))),
                "{dir}: {has:?}\n{s}"
            );
        };
        line(&["PRD-4", "╎ Interval", "Under review"]);
        line(&["RIG-7", "╎ Rig", "Being built"]);
        line(&["bay nine", "╎ Bay", "Waiting for customer"]);
        line(&["NOTE-1", "╎ Note", "Just in"]);
        assert!(
            !s.contains("bench two ╎") && !s.contains("0000-4000 ╎"),
            "{s}"
        );
    }

    let mut app = open(&d.path().join("vehicle"), BAY);
    app.set_perspective(app::Perspective::Document);
    assert!(app.open_doc(0, "full.md"), "{}", app.status);
    let s = screen(&app, 200, 80);
    for want in [
        "╎ Safety grade ASIL B",
        "Some bold text",
        "Plain **stars** kept",
        "╎ Paint grade Bee",
        "Switched on",
        "Own bold notes",
    ] {
        assert!(s.contains(want), "{want}\n{s}");
    }

    // The other project's document, opened from here: its layout, each item's own values.
    assert!(app.open_doc(1, "full.md"), "{}", app.status);
    let s = screen(&app, 200, 80);
    let line = |has: &[&str]| {
        assert!(
            s.lines().any(|l| has.iter().all(|h| l.contains(h))),
            "{has:?}\n{s}"
        );
    };
    line(&["╎ Interval", "ASIL B"]);
    line(&["╎ Key PRD-4"]);
    line(&["╎ Bay", "Bee"]);
    line(&["╎ Key bay nine"]);
}

/// <tyr-item id="372ecd16-8cf5-4cfd-bcd3-1d04e1c3ebb1" type="unittest">
/// The actions of an item of another project name the fields its own project gives it, also
/// where the opened project has a type of that name with other fields, and say why none can
/// be set; an own item's name the opened project's.
/// <tyr-link type="verifies" target="bddbb086-978a-4e8f-9e4b-274d2abc0ee1"></tyr-link>
/// </tyr-item>
#[test]
fn actions_name_the_fields_of_the_items_project() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    let menu = |project: usize, id: &str| {
        let mut app = open(&d.path().join("vehicle"), BAY);
        let items = &app
            .ws
            .snapshot()
            .world()
            .member(project)
            .unwrap()
            .project
            .items;
        let item = items.iter().position(|i| i.id == id).unwrap();
        app.focus = Some(tyr_core::graph::ItemRef { project, item });
        app.set_perspective(app::Perspective::Document);
        app.handle_key(key(KeyCode::Char(' ')));
        screen(&app, 200, 60)
    };
    let own = menu(0, BAY);
    assert!(
        own.contains("set a field (site, status, grade, …)"),
        "{own}"
    );
    let other = menu(1, PRD);
    assert!(
        other.contains("set a field (key, site, status, …)"),
        "{other}"
    );
    let rig = menu(1, contradicting::RIG);
    assert!(rig.contains("set a field (code, status)"), "{rig}");
}
