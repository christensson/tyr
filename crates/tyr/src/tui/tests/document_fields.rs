//! Tests of a document whose own fields changed, in Impact and Log.

use super::*;
use app::Perspective;

/// `a.md`, a draft committed, now approved; `gone.md`, a draft deleted in the second commit;
/// and an item in `a.md`. `None` without git.
fn approved() -> Option<(tempfile::TempDir, App)> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let model = concat!(
        "vcs: git\n",
        "documents:\n  fields:\n",
        "    - {name: state, type: string}\n    - {name: domain, type: string}\n",
        "items:\n  - name: req\n    fields:\n      - {name: seq, type: string}\n",
        "      - {name: key, derive: '{doc.domain}-{seq}', unique: true}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let doc = |state: &str| {
        format!(
            "# Brakes\n\n```xml tyr\n<tyr-doc state=\"{state}\" domain=\"BRK\"/>\n```\n\n```xml tyr\n<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" seq=\"1\">\n```\n\n## One\n\n```xml tyr\n</tyr-item>\n```\n"
        )
    };
    std::fs::write(p.join("a.md"), doc("draft")).unwrap();
    let gone = "# Old\n\n```xml tyr\n<tyr-doc state=\"draft\"/>\n```\n";
    std::fs::write(p.join("gone.md"), gone).unwrap();
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    std::fs::remove_file(p.join("gone.md")).unwrap();
    assert!(git(p, &["commit", "-qam", "Second"]));
    std::fs::write(
        p.join("a.md"),
        doc("approved").replace("\"BRK\"", "\"BRAKE\""),
    )
    .unwrap();
    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, None).unwrap();
    Some((d, app))
}

/// <tyr-item id="37ae0b72-9c1d-4f5e-b6a8-7de42c90fb55" type="unittest">
/// Impact lists a document whose field changed with its old and new value, cut where the
/// list is narrow, and the item pane shows the document, not the focused item. `Enter` opens
/// it in Document; `d` opens the project's Log on the diff of the document alone.
/// <tyr-link type="verifies" target="b7dd6690-6cb0-4d85-a9fc-a7c239a776a4"></tyr-link>
/// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_document_in_impact() {
    let Some((_d, mut app)) = approved() else {
        return;
    };
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.perspective, Perspective::Impact);
    for (w, words) in [
        (160, "domain: BRK → BRAKE"),
        (100, "domain: B"),
        (70, "a.md"),
    ] {
        let s = screen(&app, w, 30);
        assert!(s.contains(words), "{w}: {s}");
    }
    assert_eq!(app.tree_doc(), Some((0, "a.md".to_string())));
    let s = screen(&app, 160, 30);
    assert!(s.contains("tyr-doc"), "{s}");
    assert!(footer(&app, 200, 30).contains("read it"), "{s}");
    // The keys act on the document, not on the item in focus.
    assert!(app.focus.is_some());
    let row = app::NonItem::Document(0, "a.md".into());
    assert_eq!(app.new_item_at(), Some(row));
    match app.handle_key(key(KeyCode::Char('e'))) {
        Action::Edit(path, 1, _) => assert!(path.ends_with("a.md"), "{path:?}"),
        a => panic!("{a:?}"),
    }
    press(&mut app, KeyCode::Char('a'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(
        app.status.contains("a document is selected"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Log, "{}", app.status);
    assert_eq!(hist(&app).diff.item.as_deref(), Some("./a.md"));
    let s = screen(&app, 160, 30);
    assert!(s.contains("~ state: draft → approved"), "{s}");
    let line = "  changes key of 1 item ";
    assert!(s.contains(line), "{s}");
    press(&mut app, KeyCode::Char('6'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Document);
    assert!(screen(&app, 160, 30).contains("Brakes"));
}

/// <tyr-item id="48bf1c83-ad2e-4a6f-87b9-8ef53da10c66" type="unittest">
/// In the Log, `Enter` on a document in a commit's list opens it in Document, `d` narrows
/// the diff to it, and a document that is gone is said to be, without leaving the Log.
/// <tyr-link type="verifies" target="b7dd6690-6cb0-4d85-a9fc-a7c239a776a4"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_document_in_the_log() {
    let Some((d, mut app)) = approved() else {
        return;
    };
    press(&mut app, KeyCode::Char('7'));
    if hist(&app).log.subject != super::log::Subject::Project {
        view(&mut app, 'a');
    }
    assert_eq!(log_rows(&app), ["uncommitted 1", "Second 1", "First 3"]);
    press(&mut app, KeyCode::Tab);
    let s = screen(&app, 160, 30);
    let row = "modified   a.md  tyr-doc  Brakes  domain: BRK → BRAKE, state: draft → approved";
    assert!(s.contains(row), "{s}");
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.perspective, Perspective::Log);
    assert_eq!(hist(&app).diff.item.as_deref(), Some("./a.md"));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Document, "{}", app.status);

    press(&mut app, KeyCode::Char('7'));
    view(&mut app, 'a');
    press(&mut app, KeyCode::Down);
    assert_eq!(hist(&app).diff.item, None, "the whole commit");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Log, "{}", app.status);
    let gone = "gone.md is not in the project any more";
    assert!(app.status.contains(gone), "{}", app.status);

    // Gone in Impact: no key acts on the item in focus instead.
    assert!(git(d.path(), &["reset", "-q", "--hard"]));
    std::fs::remove_file(d.path().join("a.md")).unwrap();
    let other =
        "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\">\nB.\n</tyr-item>\n";
    std::fs::write(d.path().join("b.md"), other).unwrap();
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('6'));
    while app.tree_doc().is_none() {
        press(&mut app, KeyCode::Down);
    }
    assert!(app.focus.is_some());
    for c in ['e', ' ', 'n', 'a', 'p'] {
        app.status.clear();
        assert_eq!(app.handle_key(key(KeyCode::Char(c))), Action::None, "{c}");
        assert!(matches!(app.mode, Mode::Browse), "{c}");
        let said = ["a document that is gone is selected", "nothing to pin"];
        assert!(
            said.iter().any(|s| app.status.contains(s)),
            "{c}: {}",
            app.status
        );
    }
}
