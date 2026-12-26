//! A chapter moved with its items: the places, what the move does, and where the keys are then.

use super::*;
use crate::tui::document::OutlineRow;

pub(super) const KETTLE: &str = "reqs/kettle.md";
pub(super) const PUMP: &str = "reqs/pump.md";

const MODEL: &str = concat!(
    "documents:\n  fields:\n    - {name: area, type: string}\n",
    "items:\n  - name: req\n    paths: ['reqs/**']\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: place, type: string, derive: '{doc.area}'}\n",
);

fn item(n: u32) -> String {
    format!(
        concat!(
            "```xml tyr\n<tyr-item id=\"{}aaaaaaa-0000-4000-8000-000000000000\" type=\"req\">\n```\n\n",
            "### Item {}\n\nIt holds.\n\n",
            "```xml tyr\n<tyr-field name=\"key\">K-{}</tyr-field>\n</tyr-item>\n```\n\n"
        ),
        n, n, n
    )
}

pub(super) fn kettle() -> String {
    format!(
        concat!(
            "# Kettle\n\n<tyr-doc area=\"front\"/>\n\nSee [the limits](#limits).\n\n",
            "## Safety\n\nSafe.\n\n{}## Heating\n\nHeat.\n\n{}",
            "### Limits\n\nLow.\n\n### Tests\n\nTry.\n\n",
            "## Lid\n\n### Tests\n\nLid tests.\n"
        ),
        item(1),
        item(2)
    )
}

/// An invented project with chapters in two documents and one for text only, the lines ended
/// by `eol`; the outline of `reqs/kettle.md` has the keys.
pub(super) fn project(eol: &str) -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("reqs")).unwrap();
    let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t.replace('\n', eol)).unwrap();
    write("tyr-model.yaml", MODEL);
    write(KETTLE, &kettle());
    let pump = format!(
        "# Pump\n\n<tyr-doc area=\"rear\"/>\n\nSee [heat](kettle.md#heating).\n\n## Flow\n\n{}",
        item(7)
    );
    write(PUMP, &pump);
    write("notes.md", "# Notes\n\nWords.\n");
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    app.pane = Pane::Tree;
    (d, app)
}

pub(super) fn read(d: &tempfile::TempDir, file: &str) -> String {
    std::fs::read_to_string(d.path().join(file)).unwrap()
}

/// The keys on the `n`th heading `text` of the outline.
pub(super) fn on(app: &mut App, text: &str, n: usize) {
    app.pane = Pane::Tree;
    let rows = app.outline();
    let is = |r: &OutlineRow| matches!(r, OutlineRow::Heading { text: t, .. } if t == text);
    let at = (0..rows.len()).filter(|&i| is(&rows[i])).nth(n).unwrap();
    press(app, KeyCode::Home);
    for _ in 0..at {
        press(app, KeyCode::Down);
    }
}

pub(super) fn begin(app: &mut App) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char('m'));
}

pub(super) fn picker(app: &App) -> &app::Picker {
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            app::Prompt::Pick(p) => p,
            _ => panic!("no list of choices: {:?}", w.error),
        },
        _ => panic!("no wizard: {}", app.status),
    }
}

/// The options offered, stepped in as they are drawn, `*` at the one that is chosen.
pub(super) fn offered(app: &App) -> Vec<String> {
    let p = picker(app);
    (p.filtered.iter().enumerate())
        .map(|(k, &i)| {
            let step = p.place(i).map_or(0, |r| r.step);
            let here = p.place(i).is_some_and(|r| r.here);
            let on = k == p.selected && !p.unchosen;
            format!(
                "{}{}{}{}",
                "  ".repeat(step),
                p.options[i].label,
                if here { " (here)" } else { "" },
                if on { " *" } else { "" }
            )
        })
        .collect()
}

/// What the move does, as shown, and why it is shown again.
pub(super) fn shown(app: &App) -> (Vec<String>, Option<String>) {
    match &app.mode {
        Mode::Wizard(w) => match &w.prompt {
            app::Prompt::Look(l) => (
                l.lines.iter().map(|(_, t)| t.clone()).collect(),
                w.error.clone(),
            ),
            _ => panic!("a question: {:?}", question(app)),
        },
        _ => panic!("no wizard: {}", app.status),
    }
}

/// The heading that has the keys in the outline.
pub(super) fn heading(app: &App) -> (String, usize) {
    match app.selected_row() {
        Some(app::place::NonItem::Heading { text, line }) => (text, line),
        other => panic!("{other:?}"),
    }
}

/// <tyr-item id="dc996abc-29f2-4e72-845c-c448e6d96922" type="unittest">
/// `m` in the menu of a heading lists the places of its chapter, stepped in by the level it
/// gets there, opened on the one it has, and says below how many are left out and why. A place
/// chosen shows what the move does, Backspace goes back to it, and Enter moves the chapter with
/// its items, the keys then on its heading; the items keep every byte. Esc writes nothing, and
/// at the place it has nothing can be written.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapter_is_moved_in_its_document() {
    let (d, mut app) = project("\n");
    on(&mut app, "Heating", 0);
    begin(&mut app);
    assert_eq!(
        offered(&app),
        [
            "before Safety",
            "after Safety (here) *",
            "after Lid",
            "another document…"
        ]
    );
    for w in [160, 100, 70] {
        let s = screen(&app, w, 40);
        assert!(
            s.contains("4 places are left out: K-2's title (level 3)"),
            "{w}: {s}"
        );
        assert!(
            s.contains("enter: ok  end: another document  esc: cancel"),
            "{w}: {s}"
        );
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(shown(&app).0, ["It stands there already."]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "nothing to write: backspace goes back");
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let lines = shown(&app).0;
    assert_eq!(
        lines,
        [
            "under Kettle, after the chapter Lid",
            "in reqs/kettle.md",
            "1 item and 2 chapters go along: Limits, Tests",
        ]
    );
    press(&mut app, KeyCode::Backspace);
    assert_eq!(offered(&app)[2], "after Lid *");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.status, "cancelled: nothing written");
    assert_eq!(read(&d, KETTLE), kettle());

    begin(&mut app);
    typed(&mut app, "lid");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        (app.status).starts_with(
            "moved the chapter Heating under Kettle, after the chapter Lid, reqs/kettle.md:"
        ),
        "{}",
        app.status
    );
    assert!(
        app.status
            .contains(" · it was under Kettle, after the chapter Safety, ")
    );
    let text = read(&d, KETTLE);
    let chapter = &kettle()[kettle().find("## Heating").unwrap()..kettle().find("## Lid").unwrap()];
    assert!(text.trim_end().ends_with(chapter.trim_end()), "{text}");
    let line = text[..text.find("## Heating").unwrap()].lines().count() + 1;
    assert_eq!(heading(&app), ("Heating".into(), line));

    // Back, by the same way: the bytes it had.
    begin(&mut app);
    typed(&mut app, "after safety");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d, KETTLE), kettle());
}

/// <tyr-item id="b1addba0-1900-4a76-b873-71535ab8e7f3" type="unittest">
/// The chapter of one of two equal headings goes next to the other, which its place tells
/// apart; it takes the level of the place with its subheadings, said before, and a file with
/// CRLF keeps its line ends. From a heading chosen with `V` the heading is chosen again in its
/// new place.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapter_takes_the_level_of_its_place() {
    let (d, mut app) = project("\r\n");
    on(&mut app, "Tests", 1);
    begin(&mut app);
    let all = offered(&app);
    assert!(
        all.contains(&"    under Tests (in Heating)".into()),
        "{all:?}"
    );
    typed(&mut app, "under tests (in heating)");
    press(&mut app, KeyCode::Enter);
    assert!(
        shown(&app)
            .0
            .contains(&"its heading goes from level 3 to 4".into()),
        "{:?}",
        shown(&app)
    );
    press(&mut app, KeyCode::Enter);
    let text = read(&d, KETTLE);
    assert!(
        text.contains("### Tests\r\n\r\nTry.\r\n\r\n#### Tests\r\n\r\nLid tests.\r\n\r\n## Lid"),
        "{text}"
    );
    assert!(!text.replace("\r\n", "").contains('\n'), "{text}");

    let line = text[..text.find("## Lid").unwrap()].lines().count() + 1;
    app.choose_heading(line);
    app.pane = Pane::Doc;
    begin(&mut app);
    typed(&mut app, "before safety");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let text = read(&d, KETTLE);
    let line = text[..text.find("## Lid").unwrap()].lines().count() + 1;
    assert!(line < 20, "{text}");
    assert_eq!(heading(&app), ("Lid".into(), line));
    assert!(app.choice().is_some());
}

/// <tyr-item id="6be1b318-099d-45c5-8610-87fd3931ec83" type="unittest">
/// The last row leads to the other documents all items of the chapter may be in, whose list
/// opens with nothing chosen. Before the move the field read from the document and the links
/// that lose the heading are shown, after it the links are named, that document is shown with
/// the keys on the heading, and Esc goes back to the one it left.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapter_goes_to_another_document() {
    let (d, mut app) = project("\n");
    on(&mut app, "Limits", 0);
    begin(&mut app);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    // Without items it may go to any document.
    assert_eq!(offered(&app), ["notes.md *", "reqs/pump.md", "a new file…"]);
    press(&mut app, KeyCode::Esc);
    on(&mut app, "Heating", 0);
    begin(&mut app);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    assert_eq!(offered(&app), ["reqs/pump.md *", "a new file…"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        offered(&app),
        ["before Flow", "after Flow", "another document…"]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "choose one first: ↑ ↓ or type");
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter);
    let lines = shown(&app).0;
    for said in [
        "from reqs/kettle.md to reqs/pump.md",
        "place goes from front to rear for 1 item",
        "2 links are not rewritten:",
        "reqs/pump.md:5: the link kettle.md#heating would lead nowhere",
    ] {
        assert!(lines.contains(&said.into()), "{said}: {lines:?}");
    }
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.contains(
            "2 links lead nowhere or to another heading now: reqs/kettle.md:5, reqs/pump.md:5"
        ),
        "{}",
        app.status
    );
    assert!(!read(&d, KETTLE).contains("## Heating"));
    assert!(read(&d, PUMP).contains("## Heating"));
    assert_eq!(app.doc.as_ref().unwrap().doc.file, PUMP);
    assert_eq!(heading(&app).0, "Heating");
    assert_eq!(focused_key(&app), "K-2");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, KETTLE);
}

/// <tyr-item id="a1f84a19-bee5-49cd-be86-bd999cba58f5" type="unittest">
/// A new file is asked for by its path, one that the items may not be in, or that is no
/// document, refused there with what was typed kept; the heading becomes its title, a chapter
/// without items too, and the document is shown.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapter_goes_to_a_new_file() {
    let (d, mut app) = project("\n");
    on(&mut app, "Heating", 0);
    begin(&mut app);
    for _ in 0..2 {
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
    }
    assert_eq!(question(&app).0, "Move the chapter Heating to a new file");
    let refused = |app: &mut App, path: &str, why: &str| {
        answer(app, path);
        let (_, kept, error) = question(app);
        assert_eq!(kept, path);
        let error = error.unwrap_or_default();
        assert!(error.contains(why), "{path}: {error}");
    };
    refused(&mut app, "", "no file given");
    refused(&mut app, "heat.md", "req items may not be in heat.md");
    refused(&mut app, "notes.md", "req items may not be in notes.md");
    refused(
        &mut app,
        "reqs/heat.xyz",
        "reqs/heat.xyz has an extension the model does not know",
    );
    refused(&mut app, "../heat.md", "outside the project");
    answer(&mut app, "reqs/heat.md");
    let lines = shown(&app).0;
    for said in [
        "its headings go from level 2 to 1",
        "reqs/heat.md is made, with this heading as its title",
    ] {
        assert!(lines.contains(&said.into()), "{said}: {lines:?}");
    }
    press(&mut app, KeyCode::Backspace);
    assert_eq!(question(&app).1, "reqs/heat.md");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .starts_with("moved the chapter Heating to reqs/heat.md, a new file · "),
        "{}",
        app.status
    );
    assert!(read(&d, "reqs/heat.md").starts_with("# Heating\n\nHeat.\n"));
    assert_eq!(heading(&app), ("Heating".into(), 1));

    // Text alone: no item takes the focus, and the document stays shown.
    press(&mut app, KeyCode::Esc);
    on(&mut app, "Lid", 0);
    begin(&mut app);
    for _ in 0..2 {
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
    }
    refused(&mut app, "lid.rs", "lid.rs");
    answer(&mut app, "lid.md");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.doc.as_ref().unwrap().doc.file, "lid.md");
    assert_eq!(heading(&app), ("Lid".into(), 1));
    assert!(screen(&app, 160, 40).contains("Lid tests."));
}

/// <tyr-item id="de314d41-ba6d-43fa-bb31-72acb32bd1f3" type="unittest">
/// A document changed by another program: the open list of places follows it, a chapter that
/// changed since it was shown is not moved but shown again with the reason, lines added above
/// it do no harm, and a chapter that is gone ends the move, saying so.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapters_move_follows_the_document() {
    let (d, mut app) = project("\n");
    let file = d.path().join(KETTLE);
    on(&mut app, "Heating", 0);
    begin(&mut app);
    press(&mut app, KeyCode::Down);
    let more = kettle().replace("## Safety", "## Doors\n\nShut.\n\n## Safety");
    write_later(&file, &more);
    assert!(app.files_changed());
    assert_eq!(
        offered(&app),
        [
            "before Doors",
            "after Doors",
            "after Safety (here)",
            "after Lid *",
            "another document…"
        ]
    );
    press(&mut app, KeyCode::Enter);
    let before = shown(&app).0;
    let changed = more.replace("Heat.", "Much heat.");
    write_later(&file, &changed);
    press(&mut app, KeyCode::Enter);
    let (lines, why) = shown(&app);
    assert_eq!(lines, before);
    assert!(why.is_some_and(|w| w.contains("'Heating' changed since it was read")));
    assert_eq!(read(&d, KETTLE), changed);
    // Only lines above it: the same move.
    let lower = changed.replace("## Doors", "New words.\n\n## Doors");
    write_later(&file, &lower);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("moved the chapter Heating "),
        "{}",
        app.status
    );

    begin(&mut app);
    typed(&mut app, "before doors");
    press(&mut app, KeyCode::Enter);
    let text = read(&d, KETTLE);
    let gone = &text[..text.find("## Heating").unwrap()];
    write_later(&file, gone);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status
            .contains("the chapter Heating is gone from reqs/kettle.md: nothing moved"),
        "{}",
        app.status
    );
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(read(&d, KETTLE), gone);
}

/// <tyr-item id="d6250591-6e19-41ff-a48d-1c62c083678c" type="unittest">
/// A place that is gone when the move is written is asked for again, and a move that would do
/// something else than was shown, such as lose another link, is shown anew first.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapters_move_does_what_was_shown() {
    let (d, mut app) = project("\n");
    on(&mut app, "Heating", 0);
    begin(&mut app);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "after flow");
    press(&mut app, KeyCode::Enter);
    let link = "# Notes\n\nSee [it](reqs/kettle.md#heating).\n";
    write_later(&d.path().join("notes.md"), link);
    press(&mut app, KeyCode::Enter);
    let (lines, why) = shown(&app);
    assert!(
        lines.iter().any(|l| l.starts_with("notes.md:3: ")),
        "{lines:?}"
    );
    assert!(why.is_some_and(|w| w.contains("changed meanwhile")));
    assert_eq!(read(&d, KETTLE), kettle());
    let pump = read(&d, PUMP).replace("## Flow", "## Stream");
    write_later(&d.path().join(PUMP), &pump);
    press(&mut app, KeyCode::Enter);
    let (title, _, why) = question(&app);
    assert_eq!(title, "Move the chapter Heating to: reqs/pump.md");
    assert!(why.is_some_and(|w| w.contains("Flow")), "{title}");
    assert_eq!(read(&d, KETTLE), kettle());
}

/// <tyr-item id="fae4c181-08c2-448c-aa59-817621fedc20" type="unittest">
/// The menu says why a chapter does not move: the document's title, a heading in a comment,
/// in another project's document, and in a read-only session. `e` on a document's row, and in its menu, opens that document in your editor.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_heading_and_a_document_offer() {
    let (d, mut app) = project("\n");
    let why = |app: &mut App| {
        press(app, KeyCode::Char(' '));
        let m = menu(app).items.iter().find(|i| i.key == 'm').cloned();
        press(app, KeyCode::Esc);
        m.unwrap().blocked
    };
    on(&mut app, "Kettle", 0);
    assert_eq!(
        why(&mut app).as_deref(),
        Some("it is the document's title, which stays first")
    );
    on(&mut app, "Lid", 0);
    assert_eq!(why(&mut app), None);
    let rows = app.outline();
    let is = |r: &OutlineRow| matches!(r, OutlineRow::File { path, .. } if path == PUMP);
    let at = rows.iter().position(is).unwrap();
    press(&mut app, KeyCode::Home);
    for _ in 0..at {
        press(&mut app, KeyCode::Down);
    }
    let pump = app.ws.project().model.root.join(PUMP);
    let edit = app::Action::Edit(pump, 1, 1);
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), edit);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), edit);

    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadOnly).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Lid", 0);
    assert!(why(&mut app).is_some_and(|w| w.contains("read-only")));

    write_later(
        &d.path().join("notes.md"),
        "# Notes\n\n<!--\n## Hidden\n-->\n",
    );
    let ws = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    let hidden = app::place::NonItem::Heading {
        text: "Hidden".into(),
        line: 4,
    };
    app.open_document("notes.md");
    let blocked = app.chapter_at(&hidden).unwrap_err();
    assert!(blocked.contains("in an HTML comment"), "{blocked}");

    let (_e, mut app) = example();
    app.show_document(1, "requirements/customer.md");
    press(&mut app, KeyCode::Char('2'));
    screen(&app, 160, 40);
    let rows = app.outline();
    let is = |r: &OutlineRow| matches!(r, OutlineRow::Heading { .. });
    app.doc.as_mut().unwrap().outline_sel = rows.iter().rposition(is).unwrap();
    app.pane = Pane::Tree;
    assert!(why(&mut app).is_some_and(|w| w.contains("belongs to project")));
}

/// <tyr-item id="d38ef908-303b-4193-99b6-a059afbc7c51" type="unittest">
/// Of two equal headings under one the place chosen stays the one it was: after Backspace,
/// also in the move of several items, and when the document changed below. A heading that reads
/// like an item's key is a heading. When another program adds an equal heading, the move of
/// the chapter ends saying so, not that it is gone, and a place is asked for again.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_of_equal_headings_stays_itself() {
    let (d, mut app) = project("\n");
    let file = d.path().join(KETTLE);
    let text = kettle().replace("## Lid\n", "## Lid\n\n### Tests\n\nMore.\n");
    let text = text + "\n## K-1\n\nWords.\n";
    write_later(&file, &text);
    app.reload().unwrap();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Limits", 0);
    let chosen = |app: &App| offered(app).into_iter().find(|o| o.ends_with(" *"));
    begin(&mut app);
    typed(&mut app, "after tests (in lid");
    press(&mut app, KeyCode::Down);
    let was = chosen(&app);
    assert_eq!(offered(&app)[1..2], [was.clone().unwrap()]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(chosen(&app), was);
    write_later(&file, &format!("{text}\nOne more line.\n"));
    assert!(app.files_changed());
    assert_eq!(chosen(&app), was);
    press(&mut app, KeyCode::Esc);

    // Several items: their list, looked at and gone back to.
    press(&mut app, KeyCode::Char('3'));
    app.search.text = "K-".into();
    app.search.part = crate::tui::search::Part::Input;
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('*'));
    begin(&mut app);
    typed(&mut app, "under tests (in lid");
    press(&mut app, KeyCode::Down);
    let was = chosen(&app);
    assert!(
        was.as_ref().is_some_and(|w| offered(&app)[0] != *w),
        "{was:?}"
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(chosen(&app), was);
    press(&mut app, KeyCode::Esc);

    // Beside the chapter K-1, not the item K-1.
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Safety", 0);
    begin(&mut app);
    typed(&mut app, "after k-1");
    press(&mut app, KeyCode::Enter);
    assert_eq!(shown(&app).0[0], "under Kettle, after the chapter K-1");
    press(&mut app, KeyCode::Esc);

    // An equal heading added by another program, at the preview: of the place, of the chapter.
    begin(&mut app);
    typed(&mut app, "after k-1");
    press(&mut app, KeyCode::Enter);
    let two = read(&d, KETTLE) + "\n## K-1\n\nAgain.\n";
    write_later(&file, &two);
    press(&mut app, KeyCode::Enter);
    let (title, _, why) = question(&app);
    assert_eq!(title, "Move the chapter Safety to: reqs/kettle.md");
    let why = why.unwrap_or_default();
    assert!(
        why.contains("several headings read K-1") && !why.contains("--line"),
        "{why}"
    );
    write_later(&file, &(two + "\n## Safety\n\nAgain.\n"));
    app.files_changed();
    assert!(
        app.status
            .contains("which heading Safety was meant is not clear now: nothing moved"),
        "{}",
        app.status
    );
}

/// <tyr-item id="565b7e6f-eeca-4982-b02f-daea5d081337" type="unittest">
/// The document whose places are listed deleted by another program: the files are listed again
/// with the reason. Started in a folder of the project, a chapter and an item move, and an
/// item is made, by paths of the project.
/// <tyr-link type="verifies" target="3d740d71-9b1a-4bcf-a046-e5c2b765a6cc"></tyr-link>
/// <tyr-link type="verifies" target="ad6cdab1-3459-410e-bba5-a0258e586809"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_from_a_folder_and_to_a_file_that_goes() {
    let (d, mut app) = project("\n");
    on(&mut app, "Lid", 0);
    begin(&mut app);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "notes");
    press(&mut app, KeyCode::Enter);
    std::fs::remove_file(d.path().join("notes.md")).unwrap();
    assert!(app.files_changed());
    assert_eq!(offered(&app)[1..], ["a new file…"]);
    assert_eq!(
        question(&app).2.as_deref(),
        Some("notes.md is gone: choose another")
    );

    let (d, _) = project("\n");
    let ws = Workspace::open(&d.path().join("reqs"), tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    app.load();
    app.open_document(KETTLE);
    screen(&app, 160, 40);
    on(&mut app, "Lid", 0);
    begin(&mut app);
    for _ in 0..2 {
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Enter);
    }
    answer(&mut app, "reqs/lid.md");
    assert!(
        shown(&app)
            .0
            .contains(&"reqs/lid.md is made, with this heading as its title".into())
    );
    press(&mut app, KeyCode::Enter);
    assert!(
        read(&d, "reqs/lid.md").starts_with("# Lid\n"),
        "{}",
        app.status
    );
    assert!(!d.path().join("reqs/reqs").exists());
    press(&mut app, KeyCode::Char('n'));
    typed(&mut app, "Fits");
    press(&mut app, KeyCode::Enter);
    while matches!(app.mode, Mode::Wizard(_)) {
        press(&mut app, KeyCode::Enter);
    }
    assert!(read(&d, "reqs/lid.md").contains("Fits"), "{}", app.status);
}
