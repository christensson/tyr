//! Tests of splitting the focused item (`app/split.rs`).

use super::*;
use app::split::{Splitting, Step};
use tyr_core::api::split::pieces::Answer;

const SW: &str = "requirements/software/brake-sw.md";

fn read(d: &Example, file: &str) -> String {
    std::fs::read_to_string(d.path().join(file)).unwrap()
}

/// The files of the example that a split of SW-BRK-1 may write.
fn files(d: &Example) -> [String; 3] {
    [SW, "tests/test_latency.cpp", "tests/test_light.py"].map(|f| read(d, f))
}

fn form(app: &App) -> &Splitting {
    match &app.mode {
        Mode::Split(s) => s,
        _ => panic!("no split is open: {}", app.status),
    }
}

/// An example whose SW-BRK-1 says two things, and its form.
fn split() -> (Example, App) {
    let (d, mut app) = example();
    let was = read(&d, SW);
    let from = was.find("When the pedal sensor").unwrap();
    let to = from + was[from..].find("\n\n").unwrap();
    let text = "It lights the lamp within 10 ms.\nIt logs the time.";
    let now = format!("{}{text}{}", &was[..from], &was[to..]);
    std::fs::write(d.path().join(SW), now).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('S'));
    assert_eq!(form(&app).step, Step::Text, "{}", app.status);
    (d, app)
}

/// The second sentence to the new one, up to the links.
fn to_links(app: &mut App) {
    press(app, KeyCode::Down);
    press(app, KeyCode::Char('n'));
    press(app, KeyCode::Enter);
    typed(app, "Log it");
    press(app, KeyCode::Enter);
    while let Step::Field(_) = form(app).step {
        press(app, KeyCode::Enter);
    }
    assert_eq!(form(app).step, Step::Links);
}

fn editor(app: &mut App, key_: char, change: impl Fn(&str) -> String) {
    let app::Action::SplitText(e) = app.handle_key(super::key(KeyCode::Char(key_))) else {
        panic!("{}", app.status);
    };
    let t = crate::tui::typed_in_editor(&e.name, &e.kept, &e.start, |p| {
        std::fs::write(p, change(&std::fs::read_to_string(p)?))?;
        Ok(())
    });
    app.status = app.split_text(&e, t.unwrap());
}

/// <tyr-item id="eca1deb8-9a18-4339-b4d6-fb90ca7d5615" type="unittest">
/// `space` `S` deals the pieces of the focused item's text and the links to it with one key
/// each, no link answered for beforehand; Shift+Tab goes back with every answer kept. The last
/// page shows both texts, what is taken and how many reviews come, at 160 and 80 columns, and
/// Enter writes it all: each link where it was answered to, the new item in focus, and the core's
/// words in the status line.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_is_dealt_out() {
    let (d, mut app) = split();
    press(&mut app, KeyCode::Enter);
    let why = form(&app).error.clone().unwrap();
    assert_eq!(why, "Say what goes to the new one first");
    to_links(&mut app);
    let n = form(&app).form.links.len();
    assert_eq!(n, 2);
    assert!(form(&app).form.links.iter().all(Option::is_none));
    for w in [160, 80] {
        let s = screen(&app, w, 40);
        for part in [
            "which part is each about?",
            "2 of 2 still to say",
            "verifies",
        ] {
            assert!(s.contains(part), "{w} {part}: {s}");
        }
    }
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('b'));
    // Back to the first question and here again.
    while form(&app).step != Step::Text {
        press(&mut app, KeyCode::BackTab);
    }
    assert_eq!(form(&app).form.title, "Log it");
    assert_eq!(form(&app).form.given[..2], [None, Some(Answer::New)]);
    while form(&app).step != Step::Look {
        press(&mut app, KeyCode::Enter);
    }
    assert_eq!(
        form(&app).form.links,
        [Some(Answer::New), Some(Answer::Both)]
    );
    let key = form(&app).new_name();
    let reviews = form(&app).form.comes();
    let deals = format!("1 link goes to {key}, 1 leads to both.");
    for w in [160, 80] {
        let s = screen(&app, w, 40);
        for part in [
            "SW-BRK-1 keeps",
            "It logs the time.",
            "(to review)",
            "enter: split",
        ] {
            assert!(s.contains(part), "{w} {part}: {s}");
        }
        assert!(s.contains(&deals) && s.contains(&reviews), "{s}");
    }
    let count = form(&app).form.to_review();
    press(&mut app, KeyCode::Enter);
    let said = format!("SW-BRK-1 is split: {key} Log it is new. 1 link went to {key}");
    assert!(app.status.starts_with(&said), "{}", app.status);
    let to = format!("5 Review: {count} links");
    assert!(app.status.contains(&to), "{to}: {}", app.status);
    assert_eq!(focused_key(&app), key);
    let new = app.ws.item(app.focus.unwrap().item).clone();
    let now = files(&d).concat();
    assert_eq!(now.matches(&format!("target=\"{}\"/>", new.id)).count(), 2);
    assert!(new.links.iter().all(|l| l.reviewed.is_none()));
    assert!(new.data.ends_with("It logs the time."), "{}", new.data);
}

/// <tyr-item id="59e65c27-b665-49e2-998a-28334241e10c" type="unittest">
/// After a split `space` `U` on either item takes it back: each file as it was, the item split in
/// focus. The status line names it. Overtaken by a change on disk it stays in the menu, greyed with
/// the file that was changed, at 80 columns too, and is refused with the files as they are; once
/// done, or put back by another program, the menu has it no more.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_is_undone() {
    let (d, mut app) = split();
    let was = files(&d);
    to_links(&mut app);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(form(&app).step, Step::Look);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains("space U: undo the split"),
        "{}",
        app.status
    );
    let split = files(&d);
    assert_ne!(split, was);
    let undo = |app: &mut App, on: &str| {
        app.focus_key_for_test(on);
        press(app, KeyCode::Char(' '));
        let s = [screen(app, 80, 50), screen(app, 160, 50)];
        let offered = s
            .each_ref()
            .map(|s| s.contains("undo the split of SW-BRK-1"));
        assert_eq!(offered[0], offered[1], "{}", s[0]);
        let why = format!("{SW} was changed since");
        let whole = s[0].split_whitespace().collect::<Vec<_>>().join(" ");
        let greyed = s[1].contains(&why);
        assert_eq!(whole.contains("was changed since"), greyed, "{}", s[0]);
        press(app, KeyCode::Char('U'));
        if greyed {
            assert_eq!(app.status, why);
        }
        app.mode = Mode::Browse;
        (offered[0], greyed)
    };
    let new = focused_key(&app);
    let other = format!("{}\n", split[0]);
    std::fs::write(d.path().join(SW), &other).unwrap();
    // Not read yet, and then read.
    undo(&mut app, "SW-BRK-1");
    assert_eq!(read(&d, SW), other);
    app.reload().unwrap();
    assert_eq!(undo(&mut app, "SW-BRK-1"), (true, true));
    assert_eq!(undo(&mut app, &new), (true, true));
    app.undo_split();
    let said = format!("can't be undone any more: {SW} was changed since");
    assert_eq!(app.status, said);
    assert_eq!(read(&d, SW), other);
    // Another program put the file back as it was before the split.
    std::fs::write(d.path().join(SW), &was[0]).unwrap();
    app.reload().unwrap();
    assert_eq!(undo(&mut app, "SW-BRK-1"), (false, false));
    assert_eq!(read(&d, SW), was[0]);
    std::fs::write(d.path().join(SW), &split[0]).unwrap();
    app.reload().unwrap();
    assert_eq!(undo(&mut app, &new), (true, false));
    assert_eq!(files(&d), was, "{}", app.status);
    let said = format!("The split is undone: SW-BRK-1 is as it was, {new} is gone.");
    assert!(app.status.starts_with(&said), "{}", app.status);
    assert_eq!(focused_key(&app), "SW-BRK-1");
    assert_eq!(undo(&mut app, "SW-BRK-1"), (false, false));
}

/// <tyr-item id="045e5e31-cec5-462f-b103-ff1bfc302514" type="unittest">
/// What was answered and typed in a split goes only by the second Escape, any other key goes on
/// with it, and a text written in your editor stays in its file, which is named. A link of a type
/// that is not reviewed has to be answered for before the last page.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_is_left_by_the_second_escape() {
    let (d, mut app) = split();
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    let model = "tyr-model.yaml";
    let text = read(&d, model).replace("review: true", "review: false");
    std::fs::write(d.path().join(model), text).unwrap();
    app.reload().unwrap();
    let before = files(&d);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('S'));
    to_links(&mut app);
    press(&mut app, KeyCode::Enter);
    let why = form(&app).error.clone().unwrap();
    assert!(why.starts_with("Say which part 2 links are about"), "{why}");
    assert!(screen(&app, 80, 30).contains("nothing will ask later"));
    while form(&app).step != Step::Text {
        press(&mut app, KeyCode::BackTab);
    }
    editor(&mut app, 'e', |t| t.replace("It logs", "The software logs"));
    assert!(form(&app).form.takes().starts_with("The software logs"));
    press(&mut app, KeyCode::Esc);
    assert!(screen(&app, 80, 30).contains("Escape again drops what you answered."));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(form(&app).form.answers()[1], Answer::New);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    let file = app.status.split("your text is kept in ").nth(1);
    let file = file.unwrap_or_else(|| panic!("{}", app.status));
    let kept = std::fs::read_to_string(file).unwrap();
    assert!(kept.starts_with("The software logs"), "{kept}");
    std::fs::remove_file(file).unwrap();
    assert_eq!(files(&d), before);
}

/// <tyr-item id="f566320c-6f3f-4e42-9b5a-85b20abb1034" type="unittest">
/// What another program changes while a split is open is not written over: the item or a test
/// changed right before the write refuses it, writing nothing; the form names the changed one,
/// which has to be read, asks for it again and keeps the rest. A change read while the form is
/// open does the same.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_never_writes_over_a_change() {
    let (d, mut app) = split();
    to_links(&mut app);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Enter);
    let file = "tests/test_latency.cpp";
    let links = &form(&app).form.shown.links;
    let link = links.iter().find(|l| l.link.from.file == file).unwrap();
    let id = link.link.from.id.clone();
    // The test says something else by now.
    let now = read(&d, file).replace("a simulated pedal", "a real pedal");
    std::fs::write(d.path().join(file), now).unwrap();
    let theirs = files(&d);
    press(&mut app, KeyCode::Enter);
    assert_eq!(files(&d), theirs);
    let f = &form(&app).form;
    assert!(form(&app).error.is_some() && !f.changed.is_empty());
    assert!(f.waits(&[]).unwrap().starts_with("Read what changed"));
    let k = f
        .shown
        .links
        .iter()
        .position(|l| l.link.from.id == id)
        .unwrap();
    assert_eq!((f.links[k], f.links[1 - k]), (None, Some(Answer::New)));
    assert_eq!(f.title, "Log it");
    let s = screen(&app, 80, 40);
    assert!(
        s.contains("say again which part") && s.contains("enter: go on"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(form(&app).step, Step::Text);
    // The item itself, read by a look at the files.
    let text = read(&d, SW).replace("It logs the time.", "It logs the hour.");
    std::fs::write(d.path().join(SW), text).unwrap();
    assert!(app.files_changed(), "{}", app.status);
    let f = &form(&app).form;
    assert!(f.changed[0].contains("“It logs the time.” is no longer in SW-BRK-1"));
    assert!(f.given.iter().all(Option::is_none));
}

/// <tyr-item id="a7254c25-0a74-4668-92f3-06f50cac2217" type="unittest">
/// `o` makes one item of each piece that goes: a title is asked for each, `e` on its piece opens
/// the editor on its text, and a link has a box for the item and for every new one, none ticked,
/// that arrows and space, numbers and `a` give. The last page shows every text, at 160 and 80
/// columns, and Enter writes them all in the order of the text with the next free keys.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// <tyr-link type="verifies" target="9643fae3-dcd9-4253-a2fe-6dc9b86a5547"></tyr-link>
/// </tyr-item>
#[test]
fn each_piece_gets_an_item() {
    let (d, mut app) = split();
    press(&mut app, KeyCode::Esc);
    let text = "It lights the lamp within 10 ms.\nIt logs the time.";
    let list = "It lights the lamp when:\n- it brakes,\n- it is told to,\n- it is dark.";
    let now = read(&d, SW).replace(text, list);
    std::fs::write(d.path().join(SW), now).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('S'));
    press(&mut app, KeyCode::Char('o'));
    for _ in 0..2 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(form(&app).form.ones(), [2, 3]);
    editor(&mut app, 'e', |t| t.replace("dark", "dark outside"));
    let s = screen(&app, 160, 40);
    for part in [
        "new item 2",
        "New item 1",
        "o: one new item",
        "it is dark outside",
    ] {
        assert!(s.contains(part), "{part}: {s}");
    }
    press(&mut app, KeyCode::Enter);
    for title in ["Light when told", "Light when dark"] {
        assert!(matches!(form(&app).step, Step::TitleOf(_)));
        press(&mut app, KeyCode::Enter);
        assert_eq!(form(&app).error.as_deref(), Some("Give a title first"));
        typed(&mut app, title);
        press(&mut app, KeyCode::Enter);
    }
    while let Step::Field(_) = form(&app).step {
        press(&mut app, KeyCode::Enter);
    }
    assert!(form(&app).form.links.iter().all(Option::is_none));
    press(&mut app, KeyCode::Char('n'));
    assert!(form(&app).error.as_ref().unwrap().contains("space"));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('2'));
    let s = screen(&app, 160, 40).replace('\u{a0}', " ");
    assert!(s.contains("[ ] SW-BRK-1"), "{s}");
    assert!(s.contains("[x] 1") && s.contains("▸[x] 2"), "{s}");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        form(&app).form.links,
        [Some(Answer::New), Some(Answer::Both)]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(form(&app).step, Step::Look);
    let count = form(&app).form.to_review();
    for w in [160, 80] {
        let s = screen(&app, w, 60);
        for part in [
            "Light when told",
            "2 Light when dark",
            "it is dark outside",
            "enter: split",
        ] {
            assert!(s.contains(part), "{w} {part}: {s}");
        }
    }
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains(" and ") && app.status.contains(" are new. "),
        "{}",
        app.status
    );
    assert!(
        app.status.contains(&format!("5 Review: {count} links")),
        "{}",
        app.status
    );
    let now = read(&d, SW);
    let at = |t: &str| now.find(t).unwrap_or_else(|| panic!("{t}: {now}"));
    assert!(
        at("it brakes,") < at("Light when told") && at("Light when told") < at("Light when dark")
    );
    assert!(
        now.contains("It lights the lamp when:\n- it is dark outside."),
        "{now}"
    );
}

/// <tyr-item id="015a2b65-5eb6-4a3f-ab89-0ea27fcbf2dc" type="unittest">
/// The editor opens on the text as it is dealt now, not as an earlier look at it left it: nothing
/// that went elsewhere since, or was changed on disk, comes back. One that was edited opens as it
/// was left. What is typed for a field is there when the question comes again, also after a change
/// on disk was read.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// </tyr-item>
#[test]
fn a_text_not_edited_is_not_kept() {
    let (d, mut app) = split();
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('n'));
    editor(&mut app, 'e', str::to_string);
    editor(&mut app, 'E', str::to_string);
    // The other sentence goes instead, and the limit is another on disk.
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('n'));
    editor(&mut app, 'e', |t| {
        assert!(t.contains("lights the lamp") && !t.contains("logs"), "{t}");
        t.to_string()
    });
    let text = read(&d, SW).replace("It logs the time.", "It logs the date.");
    std::fs::write(d.path().join(SW), text).unwrap();
    app.reload().unwrap();
    app.split_changed();
    while !form(&app).form.changed.is_empty() {
        press(&mut app, KeyCode::Enter);
    }
    editor(&mut app, 'E', |t| {
        assert!(t.contains("the date") && !t.contains("the time"), "{t}");
        t.replace("the date", "the day")
    });
    editor(&mut app, 'E', |t| {
        assert!(t.contains("the day"), "{t}");
        t.to_string()
    });
    assert_eq!(form(&app).form.text, None);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "Light it");
    press(&mut app, KeyCode::Enter);
    assert_eq!(form(&app).step, Step::Field(0));
    typed(&mut app, "7");
    let key = form(&app).form.fields.values().next().unwrap().clone();
    assert!(key.starts_with("SW-BRK-") && key.ends_with('7'), "{key}");
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app, 100, 40).contains(&key));
    app.split_changed();
    assert!(screen(&app, 100, 40).contains(&key));
}

/// <tyr-item id="9181ab87-d466-47f7-848d-74027438932b" type="unittest">
/// The item's own links, where it refines two items, stand above the tests as they read from it,
/// at both until a key says otherwise; the one asked about first is the first that has no answer.
/// At 80 columns and 24 rows every row, the number still to say and the keys are there. The last
/// page names the links the new one takes by the answers, and a part that would have none, and
/// each part gets its own. With one item per piece they are no rows, and every key goes past them.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// </tyr-item>
#[test]
fn the_own_links_are_dealt_out() {
    let (d, mut app) = split();
    press(&mut app, KeyCode::Esc);
    let one = "7712bd70-d5e9-4d9f-92a2-e1c40e5490e6";
    let two = "90d90628-8b5a-426d-8caf-9f707e50f4ff";
    let link = |to: &str| format!("<tyr-link type=\"refines\" target=\"{to}\"");
    let was = read(&d, SW);
    let now = was.replacen(&link(one), &format!("{}/>\n{}", link(two), link(one)), 1);
    std::fs::write(d.path().join(SW), now).unwrap();
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('S'));
    to_links(&mut app);
    let rows = ["refines → SYS-BRK-2", "refines → SYS-BRK-1"];
    assert_eq!(form(&app).at, 2);
    for (w, h) in [(160, 40), (80, 24)] {
        let s = screen(&app, w, h);
        for row in rows {
            let line = s
                .lines()
                .find(|l| l.contains(row))
                .unwrap_or_else(|| panic!("{s}"));
            assert!(line.contains("  both   refines"), "{line}");
        }
        assert!(
            s.contains("2 of 2 still to say") && s.contains("s stays"),
            "{s}"
        );
    }
    // Up past the first row, and one step down.
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('n'));
    let (stays, new) = (Some(Answer::Stays), Some(Answer::New));
    assert_eq!(form(&app).form.links, [new, new, None, None]);
    let s = screen(&app, 80, 24);
    assert!(s.contains("SW-BRK-1 would have no refines link"), "{s}");
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(form(&app).form.links[1], stays);
    // Nothing would ask about the note's later.
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Enter);
    let s = screen(&app, 80, 60);
    let takes = s
        .lines()
        .find(|l| l.contains("as SW-BRK-1: "))
        .unwrap_or_else(|| panic!("{s}"));
    let after = &s[s.find(takes).unwrap_or_else(|| panic!("{s}"))..];
    let after = &after[..after.find("not taken").unwrap()];
    assert!(
        after.contains("SYS-BRK-2") && !after.contains("SYS-BRK-1"),
        "{s}"
    );
    let key = form(&app).new_name();
    assert!(
        s.contains(&format!("Its own: 1 link stays, 1 goes to {key}.")),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .contains(&format!("Its own: 1 link stays, 1 went to {key}.")),
        "{}",
        app.status
    );
    let targets = |app: &App, item: &str| -> Vec<String> {
        let it = app.ws.item(app.ws.resolve(item).unwrap());
        assert!(it.links.iter().all(|l| l.reviewed.is_none()));
        it.links.iter().map(|l| l.target.clone()).collect()
    };
    assert_eq!(targets(&app, "SW-BRK-1"), [one]);
    assert_eq!(targets(&app, &key), [two]);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('U'));

    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('S'));
    press(&mut app, KeyCode::Char('o'));
    to_links(&mut app);
    let s = screen(&app, 80, 24);
    assert!(
        !s.contains("refines") && s.contains("2 of 2 still to say"),
        "{s}"
    );
    for (key, at) in [
        (KeyCode::Up, 2),
        (KeyCode::Home, 2),
        (KeyCode::End, 3),
        (KeyCode::Down, 3),
    ] {
        press(&mut app, key);
        assert_eq!(form(&app).at, at);
    }
}

/// <tyr-item id="56e852ac-5267-427e-81c4-f16945defa51" type="unittest">
/// In 80 columns the reason of a greyed row is whole, over as many lines as it needs, and an own
/// link of a split is told by its type and target where its file has a long path.
/// <tyr-link type="verifies" target="91d4e71c-a62d-468f-b613-86aa58052630"></tyr-link>
/// </tyr-item>
#[test]
fn long_paths_cut_no_words() {
    let (_d, mut app) = split();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    let path = format!("requirements/{}/fan.md", "of-the-cooling/".repeat(5));
    let Mode::Actions(m) = &mut app.mode else {
        panic!()
    };
    m.items[0].blocked = Some(format!("{path} was changed since"));
    let s = screen(&app, 80, 50);
    let bars = |c: char| c == '│' || c.is_whitespace();
    let flat: String = s.chars().filter(|c| !bars(*c)).collect();
    assert!(flat.contains(&format!("({path}waschangedsince)")), "{s}");

    let (_d, mut app) = split();
    to_links(&mut app);
    let Mode::Split(s) = &mut app.mode else {
        panic!()
    };
    for (k, l) in s.form.shown.links.iter_mut().enumerate() {
        l.link.way = tyr_core::api::split::Way::Up;
        l.link.link_type = "refines".into();
        l.link.from.file.clone_from(&path);
        l.link.from.key = Some(format!("SYS-THERMAL-{k}"));
    }
    let s = screen(&app, 80, 24);
    for k in 0..2 {
        assert!(s.contains(&format!("refines → SYS-THERMAL-{k}")), "{s}");
    }
}
