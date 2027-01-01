//! Tests of what Review shows beside its list (`ui/review.rs`) and of its second answer.

use super::*;

const MODEL: &str = "\
version: 1
name: Kettle
id: kettle
field_types:
  - {name: prio, type: enum, values: [must, should]}
items:
  - name: requirement
    files: [markdown]
    fields:
      - {name: key, type: string, required: true, unique: true, show: true}
      - {name: priority, type: prio}
      - {name: tags, type: string, multiple: true}
      - {name: acceptance, type: markdown}
      - {name: rationale, type: text}
      - {name: status, type: string, suspect: false}
  - {name: unittest, files: [cpp, py]}
  - {name: decision, files: [markdown]}
links:
  - {name: verifies, from: unittest, to: requirement, direction: up, review: true}
  - {name: concerns, from: decision, to: requirement, direction: up}
";

const K7: &str = "77777777-7777-4777-8777-777777777777";
const BOIL: &str = "b0110001-0000-4000-8000-000000000000";
const PROFILE: &str = "b0110002-0000-4000-8000-000000000000";
const POWER: &str = "b0110003-0000-4000-8000-000000000000";

/// A test in a comment of `mark`, linked to K-7.
fn test_item(mark: &str, id: &str, title: &str) -> String {
    format!(
        "{mark} <tyr-item id=\"{id}\" type=\"unittest\">\n{mark} {title}\n\
         {mark} <tyr-link type=\"verifies\" target=\"{K7}\"/>\n{mark} </tyr-item>\n"
    )
}

/// A project whose requirement K-7 three tests verify and a decision concerns, all reviewed
/// and, with `vcs`, committed; then K-7's text, acceptance and priority change, and
/// `POWER`'s link is reviewed again. `None` without git where it is asked for.
fn kettle(vcs: bool) -> Option<(tempfile::TempDir, App)> {
    let d = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| std::fs::write(d.path().join(file), text).unwrap();
    let vcs_line = if vcs { "vcs: git\n" } else { "" };
    write("tyr-model.yaml", &format!("{MODEL}{vcs_line}"));
    let requirement = format!(
        "```xml tyr\n<tyr-item id=\"{K7}\" type=\"requirement\" priority=\"should\" \
         tags=\"a, b\" status=\"draft\">\n```\n\n### Hold a profile\n\n\
         The kettle shall hold up to 8 steps.\n\n\
         After a power cut it shall go on with the step it was in.\n\n```xml tyr\n\
         <tyr-field name=\"key\">K-7</tyr-field>\n\
         <tyr-field name=\"acceptance\">\n- 8 steps: each within 2 °C.\n- Power off for 9 s.\n</tyr-field>\n\
         <tyr-field name=\"rationale\">\nTea and baby food need steps held very close.\n</tyr-field>\n\
         </tyr-item>\n```\n\n\
         ```xml tyr\n<tyr-item id=\"dec10000-0000-4000-8000-000000000001\" type=\"decision\">\n```\n\n\
         ### Eight steps are enough\n\nSee above.\n\n```xml tyr\n\
         <tyr-link type=\"concerns\" target=\"{K7}\"/>\n</tyr-item>\n```\n"
    );
    write("kettle.md", &requirement);
    let steps: String = (0..30).map(|i| format!("  step({i});\n")).collect();
    let cpp = test_item("//", BOIL, "Holds each step")
        + "TEST(Profile, HoldsEachStep) {\n"
        + &steps
        + "}\n\nTEST(Other, NotShown) {}\n";
    write("boil.cpp", &cpp);
    let py = test_item("#", PROFILE, "A whole profile")
        + "@slow\ndef test_whole():\n    assert step() == 3\n\ndef not_shown():\n    pass\n\n"
        + &test_item("#", POWER, "Goes on after a power cut")
        + "\ndef test_power():\n    pass\n";
    write("power.py", &py);
    let review = |item: &str| {
        let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![item.into()],
            ..Default::default()
        };
        tyr_core::api::review::run(&mut ws, &args).unwrap();
    };
    review(".");
    if vcs {
        if !git(d.path(), &["init", "-q"]) {
            eprintln!("git is not installed: skipped");
            return None;
        }
        assert!(git(d.path(), &["add", "-A"]));
        assert!(git(d.path(), &["commit", "-qm", "First"]));
    }
    let mut text = std::fs::read_to_string(d.path().join("kettle.md")).unwrap();
    for (from, to) in [
        ("up to 8 steps", "up to 12 steps"),
        (
            "- 8 steps: each within 2 °C.",
            "- 12 steps: each within 1 °C.",
        ),
        ("priority=\"should\"", "priority=\"must\""),
        ("tags=\"a, b\"", "tags=\"a, c\""),
    ] {
        assert!(text.contains(from), "no '{from}'");
        text = text.replacen(from, to, 1);
    }
    write("kettle.md", &text);
    review(POWER);
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let app = App::new(ws, Some(BOIL)).unwrap();
    Some((d, app))
}

/// The text of the pane whose title holds `title`, its rows without the edges.
fn pane(s: &str, title: &str) -> Vec<String> {
    let rows: Vec<Vec<char>> = s.lines().map(|l| l.chars().collect()).collect();
    let (top, left) = (rows.iter().enumerate())
        .find_map(|(y, row)| {
            let line: String = row.iter().collect();
            let at = line.find(title)?;
            let before = line[..at].chars().count();
            Some((y, row[..before].iter().rposition(|c| *c == '╭')?))
        })
        .unwrap_or_else(|| panic!("no pane '{title}':\n{s}"));
    (rows[top + 1..].iter())
        .take_while(|r| r.get(left) == Some(&'│'))
        .map(|r| {
            let rest = &r[left + 1..];
            let end = rest.iter().position(|c| *c == '│').unwrap_or(rest.len());
            // The bar between two versions side by side is no edge.
            let end = match rest.iter().rposition(|c| *c == '│') {
                Some(last) if last > end => last,
                _ => end,
            };
            rest[..end]
                .iter()
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn at(rows: &[String], what: &str) -> usize {
    (rows.iter().position(|r| r.contains(what)))
        .unwrap_or_else(|| panic!("no '{what}' in\n{}", rows.join("\n")))
}

/// <tyr-item id="3cb80899-950f-4cd0-8547-9dff14c2be39" type="unittest">
/// Review shows what is judged on one screen: the item with its file and the code below its
/// comment, in C++ and Python, at most 20 lines and none below a blank line; its target with
/// what changed, a changed list with the values it has now, then under "unchanged since the
/// review" every other field whole, one that is no part of a review marked so and the key
/// left to the title, then the other links with their titles and states, a reviewed one with
/// the commit that recorded it where the titles keep room, those of the type judged first. The
/// footer asks whether it still holds.
/// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn both_sides_are_shown_whole() {
    let Some((d, mut app)) = kettle(true) else {
        return;
    };
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 160, 80);
    let item = pane(&s, " b0110001  verifies → K-7 ");
    assert_eq!(item[0], "unittest  boil.cpp", "{s}");
    assert_eq!(item[1], "Holds each step");
    assert_eq!(item[3], "Below the comment (boil.cpp:5):", "{s}");
    assert_eq!(item[4], "  TEST(Profile, HoldsEachStep) {");
    assert_eq!(at(&item, "step(18);"), 23, "{s}");
    assert_eq!(item[24], "  … 12 more lines (2: the whole file)");
    let k7 = pane(&s, " K-7 since ");
    assert_eq!(k7[0], "requirement  Hold a profile", "{s}");
    let order = [
        "Text",
        "up to 12 steps",
        "acceptance",
        "each within 1 °C",
        "Fields",
        "~ priority: should → must",
        "~ tags: +c -b  (now: a, c)",
        "As it is now, unchanged since the review",
        "  rationale:",
        "    Tea and baby food need steps held very close.",
        "  status: draft (not part of the review)",
        "Other links to K-7 (3)",
        "  verifies ← b0110002  A whole profile",
        "  concerns ← dec10000  Eight steps are enough",
    ];
    let rows: Vec<usize> = order.iter().map(|o| at(&k7, o)).collect();
    assert!(rows.is_sorted(), "{rows:?}\n{s}");
    let unchanged = &k7[at(&k7, "As it is now")..];
    for shown in ["priority", "acceptance", "K-7</", "key"] {
        assert!(!unchanged.iter().any(|l| l.contains(shown)), "{shown}: {s}");
    }
    assert!(k7[at(&k7, "A whole profile")].ends_with("suspect"), "{s}");
    assert!(
        k7[at(&k7, "after a power cut  ")].ends_with("reviewed, not in a commit yet"),
        "{s}"
    );
    assert!(
        k7[at(&k7, "Eight steps")].trim_end().ends_with("enough"),
        "{s}"
    );
    let foot = s.lines().last().unwrap();
    assert!(
        foot.starts_with(" Does it still hold?  R mark reviewed"),
        "{foot}"
    );

    // The Python test: its decorator and body, nothing of the next function.
    press(&mut app, KeyCode::Down);
    let s = screen(&app, 160, 80);
    let item = pane(&s, " b0110002  verifies → K-7 ");
    let code = at(&item, "Below the comment (power.py:5):");
    assert_eq!(
        item[code + 1..code + 4],
        ["  @slow", "  def test_whole():", "      assert step() == 3"]
    );
    assert!(!s.contains("not_shown"), "{s}");

    // Committed, the row names the commit; a narrow pane keeps the title instead.
    assert!(git(d.path(), &["commit", "-qam", "Second"]));
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, Some(BOIL)).unwrap();
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 160, 80);
    let k7 = pane(&s, " K-7 since ");
    let row = &k7[at(&k7, "after a power cut  ")];
    let (_, said) = row.split_once("reviewed, recorded ").expect(row);
    let (day, commit) = said.split_once(" in ").unwrap();
    assert_eq!((day.len(), commit.len()), (10, 8), "{row}");
    let s = screen(&app, 80, 80);
    let k7 = pane(&s, " K-7 since ");
    let row = &k7[at(&k7, "after a power cut  ")];
    assert!(row.ends_with("reviewed"), "{s}");
}

/// <tyr-item id="7ee3ff94-4708-4606-adfa-23e411a8d53d" type="unittest">
/// Without version control, and for a link never reviewed, Review shows the whole target as
/// it is now under the reason, claiming nothing of what changed, with the other links to it;
/// a test above a blank line shows no code. Of more than ten other links ten are named and
/// the rest counted.
/// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
/// </tyr-item>
#[test]
fn a_target_that_is_not_compared_is_whole() {
    use tyr_core::api::review::{NEVER, NO_VCS};
    let (d, mut app) = kettle(false).unwrap();
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 160, 80);
    let k7 = pane(&s, " K-7  rendered (v)");
    assert_eq!(k7[1], NO_VCS, "{s}");
    let order = [
        "As it is now",
        "up to 12 steps",
        "Acceptance:",
        "12 steps: each within 1 °C.",
        "Rationale:",
        "Priority: must",
        "Status: draft (not part of the review)",
        "Other links to K-7 (3)",
    ];
    let rows: Vec<usize> = order.iter().map(|o| at(&k7, o)).collect();
    assert!(rows.is_sorted(), "{rows:?}\n{s}");
    assert!(!s.contains("unchanged since"), "{s}");
    assert!(
        k7[at(&k7, "after a power cut  ")].ends_with(" reviewed"),
        "{s}"
    );

    // Twelve more tests, never reviewed; the last one is judged.
    let more: String = (10..22)
        .map(|i| {
            let id = format!("c01100{i}-0000-4000-8000-000000000000");
            test_item("#", &id, &format!("More {i}")) + "\n"
        })
        .collect();
    std::fs::write(d.path().join("more.py"), more).unwrap();
    app.reload().unwrap();
    app.load();
    press(&mut app, KeyCode::End);
    let s = screen(&app, 160, 80);
    let item = pane(&s, " c0110021  verifies → K-7 ");
    assert_eq!(item[1], "More 21", "{s}");
    assert!(!s.contains("Below the comment"), "{s}");
    let k7 = pane(&s, " K-7  rendered (v)");
    assert_eq!(k7[1], NEVER, "{s}");
    let from = at(&k7, "Other links to K-7 (15)");
    assert_eq!(k7[from + 11], "  and 5 more", "{s}");
    assert!(
        s.contains("Does it hold?") && !s.contains("still hold"),
        "{s}"
    );
}

/// <tyr-item id="9db64b2d-2bf9-4283-978a-3cdf670dc3db" type="unittest">
/// Review on narrow screens: at 100 columns the list stands beside the panes, at 70 above
/// them in full width and five rows high; a row names the item and its title, the link's type
/// gives way first; what is out of sight is counted at each pane's lower edge, with the place
/// in the list, and PgDn brings the target's rest. No line is cut without `…`, and t hides the
/// list.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn review_on_narrow_screens() {
    let Some((d, mut app)) = kettle(true) else {
        return;
    };
    let more: String = (10..50)
        .map(|i| {
            let id = format!("c01100{i}-0000-4000-8000-000000000000");
            let title = format!("More {i} about what the kettle does when it is told to hold");
            test_item("#", &id, &title) + "\n"
        })
        .collect();
    std::fs::write(d.path().join("more.py"), more).unwrap();
    app.reload().unwrap();
    app.fit(70);
    press(&mut app, KeyCode::Char('5'));
    let lines = |s: &str| s.lines().map(str::to_string).collect::<Vec<_>>();

    let s = screen(&app, 100, 30);
    let list = lines(&s);
    assert!(list[1].starts_with("╭ 42 links to review ───────"), "{s}");
    assert!(list[3].starts_with("│▶ b0110001 Holds each step"), "{s}");
    assert!(list[1].contains("╮╭ b0110001  verifies → K-7"), "{s}");
    assert!(
        s.contains("K-7 since ") && !s.contains("the reviewed version"),
        "{s}"
    );
    assert!(s.contains("lines (z W)"), "{s}");

    let s = screen(&app, 70, 40);
    let rows = lines(&s);
    assert!(rows[3].starts_with("│▶ b0110001 Holds each step"), "{s}");
    assert!(rows[3].ends_with("verifies│"), "{s}");
    assert!(rows[5].ends_with(" 1 of 42  ▼ 40 more ╯"), "{s}");
    assert!(rows[6].starts_with("╭ b0110001  verifies → K-7 ─"), "{s}");
    assert!(s.contains(" more lines (tab) ╯"), "{s}");
    assert!(s.contains(" more lines (PgDn) ╯"), "{s}");
    assert!(rows.iter().all(|r| r.chars().count() <= 70), "{s}");
    let foot = rows.last().unwrap();
    assert!(foot.starts_with(" Still holds?  R mark reviewed"), "{foot}");
    assert!(
        foot.contains("tab item") && foot.ends_with("? help"),
        "{foot}"
    );
    // To the target's end.
    for _ in 0..10 {
        press(&mut app, KeyCode::PageDown);
        screen(&app, 70, 40);
    }
    let s = screen(&app, 70, 40);
    assert!(s.contains("  and 33 more"), "{s}");
    assert!(s.contains(" ▲ "), "{s}");

    // In the middle of the list a row on each side is seen, at its end none is below.
    for _ in 0..20 {
        press(&mut app, KeyCode::Down);
        screen(&app, 70, 40);
    }
    let s = screen(&app, 70, 40);
    let rows = lines(&s);
    assert!(rows[3].starts_with("│▶ "), "{s}");
    assert!(
        rows[2].contains(" → K-7 More ") && rows[2].ends_with("…│"),
        "{s}"
    );
    assert!(rows[5].contains(" 21 of 42  ▼ 20 more "), "{s}");
    press(&mut app, KeyCode::End);
    let s = screen(&app, 70, 40);
    let rows = lines(&s);
    assert!(rows[4].starts_with("│▶ "), "{s}");
    assert!(rows[5].contains(" 42 of 42  ▲ 39 more "), "{s}");
    press(&mut app, KeyCode::Char('t'));
    assert!(!screen(&app, 70, 40).contains("links to review"));
}

/// <tyr-item id="7903a7b1-3926-473c-8a06-40622aed1839" type="unittest">
/// `x` in Review offers what to do about a link that does not hold: its item's title or text,
/// the target, pointing the link at another item, taking it out, or going on; each opens the action that exists, the
/// target's in Browse, from where Esc comes back to the same link, and the question which link
/// to remove stands at the one judged. Going on writes nothing, says that the link stays
/// suspect and selects the next one, at the last one says so. Esc closes the menu.
/// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn no_offers_what_to_do() {
    let (d, mut app) = kettle(false).unwrap();
    let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    let files = || [read("boil.cpp"), read("power.py"), read("kettle.md")];
    let before = files();
    press(&mut app, KeyCode::Char('5'));
    press(&mut app, KeyCode::Char('x'));
    let m = menu(&app).clone();
    assert_eq!(m.title, "No: b0110001 verifies → K-7");
    let rows: Vec<(char, &str)> = (m.items.iter())
        .map(|i| (i.key, i.label.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ('T', "change the title of b0110001"),
            ('e', "change the text of b0110001"),
            ('C', "change K-7"),
            ('i', "point the link at another item"),
            ('x', "remove the link, which ends this trace"),
            ('g', "leave it suspect and go on"),
        ]
    );
    assert!(m.items.iter().all(|i| i.blocked.is_none()));
    assert!(screen(&app, 70, 30).contains("remove the link, which ends this trace"));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));

    // Go on: the next link, then the last one; no byte written.
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(app.status, "b0110001 verifies → K-7 stays suspect");
    assert_eq!(rev(&app).current().unwrap().item.name(), "b0110002");
    assert!(screen(&app, 160, 40).contains("def test_whole"));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(
        app.status,
        "b0110002 verifies → K-7 stays suspect; it is the last one"
    );
    assert_eq!(files(), before);
    assert_eq!(rev(&app).links.len(), 2);

    // The text, in the editor, at the item.
    press(&mut app, KeyCode::Char('x'));
    match app.handle_key(key(KeyCode::Char('e'))) {
        Action::Edit(path, line, _) => assert!(path.ends_with("power.py") && line == 1),
        a => panic!("{a:?}"),
    }
    // The title.
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('T'));
    assert!(screen(&app, 160, 40).contains("Title of b0110002"));
    press(&mut app, KeyCode::Esc);

    // The target's own actions, in Browse; back at the same link.
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('C'));
    assert_eq!(app.perspective, super::app::Perspective::Browse);
    assert_eq!(menu(&app).title, "Actions for K-7");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.perspective, super::app::Perspective::Review);
    assert_eq!(rev(&app).current().unwrap().item.name(), "b0110002");

    // Taking the link out: the one judged is chosen among the item's links.
    let other = "0ec10000-0000-4000-8000-000000000001";
    let two = read("power.py").replacen(
        "# <tyr-link",
        &format!("# <tyr-link type=\"verifies\" target=\"{other}\" reviewed=\"v2:sha256:00000000\"/>\n# <tyr-link"),
        1,
    );
    std::fs::write(d.path().join("power.py"), two).unwrap();
    let more = format!(
        "\n```xml tyr\n<tyr-item id=\"{other}\" type=\"requirement\">\n```\n\n### Another\n\nIt shall.\n\n\
         ```xml tyr\n<tyr-field name=\"key\">K-8</tyr-field>\n</tyr-item>\n```\n"
    );
    std::fs::write(d.path().join("kettle.md"), read("kettle.md") + &more).unwrap();
    app.reload().unwrap();
    app.load();
    let l = rev(&app).current().unwrap();
    assert_eq!(
        (l.item.name(), l.target.name()),
        ("b0110002".into(), "K-7".into())
    );
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('x'));
    let Mode::Wizard(w) = &app.mode else {
        panic!("{}", app.status)
    };
    let app::Prompt::Pick(p) = &w.prompt else {
        panic!("no choice")
    };
    assert_eq!((p.options.len(), p.selected), (2, 1));
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("removed verifies K-7"),
        "{}",
        app.status
    );
    assert!(read("power.py").contains(other));
    app.load();
    assert!(!review_rows(&app).contains(&"b0110002 verifies K-7".to_string()));
}

/// <tyr-item id="d447f1a3-3583-404b-9fc0-b0802310c243" type="unittest">
/// In a read-only session `x` in Review offers going on alone, selected at once; the other
/// answers say why not. A target in another project is not changed from here either, and a
/// link never reviewed is left unreviewed. With nothing to review `x` says so.
/// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
/// </tyr-item>
#[test]
fn no_where_nothing_may_be_written() {
    let (d, _) = kettle(false).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, Some(BOIL)).unwrap();
    press(&mut app, KeyCode::Char('5'));
    press(&mut app, KeyCode::Char('x'));
    let m = menu(&app).clone();
    let free: Vec<char> = (m.items.iter().filter(|i| i.blocked.is_none()))
        .map(|i| i.key)
        .collect();
    assert_eq!((free, m.selected), (vec!['g'], 5));
    press(&mut app, KeyCode::Char('x'));
    assert!(app.status.contains("read-only"), "{}", app.status);
    press(&mut app, KeyCode::Enter);
    assert_eq!(rev(&app).current().unwrap().item.name(), "b0110002");

    let (d, mut app) = example();
    press(&mut app, KeyCode::Char('5'));
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.status, "nothing to review");
    let sys = d.path().join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sys).unwrap();
    let start = text.find(" reviewed=\"").unwrap();
    let end = start + 11 + text[start + 11..].find('"').unwrap() + 1;
    std::fs::write(&sys, format!("{}{}", &text[..start], &text[end..])).unwrap();
    app.reload().unwrap();
    app.load();
    let l = rev(&app).current().unwrap();
    assert!(
        l.target.project.is_some() && l.state == "unreviewed",
        "{l:?}"
    );
    press(&mut app, KeyCode::Char('x'));
    let m = menu(&app);
    assert_eq!(m.items[5].label, "leave it unreviewed and go on");
    let why = m.items[2].blocked.as_deref().unwrap();
    assert!(why.contains("belongs to project"), "{why}");
}

/// <tyr-item id="2f6b0c1e-93d4-4a57-8e0b-6c1d7f4a9b25" type="unittest">
/// `x` typed right after `R`, before the list is read again, opens no menu on the link just
/// marked: it says that the list is still read. An answer to a link that is not the one
/// selected any more does nothing and says so. The question which link to remove names the
/// item.
/// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
/// </tyr-item>
#[test]
fn no_is_about_the_link_it_was_asked_of() {
    let (d, mut app) = kettle(false).unwrap();
    let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    press(&mut app, KeyCode::Char('5'));
    // Both keys waiting: nothing is loaded between them.
    app.handle_key(key(KeyCode::Char('R')));
    let marked = [read("boil.cpp"), read("power.py")];
    app.handle_key(key(KeyCode::Char('x')));
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.status, tyr_core::api::review::STILL_READING);
    app.load();
    assert_eq!(rev(&app).current().unwrap().item.name(), "b0110002");

    press(&mut app, KeyCode::Char('x'));
    let Mode::Actions(m) = &mut app.mode else {
        panic!("{}", app.status)
    };
    let Some(app::Judging::Link(asked)) = &mut m.no else {
        panic!("{:?}", m.no)
    };
    asked.0 = BOIL.into();
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.status.contains("another link"), "{}", app.status);
    assert_eq!([read("boil.cpp"), read("power.py")], marked);

    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('x'));
    let s = screen(&app, 100, 30);
    assert!(s.contains("Remove which link of b0110002?"), "{s}");
}

/// <tyr-item id="5d0e8a37-1c62-4f9b-b7a4-e83f20c9d416" type="unittest">
/// In Review a derived field stands under "As it is now", not among what is unchanged since
/// the review: a comparison does not look at it. Wide characters and tabs in a text, a field,
/// a title and the list are wrapped or cut with `…` by the columns they take, nothing lost.
/// The next change is scrolled to where it stands, also below a title of several rows.
/// <tyr-link type="verifies" target="8c7cc733-6577-44b2-829e-c58c93ba566a"></tyr-link>
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn derived_fields_wide_characters_and_long_titles() {
    let edit = |d: &tempfile::TempDir, file: &str, from: &str, to: &str| {
        let path = d.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(path, text.replacen(from, to, 1)).unwrap();
    };
    // Not compared: every field and the text as they are now.
    let (d, mut app) = kettle(false).unwrap();
    let wide = "温度を保つ".repeat(12);
    let tea = "Tea and baby food";
    edit(&d, "kettle.md", tea, &format!("{wide}終\n\ta\tb\n{tea}"));
    edit(&d, "boil.cpp", "Holds each step", &format!("{wide}了"));
    app.reload().unwrap();
    app.load();
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 100, 80);
    let k7 = pane(&s, " K-7  rendered");
    assert!(k7.iter().any(|l| l.contains('終')), "{s}");
    assert!(k7.iter().any(|l| l.ends_with("a    b")), "{s}");
    let item = pane(&s, " b0110001  verifies");
    assert!(item.iter().any(|l| l.contains('了')), "{s}");
    let list = pane(&s, " 3 links to review ");
    let row = &list[at(&list, "▶ b0110001")];
    assert!(row.contains('…'), "{s}");

    let Some((d, mut app)) = kettle(true) else {
        return;
    };
    let status = "      - {name: status, type: string, suspect: false}\n";
    let level = "      - {name: level, derive: \"{priority}!\"}\n";
    edit(&d, "tyr-model.yaml", status, &format!("{status}{level}"));
    let title = format!("### Hold a profile {}", "very long ".repeat(40));
    edit(&d, "kettle.md", "### Hold a profile", title.trim_end());
    app.reload().unwrap();
    app.load();
    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 100, 80);
    let k7 = pane(&s, " K-7 since ");
    let same = at(&k7, "unchanged since the review");
    let now = at(&k7, "level = must!");
    assert_eq!(k7[now - 1], "As it is now", "{s}");
    assert!(same < now, "{s}");

    screen(&app, 100, 24);
    press(&mut app, KeyCode::Char('n'));
    let s = screen(&app, 100, 24);
    let first = &pane(&s, " K-7 since ")[0];
    assert!(first.starts_with("- Hold a profile"), "{s}");
}

/// <tyr-item id="d901e68c-f042-48c3-8eae-3e152b5da9ef" type="unittest">
/// At a link into another project whose copy is not the version the model names, Review asks to
/// get that version, and not whether the link still holds.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_into_another_version_asks_for_it() {
    let top = tempfile::tempdir().unwrap();
    let (lib, app) = (top.path().join("lib"), top.path().join("app"));
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    let markdown = "files:\n  - {name: markdown, tags: hidden}\n";
    let model = format!("id: x/lib\nvcs: git\n{markdown}items:\n  - {{name: need}}\n");
    std::fs::write(lib.join("tyr-model.yaml"), model).unwrap();
    let need = format!("<tyr-item id=\"{K7}\" type=\"need\">\nStop.\n</tyr-item>\n");
    std::fs::write(lib.join("n.md"), &need).unwrap();
    if !git(&lib, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert!(git(&lib, &["add", "-A"]) && git(&lib, &["commit", "-qm", "First"]));
    assert!(git(&lib, &["tag", "v1"]));
    std::fs::write(lib.join("n.md"), "Empty.\n").unwrap();
    std::fs::write(lib.join("m.md"), &need).unwrap();
    let test = format!(
        "<tyr-item id=\"{BOIL}\" type=\"test\">\nTry.\n<tyr-link type=\"verifies\" target=\"{K7}\" project=\"x/lib\"/>\n</tyr-item>\n"
    );
    std::fs::write(app.join("t.md"), test).unwrap();
    for (version, asks) in [
        (
            ", version: v1",
            "First get the version of its project that the model names",
        ),
        ("", "Does it hold?"),
    ] {
        let model = format!(
            "id: x/app\nexternals:\n  - {{id: x/lib, path: ../lib{version}}}\n{markdown}\
             items:\n  - {{name: test}}\nlinks:\n  \
             - {{name: verifies, from: test, to: 'x/lib:need', review: true}}\n"
        );
        std::fs::write(app.join("tyr-model.yaml"), model).unwrap();
        let ws = Workspace::open(&app, tyr_core::api::Access::ReadWrite).unwrap();
        let mut app = App::new(ws, Some(BOIL)).unwrap();
        press(&mut app, KeyCode::Char('5'));
        let s = screen(&app, 160, 30);
        let foot = s.lines().last().unwrap();
        assert!(foot.contains(asks), "{version}: {s}");
    }
}

/// <tyr-item id="9d02a0cd-28fd-4255-a2e8-c19e9d6edce2" type="unittest">
/// `space` `W` lists the reviewed links of the focused item, each with the commit of its review,
/// and `Enter` goes to the item at the other end; it says first that it reads, and why it
/// cannot be asked of an item without one. In Review with nothing to review `Enter` lists the
/// project's, and with a link waiting it goes to the item as before. Nobody is named.
/// <tyr-link type="verifies" target="cbaa4231-c517-4365-84c4-499cccd8a92a"></tyr-link>
/// </tyr-item>
#[test]
fn reviewed_links_are_listed_when_asked() {
    let Some((d, mut app)) = kettle(true) else {
        return;
    };
    app.focus = app.ws.resolve_any(BOIL).ok();
    press(&mut app, KeyCode::Char(' '));
    let s = screen(&app, 120, 50);
    assert!(
        s.contains("none of its links has a review that stands"),
        "{s}"
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('5'));
    press(&mut app, KeyCode::Enter);
    assert!(!matches!(app.mode, Mode::LinkPicker(_)), "a link waits");

    // Everything judged and committed: nothing waits.
    let args = tyr_core::api::review::ReviewArgs {
        items: vec![".".into()],
        ..Default::default()
    };
    let mut ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    tyr_core::api::review::run(&mut ws, &args).unwrap();
    assert!(git(d.path(), &["commit", "-qam", "Judged"]));
    let mut app = App::new(ws, Some(BOIL)).unwrap();
    let target = app.ws.resolve_any(K7).unwrap();
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.pending(), "nothing is read until asked");
    let asked = app.handle_key(key(KeyCode::Char('W')));
    assert!(
        asked == Action::Load && app.status.contains("Reading"),
        "{}",
        app.status
    );
    app.load();
    let s = screen(&app, 160, 40);
    assert!(s.contains("1 reviewed link"), "{s}");
    assert!(s.contains("verifies → "), "{s}");
    assert!(s.contains("recorded 20") && s.contains(" in "), "{s}");
    assert!(s.contains(tyr_core::api::review::when::NOT_WHO), "{s}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Some(target));

    // Of the target: the tests that verify it.
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('W'));
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("verifies ← ") && !s.contains("verifies → "),
        "{s}"
    );
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('5'));
    let s = screen(&app, 160, 40);
    assert!(s.contains("enter: show reviewed links"), "{s}");
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 160, 40);
    assert!(
        s.contains("reviewed links") && s.contains("verifies → "),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert_ne!(app.focus, Some(target), "the item the link is written in");
    assert_eq!(
        app.perspective,
        app::Perspective::Browse,
        "where it is shown"
    );
}

/// <tyr-item id="a0e46cc8-9ef4-4844-9531-4a991e9aacc8" type="unittest">
/// With nothing to review, the keys that go through the list in Review do nothing and end nothing.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn keys_in_an_empty_review_do_nothing() {
    let (d, _) = example();
    let reviewed = std::fs::read_to_string(d.path().join("tyr-model.yaml")).unwrap();
    assert!(reviewed.contains("review: true"));
    for dir in ["requirements", "src", "tests"] {
        std::fs::remove_dir_all(d.path().join(dir)).unwrap();
    }
    let one = "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"note\">\n\n# One\n\n</tyr-item>\n";
    std::fs::write(d.path().join("a.md"), one).unwrap();
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.perspective, app::Perspective::Review);
    for c in "jkgG,.JK[]".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    for c in [KeyCode::Down, KeyCode::Up, KeyCode::Home, KeyCode::End] {
        press(&mut app, c);
    }
    assert_eq!(app.perspective, app::Perspective::Review);
}

/// <tyr-item id="6b3a29db-a602-4a91-8e45-77cc56155b54" type="unittest">
/// When another changes the target of the link shown, or its own item, and a rescan draws the
/// new text, the next `R` writes nothing and says so, and the one after it marks the link;
/// so it is after each such change, also of another project's target. Nothing is asked after
/// a write made here, after a change of what was not shown, and of another link gone to; a
/// change that a write made here finds on its way is asked about, and one made while the user's
/// editor was open, but for the file it had open.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn a_text_that_changed_while_shown_is_looked_at_again() {
    let sys = "requirements/system/brake.md";
    let sw = "requirements/software/brake-sw.md";
    let (d, mut app) = example();
    let text = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
    edit_later(
        &d,
        sys,
        "when the driver presses",
        "once the driver presses",
    );
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('5'));
    app.load();
    let selected = rev(&app).current().unwrap().clone();
    assert_eq!(selected.target.name(), "SYS-BRK-1");
    let rescan = |app: &mut App, shows: &str| {
        assert!(app.files_changed());
        app.load();
        let s = screen(app, 160, 60);
        assert!(s.contains(shows), "{s}");
    };
    let refused = |app: &mut App, name: &str| {
        let before = text(sw);
        press(app, KeyCode::Char('R'));
        let said = tyr_core::api::review::changed_shown(name);
        assert_eq!(app.status, said);
        assert_eq!(text(sw), before);
        app.load();
        let now = rev(app).current().unwrap();
        assert_eq!(
            (&now.item.id, &now.target.id),
            (&selected.item.id, &selected.target.id)
        );
    };
    edit_later(
        &d,
        sys,
        "once the driver presses",
        "after the driver presses",
    );
    rescan(&mut app, "after the driver");
    refused(&mut app, "SYS-BRK-1");
    edit_later(
        &d,
        sys,
        "after the driver presses",
        "before the driver presses",
    );
    rescan(&mut app, "before the driver");
    refused(&mut app, "SYS-BRK-1");
    edit_later(&d, sw, "within 10 ms[^", "within 90 ms[^");
    rescan(&mut app, "within 90 ms");
    refused(&mut app, "SW-BRK-1");
    // Of both, the target is named.
    edit_later(
        &d,
        sys,
        "before the driver presses",
        "as the driver presses",
    );
    rescan(&mut app, "as the driver");
    edit_later(&d, sw, "within 90 ms[^", "within 80 ms[^");
    rescan(&mut app, "within 80 ms");
    refused(&mut app, "SYS-BRK-1");

    // Found by a write made here of something else, which draws it.
    edit_later(&d, sys, "as the driver presses", "while the driver presses");
    let set = |app: &mut App, name: &str, value: &str| {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('s'));
        typed(app, name);
        press(app, KeyCode::Enter);
        app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        typed(app, value);
        press(app, KeyCode::Enter);
        assert!(app.status.contains(&format!("→ {value}")), "{}", app.status);
        app.load();
    };
    set(&mut app, "status", "draft");
    assert!(screen(&app, 160, 60).contains("while the driver"));
    refused(&mut app, "SYS-BRK-1");

    // Another link gone to says what it says now; what was not shown is no news.
    edit_later(&d, sys, "while the driver presses", "if the driver presses");
    rescan(&mut app, "if the driver");
    press(&mut app, KeyCode::Down);
    app.load();
    assert_ne!(rev(&app).current().unwrap().item.id, selected.item.id);
    press(&mut app, KeyCode::Up);
    app.load();
    assert_eq!(rev(&app).current().unwrap().item.id, selected.item.id);
    // Its own item changed here, in a field that counts.
    set(&mut app, "latency_ms", "20");
    press(&mut app, KeyCode::Char('R'));
    let said = "reviewed SW-BRK-1 refines → SYS-BRK-1";
    assert!(app.status.starts_with(said), "{}", app.status);

    // While your editor has the item's file open: another's change of the target is, yours
    // is not.
    let (d, mut app) = example();
    edit_later(&d, sys, "driver presses", "driver has pressed");
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('5'));
    app.load();
    let at = app.ws.item_ref(app.focus.unwrap()).path.clone();
    assert!(at.ends_with("brake-sw.md"));
    let before = app.before_edit(&at);
    edit_later(&d, sw, "within 10 ms[^", "within 70 ms[^");
    edit_later(
        &d,
        sys,
        "when the driver has pressed",
        "once the driver has pressed",
    );
    app.edited(&before).unwrap();
    app.load();
    press(&mut app, KeyCode::Char('R'));
    let said = tyr_core::api::review::changed_shown("SYS-BRK-1");
    assert_eq!(app.status, said);
    let before = app.before_edit(&at);
    edit_later(&d, sw, "within 70 ms[^", "within 60 ms[^");
    app.edited(&before).unwrap();
    app.load();
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status.starts_with("reviewed SW-BRK-1"),
        "{}",
        app.status
    );

    // Another project's target.
    let (d, mut app) = example();
    let cus = "../brake-customer-reqs/requirements/customer.md";
    edit_later(&d, cus, "150 ms", "120 ms");
    app.reload().unwrap();
    press(&mut app, KeyCode::Char('5'));
    app.load();
    edit_later(&d, cus, "120 ms", "9 s");
    rescan(&mut app, "9 s");
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.status,
        tyr_core::api::review::changed_shown("CUS-BRK-2")
    );
    press(&mut app, KeyCode::Char('R'));
    assert!(
        app.status.starts_with("reviewed SYS-BRK-1"),
        "{}",
        app.status
    );
}
