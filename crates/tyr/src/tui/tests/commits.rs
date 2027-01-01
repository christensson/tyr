//! Whose commits the terminal UI offers and shows.

use super::*;

/// The example and the project it uses in one repository, with a commit of each alone and one of
/// both.
fn two_projects() -> Option<(Example, App)> {
    let (d, _) = example();
    let top = d.path().parent().unwrap().to_path_buf();
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let (own, other) = (
        d.path().join("requirements/system/brake.md"),
        top.join("brake-customer-reqs/requirements/customer.md"),
    );
    let edit = |file: &Path, more: &str| {
        let text = std::fs::read_to_string(file).unwrap();
        // In the text of the first item.
        let at = text.find(" shall ").unwrap();
        std::fs::write(file, format!("{} {more}{}", &text[..at], &text[at..])).unwrap();
    };
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text + "vcs: git\n").unwrap();
    assert!(git(&top, &["init", "-q"]));
    let commit = |subject: &str| {
        assert!(git(&top, &["add", "-A"]));
        assert!(git(&top, &["commit", "-qm", subject]));
    };
    commit("First");
    edit(&own, "always");
    commit("Our text");
    edit(&other, "always");
    commit("Their text");
    edit(&own, "ever");
    edit(&other, "ever");
    commit("Both texts");
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, Some("SYS-BRK-1")).unwrap();
    Some((d, app))
}

fn offered(app: &mut App) -> (Vec<String>, Option<String>) {
    press(app, KeyCode::Char('6'));
    press(app, KeyCode::Char('b'));
    let Mode::BasePicker(p) = &app.mode else {
        panic!("no list: {}", app.status)
    };
    let labels = p.options.iter().map(|o| o.label.clone()).collect();
    (labels, p.typed.below.clone())
}

/// <tyr-item id="6c1ed3e4-2179-4b8c-b427-393ce8aa61cf" type="unittest">
/// The versions Impact offers are the commits that changed this project, one that changed
/// another project too among them with this one's items counted, and not one that changed the
/// other alone. The Log lists that one with the name of its project, in its row at 160 and 100
/// columns and before its author at 80 too, and names no other commit's.
/// <tyr-link type="verifies" target="9e13d790-2e51-4f75-8e2c-0f75b366b139"></tyr-link>
/// <tyr-link type="verifies" target="8c828fcf-2e3f-45c9-a006-1f2bf8e7cc82"></tyr-link>
/// </tyr-item>
#[test]
fn commits_of_another_project() {
    let Some((_d, mut app)) = two_projects() else {
        return;
    };
    let (labels, below) = offered(&mut app);
    let commits: Vec<&String> = labels.iter().filter(|l| l.contains("  tyr  ")).collect();
    assert_eq!(commits.len(), 3, "{labels:?}");
    assert!(commits[0].contains("Both texts  tyr  1 item"), "{labels:?}");
    assert!(commits[1].contains("Our text  tyr  1 item"), "{labels:?}");
    assert!(commits[2].contains("First  tyr"), "{labels:?}");
    assert_eq!(below, None);

    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('7'));
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('a'));
    // Some of the name is read, and of the subject where there is room.
    for w in [160, 100] {
        let s = screen(&app, w, 30);
        let named: Vec<&str> = s.lines().filter(|l| l.contains("[")).collect();
        let [row] = named[..] else { panic!("{w}: {s}") };
        assert!(row.contains("[brake-c"), "{w}: {row}");
        assert_eq!(row.contains("] Their"), w == 160, "{w}: {row}");
    }
    assert!(!screen(&app, 160, 30).contains("[tyr/brake-customer-reqs]"));
    // One that fits is not cut.
    let call_it = |app: &mut App, name: &str| {
        for r in &mut app.hist.as_mut().unwrap().log.rows {
            r.whose = r.whose.take().map(|_| name.to_string());
        }
    };
    call_it(&mut app, "tyr/fan");
    for w in [220, 100] {
        let s = screen(&app, w, 30);
        assert!(s.contains("[tyr/fan] ") || s.contains("[fan]"), "{w}: {s}");
    }
    call_it(&mut app, "tyr/brake-customer-reqs");
    // Where it stands depends on whether the commits were made within one second.
    let rows = &app.hist.as_ref().unwrap().log.rows;
    let theirs =
        |r: &crate::tui::log::Row| (r.commit.as_ref()).is_some_and(|c| c.summary == "Their text");
    for _ in 0..rows.iter().position(theirs).unwrap() {
        press(&mut app, KeyCode::Down);
    }
    for w in [160, 100, 80] {
        let s = screen(&app, w, 30);
        assert!(s.contains("  [tyr/brake-customer-reqs]"), "{w}: {s}");
    }
}

/// <tyr-item id="8df685c8-2021-4ce3-84b4-1fbb44daa0eb" type="unittest">
/// Where no commit changed an item, the list of versions says so below what it still offers.
/// <tyr-link type="verifies" target="9e13d790-2e51-4f75-8e2c-0f75b366b139"></tyr-link>
/// </tyr-item>
#[test]
fn a_list_without_commits_says_so() {
    let (d, _) = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        return;
    }
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    assert!(git(p, &["init", "-q"]));
    std::fs::write(p.join("notes.txt"), "Text.\n").unwrap();
    assert!(git(p, &["add", "notes.txt"]));
    assert!(git(p, &["commit", "-qm", "Notes"]));
    std::fs::write(&model, text + "vcs: git\n").unwrap();
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    let (labels, below) = offered(&mut app);
    assert!(!labels.iter().any(|l| l.contains("Notes")), "{labels:?}");
    assert_eq!(below.as_deref(), Some("no commit changed an item here"));
    assert!(screen(&app, 80, 30).contains("no commit changed an item here"));
}

/// <tyr-item id="aac3e7d9-5db3-4504-8903-99237dd17817" type="unittest">
/// The Log's diff of a commit that split an item says below the new one where its text stood.
/// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
/// </tyr-item>
#[test]
fn a_diff_says_where_the_text_stood() {
    let Some((d, _)) = two_projects() else {
        return;
    };
    let file = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let said = "The horn shall sound while the pedal of the horn is pressed.";
    let item = |id: &str, text: &str| {
        format!("\n<tyr-item id=\"{id}\" type=\"sys_req\">\n{text}\n</tyr-item>\n")
    };
    let (old, new) = (
        "0b0e51a1-7d1c-4a51-9f0e-6a7c0f3b1d01",
        "1c0e51a1-7d1c-4a51-9f0e-6a7c0f3b1d02",
    );
    let commit = |more: &str| {
        std::fs::write(&file, format!("{text}{more}")).unwrap();
        assert!(git(d.path(), &["commit", "-qam", "horn"]));
    };
    commit(&item(old, &format!("A horn. {said}")));
    commit(&(item(old, "A horn.") + &item(new, said)));
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some(new)).unwrap();
    press(&mut app, KeyCode::Char('7'));
    for w in [160, 100, 80] {
        let s = screen(&app, w, 40);
        assert!(s.contains("its text stood in 0b0e51a1"), "{w}: {s}");
    }
}

/// <tyr-item id="2375e8cd-3da0-455f-aaf8-f4dff2b78c1b" type="unittest">
/// Impact says at 160 and 100 columns which files with items or events changed outside of
/// items, also where no item did, and nothing of code without, and that the model changed; and the Log at its end how many
/// commits it does not list.
/// <tyr-link type="verifies" target="32c00fbc-42f3-4428-bfe2-64d07663626a"></tyr-link>
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
/// </tyr-item>
#[test]
fn what_no_item_holds_is_told() {
    let Some((d, _)) = two_projects() else {
        return;
    };
    let p = d.path();
    std::fs::write(p.join("speedwatch.c"), "int limit = 250;\n").unwrap();
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-qm", "Code"]));
    std::fs::write(p.join("speedwatch.c"), "int limit = 900;\n").unwrap();
    let event = "<tyr-event target=\"T-1\" status=\"passed\"/>\n";
    std::fs::write(p.join("run.log"), event).unwrap();
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    let line = "Outside of items, 1 file with items or events changed: run.log";
    press(&mut app, KeyCode::Char('6'));
    for w in [160, 100] {
        let s = screen(&app, w, 30);
        assert!(s.contains("No item changed since"), "{s}");
        assert!(
            s.contains("Outside of items, 1") && s.contains("run.log"),
            "{w}: {s}"
        );
    }
    assert_eq!(app.impact.as_ref().unwrap().notes[0], line);
    // A changed rule is said before it, and no longer once it is as it was.
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    std::fs::write(
        p.join("tyr-model.yaml"),
        format!("{model}description: Ours.\n"),
    )
    .unwrap();
    press(&mut app, KeyCode::Char('r'));
    let said = "The model changed: `tyr diff` shows how";
    assert_eq!(app.impact.as_ref().unwrap().notes[..2], [said, line]);
    assert!(screen(&app, 100, 30).contains("The model changed"));
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.impact.as_ref().unwrap().notes[0], line);
    press(&mut app, KeyCode::Char('7'));
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('a'));
    let s = screen(&app, 160, 30);
    assert!(s.contains("1 of the commits looked at changed"), "{s}");
    assert!(s.contains("Our text") && !s.contains("  Code"), "{s}");
}
