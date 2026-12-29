//! The top line at every width: tabs, counts and what a click on a tab takes.

use super::*;
use crate::tui::app::Perspective;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

const MODEL: &str = concat!(
    "id: lamps/street-lights\nbroken_links: warn\n",
    "files:\n  - {name: markdown, tags: hidden}\n",
    "items:\n",
    "  - name: req\n",
    "    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: load, type: int, required: true}\n",
    "  - name: test\n",
    "links:\n",
    "  - {name: verifies, from: test, to: req, direction: up, require_incoming: true}\n",
);

/// <tyr-item id="9091930e-48b3-4ecd-8f7e-c319f86878b1" type="unittest">
/// A project with 12 errors, 34 gaps and 23 warnings, in every terminal from 1 to 220 columns,
/// in Browse, Check and Model: the top line shows each number whole and with its word, or ends in
/// `…`, the errors staying longest; the Check tab keeps the number of them all; and a click on
/// any part of a tab shown opens that one. At 60 columns the project's name gives way for the
/// errors, and at 160 all of it is there.
/// <tyr-link type="verifies" target="4f43a673-49b9-42bd-ae9c-c48a445f5465"></tyr-link>
/// </tyr-item>
#[test]
fn top_line_is_whole_at_every_width() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
    let lamps: String = (0..34)
        .map(|n| {
            let broken = ["", " See [it](none.md)."][usize::from(n < 23)];
            let load = ["", "<tyr-field name=\"load\">3</tyr-field>\n"][usize::from(n >= 12)];
            format!(
                "<tyr-item id=\"{n:08}-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n\n\
                 It shines.{broken}\n\n<tyr-field name=\"key\">L-{n}</tyr-field>\n{load}</tyr-item>\n\n"
            )
        })
        .collect();
    std::fs::write(d.path().join("lamps.md"), lamps).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    let counts = ["12 errors", "34 gaps", "23 warnings"];
    let digits = |s: &str| s.chars().any(|c| c.is_ascii_digit());
    for tab in ['1', '4', '8'] {
        app.handle_key(key(KeyCode::Char(tab)));
        for w in 1..=220 {
            let s = screen(&app, w, 12);
            let line = s.lines().next().unwrap();
            if w < 8 {
                continue;
            }
            let (tabs, rest) = line.split_once(" │ ").unwrap_or((line, "…"));
            assert!(tabs.contains("(69)") || tabs.ends_with('…'), "{w}: {line}");
            assert!(w < 60 || tabs.contains("(69)"), "{w}: {line}");
            let said: Vec<&str> = rest.split("  ").map(str::trim).collect();
            let shown = counts.iter().filter(|c| said.contains(c)).count();
            assert_eq!(said.iter().filter(|p| counts.contains(p)).count(), shown);
            assert!(
                counts[..shown].iter().all(|c| said.contains(c)),
                "{w}: {line}"
            );
            // No other number, but the items' and what is in the path after it.
            let items = said.iter().position(|p| *p == "34 items");
            let before = &said[..items.unwrap_or(said.len())];
            assert_eq!(before.iter().filter(|p| digits(p)).count(), shown, "{line}");
            // The items' number needs no `…` where all the rest just fits.
            let full = shown == 3 && line.chars().count() >= usize::from(w) - 2;
            assert!(
                rest.ends_with('…') || items.is_some() || full,
                "{w}: {line}"
            );
            assert!(shown == 3 || items.is_none(), "{w}: {line}");
            for (at, p) in app.hits.borrow().tabs.clone() {
                let drawn: String = line
                    .chars()
                    .skip(at.x.into())
                    .take(at.width.into())
                    .collect();
                let number = match p {
                    Perspective::Browse => "1",
                    Perspective::Document => "2",
                    Perspective::Search => "3",
                    Perspective::Check => "4",
                    _ => "8",
                };
                assert!(
                    drawn.trim().starts_with(number),
                    "{w}: {drawn:?} for {number}"
                );
            }
        }
    }
    // The current tab loses its name before a tab is left out.
    app.handle_key(key(KeyCode::Char('8')));
    let s = screen(&app, 32, 12);
    assert!(s.starts_with(" tyr   1  2  3  4 (69)  8"), "{s}");
    let hits = |app: &App| app.hits.borrow().tabs.clone();
    for w in [30, 60, 97, 160] {
        app.handle_key(key(KeyCode::Char('1')));
        screen(&app, w, 12);
        for n in 0..hits(&app).len() {
            screen(&app, w, 12);
            let (at, p) = hits(&app)[n];
            app.handle_mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: at.x + at.width - 1,
                row: at.y,
                modifiers: KeyModifiers::NONE,
            });
            assert_eq!(app.perspective, p, "{w}");
        }
    }
    app.handle_key(key(KeyCode::Char('1')));
    let line = |w| screen(&app, w, 12).lines().next().unwrap().to_string();
    assert!(line(160).contains("lamps/street-lights  12 errors  34 gaps  23 warnings  34 items"));
    assert!(
        line(60).ends_with("lamps/str…  12 errors  …"),
        "{}",
        line(60)
    );
}
