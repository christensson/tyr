//! Items whose test function is gone or switched off: what `check`, `coverage`, the list of known
//! gaps make of them (ADR 0062, 0065).

use super::*;
use std::path::Path;

const LIST: &str = "tyr-known-gaps.yaml";
const MODEL: &str = concat!(
    "id: t/lamp\nvcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n",
    "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
    "  - {name: test, test_function: true, fields: [{name: function, type: string, unique: true}]}\n",
    "links:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n",
);

fn id(n: usize) -> String {
    format!("{n:08}-0000-4000-8000-000000000000")
}

/// The requirements R-1 to R-`n`.
fn reqs(n: usize) -> String {
    (1..=n)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\nLamp {n} is on.\n</tyr-item>\n\n",
                id(n)
            )
        })
        .collect()
}

/// The item `n` of a test, which verifies R-`to`, in comments.
fn test(n: usize, to: usize) -> String {
    format!(
        "// <tyr-item id=\"{}\" type=\"test\">\n// Lamp.\n// <tyr-link type=\"verifies\" target=\"{}\"></tyr-link>\n// </tyr-item>\n",
        id(n),
        id(to)
    )
}

fn last(dir: &Path, args: &[&str]) -> (i32, String) {
    let r = tyr(dir, args);
    (
        r.code,
        r.stdout.lines().last().unwrap_or_default().to_string(),
    )
}

/// <tyr-item id="e7a3b5c1-0d94-4f6e-8b27-5c1d9e3f7a48" type="integrationtest">
/// A requirement whose only test is gone, or stands below `#if 0`, counts as covered and is named
/// below the rule; `coverage --strict` fails and says so in its last line, also beside a missing
/// link and a file not read; `info` and `report` say it with the rule. With a second test that is
/// there, below `#ifdef` or in the `#else`, or without `test_function` in the model, nothing is
/// said and the gate passes.
/// <tyr-link type="verifies" target="6daf98e6-6fc1-4a74-97ca-8ddec7603ccf"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_by_a_test_that_is_gone() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(p, "tyr-model.yaml", MODEL);
    write_file(p, "r.md", &reqs(2));
    let real = |n: usize| format!("void test_{n}(void) {{}}\n\n");
    let one = test(11, 1) + &real(1);
    let strict = ["coverage", "--strict"];
    let says = "1 item is covered only through a test that isn't there (`tyr check`)";
    let covered = "covered: 1 rule, every item has its links";
    for gone in [
        "int lamps;\n".to_string(),
        format!("#if 0\n{}#endif\n", real(2)),
    ] {
        write_file(p, "t.c", &format!("{one}{}{gone}", test(12, 2)));
        assert_eq!(last(p, &strict), (1, format!("failed: {says}")));
        assert_eq!(last(p, &["coverage"]), (0, format!("{covered}; {says}")));
        let text = tyr(p, &["coverage"]).stdout;
        let below = "\n    1 of these counts only through a test that isn't there: R-2\n";
        assert!(
            text.contains("2/2 (100%)") && text.contains(below),
            "{text}"
        );
        let j = tyr(p, &["coverage", "--format", "json"]).json();
        assert_eq!(j["rules"][0]["covered"], 2);
        assert_eq!(j["rules"][0]["test_gone_items"][0]["key"], "R-2");
        assert_eq!(j["doubts"], serde_json::json!({"test_gone": 1}));
        let row = "2 of 2 req have a test, 1 of these counts only through a test that isn't there";
        let info = tyr(p, &["info"]).stdout;
        assert!(info.contains(row), "{info}");
        let report = tyr(p, &["report"]).stdout;
        assert!(report.contains(&format!("**{says}**")), "{report}");
        assert!(report.contains("isn't there**: R-2"), "{report}");
    }
    let off = "its test is switched off by `#if 0` on line 11, so it never runs";
    let check = tyr(p, &["check"]);
    assert!(check.stdout.contains(off), "{}", check.stdout);

    // Three reasons at once: a missing link, a place not read, and the test.
    let gone = test(12, 2) + "int lamps;\n";
    write_file(p, "t.c", &gone);
    write_file(p, "x.md", "A <tyr-itme>.\n");
    let all = format!(
        "gaps: 1 rule, 0 met; 1 missing link; 1 place could not be read, so items may be missing here (`tyr check`); {says}"
    );
    assert_eq!(last(p, &strict), (1, all));
    std::fs::remove_file(p.join("x.md")).unwrap();

    // Its test is there.
    let good = |code: String| {
        write_file(p, "t.c", &(one.clone() + &code));
        assert_eq!(last(p, &strict), (0, covered.to_string()), "{code}");
        let info = tyr(p, &["info"]).stdout;
        assert!(!info.contains("isn't there"), "{info}");
    };
    good(format!("{gone}\n{}{}", test(13, 2), real(3)));
    good(format!("#ifdef LAMP\n{}{}#endif\n", test(12, 2), real(2)));
    good(format!(
        "#if 0\nint a;\n#else\n{}{}#endif\n",
        test(12, 2),
        real(2)
    ));
    let plain = MODEL.replace("test_function: true, ", "");
    assert_ne!(plain, MODEL);
    write_file(p, "tyr-model.yaml", &plain);
    good(gone);
}

/// <tyr-item id="b8d4f2a6-3c71-4e05-9a8d-6f2b1c7e4d90" type="integrationtest">
/// A known gap is not closed by a link from a test that is gone: no `stale-known-gap`, and `check
/// --fix` leaves the list. A test that is there closes it, and `--fix` names what it takes off
/// with its reason. When that test goes before the next commit, `check`, `delete` and `unlink`
/// say what the list accepted and the command for a person, and none writes the list; after the
/// commit, and of a gap the list never held, nothing is said.
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn a_test_that_is_gone_closes_no_known_gap() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(p, "tyr-model.yaml", MODEL);
    write_file(p, "r.md", &reqs(3));
    write_file(p, "t.c", &(test(13, 3) + "void test_3(void) {}\n"));
    let list = format!(
        "gaps:\n  - missing: incoming verifies from test\n    reason: The bench comes in May.\n    items:\n      - {}  # R-1\n",
        id(1)
    );
    write_file(p, LIST, &list);
    let commit = |m: &str| git(p, &["add", "-A"]) && git(p, &["commit", "-qm", m]);
    if !(git(p, &["init", "-q"]) && commit("one")) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let read = || std::fs::read_to_string(p.join(LIST)).unwrap();
    // An item for R-1 above no test, as an assistant writes one that cannot write code.
    let with = |code: &str| {
        let all = test(13, 3) + "void test_3(void) {}\n\n" + &test(11, 1) + code;
        write_file(p, "t.c", &all);
    };
    for code in ["", "int lamp;\n", "#if 0\nvoid test_1(void) {}\n#endif\n"] {
        with(code);
        let r = tyr(p, &["check", "--fix"]);
        assert!(r.stdout.contains("[no-test-function]"), "{}", r.stdout);
        assert!(!r.stdout.contains("stale-known-gap"), "{}", r.stdout);
        assert!(!r.stdout.contains("off the list"), "{}", r.stdout);
        assert_eq!(read(), list);
    }
    with("void test_1(void) {}\n");
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("[stale-known-gap]"), "{}", r.stdout);
    let r = tyr(p, &["check", "--fix"]);
    let took = "took 1 closed gap off the list: R-1 (The bench comes in May.)\n";
    assert!(r.stdout.contains(took), "{}", r.stdout);
    let shorter = read();
    assert_ne!(shorter, list);

    let again = "R-1: 'incoming verifies from test' was accepted as missing until this change: The bench comes in May. A person can accept it again: `tyr known-gaps --add R-1 --rule verifies --reason \"The bench comes in May.\"`";
    for args in [
        &["unlink", &id(11), "verifies", "R-1"][..],
        &["delete", &id(11)],
    ] {
        with("void test_1(void) {}\n");
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(r.stdout.matches(again).count(), 1, "{args:?}: {}", r.stdout);
        let r = tyr(p, &["check"]);
        assert_eq!((r.stdout + &r.stderr).matches(again).count(), 1, "{args:?}");
        // R-3 was never on the list, and R-2 has no test either.
        assert_eq!(read(), shorter);
    }
    let r = tyr(p, &["unlink", &id(13), "verifies", "R-3"]);
    assert!(!r.stdout.contains("was accepted"), "{}", r.stdout);
    assert!(commit("two"));
    let r = tyr(p, &["check"]);
    assert!(!(r.stdout + &r.stderr).contains("was accepted"));
    // The command does what it says.
    write_file(p, LIST, &list);
    assert!(commit("three"));
    write_file(p, LIST, &shorter);
    let r = tyr(p, &["check"]);
    assert_eq!((r.stdout + &r.stderr).matches(again).count(), 1);
    let add = [
        "known-gaps",
        "--add",
        "R-1",
        "--rule",
        "verifies",
        "--reason",
    ];
    let r = tyr(p, &[&add[..], &["The bench comes in May."]].concat());
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read().contains(&id(1)));
}
