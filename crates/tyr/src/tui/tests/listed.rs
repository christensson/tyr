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

/// <tyr-item id="585229bf-c990-4b4c-a143-b150f9e3f591" type="unittest">
/// The Document perspective heads a table's columns by the names of the projects it asks, in
/// both directions; with a column none of them has it says that the table has no valid columns.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_is_headed_by_the_projects_it_asks() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    let shown = |dir: &str, item: &str, k: usize| {
        let mut app = open(&d.path().join(dir), item);
        app.set_perspective(app::Perspective::Document);
        assert!(app.open_doc(k, "table.md"), "{}", app.status);
        screen(&app, 200, 60)
    };
    let (theirs, ours) = ("Safety grade / Paint grade", "Paint grade / Safety grade");
    // The other project's document, opened from here, too.
    for (dir, item, k, grade) in [
        ("vehicle", BAY, 0, theirs),
        ("platform", PRD, 0, ours),
        ("vehicle", BAY, 1, ours),
    ] {
        let s = shown(dir, item, k);
        let head = s.lines().find(|l| l.contains("╎ Key"));
        let head = head.unwrap_or_else(|| panic!("{dir}\n{s}"));
        assert!(head.contains(grade) && head.contains("Code"), "{head}");
    }
    let table = d.path().join("vehicle/table.md");
    let text = std::fs::read_to_string(&table).unwrap();
    std::fs::write(&table, text.replace("site, code", "site, cod")).unwrap();
    let s = shown("vehicle", BAY, 0);
    assert!(s.contains("a table without valid columns"), "{s}");
}

/// <tyr-item id="0ea8f515-2c34-4413-bb5e-f138d6ce0f3d" type="unittest">
/// Whether a changed long field of another project's item is shown rendered is said by that
/// project's model, also where the opened project has a type and a field of the same names of
/// another kind; an own item's by the opened project's.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn a_compared_field_is_markdown_by_its_own_model() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    if !git(d.path(), &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    for dir in ["vehicle", "platform"] {
        let p = d.path().join(dir);
        let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
        std::fs::write(p.join("tyr-model.yaml"), model + "vcs: git\n").unwrap();
    }
    assert!(git(d.path(), &["init", "-q"]));
    assert!(git(d.path(), &["add", "-A"]));
    assert!(git(d.path(), &["commit", "-qm", "First"]));
    // Each long enough to be compared as a text.
    let more = "and more of it, so that the value is a long one";
    for dir in ["vehicle", "platform"] {
        let f = d.path().join(dir).join("own.md");
        let text = std::fs::read_to_string(&f).unwrap();
        let text = text.replace("bold** ", &format!("bold** {more} "));
        std::fs::write(&f, text.replace("stars** ", &format!("stars** {more} "))).unwrap();
    }
    let ws = Workspace::open(&d.path().join("vehicle"), tyr_core::api::Access::ReadOnly).unwrap();
    let kinds = |item: &str| -> Vec<(String, bool)> {
        let args = tyr_core::api::diff::DiffArgs {
            item: Some(item.to_string()),
            ..Default::default()
        };
        let r = tyr_core::api::diff::diff(&ws, &args).unwrap();
        (r.items[0].fields.iter())
            .filter(|f| f.text(&Default::default()).is_some())
            .map(|f| (f.name.clone(), f.markdown))
            .collect()
    };
    let is = |n: &str, markdown| (n.to_string(), markdown);
    assert_eq!(
        kinds(&format!("t/platform:{PRD}")),
        [is("notes", false), is("test_field", true)]
    );
    assert_eq!(kinds(BAY), [is("notes", true)]);
}
