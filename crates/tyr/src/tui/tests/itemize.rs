//! Items made of a document's text: what is said of each paragraph before the write, and keys
//! from the numbers of the text (SW-CREATE-25, SW-CREATE-26).

use super::*;
use tyr_core::api::Access;

const MODEL: &str = concat!(
    "items:\n  - name: req\n    required_words: [shall, must]\n    fields:\n",
    "      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true, show: true}\n",
);

const OLD: &str = concat!(
    "# Lamp\n\n",
    "R-5 The user can set the level.\n\n",
    "R-6 The lamp shall light at dusk.\n\n",
    "At noon it is dark.\n\n",
    "R-7 The lamp cannot flash.\n",
);

/// A project with `old.md`, open in Document, all of its text below the heading chosen.
fn chosen(text: &str) -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
    std::fs::write(d.path().join("old.md"), text).unwrap();
    let root = d.path().canonicalize().unwrap();
    let mut app = App::new(Workspace::open(&root, Access::ReadWrite).unwrap(), None).unwrap();
    app.open_document("old.md");
    choose(&mut app);
    (d, app)
}

fn choose(app: &mut App) {
    screen(app, 80, 24);
    press(app, KeyCode::Char('V'));
    press(app, KeyCode::Char('j'));
    for _ in 0..12 {
        press(app, KeyCode::Char('J'));
    }
    press(app, KeyCode::Char('c'));
}

fn labels(app: &App) -> Vec<String> {
    let p = picker(app);
    let mut all = vec![p.title.clone()];
    all.extend(p.options.iter().map(|o| o.label.clone()));
    all
}

fn read(d: &tempfile::TempDir) -> String {
    std::fs::read_to_string(d.path().join("old.md")).unwrap()
}

/// <tyr-item id="a1e60a6a-23cf-418a-b70a-5cd4b166d5c2" type="unittest">
/// A numbered document: one item per paragraph first, the numbers as keys first, and before
/// the write a row for every chosen paragraph, one joined for its words with the reason at 80
/// columns by 24 rows; the items written are those rows, and turned back into text the file
/// is as it was.
/// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
/// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn a_numbered_document_keeps_its_numbers() {
    let (d, mut app) = chosen(OLD);
    assert_eq!(
        labels(&app),
        [
            "Make",
            "One per paragraph  (3 items, 1 joined)",
            "One item  (1 item)",
            "Every paragraph  (4 items)",
        ]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        labels(&app),
        [
            "Key (req, all 3)",
            "from the text (R-5 … R-7)",
            "counting up"
        ]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        labels(&app),
        [
            "Make 3 items? 1 joined",
            "make 3 items in old.md",
            "  R-5  R-5 The user can set the level.  (line 3)",
            "  R-6  R-6 The lamp shall light at dusk.  (line 5)",
            "      joined (no shall or must): At noon it is dark.  (line 7)",
            "  R-7  R-7 The lamp cannot flash.  (line 9)",
            "cancel",
        ]
    );
    let s = screen(&app, 80, 24);
    assert!(s.contains("joined (no shall or must): At noon"), "{s}");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.status.starts_with("made R-5, R-6, R-7 of the text"),
        "{}",
        app.status
    );
    let made = read(&d);
    assert_eq!(made.matches("<tyr-item ").count(), 3);
    for k in ["R-5", "R-6", "R-7"] {
        app.focus_key_for_test(k);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('b'));
    }
    assert_eq!(read(&d), OLD);
}

/// <tyr-item id="bdde32bc-28ef-4b03-8182-c6ebfc585b1a" type="unittest">
/// Counting up, a row whose key is not the number of its text says so; where the numbers
/// can't be the keys, no choice is offered and the key's question says why, at 80 columns; a
/// text left out is a row with its reason. One item is offered the number of its text.
/// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
/// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
/// </tyr-item>
#[test]
fn keys_that_are_not_the_numbers_say_so() {
    let (_d, mut app) = chosen(OLD);
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "counting");
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).1, "R-#");
    press(&mut app, KeyCode::Enter);
    let rows = labels(&app);
    assert_eq!(
        rows[2],
        "  R-1  ≠ R-5 in the text  R-5 The user can set the level.  (line 3)"
    );

    let taken = concat!(
        "# Lamp\n\nIt can.\n\nR-5 It shall.\n\nR-6 It must.\n\n",
        "<tyr-item id=\"1a2b3c4d-0000-4000-8000-000000000000\" type=\"req\" key=\"R-6\">\n\n### Theirs\n\nIt shall.\n</tyr-item>\n",
    );
    let (_d, mut app) = chosen(taken);
    press(&mut app, KeyCode::Enter);
    assert_eq!(question(&app).1, "R-#");
    let s = screen(&app, 80, 24);
    assert!(
        s.contains("not from the") && s.contains("text: R-6 is taken by 1a2b3c4d"),
        "{s}"
    );
    press(&mut app, KeyCode::Enter);
    let rows = labels(&app);
    assert_eq!(rows[0], "Make 2 items? 1 left out");
    assert_eq!(
        rows[2],
        "      left out (no shall or must): It can.  (line 3)"
    );

    let (_d, mut app) = chosen("# Lamp\n\nR-8 The lamp shall light.\n");
    answer(&mut app, "Light");
    assert_eq!(question(&app).1, "R-8");
}

/// <tyr-item id="2e9a1356-9ba7-4565-a94c-257896374014" type="unittest">
/// What was shown is what is written, or nothing is: a key that another writer takes, or the
/// file changed, after the rows are shown, writes nothing and asks again.
/// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
/// </tyr-item>
#[test]
fn nothing_else_is_written_than_was_shown() {
    let other = |d: &tempfile::TempDir, file: &str, key: &str| {
        let ws = Workspace::open(&d.path().canonicalize().unwrap(), Access::ReadWrite).unwrap();
        let args = tyr_core::api::create::CreateArgs {
            item_type: "req".into(),
            file: Some(file.into()),
            title: Some("Theirs".into()),
            text: Some("It shall.".into()),
            fields: vec![format!("key={key}")],
            ..Default::default()
        };
        tyr_core::api::create::run(&ws, &args).unwrap();
    };
    // A number of the text taken meanwhile.
    let (d, mut app) = chosen(OLD);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    other(&d, "new.md", "R-6");
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d), OLD);
    let said = question(&app).2.expect(&app.status);
    assert!(said.contains("R-6"), "{said}");
    assert_eq!(question(&app).1, "R-#");
    // The free keys moved: the rows are shown again with the new ones.
    let (d, mut app) = chosen("# Lamp\n\nIt shall a.\n\nIt shall b.\n");
    typed(&mut app, "per paragraph");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(labels(&app)[2].starts_with("  R-1  "), "{:?}", labels(&app));
    other(&d, "new.md", "R-1");
    app.reload().unwrap();
    press(&mut app, KeyCode::Enter);
    let said = question(&app).2.expect(&app.status);
    assert!(said.contains("changed since it was read"), "{said}");
    assert!(labels(&app)[2].starts_with("  R-2  "), "{:?}", labels(&app));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.starts_with("made R-2, R-3"), "{}", app.status);
    // The text itself.
    let (d, mut app) = chosen(OLD);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let changed = OLD.replace("At noon", "At night");
    std::fs::write(d.path().join("old.md"), &changed).unwrap();
    app.reload().unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(read(&d), changed, "{}", app.status);
}

/// <tyr-item id="dcd5caf2-6aa6-474c-8e2a-4438d05b099c" type="unittest">
/// A text of 1,000 paragraphs is asked about with work that grows with its length, not with
/// its square, and lists a row for each.
/// <tyr-link type="verifies" target="dff4a937-7aea-4ed0-a880-c7e5a8b87a33"></tyr-link>
/// </tyr-item>
#[test]
fn a_thousand_paragraphs_are_listed() {
    let text: String = (0..1000)
        .map(|k| format!("R-{k} The lamp can.\n\n"))
        .collect();
    let (_d, mut app) = chosen(&format!("# Lamp\n\n{text}"));
    press(&mut app, KeyCode::Esc);
    let c = app.choice.as_mut().unwrap();
    c.head = c.anchor + 999;
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(labels(&app).len(), 1003, "{}", app.status);
}
