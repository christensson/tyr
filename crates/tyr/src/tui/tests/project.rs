//! The project's row at the top of Browse, and its page: how far the project is.

use super::*;
use crate::tui::app::{Pane, Perspective};
use crate::tui::project::places;
use crate::tui::tree::TreeMode;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use tyr_core::api::events::results::ResultsArgs;
use tyr_core::api::how_far::{Kind, Open};
use tyr_core::api::info::{self, InfoArgs};

/// The example with something in every line: links whose target changed, a link not reviewed, a
/// requirement without links, one without a status and one with a status the model lacks, and an
/// obsolete one that is not counted.
fn unfinished() -> (Example, App) {
    let (d, _) = example();
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(&sys, text.replace("**shall** switch on", "shall turn on")).unwrap();
    // In a file and a folder of their own, for the paths.
    let more = d.path().join("requirements/software/more");
    std::fs::create_dir(&more).unwrap();
    let mut text = String::from("# More\n");
    let one = |n: usize, more: &str, link: &str| {
        format!(
            "\n```xml tyr\n<tyr-item id=\"0000000{n}-5e8c-4b0e-9c43-5a1c8c1f2b0{n}\" type=\"sw_req\" \
             asil=\"B\"{more}>\n```\n\n### Extra {n}\n\nIt shall do {n}.\n\n```xml tyr\n\
             <tyr-field name=\"key\">SW-X-{n}</tyr-field>\n{link}</tyr-item>\n```\n"
        )
    };
    let link = "<tyr-link type=\"refines\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>\n";
    text.push_str(&one(1, " status=\"draft\"", ""));
    text.push_str(&one(2, "", link));
    text.push_str(&one(3, " status=\"done\"", ""));
    text.push_str(&one(4, " status=\"approved\" obsolete=\"true\"", ""));
    std::fs::write(more.join("extra.md"), text).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, None).unwrap();
    (d, app)
}

/// A project of its own, without external ones: `n` items.
fn alone(n: usize) -> (tempfile::TempDir, App) {
    let t = tempfile::tempdir().unwrap();
    let model =
        "name: Lamp\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n";
    std::fs::write(t.path().join("tyr-model.yaml"), model).unwrap();
    let text: String = (1..=n)
        .map(|n| {
            format!(
                "```xml tyr\n<tyr-item id=\"0000000{n}-a4d0-4f20-8a3b-0592d6f1b413\" type=\"req\" \
                 key=\"R-{n}\">\n```\n\n### Item {n}\n\n```xml tyr\n</tyr-item>\n```\n\n"
            )
        })
        .collect();
    std::fs::write(t.path().join("r.md"), text).unwrap();
    let ws = Workspace::open(t.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, None).unwrap();
    (t, app)
}

/// The page of this project, its numbers with the keys.
fn page(app: &mut App) {
    app.tree.visible = true;
    press(app, KeyCode::Char('P'));
    press(app, KeyCode::Enter);
    assert_eq!((app.tree_project(), app.pane), (Some(0), Pane::Lists));
}

/// The numbers of the page: the line, the words and what each opens.
fn numbers(app: &App) -> Vec<(Kind, String, Open)> {
    (places(&app.how_far().unwrap()).into_iter())
        .map(|((k, _), p)| (k, p.text.clone(), p.open.clone().unwrap()))
        .collect()
}

/// The number a part says, after the name of what it counts: `sw_req: 41`.
fn count(text: &str) -> usize {
    let after = text.split_once(": ").map_or(text, |(_, n)| n);
    after.split(' ').next().unwrap().parse().expect(text)
}

/// The right-hand pane of the screen, its rows without the border.
fn page_text(app: &App, w: u16, h: u16) -> Vec<String> {
    let s = screen(app, w, h);
    s.lines()
        .filter_map(|l| {
            Some(
                l.split_once("││")?
                    .1
                    .trim_end_matches('│')
                    .trim()
                    .to_string(),
            )
        })
        .collect()
}

fn settled(dir: &Path) {
    for e in std::fs::read_dir(dir.join("test-results")).unwrap() {
        let f = std::fs::File::options().write(true).open(e.unwrap().path());
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
        f.unwrap().set_modified(old).unwrap();
    }
}

fn name_run(app: &mut App, path: &str) {
    app.name_results(ResultsArgs {
        paths: vec![path.into()],
        head: None,
    });
}

/// Goes through the event loop's part for the results until they are judged and looked at.
fn judged(app: &mut App) {
    let start = std::time::Instant::now();
    app.results.look_soon();
    app.follow_results();
    while app.results.job.is_some() || app.results.due || app.results.at == 0 {
        assert!(start.elapsed() < std::time::Duration::from_secs(60));
        app.follow_results();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// <tyr-item id="339915df-22e9-44a6-ab1a-7108369f87c3" type="unittest">
/// The terminal UI starts on an item, whose text it shows, though the project's row is the
/// first: without an item named, with one, with paths and with external projects; `g` reaches
/// the row, `j` the first item again, and `P` selects it from elsewhere, also from the layout
/// current.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn starts_on_an_item_below_the_projects_row() {
    let (_t, mut app) = alone(3);
    assert_eq!(app.tree.rows[0].project(), Some(0));
    assert_eq!(tree_labels(&app)[0], "[Lamp]");
    assert_eq!((focused_key(&app), app.tree.sel), ("R-1".into(), 1));
    assert_eq!(app.tree_project(), None);
    let s = screen(&app, 160, 24);
    assert!(s.contains("  Lamp  3 items") && s.contains(" Item "), "{s}");
    assert!(!s.contains(" Project "), "{s}");

    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(app.tree_project(), Some(0));
    let s = screen(&app, 160, 24);
    assert!(s.contains(" Project ") && s.contains("To repair"), "{s}");
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.tree_project(), None);
    assert_eq!(app.tree.selected().unwrap().item(), app.focus);

    for start in ['4', '.'] {
        press(&mut app, KeyCode::Char(start));
        press(&mut app, KeyCode::Char('P'));
        assert_eq!(app.perspective, Perspective::Browse);
        assert_eq!(app.tree_project(), Some(0), "after {start}");
    }
    assert_eq!(app.tree.mode, TreeMode::Trace);

    let (d, app) = unfinished();
    assert!(app.tree.selected().unwrap().item().is_some());
    assert!(app.tree_project().is_none());
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.set_scope(&["requirements/software".into()]).unwrap();
    assert!(app.tree.selected().unwrap().item().is_some());
    assert!(app.tree_project().is_none());
}

/// <tyr-item id="35792d5f-8233-43f7-b658-2762f7bcd0be" type="unittest">
/// The project's row is no match: a filter leaves it out, so that one that matches nothing
/// says so, and `P` says why it is not there; paths given at the start keep it, with their
/// items counted. A project without items has none, and says how to make one.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn a_filter_or_no_item_leaves_the_row_out() {
    let (_t, mut app) = alone(2);
    app.apply_filter(r#"key == "R-2""#).unwrap();
    assert!(app.tree.rows.iter().all(|r| r.project().is_none()));
    press(&mut app, KeyCode::Char('P'));
    assert!(app.status.contains("F removes it"), "{}", app.status);
    assert_eq!(app.tree_project(), None);
    app.apply_filter(r#"key == "R-7""#).unwrap();
    let s = screen(&app, 160, 24);
    assert!(s.contains("No items match."), "{s}");
    press(&mut app, KeyCode::Char('F'));
    press(&mut app, KeyCode::Char('P'));
    assert_eq!(app.tree_project(), Some(0));

    app.set_scope(&["r.md".into()]).unwrap();
    assert_eq!(app.tree.rows[0].project(), Some(0));

    let (_t, app) = alone(0);
    let s = screen(&app, 160, 24);
    assert!(s.contains("No items yet. Press c"), "{s}");
}

/// <tyr-item id="7b79837a-4119-40da-b265-48f8ede79162" type="unittest">
/// The page's rows are those of `tyr info` for the same project, word for word, also with
/// paths and with a run; on 160, 100 and 70 columns no part of a row is cut in two where it
/// fits, and on the narrowest the lines' names stand above.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_page_says_what_tyr_info_says() {
    let (d, mut app) = unfinished();
    settled(d.path());
    for paths in [vec![], vec!["requirements/software".to_string()]] {
        app.set_scope(&paths).unwrap();
        page(&mut app);
        for events in [vec![], vec!["test-results/*".to_string()]] {
            if !events.is_empty() {
                name_run(&mut app, &events[0]);
                judged(&mut app);
            }
            let args = InfoArgs {
                paths: paths.clone(),
                events,
                ..Default::default()
            };
            let info = info::run(&app.ws, &args).unwrap();
            let mut shown = app.how_far().unwrap();
            if !args.events.is_empty() {
                // When it was judged, which only a UI that keeps it says.
                let tested = shown.lines.iter_mut().find(|l| l.kind == Kind::Tested);
                let last = tested.unwrap().rows.pop().unwrap().text();
                assert_eq!(last, "judged now; this view is not the evidence");
            }
            // Results are of the UIs alone, and so is which rows of them a number counts.
            for p in (shown.lines.iter_mut().flat_map(|l| &mut l.rows)).flat_map(|r| &mut r.parts) {
                if let Some(Open::Results(c)) = &mut p.open {
                    *c = None;
                }
            }
            assert_eq!(shown, info.how_far);
        }
        name_run(&mut app, "test-results/*");
        judged(&mut app);
        let all = app.how_far().unwrap();
        for (w, h) in [(160, 40), (100, 40), (70, 60)] {
            let rows = page_text(&app, w, h);
            for l in &all.lines {
                let beside = w > 70;
                assert!(
                    rows.iter().any(|r| match beside {
                        true => r.starts_with(l.kind.name()),
                        false => r == l.kind.name(),
                    }),
                    "{w}: {rows:#?}"
                );
                for p in l.rows.iter().flat_map(|r| &r.parts) {
                    let room = if beside { 53 } else { 38 };
                    assert!(
                        p.text.chars().count() > room || rows.iter().any(|r| r.contains(&p.text)),
                        "{w}: {:?} in {rows:#?}",
                        p.text
                    );
                }
            }
        }
        name_run(&mut app, "");
        app.results = Default::default();
    }
}

/// <tyr-item id="dd053be6-595f-4892-9a79-50c173f8dd5e" type="unittest">
/// Enter on each number of the page opens the list of what it counts, with as many in it:
/// Search's matches, Check's problems, the items without a link of Check's coverage, Review's
/// links, also with paths (a folder, a file, a pattern) and when Review was narrowed or Check
/// was started with other options; Esc comes back to the page, the same number chosen. A zero
/// opens its empty list.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn each_number_opens_a_list_of_as_many() {
    let (_d, mut app) = unfinished();
    let mut seen: Vec<Kind> = Vec::new();
    for paths in [
        vec![],
        vec!["requirements/software".to_string()],
        vec![
            "requirements/software/brake-sw.md".to_string(),
            "requirements/*/brake.md".to_string(),
        ],
        vec!["requirements/s*/b*.md".to_string()],
        vec!["requirements/software/more".to_string()],
    ] {
        app.set_scope(&paths).unwrap();
        page(&mut app);
        press(&mut app, KeyCode::Char('g'));
        let all = numbers(&app);
        for (n, (kind, text, open)) in all.iter().enumerate() {
            let focus = app.focus;
            app.check.options.strict = true;
            app.check.options.types = vec!["note".into()];
            assert_eq!(
                app.project.chosen(&places(&app.how_far().unwrap())),
                Some(n)
            );
            press(&mut app, KeyCode::Enter);
            let of_line =
                |k: Kind| -> usize { all.iter().filter(|x| x.0 == k).map(|x| count(&x.1)).sum() };
            match open {
                Open::Search(q) => {
                    assert_eq!(app.perspective, Perspective::Search, "{text}");
                    assert_eq!(
                        app.search.matches.len(),
                        count(text),
                        "{paths:?} {text}: {q}"
                    );
                    assert_eq!(app.search.error, None);
                }
                Open::Problems => {
                    assert_eq!(app.perspective, Perspective::Check, "{text}");
                    assert!(!app.check.options.coverage && !app.check.options.results);
                    assert_eq!(app.check.problems.len(), of_line(Kind::ToRepair), "{text}");
                }
                Open::Coverage => {
                    assert!(app.check.options.coverage, "{text}");
                    let rules = &app.check.coverage;
                    let listed: Vec<_> = rules.iter().map(|r| (r.covered, r.total)).collect();
                    let of = text.split(' ').nth(2).and_then(|t| t.parse().ok());
                    assert!(
                        listed.contains(&(count(text), of.unwrap())),
                        "{text}: {listed:?}"
                    );
                    let missing: usize = rules.iter().map(|r| r.total - r.covered).sum();
                    let rows = app.check.rows();
                    let items = rows
                        .iter()
                        .filter(|r| matches!(r, crate::tui::check::Row::Uncovered(_)));
                    assert_eq!(items.count(), missing);
                }
                Open::Review => {
                    let r = app.review().unwrap();
                    assert_eq!(r.links.len(), of_line(Kind::ToReview), "{paths:?} {text}");
                    let suspect = r.links.iter().filter(|l| l.state == "suspect").count();
                    assert!(
                        text.contains("no review") || suspect == count(text),
                        "{text}"
                    );
                    // Narrowed by hand: all are there again the next time.
                    app.narrow_for_test(r#"key == "SW-BRK-1""#);
                }
                Open::Results(_) => unreachable!("no run is named"),
            }
            assert!(app.focus.is_some() || focus.is_none());
            seen.push(*kind);
            press(&mut app, KeyCode::Esc);
            assert_eq!(
                (app.tree_project(), app.pane),
                (Some(0), Pane::Lists),
                "{text}"
            );
            press(&mut app, KeyCode::Down);
        }
    }
    for k in [Kind::Decided, Kind::Linked, Kind::ToReview, Kind::ToRepair] {
        assert!(seen.contains(&k), "{k:?}");
    }
    // The page to the tree, and Esc there is as before.
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.tree_project(), app.pane), (Some(0), Pane::Tree));
    // An address of its own: 1 shows the item in focus.
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.tree_project(), None);
}

/// <tyr-item id="d80c5aab-38ef-415b-9aa1-5be6cee1a563" type="unittest">
/// On the project's row and in its page, `e` `a` `c` `n` `p` `d` `u` `y` `Y` `.`, Space and
/// Ctrl+F do nothing to the item last in focus, which is not shown, and say to choose one;
/// beside Search too, on this project's row and on another's. The footer names none of them.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn no_key_acts_on_an_item_from_the_projects_row() {
    let (_d, mut app) = example();
    let before = app.pins.read.entries.len();
    let refused = |app: &mut App, at: &str| {
        for c in ['e', 'a', 'c', 'n', 'p', 'd', 'u', 'y', 'Y', '.', ' '] {
            let a = app.handle_key(key(KeyCode::Char(c)));
            assert_eq!(a, Action::None, "{at}: {c}");
            assert!(matches!(app.mode, Mode::Browse), "{at}: {c}");
            assert!(
                app.status.starts_with("a project is selected: choose"),
                "{at}: {c}: {}",
                app.status
            );
        }
        assert_eq!(app.pins.read.entries.len(), before);
    };
    app.tree.visible = true;
    press(&mut app, KeyCode::Char('P'));
    refused(&mut app, "the row");
    assert!(app.tree_project().is_some());
    press(&mut app, KeyCode::Enter);
    refused(&mut app, "the page");
    let a = app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    assert!(a == Action::None && matches!(app.mode, Mode::Browse));
    app.status.clear();
    let s = screen(&app, 160, 24);
    let foot = s.lines().last().unwrap();
    assert!(
        foot.contains("enter open its list") && !foot.contains("actions"),
        "{foot}"
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(app.tree_project(), Some(1));
    refused(&mut app, "another project");

    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('t'));
    app.tree.select_project(0);
    assert_eq!(
        (app.perspective, app.pane),
        (Perspective::Search, Pane::Tree)
    );
    refused(&mut app, "beside Search");
}

/// <tyr-item id="203f3367-64f8-4277-92d3-1f292249f016" type="unittest">
/// The page's counts are made once, not at each draw or key, and anew when the project was
/// read again, which keeps the page and the number chosen; nothing is counted while no page
/// is shown.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_counts_are_made_once_for_each_state() {
    let (d, mut app) = unfinished();
    screen(&app, 160, 40);
    assert_eq!(app.project.made.get(), 0);
    page(&mut app);
    press(&mut app, KeyCode::Char('G'));
    for _ in 0..5 {
        screen(&app, 160, 40);
        press(&mut app, KeyCode::Up);
    }
    assert_eq!(app.project.made.get(), 1);
    press(&mut app, KeyCode::Char('g'));
    press(&mut app, KeyCode::Char('j'));
    let chosen = app.project.sel;
    let was = numbers(&app);

    let sw = d.path().join("requirements/software/more/extra.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(&sw, text.replace("status=\"done\"", "status=\"approved\"")).unwrap();
    app.rescan().unwrap();
    assert_eq!((app.tree_project(), app.pane), (Some(0), Pane::Lists));
    assert_eq!(app.project.sel, chosen);
    let now = numbers(&app);
    assert!(
        was.iter().any(|x| x.1.contains("the model doesn't have")),
        "{was:?}"
    );
    assert!(
        !now.iter().any(|x| x.1.contains("the model doesn't have")),
        "{now:?}"
    );
    screen(&app, 160, 40);
    assert_eq!(app.project.made.get(), 2);
}

/// <tyr-item id="d764a52a-47d9-44d5-8223-9667f2f19052" type="unittest">
/// The Tested line stands there only when a run's files are named: `judging…` first, then the
/// counts with when they were judged and that they are not the evidence; after a change of
/// the files or the project it starts with why it may be out of date, and files that are
/// refused give the reason and no number. Each of its numbers opens Results, at the first of the
/// rows it counts, below their heading.
/// <tyr-link type="verifies" target="cf4f121b-5a57-48ab-ba0a-a46ad6781227"></tyr-link>
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_tested_line_says_how_sure_it_is() {
    let (d, mut app) = example();
    settled(d.path());
    page(&mut app);
    let tested = |app: &App| -> Vec<String> {
        let h = app.how_far().unwrap();
        let of = h.lines.iter().find(|l| l.kind == Kind::Tested);
        of.map_or(Vec::new(), |l| l.rows.iter().map(|r| r.text()).collect())
    };
    assert_eq!(tested(&app), Vec::<String>::new());
    name_run(&mut app, "test-results/*");
    assert_eq!(tested(&app), ["judging…"]);
    judged(&mut app);
    let sure = tested(&app);
    assert!(sure[0].contains(" pass"), "{sure:?}");
    assert!(
        sure.last()
            .unwrap()
            .ends_with("; this view is not the evidence"),
        "{sure:?}"
    );
    let s = page_text(&app, 160, 40).join("\n");
    assert!(s.contains(&sure[0]), "{s}");

    // Another state of the project than it was judged by.
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(&sys, text.replace("on brake light", "on the light")).unwrap();
    std::fs::write(&sys, text + "\nMore text.\n").unwrap();
    app.rescan().unwrap();
    app.follow_results();
    assert_eq!(tested(&app)[0], "may be out of date: the project changed");
    judged(&mut app);
    assert!(!tested(&app)[0].starts_with("may be"), "{:?}", tested(&app));

    let runs = numbers(&app).into_iter().filter(|n| n.0 == Kind::Tested);
    let mut opened = 0;
    for (_, text, open) in runs {
        // A row may have come above it: that the files are looked at again.
        let n = numbers(&app).iter().position(|n| n.1 == text).unwrap();
        press(&mut app, KeyCode::Char('g'));
        for _ in 0..n {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.results_shown(), "{text}");
        if let Open::Results(Some(c)) = &open {
            opened += 1;
            let r = &app.results.shown;
            assert_eq!(r.counted(c), (Some(app.results.sel), None), "{text}");
            // Its heading stands in sight.
            screen(&app, 160, 40);
            assert!(app.results.offset.get() < app.results.sel);
            assert_eq!(app.status, "");
        }
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.tree_project(), Some(0));
    }
    assert!(opened >= 2, "{opened}");

    name_run(&mut app, "nowhere/*.xml");
    judged(&mut app);
    let refused = tested(&app);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("nowhere/*.xml") && !refused[0].contains("pass"),
        "{refused:?}"
    );
}

/// <tyr-item id="60545fde-25b0-4483-919f-67301feae138" type="unittest">
/// The row of another project shows how many items it has and the command for its own page,
/// not numbers as seen from here, or why it is not available; Enter unfolds it, and Tab stays
/// in the tree.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn another_projects_row_names_its_own_page() {
    let (d, mut app) = example();
    app.tree.visible = true;
    press(&mut app, KeyCode::Char('P'));
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.tree_project(), Some(1));
    let s = page_text(&app, 160, 24).join("\n");
    assert!(s.contains("3 items"), "{s}");
    assert!(
        s.contains("its own page: `tyr --project tyr/brake-customer-reqs tui`"),
        "{s}"
    );
    assert!(!s.contains("To repair"), "{s}");
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.pane, Pane::Tree);
    let rows = app.tree.rows.len();
    press(&mut app, KeyCode::Enter);
    assert!(app.tree.rows.len() > rows && app.pane == Pane::Tree);

    std::fs::rename(
        d.path().join("../brake-customer-reqs"),
        d.path().join("../moved"),
    )
    .unwrap();
    app.reload().unwrap();
    app.pane = Pane::Tree;
    app.tree.select_project(1);
    let s = page_text(&app, 160, 24).join("\n");
    assert!(s.contains("not available: "), "{s}");
}

/// <tyr-item id="9913130a-eea1-4fd5-b07b-77aa651b6b42" type="unittest">
/// From the project's page, going to an item shows the item, also one the tree leaves out
/// (obsolete), with the keys acting on it; back in the tree the project's row shows the page
/// again. Hiding the tree shows the item in focus.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_gone_to_is_shown_in_place_of_the_page() {
    let (_d, mut app) = unfinished();
    page(&mut app);
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "SW-BRK-2");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        (focused_key(&app), app.tree_project()),
        ("SW-BRK-2".into(), None)
    );

    page(&mut app);
    let old = app.ws.resolve_any("SW-X-4").unwrap();
    app.set_focus_ref(old, true);
    assert_eq!(app.tree_project(), None);
    let s = screen(&app, 160, 40);
    assert!(s.contains("Extra 4") && !s.contains(" Project "), "{s}");
    assert!(matches!(
        app.handle_key(key(KeyCode::Char('e'))),
        Action::Edit(..)
    ));
    while app.pane != Pane::Tree {
        press(&mut app, KeyCode::BackTab);
    }
    let s = screen(&app, 160, 40);
    assert_eq!(app.tree_project(), Some(0), "{s}");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.tree_project(), None);
}

/// <tyr-item id="fffe7343-7e39-4539-a12e-417cb8eff377" type="unittest">
/// A click on a number of the page chooses it, a second one opens its list; the wheel scrolls
/// a page that does not fit, and choosing with the keys brings the number into view.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_mouse_chooses_and_opens_a_number() {
    let (_d, mut app) = unfinished();
    app.tree.visible = true;
    press(&mut app, KeyCode::Char('P'));
    let (w, h) = (70, 14);
    screen(&app, w, h);
    let (r, n) = app.hits.borrow().page[1];
    let mouse = |kind, r: ratatui::layout::Rect| MouseEvent {
        kind,
        column: r.x,
        row: r.y,
        modifiers: KeyModifiers::NONE,
    };
    let click = mouse(MouseEventKind::Down(MouseButton::Left), r);
    app.handle_mouse(click);
    assert_eq!((app.pane, app.tree_project()), (Pane::Lists, Some(0)));
    assert_eq!(
        app.project.chosen(&places(&app.how_far().unwrap())),
        Some(n)
    );
    app.handle_mouse(click);
    assert_eq!(app.perspective, Perspective::Search);
    press(&mut app, KeyCode::Esc);

    screen(&app, w, h);
    app.handle_mouse(mouse(MouseEventKind::ScrollDown, r));
    screen(&app, w, h);
    assert_eq!(app.project.top.get(), 3);
    press(&mut app, KeyCode::Char('G'));
    let s = page_text(&app, w, h).join("\n");
    assert!(s.contains("warning"), "{s}");
    press(&mut app, KeyCode::Char('g'));
    let s = page_text(&app, w, h).join("\n");
    assert!(s.starts_with("Brake controller"), "{s}");
}

/// <tyr-item id="4ffb92d4-2ad3-4559-aca3-30b330ef0f1a" type="unittest">
/// In a project with external ones and no items yet, where the project's row is all there is
/// to select, `c` and `n` make the first item, from the tree and from the page; `e` stays
/// refused.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_without_items_takes_its_first_from_its_row() {
    let (d, _) = example();
    for dir in ["requirements", "tests", "src"] {
        std::fs::remove_dir_all(d.path().join(dir)).unwrap();
    }
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.tree.visible = true;
    assert_eq!(
        (app.focus, app.tree.selected().unwrap().project()),
        (None, Some(0))
    );
    for pane in [Pane::Lists, Pane::Tree] {
        for c in ['c', 'n'] {
            (app.pane, app.status) = (pane, String::new());
            press(&mut app, KeyCode::Char(c));
            assert!(
                !app.status.contains("choose an item"),
                "{pane:?} {c}: {}",
                app.status
            );
            if c == 'c' {
                assert!(
                    !matches!(app.mode, Mode::Browse),
                    "{pane:?}: {}",
                    app.status
                );
            }
            press(&mut app, KeyCode::Esc);
            app.mode = Mode::Browse;
        }
        app.pane = pane;
        press(&mut app, KeyCode::Char('e'));
        assert!(
            app.status.contains("a project is selected"),
            "{}",
            app.status
        );
    }
}

/// <tyr-item id="88fc17f9-5983-4a54-be2f-8fcfe8efcab9" type="unittest">
/// After an item the tree leaves out was shown, a click on a number stays on the page;
/// folding the tree (`z M`) or another layout keeps such an item shown. Esc comes back to
/// what Browse showed when it was left last, the page or an item, also when it was left by
/// Esc.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_page_and_the_item_stay_apart() {
    let (_d, mut app) = unfinished();
    let hidden = |app: &mut App| {
        app.tree.visible = true;
        let old = app.ws.resolve_any("SW-X-4").unwrap();
        app.set_focus_ref(old, true);
    };
    page(&mut app);
    hidden(&mut app);
    // Back in the tree by Tab, where the page is shown again, and on with the mouse.
    while app.pane != Pane::Tree {
        press(&mut app, KeyCode::BackTab);
    }
    screen(&app, 160, 40);
    let (r, n) = app.hits.borrow().page[1];
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x,
        row: r.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.tree_project(), Some(0));
    assert_eq!(
        app.project.chosen(&places(&app.how_far().unwrap())),
        Some(n)
    );

    for c in ['M', 'm', 'm', 'm'] {
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "SW-BRK-1");
        press(&mut app, KeyCode::Enter);
        assert!(app.tree.selected().unwrap().item().is_some());
        hidden(&mut app);
        view(&mut app, c);
        assert_eq!(
            (app.tree_project(), focused_key(&app)),
            (None, "SW-X-4".into()),
            "z {c}"
        );
    }

    // The page left, then an item: Esc from Check, and Esc again, is at the item.
    page(&mut app);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('1'));
    app.focus_key_for_test("SW-BRK-1");
    assert_eq!(app.tree_project(), None);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, Perspective::Check);
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        (app.perspective, app.tree_project()),
        (Perspective::Browse, None)
    );
    // And the page, reached meanwhile.
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('1'));
    page(&mut app);
    app.pane = Pane::Tree;
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.tree_project(), Some(0));
}

/// <tyr-item id="3eab59e5-06e7-4f14-9ed9-85fd59e19687" type="unittest">
/// A number of the page opens Check as it was counted, without the options tyr was started
/// with, and says so; when Check is left, by Esc or a number key, it has them again.
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn check_keeps_the_options_it_was_started_with() {
    let (_d, mut app) = unfinished();
    app.check.options.strict = true;
    app.check.options.types = vec!["sys_req".into()];
    for back in [KeyCode::Esc, KeyCode::Char('1')] {
        page(&mut app);
        press(&mut app, KeyCode::Char('G'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.perspective, Perspective::Check);
        assert!(!app.check.options.strict && app.check.options.types.is_empty());
        assert!(
            app.status.starts_with("as `tyr check` finds it"),
            "{}",
            app.status
        );
        press(&mut app, back);
        assert!(app.check.options.strict);
        assert_eq!(app.check.options.types, ["sys_req"]);
    }
}

/// <tyr-item id="c2b97a40-1d3e-4f58-9a6b-0e7d5c8f3b12" type="unittest">
/// A file that cannot be read is told on the first page before every number, where Enter opens
/// Check's problems, and in the status line of Check's coverage, in the words of `tyr coverage`.
/// <tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"></tyr-link>
/// <tyr-link type="verifies" target="ae14707d-291a-4299-90d3-6377edb140f1"></tyr-link>
/// </tyr-item>
#[test]
fn the_page_says_first_what_was_not_read() {
    let (d, mut app) = unfinished();
    assert!(numbers(&app).iter().all(|n| n.0 != Kind::NotRead));
    let file = d.path().join("requirements/latin1.md");
    let item = "<tyr-item id=\"99999999-0000-4000-8000-000000000001\" type=\"sw_req\">\n20 ";
    std::fs::write(file, [item.as_bytes(), b"\xb0C\n</tyr-item>\n"].concat()).unwrap();
    app.rescan().unwrap();
    page(&mut app);
    press(&mut app, KeyCode::Char('g'));
    let (kind, text, open) = numbers(&app).remove(0);
    let first = (kind, text.as_str(), open);
    let says = "1 place: the numbers below may lack items";
    assert_eq!(first, (Kind::NotRead, says, Open::Problems));
    let rows = page_text(&app, 160, 40);
    let at = |t: &str| rows.iter().position(|r| r.starts_with(t)).unwrap();
    assert!(at("Not read") < at("Decided"), "{rows:#?}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.perspective, Perspective::Check);
    assert!(
        app.check
            .problems
            .iter()
            .any(|p| p.diagnostic.code.as_str() == "not-utf8")
    );
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Char('c'));
    let end = "; 1 place could not be read, so items may be missing here (`tyr check`)";
    let said = app.check.coverage_summary();
    assert!(
        said.ends_with(end) && app.status == said,
        "{said} / {}",
        app.status
    );
}
