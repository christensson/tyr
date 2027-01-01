//! Tests of Check, its coverage and Impact on a terminal under 90 columns, where their lists stand
//! above the item.

use super::*;
use crate::tui::app::Perspective;

/// <tyr-item id="8fe21663-3796-4b99-9255-b948c8dc9f2d" type="unittest">
/// Under 90 columns the lists of Check, its coverage and Impact stand above the item, as wide as
/// the terminal, at 89 and 70 columns; the links, the item and its text stay below
/// them. A click on a row selects it, `t` hides the list and shows it again, and the keys end in
/// `? help`. At 90 columns, and in a terminal too low for both, the list stands beside the item,
/// whose links keep their rows.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// </tyr-item>
#[test]
fn lists_stand_above_the_item() {
    let Some((_d, mut app)) = with_history() else {
        return;
    };
    for (perspective, heading) in [
        (Perspective::Check, " Check: what"),
        (Perspective::Check, " Coverage: what"),
        (Perspective::Impact, " Impact: changes"),
    ] {
        match perspective {
            Perspective::Impact => press(&mut app, KeyCode::Char('6')),
            _ if heading.contains("Coverage") => view(&mut app, 'c'),
            _ => press(&mut app, KeyCode::Char('4')),
        }
        assert_eq!(app.perspective, perspective);
        app.status.clear();
        for (w, h) in [(89, 30), (70, 24), (70, 20)] {
            let s = screen(&app, w, h);
            let top = s.lines().nth(1).unwrap();
            assert!(top.contains(heading), "{w}: {s}");
            assert_eq!(top.matches('╭').count(), 1, "as wide as it can be: {s}");
            for pane in ["← Upstream", "╭ Item ", "Downstream", "brake.md"] {
                assert!(s.contains(pane), "{pane} at {w}x{h}: {s}");
            }
            assert!(s.contains("› "), "a link's row at {w}x{h}: {s}");
            assert!(s.trim_end().ends_with("? help"), "{w}: {s}");
        }
        for (w, h) in [(90, 30), (70, 19), (70, 14)] {
            let s = screen(&app, w, h);
            let top = s.lines().nth(1).unwrap();
            assert!(top.matches('╭').count() > 1, "{w}x{h}: {s}");
            assert!(s.contains("› "), "a link's row at {w}x{h}: {s}");
        }
        press(&mut app, KeyCode::Char('t'));
        assert!(!screen(&app, 70, 30).contains(heading));
        press(&mut app, KeyCode::Char('t'));
        assert!(screen(&app, 70, 30).contains(heading));
    }
    // In Impact: the row clicked, at its right end, is the item the panes below show.
    let s = screen(&app, 70, 30);
    let y = (s.lines())
        .position(|l| l.contains("SW-BRK-1 ") && l.contains("via"))
        .unwrap();
    assert_ne!(focused_key(&app), "SW-BRK-1");
    app.handle_mouse(ratatui::crossterm::event::MouseEvent {
        kind: ratatui::crossterm::event::MouseEventKind::Down(
            ratatui::crossterm::event::MouseButton::Left,
        ),
        column: 60,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(focused_key(&app), "SW-BRK-1");
    assert!(screen(&app, 70, 30).contains("brake-sw.md"));
}

/// <tyr-item id="7b8e0b47-e0d7-4646-9f9a-3bcd10911eeb" type="unittest">
/// An Impact row too narrow for both what changed in an item and the word of its mark shows the
/// mark's sign and keeps what changed; one wide enough shows both.
/// <tyr-link type="verifies" target="2679cf3d-2f60-48ac-a023-964983bb1a24"></tyr-link>
/// </tyr-item>
#[test]
fn a_sign_before_what_changed_goes() {
    let Some((d, mut app)) = with_history() else {
        return;
    };
    let file = d.path().join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let now = text.replacen(r#"asil="D""#, r#"asil="C""#, 1).replacen(
        "shall command",
        "shall then command",
        1,
    );
    std::fs::write(&file, now).unwrap();
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('6'));
    let row = |w: u16| {
        let s = screen(&app, w, 40);
        let pane = s.lines().filter_map(|l| l.split('│').nth(1));
        let row = (pane.map(str::trim_end).map(str::to_string))
            .find(|l| l.contains("SW-BRK-1 ") && !l.contains("via"));
        row.unwrap_or_else(|| panic!("{s}"))
    };
    for w in [160, 89, 70] {
        assert!(row(w).ends_with("(fields, text) (suspect)"), "{}", row(w));
    }
    assert!(row(120).ends_with("(fields, text) !"), "{}", row(120));
}
