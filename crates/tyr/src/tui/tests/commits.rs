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
/// other alone.
/// <tyr-link type="verifies" target="9e13d790-2e51-4f75-8e2c-0f75b366b139"></tyr-link>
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
