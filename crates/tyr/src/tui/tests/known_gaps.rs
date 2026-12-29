//! The gaps the project knows (`tyr-known-gaps.yaml`): counted and listed apart in Check, its
//! coverage, the Model perspective and at the item, never as a problem nor as done.

use super::*;
use crate::tui::check::Row;
use ratatui::style::Color;

const MODEL: &str = concat!(
    "files:\n  - {name: markdown, tags: hidden}\n",
    "items:\n",
    "  - name: req\n",
    "    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: limit, type: string, required: true}\n",
    "  - name: test\n",
    "links:\n",
    "  - {name: verifies, from: [test], to: [req], require_incoming: true}\n",
);

const TESTS: &str = "    reason: Tests follow.\n    items:\n";

fn id(n: usize) -> String {
    format!("{n}{n}{n}{n}{n}{n}{n}{n}-51db-4cfa-80bf-0c1ce641942a")
}

fn item(n: usize, ty: &str, inside: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\">\n\n### Lamp {n}\n\nIt lights.\n\n{inside}</tyr-item>\n\n",
        id(n)
    )
}

fn req(n: usize, limit: &str) -> String {
    let field = |k: &str, v: &str| format!("<tyr-field name=\"{k}\">{v}</tyr-field>\n");
    let limit = (!limit.is_empty()).then(|| field("limit", limit));
    item(
        n,
        "req",
        &(field("key", &format!("R-{n}")) + &limit.unwrap_or_default()),
    )
}

fn listed(items: &[usize]) -> String {
    items
        .iter()
        .map(|n| format!("      - {}\n", id(*n)))
        .collect()
}

/// R-1 and R-2 without a test and R-3 without its limit, all three on the list; R-4 whole.
fn list() -> String {
    format!(
        "gaps:\n  - missing: incoming verifies from test\n{TESTS}{}  - missing: field limit\n    \
         reason: New in 1.2.\n    items:\n{}",
        listed(&[1, 2]),
        listed(&[3])
    )
}

struct Lamps(tempfile::TempDir);

impl Lamps {
    fn new() -> Lamps {
        let d = Lamps(tempfile::tempdir().unwrap());
        d.write("tyr-model.yaml", MODEL);
        d.write("lamps.md", &(req(1, "5") + &req(2, "5")));
        let link = |n| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n));
        let rest = [
            req(3, ""),
            req(4, "5"),
            item(5, "test", &(link(3) + &link(4))),
        ];
        d.write("more.md", &rest.concat());
        d.write("tyr-known-gaps.yaml", &list());
        d
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.path().join(file), text).unwrap();
    }

    fn open(&self) -> App {
        let ws = Workspace::open(self.0.path(), tyr_core::api::Access::ReadWrite).unwrap();
        App::new(ws, Some("R-4")).unwrap()
    }
}

/// What `tyr check` counts: errors and warnings, and known gaps.
fn counted(app: &App) -> (usize, usize) {
    let paths = app.scope_paths.clone();
    let args = tyr_core::api::check::CheckArgs {
        paths,
        ..Default::default()
    };
    let r = tyr_core::api::check::run(&mut app.ws.clone(), &args).unwrap();
    (
        r.errors + r.warnings,
        r.known_gaps.iter().map(|g| g.count).sum(),
    )
}

fn shown(app: &App) -> (usize, usize) {
    (app.check.found().total(), app.check.known_gaps())
}

/// The colours of what is drawn, but for blanks.
fn colours(app: &App, w: u16, h: u16) -> Vec<Color> {
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, app)).unwrap();
    let cells = t.backend().buffer().content().iter();
    cells.filter(|c| c.symbol() != " ").map(|c| c.fg).collect()
}

/// <tyr-item id="f05443aa-562c-4a32-a06a-b0aa4b8db515" type="unittest">
/// In a project whose only gaps are known, the header and Check say how many beside that there
/// is no problem, at 160, 100 and 70 columns, and neither has a ✓ or anything green. The group
/// lists them by entry with the reason, as many as `tyr check` counts, each row leading to its
/// item, whose pane says what is missing and why. They mark no item and count as no problem.
/// The commands that change the list stand below.
/// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
/// </tyr-item>
#[test]
fn known_gaps_are_listed_apart_and_counted() {
    let d = Lamps::new();
    let mut app = d.open();
    assert_eq!(counted(&app), (0, 3));
    assert_eq!(shown(&app), (0, 3));
    assert!((0..5).all(|i| app.check.mark(i).is_none()));
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(app.status, "no problems; 3 known gaps");
    for w in [160, 100, 70] {
        app.fit(w);
        let s = screen(&app, w, 40);
        let head = s.lines().next().unwrap();
        assert!(head.contains("3 known gaps"), "{w}: {head}");
        assert!(!s.contains('✓') && !s.contains('✗'), "{w}: {s}");
        assert!(!s.contains("4 Check ("), "{w}: {s}");
        let at = |t: &str| s.find(t).unwrap_or_else(|| panic!("{w}: no {t:?}\n{s}"));
        assert!(at("No problems.") < at(" 3 known gaps:"), "{s}");
        assert!(at("Known gaps") < at("Tests follow."), "{s}");
        assert!(at("Tests follow.") < at("New in 1.2."), "{s}");
        assert!(at("New in 1.2.") < at("Known gaps: Still"), "{s}");
        assert!(!colours(&app, w, 40).contains(&Color::Green), "{w}");
    }
    // Beside a problem too, shorter where there is less room.
    d.write("last.md", &req(7, "5"));
    let mut open = d.open();
    for (w, said) in [(160, "1 gap  3 known gaps  "), (64, "1 gap  3 known  ")] {
        open.fit(w);
        let s = screen(&open, w, 40);
        assert!(s.lines().next().unwrap().contains(said), "{w}: {s}");
    }
    let rows = app.check.rows();
    let (entry, why) = (Row::Accepted, Row::Why);
    assert_eq!(
        rows,
        [
            Row::KnownGaps(3),
            entry(0),
            why(0),
            Row::Known(0, 0),
            Row::Known(0, 1),
            entry(1),
            why(1),
            Row::Known(1, 0),
        ]
    );
    press(&mut app, KeyCode::Char('g'));
    assert_eq!((app.check_sel, focused_key(&app).as_str()), (3, "R-1"));
    let s = screen(&app, 160, 40);
    assert!(s.contains("· missing: verifies from test"), "{s}");
    assert!(s.contains("· known gap: without 'incoming"), "{s}");
    press(&mut app, KeyCode::Char('G'));
    assert_eq!((app.check_sel, focused_key(&app).as_str()), (7, "R-3"));
    let s = screen(&app, 160, 40);
    assert!(s.contains("· known gap: without 'field limit'"), "{s}");
    assert!(!s.contains("missing: verifies"), "{s}");
    // One at a time from entry to entry, past what is no item.
    press(&mut app, KeyCode::Up);
    assert_eq!(focused_key(&app), "R-2");
}

/// <tyr-item id="6d45c287-604e-43dc-9bbf-24ec37900aab" type="unittest">
/// The coverage of a rule and the Model perspective count its known gaps, with no full gauge and
/// nothing green: in the coverage, its items without the link that nobody accepted come first,
/// then the known ones under their reason, each once. In a pane too narrow for both numbers the
/// linked ones stay.
/// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_and_model_count_known_gaps() {
    let d = Lamps::new();
    let more = std::fs::read_to_string(d.0.path().join("more.md")).unwrap();
    d.write("more.md", &(more + &req(6, "5")));
    let mut app = d.open();
    press(&mut app, KeyCode::Char('4'));
    typed(&mut app, "zc");
    assert_eq!(
        app.status,
        "gaps: 1 rule, 0 met; 3 missing links, 2 of them known"
    );
    let rows = app.check.rows();
    let named = |k: usize| (app.check.row_item(&rows, k)).map(|r| focused_key_of(&app, r));
    let notes: Vec<_> = (rows.iter())
        .filter_map(|r| match r {
            Row::Note(l) => Some(l.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(notes, ["known gaps, 2 items:", "  Tests follow."]);
    let items: Vec<_> = (0..rows.len()).filter_map(named).collect();
    assert_eq!(items, ["R-6", "R-1", "R-2"]);
    let s = screen(&app, 160, 40);
    assert!(s.contains("2/5, 2 known gaps"), "{s}");
    assert!(!colours(&app, 160, 40).contains(&Color::Green));
    app.fit(70);
    let s = screen(&app, 70, 40);
    assert!(s.contains("2/5"), "{s}");

    let link = |n| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n));
    d.write(
        "more.md",
        &[
            req(3, ""),
            req(4, "5"),
            item(5, "test", &(link(3) + &link(4))),
        ]
        .concat(),
    );
    app.fit(160);
    app.rescan().unwrap();
    app.load();
    press(&mut app, KeyCode::Char('8'));
    let s = screen(&app, 160, 40);
    let rule = (s.lines())
        .find(|l| l.contains("2/4"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(rule.contains("░ 2 not linked, all known"), "{s}");
    assert!(s.contains("known gaps, 2 items: Tests follow."), "{s}");
    assert!(!colours(&app, 160, 40).contains(&Color::Green));
}

/// <tyr-item id="d30933ad-ec2a-4a56-b0ec-528abf45a216" type="unittest">
/// The list changed on disk while the terminal UI is open shows at its next look, with the
/// numbers of `tyr check` each time: a gap closed is a warning of its item and no known gap, with
/// a mistake in the list, or without it, all its gaps are problems. Without the list nothing
/// names it, and a project without a problem has its ✓. Paths limit them as they do the problems.
/// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_list_shows() {
    let d = Lamps::new();
    let mut app = d.open();
    press(&mut app, KeyCode::Char('4'));
    let look = |app: &mut App| {
        app.rescan().unwrap();
        app.load();
        assert_eq!(shown(app), counted(app));
        shown(app)
    };
    d.write(
        "tyr-known-gaps.yaml",
        &list().replace("items:\n", &format!("items:\n{}", listed(&[4]))),
    );
    // R-4 has its test and its limit: two lines that accept nothing.
    assert_eq!(look(&mut app), (2, 3));
    let r4 = app.ws.resolve("R-4").unwrap();
    assert_eq!(app.check.mark(r4), Some(crate::tui::check::Mark::Gap));
    assert_eq!(app.check.of(r4).count(), 2);
    assert!(
        app.check
            .known_of(tyr_core::graph::ItemRef::local(r4))
            .next()
            .is_none()
    );

    app.set_scope(&["more.md".to_string()]).unwrap();
    assert_eq!((shown(&app).1, counted(&app).1), (1, 1));
    app.set_scope(&[]).unwrap();

    d.write(
        "tyr-known-gaps.yaml",
        &list().replacen("reason", "reson", 1),
    );
    assert_eq!(look(&mut app), (4, 0));
    std::fs::remove_file(d.0.path().join("tyr-known-gaps.yaml")).unwrap();
    assert_eq!(look(&mut app), (3, 0));
    for k in ["1", "4", "8"] {
        typed(&mut app, k);
        let s = screen(&app, 160, 40);
        assert!(!s.to_lowercase().contains("known gap"), "{s}");
    }
    d.write("lamps.md", "# Lamps\n");
    d.write(
        "more.md",
        &[
            req(4, "5"),
            item(
                5,
                "test",
                &format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(4)),
            ),
        ]
        .concat(),
    );
    assert_eq!(look(&mut app), (0, 0));
    assert!(screen(&app, 160, 40).contains("✓ no problems  2 items"));
    d.write("more.md", &[req(3, ""), req(4, "5")].concat());
    d.write("tyr-known-gaps.yaml", &format!("gaps:\n  - missing: incoming verifies from test\n{TESTS}{}  - missing: field limit\n    reason: New.\n    items:\n{}", listed(&[3, 4]), listed(&[3])));
    assert_eq!(look(&mut app), (0, 3));
}
