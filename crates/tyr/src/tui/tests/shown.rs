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
    let (_d, mut app) = example();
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
}
