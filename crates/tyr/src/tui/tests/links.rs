//! Tests of links pointed at another item, and removed together (`app/links.rs`).

use super::many::{choose, look};
use super::*;

const MODEL: &str = concat!(
    "id: demo/app\nfiles: [{name: markdown, tags: hidden}]\n",
    "externals: [{id: demo/kit, path: ../kit}]\n",
    "items:\n",
    "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
    "  - {name: test, fields: [{name: key, type: string, unique: true}]}\n",
    "  - {name: note, fields: [{name: key, type: string, unique: true}]}\n",
    "links:\n",
    "  - {name: verifies, from: [test], to: [req, demo/kit:req], direction: up, review: true}\n",
    "  - {name: relates, direction: up}\n",
);

fn id(n: u32) -> String {
    format!("{n:08}-0000-4000-8000-000000000000")
}

fn item(n: u32, ty: &str, key: &str, links: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n\n### About {key}\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

/// A link of type `ty` to `n`, reviewed when it `verifies`.
fn to(ty: &str, n: u32) -> String {
    let reviewed = match ty {
        "verifies" => " reviewed=\"v2:sha256:00000000\"",
        _ => "",
    };
    format!("<tyr-link type=\"{ty}\" target=\"{}\"{reviewed}/>\n", id(n))
}

/// Two requirements and one with the key of the first in another project; T-1 has two links
/// of different types to R-1, T-2 one, T-3 none, T-4 one to R-1 and one to R-2.
fn project() -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    let write = |f: &str, t: &str| {
        let p = d.path().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    write("app/tyr-model.yaml", MODEL);
    write(
        "kit/tyr-model.yaml",
        "id: demo/kit\nfiles: [{name: markdown, tags: hidden}]\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
    );
    write("kit/k.md", &item(31, "req", "R-1", ""));
    write(
        "app/r.md",
        &[
            item(1, "req", "R-1", ""),
            item(2, "req", "R-2", ""),
            item(9, "note", "N-1", ""),
        ]
        .concat(),
    );
    write(
        "app/t.md",
        &[
            item(11, "test", "T-1", &(to("relates", 1) + &to("verifies", 1))),
            item(12, "test", "T-2", &to("verifies", 1)),
            item(13, "test", "T-3", ""),
            item(14, "test", "T-4", &(to("verifies", 1) + &to("verifies", 2))),
        ]
        .concat(),
    );
    let root = tyr_core::store::canonical(&d.path().join("app")).unwrap();
    let ws = Workspace::open(&root, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    (d, app)
}

fn read(d: &tempfile::TempDir) -> String {
    std::fs::read_to_string(d.path().join("app/t.md")).unwrap()
}

fn focus(app: &mut App, key: &str) {
    press(app, KeyCode::Char('/'));
    typed(app, key);
    press(app, KeyCode::Enter);
    assert_eq!(focused_key(app), key);
}

fn act(app: &mut App, c: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(c));
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a01" type="unittest">
/// Of an item with two links to one item, each is offered by its type, none chosen from the
/// start, and only the one chosen is pointed at another item. The question where to names
/// where it leads now, offers what the model allows, also in another project, where an item
/// has the same key, but not that item; typed, it says why. What Enter does is shown with the
/// review it needs, and the file has no fingerprint after it.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// <tyr-link type="verifies" target="784e5b2c-87d1-4ba7-a040-c5989f594105"></tyr-link>
/// </tyr-item>
#[test]
fn point_one_link_at_another_item() {
    let (d, mut app) = project();
    focus(&mut app, "T-1");
    act(&mut app, 'i');
    assert_eq!(question(&app).0, "Point which link of T-1 at another item?");
    assert_eq!(
        rows(&app),
        ["relates → R-1 About R-1", "verifies → R-1 About R-1"]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    answer(&mut app, "verifies");
    assert_eq!(question(&app).0, "T-1 verifies R-1: point it at");
    let offered = rows(&app);
    assert_eq!(offered.len(), 2, "{offered:?}");
    assert!(offered[0].starts_with("R-2  "), "{offered:?}");
    assert!(offered[1].ends_with("[demo/kit]"), "{offered:?}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    typed(&mut app, "N-1");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "N-1 is a note: no 'verifies' link from test may go there"
    );
    press(&mut app, KeyCode::Esc);
    act(&mut app, 'i');
    answer(&mut app, "verifies");
    answer(&mut app, "R-2");
    assert_eq!(
        look(&app),
        (
            vec![
                "T-1 verifies R-1 → R-2.".to_string(),
                "It will need a review.".to_string()
            ],
            Some("point it".to_string())
        )
    );
    let before = read(&d);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "T-1 verifies → R-2 (was R-1): to review");
    let old = to("relates", 1) + &to("verifies", 1);
    let new = to("relates", 1) + &format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(2));
    assert_eq!(read(&d), before.replacen(&old, &new, 1));

    // Of T-2, whose one link is no question, at the item of the same key in the other project.
    focus(&mut app, "T-2");
    act(&mut app, 'i');
    typed(&mut app, "kit");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(look(&app).0[0], "T-2 verifies R-1 → demo/kit:R-1.");
    press(&mut app, KeyCode::Enter);
    assert!(
        read(&d).contains(&format!("target=\"{}\" project=\"demo/kit\"/>", id(31))),
        "{}",
        read(&d)
    );

    // Nothing to point: the menu says why.
    focus(&mut app, "T-3");
    act(&mut app, 'i');
    assert!(app.status.contains("no links of its own"), "{}", app.status);
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a02" type="unittest">
/// A link that another program changed after it was shown is not pointed: nothing is written,
/// and what would change is asked anew with the reason. The same when the item it is to lead
/// to changed.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_changed_since_it_was_shown() {
    let (d, mut app) = project();
    focus(&mut app, "T-2");
    act(&mut app, 'i');
    answer(&mut app, "R-2");
    look(&app);
    let theirs = read(&d).replacen(&to("verifies", 1), "", 2);
    std::fs::write(d.path().join("app/t.md"), &theirs).unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d), theirs);
    assert!(!matches!(app.mode, Mode::Wizard(_)));
    let said = "error: nothing was changed: that link is gone";
    assert!(app.status.starts_with(said), "{}", app.status);

    let (d, mut app) = project();
    focus(&mut app, "T-2");
    act(&mut app, 'i');
    answer(&mut app, "R-2");
    let f = d.path().join("app/r.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replace("About R-2", "Other words")).unwrap();
    let before = read(&d);
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d), before);
    look(&app);
    let Mode::Wizard(w) = &app.mode else {
        panic!("{}", app.status)
    };
    assert_eq!(
        w.error.as_deref(),
        Some("nothing was changed: R-2 changed since it was shown")
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "T-2 verifies → R-2 (was R-1): to review");
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a03" type="unittest">
/// Links of the chosen items: each type and target with how many of the items have it, and
/// only these change, all or nothing; those without it are counted, and one that links to the
/// new item already keeps that link with its review. When one of the items without the link
/// got it since, nothing is written, and the number is told anew.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn point_links_of_the_chosen_items() {
    let (d, mut app) = project();
    choose(&mut app, "type == \"test\"");
    act(&mut app, 'p');
    assert_eq!(
        question(&app).0,
        "Point which links of 4 items at another item?"
    );
    assert_eq!(
        rows(&app),
        [
            "3 of 4 items  verifies → R-1 About R-1",
            "1 of 4 items  relates → R-1 About R-1",
            "1 of 4 items  verifies → R-2 About R-2"
        ]
    );
    answer(&mut app, "3 of 4");
    assert_eq!(question(&app).0, "3 of 4 items verifies R-1: point them at");
    answer(&mut app, "R-2");
    let shown = |n: &str| {
        vec![
            format!("{n} links point at R-2 instead of R-1, in 1 file."),
            format!(
                "verifies R-1 → R-2  {n}: T-1, T-2{}",
                if n == "3" { ", T-3" } else { "" }
            ),
            "1 links to R-2 already: only its link to R-1 goes.".to_string(),
        ]
    };
    let (lines, go) = look(&app);
    assert_eq!(lines[..3], shown("2"));
    assert_eq!(
        lines[3..],
        [
            "1 of the 4 items has no such link: nothing changes in it.",
            "They will need a review."
        ]
    );
    assert_eq!(go.as_deref(), Some("point 3 links"));

    // T-3 gets the link meanwhile.
    let f = d.path().join("app/t.md");
    let theirs = read(&d).replace(
        "### About T-3\n\n",
        &format!("### About T-3\n\n{}", to("verifies", 1)),
    );
    std::fs::write(&f, &theirs).unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d), theirs);
    assert_eq!(look(&app).0[..3], shown("3"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "pointed 3 links at R-2 (was R-1) in 1 file: to review; \
         1 links to R-2 already: only its link to R-1 goes"
    );
    let text = read(&d);
    assert!(!text.contains(&to("verifies", 1)), "{text}");
    assert!(text.contains(&to("relates", 1)), "{text}");
    // Only the link that was there keeps its fingerprint.
    assert_eq!(text.matches("reviewed=").count(), 1, "{text}");
    assert_eq!(app.search.chosen.len(), 4);
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a04" type="unittest">
/// Links of one type to one item are removed from the chosen items together, after how many
/// was shown; those of another type to the same item stay.
/// <tyr-link type="verifies" target="0641110e-67e8-445d-8bdd-86e1efeea3d7"></tyr-link>
/// </tyr-item>
#[test]
fn remove_links_of_the_chosen_items() {
    let (d, mut app) = project();
    choose(&mut app, "type == \"test\"");
    act(&mut app, 'x');
    assert_eq!(question(&app).0, "Remove which links of 4 items?");
    answer(&mut app, "3 of 4");
    let (lines, go) = look(&app);
    assert_eq!(lines[0], "3 links to R-1 are removed, in 1 file.");
    assert_eq!(go.as_deref(), Some("remove 3 links"));
    let before = read(&d);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("removed 3 links to R-1 in 1 file; 1 item without such a link"),
        "{}",
        app.status
    );
    assert_eq!(read(&d), before.replace(&to("verifies", 1), ""));
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a05" type="unittest">
/// The answer in Review that points the link at another item asks only where to, of the link
/// that is judged and not another of the same item. The link is not counted as judged: it
/// waits for its review at its new item, and the next one is selected.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// <tyr-link type="verifies" target="323bbe47-a380-4b78-b5ba-6d8528ec1bb5"></tyr-link>
/// </tyr-item>
#[test]
fn point_the_link_judged_in_review() {
    let (d, mut app) = project();
    focus(&mut app, "T-4");
    press(&mut app, KeyCode::Char('5'));
    app.load();
    let judged = |app: &App| {
        let l = app.rev.as_ref().unwrap().current().unwrap();
        (l.item.name(), l.target.name(), l.state.clone())
    };
    let n = app.rev.as_ref().unwrap().links.len();
    assert_eq!(judged(&app).0, "T-4");
    let was = judged(&app).1;
    let other = if was == "R-1" { 2 } else { 1 };
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(question(&app).0, format!("T-4 verifies {was}: point it at"));
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Backspace);
    typed(&mut app, "kit");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        format!("T-4 verifies → demo/kit:R-1 (was {was}): to review")
    );
    app.load();
    let v = app.rev.as_ref().unwrap();
    assert_eq!(v.links.len(), n);
    let moved: Vec<_> = (v.links.iter())
        .filter(|l| l.item.name() == "T-4" && l.target.project.is_some())
        .map(|l| l.state.as_str())
        .collect();
    assert_eq!(moved, ["unreviewed"]);
    assert_ne!(judged(&app).2, "unreviewed");
    assert!(read(&d).contains(&to("verifies", other)));
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a06" type="unittest">
/// Review asks of the link judged and no other: Backspace does not go back to which one, and
/// when that link is gone, or no other item may be linked, it stops with the reason, though the
/// item has more links.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// </tyr-item>
#[test]
fn review_never_asks_of_another_link() {
    let open = || {
        let (d, mut app) = project();
        focus(&mut app, "T-4");
        press(&mut app, KeyCode::Char('5'));
        app.load();
        (d, app)
    };
    let was = |app: &App| {
        let l = app.rev.as_ref().unwrap().current().unwrap();
        assert_eq!(l.item.name(), "T-4");
        l.target.name()
    };
    let (d, mut app) = open();
    let was_at = was(&app);
    let asks = format!("T-4 verifies {was_at}: point it at");
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).0, asks);
    // Gone when Enter comes.
    answer(&mut app, "kit");
    look(&app);
    let n = if was_at == "R-1" { 1 } else { 2 };
    let text = read(&d);
    let at = text.find("About T-4").unwrap();
    let theirs = text[..at].to_string() + &text[at..].replace(&to("verifies", n), "");
    std::fs::write(d.path().join("app/t.md"), &theirs).unwrap();
    press(&mut app, KeyCode::Enter);
    assert!(!matches!(app.mode, Mode::Wizard(_)));
    assert!(app.status.starts_with("error: "), "{}", app.status);
    assert_eq!(read(&d), theirs);

    // No other item of the type is left.
    let (d, mut app) = open();
    let n = if was(&app) == "R-1" { 2 } else { 1 };
    let f = d.path().join("app/r.md");
    let text = std::fs::read_to_string(&f).unwrap();
    let other = item(n, "req", &format!("R-{n}"), "");
    std::fs::write(&f, text.replace(&other, "")).unwrap();
    std::fs::write(d.path().join("kit/k.md"), "").unwrap();
    app.reload().unwrap();
    app.load();
    was(&app);
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('i'));
    assert!(!matches!(app.mode, Mode::Wizard(_)), "{:?}", app.mode);
    assert!(app.status.contains("no other item"), "{}", app.status);
}

/// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a07" type="unittest">
/// The key of the item the link leads to now, typed, does not choose the item of another
/// project that has the same key: that one is chosen by its row or its project.
/// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
/// </tyr-item>
#[test]
fn a_key_typed_never_chooses_its_namesake() {
    let (_d, mut app) = project();
    focus(&mut app, "T-2");
    act(&mut app, 'i');
    typed(&mut app, "R-1");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    assert_eq!(question(&app).0, "T-2 verifies R-1: point it at");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(look(&app).0[0], "T-2 verifies R-1 → demo/kit:R-1.");
}
