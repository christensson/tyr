//! Tests of Review's groups of links with the same small change (`app/groups.rs`).

use super::super::review::Row;
use super::*;
use std::time::Duration;
use tyr_core::api::Access;

/// The model before (`false`) and after `high` became `essential`.
fn model(now: bool) -> String {
    let high = if now { "essential" } else { "high" };
    format!(
        "version: 1\nid: plant\nvcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  \
         - name: req\n    fields:\n      - {{name: key, type: string, unique: true, show: true}}\n      \
         - {{name: priority, type: {{type: enum, values: [{high}, should]}}}}\n      \
         - {{name: status, type: string, suspect: false}}\n  - name: test\n  - name: check\n\
         links:\n  - {{name: verifies, from: [test, check], to: req, review: true}}\n"
    )
}

pub(super) fn req_id(n: usize) -> String {
    format!("{n:08x}-1111-4111-8111-111111111111")
}

pub(super) fn test_id(n: usize) -> String {
    format!("{n:08x}-2222-4222-8222-222222222222")
}

/// The requirements: 0 to 3 with the renamed value, 4 and 5 with another key, 6 with another
/// word, 7 as it was.
fn reqs(now: bool) -> String {
    (0..8)
        .map(|n| {
            let priority = match (n < 4, now) {
                (true, true) => "essential",
                (true, false) => "high",
                _ => "should",
            };
            let key = match now && (4..6).contains(&n) {
                true => format!("R-VALVE-{n}"),
                false => format!("R-{n}"),
            };
            let within = if now && n == 6 { 6 } else { 5 };
            format!(
                "<tyr-item id=\"{}\" type=\"req\" key=\"{key}\" priority=\"{priority}\">\n\n\
                 ### Close valve {n}\n\nIt shall close within {within} s.\n\n</tyr-item>\n\n",
                req_id(n)
            )
        })
        .collect()
}

/// A test of each requirement, and of 0 to 3 a second one, a check, in another folder.
fn tests() -> [(&'static str, String); 2] {
    let one = |n: usize, ty: &str, to: usize| {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\">\n\n### Valve {ty} {n}\n\nLook.\n\n\
             <tyr-link type=\"verifies\" target=\"{}\"/>\n\n</tyr-item>\n\n",
            test_id(n),
            req_id(to)
        )
    };
    [
        (
            "tests/a.md",
            (0..8).map(|n| one(16 + n, "test", n)).collect(),
        ),
        (
            "tests/pump/b.md",
            (0..4).map(|n| one(32 + n, "check", n)).collect(),
        ),
    ]
}

pub(super) fn read(d: &Path, file: &str) -> String {
    std::fs::read_to_string(d.join(file)).unwrap()
}

/// In `file`, `to` in place of the first `from`.
pub(super) fn edit(d: &Path, file: &str, from: &str, to: &str) {
    let text = read(d, file);
    assert!(text.contains(from), "no '{from}' in {file}");
    std::fs::write(d.join(file), text.replacen(from, to, 1)).unwrap();
}

/// The project with every link reviewed and committed, then changed: 11 links wait, 8 of them
/// for the renamed value, 2 for a key and 1 for a word. `None` without git.
pub(super) fn plant() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| std::fs::write(d.path().join(file), text).unwrap();
    std::fs::create_dir_all(d.path().join("tests/pump")).unwrap();
    write("tyr-model.yaml", &model(false));
    write("reqs.md", &reqs(false));
    for (file, text) in tests() {
        write(file, &text);
    }
    let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
    let all = tyr_core::api::review::ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    tyr_core::api::review::run(&mut ws, &all).unwrap();
    if !git(d.path(), &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    assert!(git(d.path(), &["add", "-A"]));
    assert!(git(d.path(), &["commit", "-qm", "Reviewed"]));
    write("tyr-model.yaml", &model(true));
    write("reqs.md", &reqs(true));
    Some(d)
}

/// The TUI on `d`, Review open.
pub(super) fn open_in(d: &Path, access: Access) -> App {
    let mut app = App::new(Workspace::open(d, access).unwrap(), Some(&req_id(7))).unwrap();
    press(&mut app, KeyCode::Char('5'));
    app
}

pub(super) const VALUE: &str = "priority: high → essential";
pub(super) const SMALL: &str = "== Only a small change, the same in each";
pub(super) const SINGLE: &str = "== To judge one by one";

/// The links of the project that wait, as the command line counts them.
pub(super) fn waiting(d: &Path) -> usize {
    let mut ws = Workspace::open(d, Access::ReadOnly).unwrap();
    let args = tyr_core::api::review::ReviewArgs::default();
    tyr_core::api::review::run(&mut ws, &args)
        .unwrap()
        .links
        .len()
}

/// <tyr-item id="38c165a5-3ab3-46b0-8fe3-7d70503dd553" type="unittest">
/// Review lists the links with the same small change first, a closed row for each group with
/// its change and number, the largest first, then the others under their targets with what
/// changed. Beside a group stand the change in words, every item by name with the key it had, and
/// under each the links to it; what does not fit is counted and PgDn brings it. → shows a
/// group's links as rows, which name item and target and are judged as any link, ← hides them
/// from any of them. At 160, 100 and 70 columns nothing is wider than the screen, and the
/// footer asks of the change and names how many links `R` marks.
/// <tyr-link type="verifies" target="a83a9c4c-fe7d-4504-b564-0512f58c5bb7"></tyr-link>
/// </tyr-item>
#[test]
fn the_same_small_change_is_one_row() {
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadWrite);
    let closed = [
        SMALL,
        "> priority: high → essential 8",
        "> key 2",
        SINGLE,
        "# R-6 changed (suspect): text 1",
        "00000016 verifies R-6",
    ];
    assert_eq!(review_rows(&app), closed);
    assert_eq!((rev(&app).sel, rev(&app).links.len()), (1, 11));

    let s = screen(&app, 160, 40);
    let rows: Vec<&str> = s.lines().collect();
    assert!(rows[1].starts_with("╭ 11 links to review ─"), "{s}");
    assert!(
        rows[1].contains("╮╭ priority: high → essential  8 links to 4 items ─"),
        "{s}"
    );
    assert!(
        rows[2].contains("Only a small change, the same in each"),
        "{s}"
    );
    assert!(
        rows[3].starts_with("│▶ ▸ priority: high → essential  "),
        "{s}"
    );
    let card = [
        "The model's value high of priority is now called essential. Nothing else that counts in a review changed in",
        "these 4 items.",
        "",
        "R-0  Close valve 0",
        "  verifies ← 00000010  Valve test 16",
        "  verifies ← 00000020  Valve check 32",
        "R-1  Close valve 1",
    ];
    for (row, want) in rows[2..].iter().zip(card) {
        let shown = row.split('│').nth(3).unwrap().trim_end();
        assert_eq!(shown, want, "{s}");
    }
    let foot = rows.last().unwrap();
    assert!(
        foot.starts_with(" Does this change leave them all true?  R mark 8 reviewed  x no…"),
        "{foot}"
    );
    assert!(
        foot.contains("→ its links") && foot.ends_with("? help"),
        "{foot}"
    );
    // The key it had beside the one it has.
    press(&mut app, KeyCode::Down);
    let s = screen(&app, 160, 40);
    assert!(s.contains("│R-4 → R-VALVE-4  Close valve 4"), "{s}");
    press(&mut app, KeyCode::Up);

    for (width, height) in [(100, 14), (70, 16)] {
        let s = screen(&app, width, height);
        assert!(
            s.lines().all(|l| l.chars().count() <= width as usize),
            "{s}"
        );
        assert!(s.contains("▸ priority: high → esse"), "{s}");
        assert!(s.contains(" more lines (PgDn) ╯"), "{s}");
        let foot = s.lines().last().unwrap();
        assert!(
            foot.contains("R mark 8 reviewed") && foot.ends_with("? help"),
            "{foot}"
        );
        for _ in 0..3 {
            press(&mut app, KeyCode::PageDown);
            screen(&app, width, height);
        }
        let s = screen(&app, width, height);
        assert!(s.contains("verifies ← 00000023  Valve check 35"), "{s}");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Up);
    }

    // Its links, in the order of the items, each with its own change beside it.
    press(&mut app, KeyCode::Right);
    let rows = review_rows(&app);
    assert_eq!(rows[1], "v priority: high → essential 8");
    assert_eq!(
        rows[2..4],
        ["00000010 verifies R-0", "00000020 verifies R-0"]
    );
    assert_eq!(rows[10], "> key 2");
    press(&mut app, KeyCode::Down);
    let s = screen(&app, 160, 40);
    assert!(s.contains("▶     00000010 → R-0 Valve test 16"), "{s}");
    assert!(s.contains("~ priority: high → essential"), "{s}");
    assert!(s.contains("Does it still hold?  R mark reviewed"), "{s}");
    press(&mut app, KeyCode::Left);
    assert_eq!(review_rows(&app), closed);
    assert_eq!(rev(&app).small(), Some(0));
    // What acts on one item says that none is chosen.
    for c in ['e', ' ', 'd', 'a'] {
        press(&mut app, KeyCode::Char(c));
        assert!(matches!(app.mode, Mode::Browse));
        assert!(
            app.status.contains("a group of links is selected"),
            "{}",
            app.status
        );
    }
}

/// <tyr-item id="1d7926b6-f23b-4fb0-a761-9c87ef7673af" type="unittest">
/// `R` on a group asks first, naming the change, the links and the items, and marks them on
/// Enter alone: neither `R` again nor Esc writes a byte. Then all of its links are reviewed and
/// no other, the status says so with how many are left, the next row is selected and the list
/// counts what was marked. `R` on a link of an open group marks that link alone, its group
/// staying open with the others.
/// <tyr-link type="verifies" target="7d01b5d0-4365-4961-b7b2-ae4a56ca4d06"></tyr-link>
/// </tyr-item>
#[test]
fn a_group_is_marked_after_a_question() {
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadWrite);
    let files = || {
        [
            read(d.path(), "tests/a.md"),
            read(d.path(), "tests/pump/b.md"),
        ]
    };
    let before = files();
    press(&mut app, KeyCode::Char('R'));
    let s = screen(&app, 70, 30);
    for said in [
        "Mark 8 links to 4 items reviewed?",
        VALUE,
        "enter: mark 8 links reviewed",
    ] {
        assert!(s.contains(said), "no '{said}': {s}");
    }
    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::MarkGroup(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(files(), before);

    // One link of it, alone.
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(
        app.status,
        "reviewed 00000010 verifies → R-0; 10 left; U takes it back"
    );
    assert_eq!(waiting(d.path()), 10);
    let rows = review_rows(&app);
    assert_eq!(
        rows[1..3],
        ["v priority: high → essential 7", "00000020 verifies R-0"]
    );
    assert_eq!(rev(&app).sel, 2);

    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "reviewed 7 links to 4 items: priority: high → essential, nothing else; 3 left; \
         U takes it back"
    );
    assert_eq!(
        review_rows(&app),
        [
            SMALL,
            "> key 2",
            SINGLE,
            "# R-6 changed (suspect): text 1",
            "00000016 verifies R-6"
        ]
    );
    assert_eq!(
        (rev(&app).small(), app.marked, waiting(d.path())),
        (Some(0), 8, 3)
    );
    app.status.clear();
    let s = screen(&app, 160, 30);
    assert!(s.contains("╰ 8 marked since you started ─"), "{s}");
}

/// <tyr-item id="203fe9cf-3fc4-4be6-8e57-facec7047846" type="unittest">
/// Only the group shown is marked: when a requirement of it changes on disk while the question is
/// open, also in a file that keeps its time, nothing is written, the status says so and the
/// list is shown anew, the changed one to be judged alone; the group selected is still that of
/// the same change, not another at its place. When a rescan changes the group selected, the
/// status says to look again. When somebody else marked all of the group selected, or the link
/// selected, `R` and `x` pressed then answer nothing for the link that stands there instead.
/// <tyr-link type="verifies" target="7d01b5d0-4365-4961-b7b2-ae4a56ca4d06"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_group_is_not_marked() {
    for keeps_time in [false, true] {
        let Some(d) = plant() else { return };
        let mut app = open_in(d.path(), Access::ReadWrite);
        let marks = || {
            [
                read(d.path(), "tests/a.md"),
                read(d.path(), "tests/pump/b.md"),
            ]
        };
        let before = marks();
        press(&mut app, KeyCode::Char('R'));
        let file = d.path().join("reqs.md");
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();
        edit(d.path(), "reqs.md", "within 5 s", "within 9 s");
        if keeps_time {
            let f = std::fs::File::options().write(true).open(&file).unwrap();
            f.set_modified(time).unwrap();
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(marks(), before);
        assert!(
            app.status
                .starts_with("the group changed while you read it: look again, then R"),
            "{}",
            app.status
        );
        let rows = review_rows(&app);
        assert_eq!(rows[1..3], ["> priority: high → essential 6", "> key 2"]);
        assert!(
            rows.contains(&"# R-0 changed (suspect): text, priority 2".into()),
            "{rows:?}"
        );
        assert_eq!(rev(&app).small(), Some(0));
        // The group shown now is marked.
        press(&mut app, KeyCode::Char('R'));
        press(&mut app, KeyCode::Enter);
        assert!(
            app.status.starts_with("reviewed 6 links to 3 items"),
            "{}",
            app.status
        );
        assert_eq!(waiting(d.path()), 5);
    }

    // The larger group stands first: what was selected is not what stands at its place then.
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadWrite);
    press(&mut app, KeyCode::Down);
    assert_eq!(rev(&app).groups[1].words, "key");
    let shown = rev(&app).groups[1].group.clone();
    for n in 1..4 {
        let id = req_id(n);
        let text = read(d.path(), "reqs.md");
        let at = text.find(&id).unwrap();
        let text = text[..at].to_string() + &text[at..].replacen("close", "shut", 1);
        std::fs::write(d.path().join("reqs.md"), text).unwrap();
    }
    app.reload().unwrap();
    app.load();
    let r = rev(&app);
    let k = r.small().unwrap();
    assert_eq!(
        (r.groups[k].words.as_str(), &r.groups[k].group),
        ("key", &shown)
    );
    // Another link to one of its items: the group is another one.
    let more = tests()[0].1.replace("00000014-", "00000099-");
    let at = more.find("00000099").unwrap() - 14;
    let end = at + more[at..].find("</tyr-item>").unwrap() + 11;
    let old = read(d.path(), "tests/a.md");
    let mark = old[old.find("00000014-").unwrap()..]
        .split_once("reviewed=\"")
        .unwrap()
        .1;
    let mark = mark.split_once('"').unwrap().0;
    let one = more[at..end].replace("/>", &format!(" reviewed=\"{mark}\"/>"));
    std::fs::write(d.path().join("tests/c.md"), one).unwrap();
    app.status.clear();
    app.reload().unwrap();
    app.load();
    let r = rev(&app);
    let g = &r.groups[r.small().unwrap()];
    assert_eq!((g.words.as_str(), g.links), ("key", 3));
    assert!(
        app.status.contains("the group shown changed: look again"),
        "{}",
        app.status
    );

    // Marked by somebody else: `R` meant that, not what stands there now.
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadWrite);
    let mark = |item: usize| {
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![test_id(item)],
            ..Default::default()
        };
        tyr_core::api::review::run(&mut ws, &args).unwrap();
    };
    let rescan = |app: &mut App| {
        app.reload().unwrap();
        app.load();
    };
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    let shown = rev(&app).current().unwrap().item.id.clone();
    assert_eq!(shown, test_id(16));
    mark(16);
    rescan(&mut app);
    assert_eq!(rev(&app).current().unwrap().item.id, test_id(32));
    // Another pane is no answer, and no other choice.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('R'));
    assert!(app.status.ends_with("look, then R"), "{}", app.status);
    assert_eq!(waiting(d.path()), 10);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(waiting(d.path()), 9);

    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Up);
    let r = rev(&app);
    assert_eq!(r.groups[r.small().unwrap()].words, "key");
    mark(20);
    mark(21);
    rescan(&mut app);
    let is = rev(&app).current().map(|l| l.item.id.clone());
    assert_eq!(is, Some(test_id(22)));
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.status.ends_with("look, then x"), "{}", app.status);
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::Actions(_)));
    // The user's own removal is no surprise.
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("removed"), "{}", app.status);
    assert!(!rev(&app).moved);
}

/// <tyr-item id="d3b99e58-994f-4f6e-8868-eaccfa1ca5b4" type="unittest">
/// While the groups are looked for the list says so, links are judged one by one, and `R` and `x`
/// on a group say to wait. A link that a key chose stays selected when its group is found, the
/// group opened around it, so that `R` pressed for the link never means the group; one that no
/// key chose gives way to its group.
/// <tyr-link type="verifies" target="a83a9c4c-fe7d-4504-b564-0512f58c5bb7"></tyr-link>
/// <tyr-link type="verifies" target="7d01b5d0-4365-4961-b7b2-ae4a56ca4d06"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_chosen_stays_when_groups_are_found() {
    let Some(d) = plant() else { return };
    let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some(&req_id(7))).unwrap();
    app.group_wait = Duration::ZERO;
    app.handle_key(key(KeyCode::Char('5')));
    app.load();
    assert!(app.pending());
    assert!(!review_rows(&app).contains(&SMALL.to_string()));
    let s = screen(&app, 160, 30);
    assert!(s.contains("looking for equal changes…"), "{s}");
    let found = Duration::from_secs(120);
    // No key moved yet: the link gives way to its group.
    let mut other = App::new(
        Workspace::open(d.path(), Access::ReadWrite).unwrap(),
        Some(&req_id(0)),
    )
    .unwrap();
    press(&mut other, KeyCode::Char('5'));
    assert_eq!(rev(&other).small(), Some(0));
    app.handle_key(key(KeyCode::Home));
    app.handle_key(key(KeyCode::Down));
    let chosen = rev(&app).current().cloned().unwrap();
    app.group_wait = found;
    app.load();
    assert!(!app.pending());
    let now = rev(&app).current().unwrap();
    assert_eq!(
        (&now.item.id, &now.target.id),
        (&chosen.item.id, &chosen.target.id)
    );
    assert!(now.group.is_some());
    assert!(review_rows(&app)[1].starts_with("v priority"));

    // So does one asked about with `x`, the menu open meanwhile.
    let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
    let mut asked = App::new(ws, Some(&req_id(0))).unwrap();
    asked.group_wait = Duration::ZERO;
    press(&mut asked, KeyCode::Char('5'));
    asked.handle_key(key(KeyCode::Char('x')));
    asked.group_wait = found;
    asked.load();
    press(&mut asked, KeyCode::Char('g'));
    assert!(asked.status.contains("suspect"), "{}", asked.status);

    // After a write the groups are looked for again: those shown answer nothing meanwhile.
    press(&mut app, KeyCode::Left);
    let r = app.rev.as_mut().unwrap();
    r.loading = true;
    for c in ['R', 'x'] {
        app.handle_key(key(KeyCode::Char(c)));
        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.status, tyr_core::api::review::STILL_LOOKING);
    }
}

/// <tyr-item id="b154db05-b24e-4626-b77e-045486be4e3e" type="unittest">
/// `x` on a group offers to judge its links one by one, which opens it at the first, and to leave
/// them suspect, which writes nothing and goes past all of them; an answer to a group that is
/// not the one selected does nothing. In a read-only session the groups are listed and `R` says
/// why it marks none; both answers of `x` stay, since they write nothing.
/// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
/// <tyr-link type="verifies" target="7d01b5d0-4365-4961-b7b2-ae4a56ca4d06"></tyr-link>
/// </tyr-item>
#[test]
fn no_to_a_group() {
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadOnly);
    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.status.contains("read-only"), "{}", app.status);

    press(&mut app, KeyCode::Char('x'));
    let m = menu(&app).clone();
    assert_eq!(m.title, "No: priority: high → essential");
    let rows: Vec<_> = (m.items.iter())
        .map(|i| (i.key, i.label.as_str(), i.blocked.is_none()))
        .collect();
    assert_eq!(
        rows,
        [
            ('o', "judge them one by one", true),
            ('g', "leave them suspect and go on", true)
        ]
    );
    press(&mut app, KeyCode::Char('o'));
    let l = rev(&app).current().unwrap();
    assert_eq!(
        (l.item.name(), l.target.name()),
        ("00000010".into(), "R-0".into())
    );
    // Open, going on leaves its links out too.
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(
        app.status,
        "8 links stay suspect: priority: high → essential"
    );
    let r = rev(&app);
    assert_eq!(r.groups[r.small().unwrap()].words, "key");

    press(&mut app, KeyCode::Char('x'));
    let Mode::Actions(m) = &mut app.mode else {
        panic!("{}", app.status)
    };
    m.no = Some(app::Judging::Group("0123456789abcdef".into()));
    press(&mut app, KeyCode::Char('o'));
    assert!(
        app.status.contains("another group is selected"),
        "{}",
        app.status
    );
    assert!(rev(&app).small().is_some());
}

/// <tyr-item id="26762422-b885-4d8a-b54c-306bf1cd1a08" type="unittest">
/// `f` in Review narrows its list to the links written in items of a type, in a folder or in a
/// document, each named with how many there are, or in items a query finds; the title says how
/// many of all are shown and where. The groups are those of the links shown: marking one
/// marks no link left out. `F` shows all links again, and so does opening a link that is left
/// out. A query with a mistake stays open with what is wrong.
/// <tyr-link type="verifies" target="44870a72-f64a-4d6e-820b-4160811d6777"></tyr-link>
/// </tyr-item>
#[test]
fn the_list_is_narrowed() {
    let Some(d) = plant() else { return };
    let mut app = open_in(d.path(), Access::ReadWrite);
    press(&mut app, KeyCode::Char('f'));
    let Mode::Narrow(p) = &app.mode else {
        panic!("{}", app.status)
    };
    let labels: Vec<_> = p.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels[1..],
        [
            "Type: check (4 links)",
            "Type: test (7 links)",
            "Folder: tests/pump/ (4 links)",
            "Document: tests/a.md (7 links)",
            "Document: tests/pump/b.md (4 links)",
        ]
    );
    typed(&mut app, "folder pump");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "4 of 11 links to review, in tests/pump/");
    app.status.clear();
    let s = screen(&app, 160, 30);
    assert!(
        s.contains("╭ 4 of 11 links to review, in tests/pump/ ─"),
        "{s}"
    );
    assert!(s.contains("F show all"), "{s}");
    assert_eq!(review_rows(&app), [SMALL, "> priority: high → essential 4"]);
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("reviewed 4 links to 4 items"),
        "{}",
        app.status
    );
    assert_eq!(waiting(d.path()), 7);
    let s = screen(&app, 160, 30);
    assert!(
        s.contains("Nothing to review in tests/pump/. F shows all 7."),
        "{s}"
    );

    let (item, target) = (test_id(16), req_id(0));
    let (action, note) = app.open_in_review(&item, "verifies", &target);
    assert_eq!((action, note), (Action::Load, None));
    app.load();
    assert!(rev(&app).narrow.is_none());
    assert_eq!(rev(&app).current().unwrap().item.id, item);

    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "type ==");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(&app.mode, Mode::Filter(f) if f.error.is_some()));
    typed(&mut app, " \"check\"");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "0 of 7 links to review, found by type == \"check\""
    );
    press(&mut app, KeyCode::Char('F'));
    assert_eq!(
        (app.status.as_str(), rev(&app).links.len()),
        ("7 links to review", 7)
    );
    press(&mut app, KeyCode::Char('F'));
    assert!(
        app.status.starts_with("all links are shown"),
        "{}",
        app.status
    );
}

/// <tyr-item id="5882660a-5f01-4dde-8c88-76089c43cf04" type="unittest">
/// The item focused leads into the list with groups: `5` selects the closed group that holds its
/// link, an agent's request or `space` `r` the link itself, its group opened. Back from another
/// perspective the group left selected is selected again. A click selects a group, a second
/// one opens it.
/// <tyr-link type="verifies" target="a83a9c4c-fe7d-4504-b564-0512f58c5bb7"></tyr-link>
/// </tyr-item>
#[test]
fn ways_into_the_groups() {
    let Some(d) = plant() else { return };
    let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
    let mut app = App::new(ws, Some(&test_id(20))).unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).small(), Some(1), "{:?}", review_rows(&app));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).small(), Some(0));
    // Also after a rescan meanwhile.
    press(&mut app, KeyCode::Char('1'));
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(rev(&app).small(), Some(0));

    press(&mut app, KeyCode::Char('1'));
    app.focus_key_for_test(&test_id(21));
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(rev(&app).current().unwrap().item.id, test_id(21));
    assert_eq!(rev(&app).rows[2], Row::Small(1));

    let click = |app: &mut App, row: usize| {
        screen(app, 160, 30);
        let at = app.hits.borrow().left.unwrap().0;
        app.handle_mouse(ratatui::crossterm::event::MouseEvent {
            kind: ratatui::crossterm::event::MouseEventKind::Down(
                ratatui::crossterm::event::MouseButton::Left,
            ),
            column: at.x + 5,
            row: at.y + row as u16,
            modifiers: KeyModifiers::NONE,
        });
        app.load();
    };
    click(&mut app, 1);
    assert_eq!((rev(&app).small(), rev(&app).is_open(0)), (Some(0), false));
    click(&mut app, 1);
    assert!(rev(&app).is_open(0));
}
