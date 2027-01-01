use super::*;

const CODE: &str = include_str!("../report.rs");

fn run(line: &str, own: bool) -> RunShown {
    RunShown {
        line: line.into(),
        at: String::new(),
        own,
    }
}

/// <tyr-item id="bd2917ae-4f7f-4a14-a9c5-880dbb5a9d86" type="unittest">
/// The dialog opens where the user is: in Impact with the change since the version compared with,
/// which the address has, elsewhere with a baseline, whatever version an address still names. What
/// is typed in Impact and not compared is not asked for.
/// <tyr-link type="verifies" target="975a186b-f584-4a74-9884-aacaa81e8fa0"></tyr-link>
/// </tyr-item>
#[test]
fn opens_where_the_user_is() {
    let at = |persp, base: Option<&str>| {
        Opening::at(&Route {
            persp,
            base: base.map(str::to_string),
            ..Route::default()
        })
    };
    let change = |since: &str| Opening {
        change: true,
        since: since.into(),
    };
    assert_eq!(at(Persp::Impact, Some("v1")), change("v1"));
    assert_eq!(at(Persp::Impact, None), change(""));
    for persp in [Persp::Browse, Persp::Check, Persp::Review] {
        assert_eq!(at(persp, Some("v1")), Opening::default());
    }
    // One button, at its three places, and the command of the palette.
    for (code, n) in [
        (include_str!("../views/overview.rs"), 1),
        (include_str!("../views/impact.rs"), 1),
        (include_str!("../views/results/files.rs"), 1),
    ] {
        assert_eq!(code.matches("{crate::report::button()}").count(), n);
    }
    let palette = include_str!("../shell/palette.rs");
    assert!(palette.contains(r#""save-report" => crate::report::open(),"#));
    // The address has each version compared with.
    let impact = include_str!("../views/impact.rs");
    assert!(impact.contains("r.base = Some(b).filter(|b| !b.is_empty());"));
}

/// <tyr-item id="d65cec93-599e-4f43-a9b1-d68e1823f539" type="unittest">
/// What the server is asked is what the form shows: a change with its base, also a blank one, and
/// without a run or the baseline's version; a baseline of the version typed, with the run shown,
/// whose line is sent when this tab named it; without version control a baseline of the files as
/// they are.
/// <tyr-link type="verifies" target="975a186b-f584-4a74-9884-aacaa81e8fa0"></tyr-link>
/// </tyr-item>
#[test]
fn asks_for_what_is_shown() {
    let all = Chosen {
        change: false,
        since: " v1 ".into(),
        of: " v2 ".into(),
        run: true,
        strict: true,
    };
    let own = run("'a b.log'", true);
    let baseline = SaveReportArgs {
        head: Some("v2".into()),
        strict: true,
        run: true,
        files: Some("'a b.log'".into()),
        ..Default::default()
    };
    assert_eq!(asked(&all, true, Some(&own)), baseline);
    // The start's files are not named again.
    let start = asked(&all, true, Some(&run("s.log", false)));
    assert_eq!((start.run, start.files), (true, None));
    let none = asked(&all, true, None);
    assert_eq!((none.run, none.files), (false, None));
    let unticked = Chosen {
        run: false,
        ..all.clone()
    };
    let unticked = asked(&unticked, true, Some(&own));
    assert_eq!((unticked.run, unticked.files), (false, None));
    let change = Chosen {
        change: true,
        ..all.clone()
    };
    let since = |base: &str| SaveReportArgs {
        base: Some(base.into()),
        strict: true,
        ..Default::default()
    };
    assert_eq!(asked(&change, true, Some(&own)), since("v1"));
    let blank = Chosen {
        since: " ".into(),
        ..change.clone()
    };
    assert_eq!(asked(&blank, true, Some(&own)), since(""));
    let as_they_are = SaveReportArgs {
        head: None,
        ..baseline
    };
    assert_eq!(asked(&change, false, Some(&own)), as_they_are);
}

/// <tyr-item id="092bfa68-9cee-47d5-9591-be223d79e50c" type="unittest">
/// The report's text goes into a file of a type that no browser draws, and into no page; the
/// project it is of is the one shown at the click. Making, a file and a refusal each have
/// their words, and another option ends the request and takes them away, as does closing.
/// <tyr-link type="verifies" target="975a186b-f584-4a74-9884-aacaa81e8fa0"></tyr-link>
/// </tyr-item>
#[test]
fn a_report_is_a_file_and_says_so() {
    assert!(!CODE.contains(&["inner", "_html"].concat()));
    assert_eq!(CODE.matches("set_type(").count(), 1);
    assert!(CODE.contains(r#"kind.set_type("application/octet-stream");"#));
    // The text is read twice: into the file, and for how long it is.
    assert_eq!(
        CODE.replace("command.text()", "").matches(".text").count(),
        2
    );
    for part in [
        "let (p, ask) = (s.project(), serde_json::json!(ask));",
        "let asks = Latest::of_view();\n    on_cleanup(drops);",
        "loading(\"Making the report…\")",
        "Err(why) => view! { <p class=\"error-text\">{said(&why)}</p> }",
        "\"Ready: \"",
        "\"Save it again\"",
    ] {
        assert!(CODE.contains(part), "{part}");
    }
    let other = CODE.split("// Other options:").nth(1).unwrap();
    let other = &other[..other.find("});").unwrap()];
    for part in [
        "ask.with(|_| ())",
        "asks.forget()",
        "making.set(None)",
        "drops()",
    ] {
        assert!(other.contains(part), "{part}");
    }
    let switch = CODE.split("pub fn dialog()").nth(1).unwrap();
    assert!(switch.contains("project.with(|_| ());\n        s.report.set(None);"));
    // A memo only tracked is not read: its first read later is a change, and none before it is heard of.
    assert!(!CODE.contains(".track()"));
    for (bytes, said) in [
        (812, "812 bytes"),
        (999, "999 bytes"),
        (1_000, "1 kB"),
        (411_600, "412 kB"),
        (999_499, "999 kB"),
        (999_500, "1.0 MB"),
        (3_460_000, "3.5 MB"),
    ] {
        assert_eq!(size(bytes), said);
    }
}

/// <tyr-item id="e3ec7fbf-49c4-4265-849f-1c204180501f" type="unittest">
/// Tab goes round in the dialog: from its last control to the first, back from the first or from
/// the dialog itself to the last, and otherwise as the browser moves it. The page's own keys do
/// nothing while it is open but close it, and closing gives the keyboard back.
/// <tyr-link type="verifies" target="975a186b-f584-4a74-9884-aacaa81e8fa0"></tyr-link>
/// </tyr-item>
#[test]
fn the_keyboard_stays_in_the_dialog() {
    assert_eq!(wraps(5, Some(4), false), Some(0));
    assert_eq!(wraps(5, Some(0), true), Some(4));
    assert_eq!(wraps(5, None, true), Some(4));
    for (at, back) in [(None, false), (Some(0), false), (Some(2), true)] {
        assert_eq!(wraps(5, at, back), None);
    }
    assert_eq!(wraps(0, None, true), None);
    let shell = include_str!("../shell.rs");
    let keys = shell.split("fn keys()").nth(1).unwrap();
    let first = keys.find("s.report.with_untracked(Option::is_some)");
    assert!(first.unwrap() < keys.find("// Ctrl+F").unwrap());
    // Before any key is heard, so that `R` on a link or a text of it marks nothing below.
    let before = shell.split("fn before_keys()").nth(1).unwrap();
    let first = before.find("if s.report.with_untracked(Option::is_some) {\n            return;");
    assert!(first.unwrap() < before.find("keyboard::stray(&e)").unwrap());
    let back = shell
        .split("gives the keyboard back to where it was")
        .nth(1);
    assert!(back.unwrap()[..400].contains("|| report;"));
}

/// <tyr-item id="5e208e38-3091-4b34-993b-179e2981443a" type="unittest">
/// Where no command can be written for the shells of Windows, the report made and Results offer
/// nothing to copy: each has its button from the command's text alone, which is none then.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn no_command_is_not_copied() {
    let button = |code: &str, from: &str, copies: &str| {
        assert_eq!(code.matches(copies).count(), 1, "{copies}");
        let (from, copied) = (code.find(from).unwrap(), code.find(copies).unwrap());
        assert!(from < copied, "{copies}");
    };
    button(
        CODE,
        "Some(command) => {",
        "copy(&command, \"the command\")",
    );
    assert!(CODE.contains("let same = match r.command.text().map(str::to_string) {"));
    let results = include_str!("../views/results.rs");
    button(
        results,
        "command.get().map(|c| view! {",
        "copy(&c, \"the command\")",
    );
    assert!(!CODE.contains("or_why") && !results.contains("or_why"));
}
