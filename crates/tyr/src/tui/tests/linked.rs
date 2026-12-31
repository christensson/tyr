//! A new link counts as reviewed only against the text the user chose, in every dialog that
//! writes one; and `R` in Review marks a link only for the two texts it shows.

use super::app::{Prompt, WizardKind};
use super::*;

const SW: &str = "requirements/software/brake-sw.md";
const SYS: &str = "requirements/system/brake.md";
const PLAIN: &str = "requirements/software/plain.md";
/// The target of every new link here, a sentence of it and one of another item of its file.
const TARGET: &str = "SYS-BRK-1";
const OF_IT: &str = "when the driver presses";
const OF_ANOTHER: &str = "### Brake light";

fn act(app: &mut App, c: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(c));
}

/// Another program's change of `part` in the file of the target.
fn change(d: &Example, part: &str) {
    let path = d.path().join(SYS);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(part), "{part}");
    write_later(&path, &text.replacen(part, &format!("{part}, changed"), 1));
}

/// Answer every question open, the target when one asks for a link: `change` is made with it
/// chosen, before Enter, or before the first answer where the link is to the item in focus.
fn answered(app: &mut App, from_focus: bool, change: impl Fn()) {
    if from_focus {
        change();
    }
    for _ in 0..12 {
        let Mode::Wizard(w) = &app.mode else { return };
        let link = w.kind == WizardKind::Link;
        assert_eq!(w.error, None);
        match &w.prompt {
            Prompt::Pick(p) if p.title.contains(" link") || (link && w.answers.is_empty()) => {
                typed(app, TARGET);
                if !from_focus {
                    change();
                }
            }
            Prompt::Pick(p) if p.title.starts_with("Make") && p.title != "Make" => {}
            Prompt::Pick(p) if p.title == "Make" => typed(app, "One item"),
            Prompt::Pick(p) if p.options.iter().any(|o| o.label.starts_with("sw_req")) => {
                typed(app, "sw_req")
            }
            Prompt::Pick(p) if p.unchosen => press(app, KeyCode::Down),
            Prompt::Pick(_) | Prompt::Look(_) => {}
            Prompt::Input(i) if i.value.is_empty() => typed(app, "Hill hold"),
            Prompt::Input(_) => {}
        }
        press(app, KeyCode::Enter);
    }
    panic!("the questions do not end: {}", screen(app, 120, 40));
}

/// <tyr-item id="aa09a80e-3a45-4fd4-a1f5-0a6d0c2f1b01" type="unittest">
/// A link added, a new item downstream, after another, under a heading, like another and made of
/// a document's text: the link of an item with a text is born reviewed when its target, or only
/// another item of the target's file, is as it was chosen, without a word of it; when the target's
/// text changed on disk since, the link is written all the same, waits for a review, and the
/// status line says why. An item just created has the template's text: its link waits for that.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_link_is_reviewed_only_against_the_text_chosen() {
    type Open = fn(&mut App);
    let dialogs: [(&str, bool, Open); 6] = [
        ("add a link", false, |app| {
            app.focus_key_for_test("SW-BRK-2");
            act(app, 'a');
        }),
        ("downstream", true, |app| {
            app.focus_key_for_test(TARGET);
            press(app, KeyCode::Char('c'));
        }),
        ("after an item", false, |app| {
            app.focus_key_for_test("SW-BRK-1");
            press(app, KeyCode::Char('n'));
        }),
        ("like an item", false, |app| {
            app.focus_key_for_test("SW-BRK-9");
            act(app, 'N');
        }),
        ("under a heading", false, |app| {
            app.open_document(SW);
            screen(app, 120, 40);
            select_heading(app, "More", 0);
            press(app, KeyCode::Char('n'));
        }),
        ("of a text", false, |app| {
            app.open_document(PLAIN);
            screen(app, 120, 40);
            for c in ['V', 'j', 'c'] {
                press(app, KeyCode::Char(c));
            }
        }),
    ];
    for (name, from_focus, open) in dialogs {
        for (part, reviewed) in [(None, true), (Some(OF_ANOTHER), true), (Some(OF_IT), false)] {
            let (d, mut app) = example();
            write_later(&d.path().join(PLAIN), "# Plain\n\nThe horn shall sound.\n");
            // One without the link its type must have, which one like it is then asked for.
            let bare = "\n```xml tyr\n<tyr-item id=\"aa09a80e-3a45-4fd4-a1f5-0a6d0c2f1b99\" type=\"sw_req\" asil=\"D\" key=\"SW-BRK-9\">\n```\n\n### Bare\n\nB.\n\n```xml tyr\n</tyr-item>\n```\n\n## More\n\nM.\n";
            let sw = std::fs::read_to_string(d.path().join(SW)).unwrap();
            write_later(&d.path().join(SW), &(sw + bare));
            app.reload().unwrap();
            let ids = |app: &App| -> Vec<(String, String, Option<String>)> {
                (app.ws.project().items.iter())
                    .flat_map(|i| {
                        i.links
                            .iter()
                            .map(|l| (i.id.clone(), l.target.clone(), l.reviewed.clone()))
                    })
                    .collect()
            };
            let before = ids(&app);
            open(&mut app);
            answered(&mut app, from_focus, || {
                if let Some(part) = part {
                    change(&d, part);
                }
            });
            let mut new = ids(&app);
            new.retain(|l| !before.contains(l));
            let said = format!("{name}, {part:?}: {} {new:?}", app.status);
            assert_eq!(new.len(), 1, "{said}");
            let has_text = ["add a link", "of a text"].contains(&name);
            assert_eq!(new[0].2.is_some(), reviewed && has_text, "{said}");
            let why = "refines SYS-BRK-1, to be reviewed: it changed since you chose it";
            assert_eq!(app.status.contains(why), !reviewed, "{said}");
            let why = "refines SYS-BRK-1, to be reviewed: the new item's title or text is still a placeholder";
            assert_eq!(app.status.contains(why), reviewed && !has_text, "{said}");
            assert!(!app.status.contains("[unreviewed-link]"), "{said}");
        }
    }
}

/// <tyr-item id="e94fa6c0-167c-429d-bdd8-bbb68d51836d" type="unittest">
/// A link to an item of another project is held to the same: born reviewed when that item is as
/// it was chosen, else written to be reviewed, and said so.
/// <tyr-link type="verifies" target="47de7152-5307-4113-98d8-8eefe6731cae"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_to_another_project_too() {
    for changes in [false, true] {
        let (d, mut app) = example();
        app.focus_key_for_test("SYS-BRK-2");
        let links = |app: &App| app.ws.item_ref(app.focus.unwrap()).links.clone();
        let before = links(&app).len();
        act(&mut app, 'a');
        typed(&mut app, "CUS-BRK-1");
        if changes {
            let top = d.path().parent().unwrap().join("brake-customer-reqs");
            let path = top.join("requirements").join("customer.md");
            let text = std::fs::read_to_string(&path).unwrap();
            let at = text.find("```\n\n### ").unwrap() + "```\n\n### ".len();
            write_later(&path, &format!("{}Now {}", &text[..at], &text[at..]));
        }
        press(&mut app, KeyCode::Enter);
        let now = links(&app);
        assert_eq!(now.len(), before + 1, "{}", app.status);
        let new = now.iter().find(|l| l.reviewed.is_none());
        assert_eq!(new.is_some(), changes, "{}", app.status);
        let why = "linked satisfies CUS-BRK-1, to be reviewed: it changed since you chose it";
        assert_eq!(app.status.starts_with(why), changes, "{}", app.status);
    }
}

/// <tyr-item id="84d36b5a-03d5-4dfe-bb33-f8ad4a6b3adf" type="unittest">
/// `R` in Review marks a link only for its own item as it is shown too: when that item's text
/// or a field that counts changes on disk meanwhile, nothing is written, the item is named as
/// the one that changed, its new text is shown, and the next `R` marks the link. A field that
/// does not count, another link of the item and the item moved down its file ask nothing.
/// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_is_marked_only_for_the_item_shown() {
    let relates = "</tyr-item>\n```\n";
    let more = format!(
        "<tyr-link type=\"relates\" target=\"53f01fb8-6050-41b0-82f1-4868135b4f67\"/>\n{relates}"
    );
    for (from, to, asks) in [
        ("within 10 ms[^", "within 90 ms[^", true),
        ("latency_ms=\"10\"", "latency_ms=\"90\"", true),
        (
            "asil=\"D\" status=\"approved\"",
            "asil=\"D\" status=\"draft\"",
            false,
        ),
        (relates, more.as_str(), false),
        ("# ", "Moved down.\n\n# ", false),
    ] {
        let (d, mut app) = example();
        change(&d, OF_IT);
        app.reload().unwrap();
        app.focus_key_for_test("SW-BRK-1");
        press(&mut app, KeyCode::Char('5'));
        app.load();
        screen(&app, 160, 60);
        let at = d.path().join(SW);
        let before = std::fs::read_to_string(&at).unwrap();
        assert!(before.contains(from), "{from}");
        let theirs = before.replacen(from, to, 1);
        write_later(&at, &theirs);
        press(&mut app, KeyCode::Char('R'));
        if asks {
            let said = "SW-BRK-1 changed while you read it: look again, then R";
            assert!(app.status.starts_with(said), "{from}: {}", app.status);
            assert_eq!(std::fs::read_to_string(&at).unwrap(), theirs);
            app.load();
            let s = screen(&app, 160, 60);
            assert!(s.contains("90"), "{s}");
            press(&mut app, KeyCode::Char('R'));
        }
        let said = "reviewed SW-BRK-1 refines → SYS-BRK-1";
        assert!(app.status.starts_with(said), "{from}: {}", app.status);
        assert_ne!(std::fs::read_to_string(&at).unwrap(), theirs);
    }
}

/// <tyr-item id="80cba732-788a-4437-a774-0d0db9602212" type="unittest">
/// The questions for a link to add or to remove and for an item to refer to or to list open
/// with nothing chosen: Enter writes nothing and says to choose first, at 160 and 70 columns
/// no row is marked, and ↓ then chooses the first. The question which link to remove that
/// Review's `x` asks has the link judged chosen.
/// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"></tyr-link>
/// </tyr-item>
#[test]
fn no_item_is_chosen_beforehand() {
    let (d, mut app) = example();
    let sw = || std::fs::read_to_string(d.path().join(SW)).unwrap();
    let before = sw();
    for c in ['a', 'x', 'f', 'l'] {
        app.focus_key_for_test("SW-BRK-1");
        act(&mut app, c);
        for w in [160, 70] {
            let s = screen(&app, w, 40);
            assert!(!s.contains("▶"), "{c}: {s}");
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.status, "choose one first: ↑ ↓ or type", "{c}");
        assert_eq!(sw(), before, "{c}");
        press(&mut app, KeyCode::Down);
        let first = picker(&app).options[picker(&app).filtered[0]].value.clone();
        assert_eq!(picker(&app).current().map(|o| o.value.clone()), Some(first));
        press(&mut app, KeyCode::Esc);
    }

    change(&d, OF_IT);
    app.reload().unwrap();
    app.focus_key_for_test("SW-BRK-1");
    press(&mut app, KeyCode::Char('5'));
    app.load();
    for c in ['x', 'x'] {
        press(&mut app, KeyCode::Char(c));
    }
    let chosen = picker(&app).current().map(|o| o.label.clone());
    assert!(chosen.is_some_and(|l| l.starts_with("refines → SYS-BRK-1")));
}

/// <tyr-item id="0cd5c015-9a60-498b-8da3-31681046adf4" type="unittest">
/// A write refused while its question is open does not make the target's text of then the one
/// chosen: answered again with the same item, the link waits for a review and the status line
/// says why. A link that the upper item writes to the new one waits too, that one being without
/// a text.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_refusal_and_a_link_down_record_no_review() {
    // One link type goes from a software to a system requirement: the target is the last question.
    let with = |change: [&str; 2]| {
        let (d, _) = example();
        let path = d.path().join("tyr-model.yaml");
        let model = std::fs::read_to_string(&path).unwrap();
        assert!(model.contains(change[0]));
        std::fs::write(&path, model.replacen(change[0], change[1], 1)).unwrap();
        let root = d.path().canonicalize().unwrap();
        let ws = tyr_core::api::Workspace::open(&root, tyr_core::api::Access::ReadWrite).unwrap();
        (d, App::new(ws, None).unwrap())
    };
    let relates = "  - name: relates\n";
    let (d, mut app) = with([relates, "  - name: relates\n    from: note\n"]);
    app.focus_key_for_test("SW-BRK-2");
    act(&mut app, 'a');
    typed(&mut app, TARGET);
    change(&d, OF_IT);
    let sw = std::fs::read_to_string(d.path().join(SW)).unwrap();
    let open = format!("{sw}\n<<<<<<< HEAD\nA.\n=======\nB.\n>>>>>>> side\n");
    write_later(&d.path().join(SW), &open);
    press(&mut app, KeyCode::Enter);
    let Mode::Wizard(w) = &app.mode else {
        panic!("{}", app.status)
    };
    assert!(
        w.error.is_some(),
        "{} {}",
        app.status,
        screen(&app, 120, 30)
    );
    write_later(&d.path().join(SW), &sw);
    press(&mut app, KeyCode::Enter);
    let why = "linked refines SYS-BRK-1, to be reviewed: it changed since you chose it";
    assert!(app.status.starts_with(why), "{}", app.status);

    let down = "links:\n  - {name: broken_down, from: sys_req, to: sw_req, direction: down, review: true}\n";
    let (_d, mut app) = with(["links:\n", down]);
    app.focus_key_for_test(TARGET);
    press(&mut app, KeyCode::Char('c'));
    typed(&mut app, "broken_down");
    for _ in 0..8 {
        if !matches!(app.mode, Mode::Wizard(_)) {
            break;
        }
        press(&mut app, KeyCode::Enter);
        if let Mode::Wizard(w) = &app.mode {
            match &w.prompt {
                Prompt::Input(i) if i.value.is_empty() => typed(&mut app, "Lamp"),
                Prompt::Pick(p) if p.unchosen => press(&mut app, KeyCode::Down),
                _ => {}
            }
        }
    }
    assert!(app.status.starts_with("created "), "{}", app.status);
    let p = app.ws.project();
    let down: Vec<_> = (p.items.iter().flat_map(|i| &i.links))
        .filter(|l| l.link_type == "broken_down")
        .collect();
    assert_eq!(down.len(), 1);
    assert_eq!(down[0].reviewed, None, "{}", app.status);
    let why = "broken_down to it, to be reviewed: the new item's title or text is still";
    assert!(app.status.contains(why), "{}", app.status);
}
