//! The tests of the list of known gaps (ADR 0065): matched, stale and written.

use super::*;
use crate::api::check::{CheckArgs, CheckResult};
use crate::api::{Access, Workspace, check};
use crate::vcs::testing::{git, has_git};

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("{n:08}-1111-4111-8111-111111111111")
}

/// Requirements that need a link from a test and one from an analysis, and a field.
const MODEL: &str = "\
id: t/lamp
externals:
  - {id: t/up, path: ../up}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true}
      - {name: wants, type: string, required: true}
      - {name: size, type: int}
  - name: analysis
  - name: test
links:
  - {name: verifies, from: [test], to: [req], require_incoming: error}
  - {name: studies, from: [analysis], to: [req], require_incoming: warn}
";

/// An item `n` of `ty`, with `inside` in its tags.
fn item(n: usize, ty: &str, inside: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"{}\" type=\"{ty}\">\n```\n\n### Item {n}\n\nText.\n\n\
         ```xml tyr\n{inside}</tyr-item>\n```\n\n",
        id(n)
    )
}

fn field(name: &str, value: &str) -> String {
    format!("<tyr-field name=\"{name}\">{value}</tyr-field>\n")
}

fn link(name: &str, n: usize) -> String {
    format!("<tyr-link type=\"{name}\" target=\"{}\"/>\n", id(n))
}

/// An entry of the list for `items`.
fn entry(missing: &str, reason: &str, items: &[usize]) -> String {
    let items: String = (items.iter())
        .map(|n| format!("      - {}  # R-{n}\n", id(*n)))
        .collect();
    format!("  - missing: {missing}\n    reason: {reason}\n    items:\n{items}")
}

struct Dir {
    d: tempfile::TempDir,
}

impl Dir {
    /// A project of [`MODEL`]: requirements 1 to 3 without a test, 1 without `wants` too.
    fn new() -> Dir {
        let dir = Dir {
            d: tempfile::tempdir().unwrap(),
        };
        dir.write("p/tyr-model.yaml", MODEL);
        dir.write("up/tyr-model.yaml", "id: t/up\nitems:\n  - name: need\n");
        dir.items(&[]);
        dir
    }

    /// The three requirements, with links from tests to those of `tested`.
    fn items(&self, tested: &[usize]) {
        let wants = field("wants", "light");
        let mut text = "# R\n\n".to_string();
        text += &item(1, "req", &field("key", "R-1"));
        text += &item(2, "req", &(field("key", "R-2") + &wants));
        text += &item(3, "req", &(field("key", "R-3") + &wants));
        for n in tested {
            text += &item(50 + n, "test", &link("verifies", *n));
        }
        text += &item(
            90,
            "analysis",
            &(1..=3).map(|n| link("studies", n)).collect::<String>(),
        );
        self.write("p/r.md", &text);
    }

    fn root(&self) -> std::path::PathBuf {
        self.d.path().join("p")
    }

    fn write(&self, file: &str, text: &str) {
        let f = self.d.path().join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    fn list(&self, entries: &[String]) {
        self.write(
            &format!("p/{FILE}"),
            &format!("gaps:\n{}", entries.concat()),
        );
    }

    fn open(&self) -> Workspace {
        Workspace::open(&self.root(), Access::ReadWrite).unwrap()
    }

    fn check(&self) -> CheckResult {
        checked(&mut self.open())
    }
}

fn checked(ws: &mut Workspace) -> CheckResult {
    let args = CheckArgs {
        strict: true,
        ..Default::default()
    };
    check::run(ws, &args).unwrap()
}

/// What a check reports: each code with its item.
fn found(r: &CheckResult) -> Vec<String> {
    (r.diagnostics.iter().flatten())
        .map(|d| format!("{} {}", d.code, d.item.as_deref().unwrap_or("-")))
        .collect()
}

fn count(r: &CheckResult) -> usize {
    r.known_gaps.iter().map(|g| g.count).sum()
}

const NO_TEST: [&str; 3] = [
    "missing-incoming-link R-1",
    "missing-incoming-link R-2",
    "missing-incoming-link R-3",
];
const NO_FIELD: &str = "missing-field R-1";

/// What the check finds without a list, in its order.
fn all() -> Vec<String> {
    let mut all = vec![NO_FIELD.to_string()];
    all.extend(NO_TEST.iter().map(|s| s.to_string()));
    all
}

/// <tyr-item id="0b0f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c01" type="unittest">
/// A listed gap gives no finding with `--strict` and is counted with its reason; what is
/// not listed is reported as before: another item, another rule of the same link, the other
/// thing the same item lacks. Without the file nothing is counted.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// <tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"></tyr-link>
/// </tyr-item>
#[test]
fn only_the_gap_that_is_listed_is_accepted() {
    let d = Dir::new();
    assert_eq!(found(&d.check()), all());
    assert!(d.check().known_gaps.is_empty());

    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2])]);
    let r = d.check();
    assert_eq!(found(&r), [NO_FIELD, NO_TEST[2]]);
    assert!(!r.ok);
    let known = serde_json::to_value(&r.known_gaps).unwrap();
    let wanted = serde_json::json!([
        {"missing": "incoming verifies from test", "reason": "Later.", "count": 2}
    ]);
    assert_eq!(known, wanted);

    d.list(&[
        entry("incoming verifies from test", "Later.", &[1, 2]),
        entry("incoming verifies from test", "Never.", &[3]),
        entry("field wants", "New.", &[1]),
    ]);
    let r = d.check();
    assert!(r.ok, "{:?}", r.diagnostics);
    assert_eq!((r.errors, r.warnings, count(&r)), (0, 0, 4));

    // Nor does an entry of one rule answer for another: of another link, or of the same link
    // about items of another type.
    let model = MODEL.replace(
        "name: studies, from: [analysis]",
        "name: studies, from: [review]",
    );
    let model = model.replace(
        "  - name: test\n",
        "  - name: test\n  - name: review\n  - name: need\n",
    );
    let more = "  - {name: verifies, from: [review], to: [need], require_incoming: error}\n";
    d.write("p/tyr-model.yaml", &(model + more));
    d.write("p/n.md", &item(8, "need", ""));
    d.list(&[
        entry("incoming verifies from test", "Later.", &[1, 2, 3, 8]),
        entry("field wants", "New.", &[1]),
    ]);
    let r = d.check();
    let missing: Vec<&Diagnostic> = (r.diagnostics.iter().flatten())
        .filter(|d| d.code == Code::MissingIncomingLink)
        .collect();
    assert_eq!((missing.len(), count(&r)), (4, 4), "{:?}", found(&r));
    let of = |what: &str| missing.iter().filter(|d| d.message.contains(what)).count();
    assert_eq!(
        (
            of("'studies' link from review"),
            of("'verifies' link from review")
        ),
        (3, 1)
    );
    assert!(found(&r).contains(&"stale-known-gap 00000008".to_string()));
}

/// <tyr-item id="1c1f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c02" type="unittest">
/// A rule whose direction, link names or types at the other end are others than the entry's
/// is not the entry's rule: its gaps are reported, and the entry is told with the nearest
/// rule. The order of names joined by `or` does not matter.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_rule_is_not_the_one_accepted() {
    let d = Dir::new();
    d.list(&[
        entry("incoming verifies from test", "Later.", &[1, 2, 3]),
        entry("field wants", "New.", &[1]),
    ]);
    assert!(d.check().ok);
    let rule = "{name: verifies, from: [test], to: [req], require_incoming: error}";
    for changed in [
        "{name: verifies, from: [test, analysis], to: [req], require_incoming: error}",
        "{name: verifies, to: [req], require_incoming: error}",
        "{name: verifies, from: [test], to: [req], require_incoming: {severity: error, any_of: [covers]}}\n  - {name: covers, from: [test], to: [req]}",
        "{name: covers, from: [test], to: [req], require_incoming: error}",
    ] {
        d.write("p/tyr-model.yaml", &MODEL.replace(rule, changed));
        let r = d.check();
        assert_eq!(count(&r), 1, "{changed}");
        let stale = (r.diagnostics.iter().flatten())
            .find(|d| d.code == Code::StaleKnownGap && d.line == 2)
            .unwrap_or_else(|| panic!("{changed}: {:?}", r.diagnostics));
        assert!(
            stale.message.contains("the nearest is 'incoming "),
            "{}",
            stale.message
        );
        assert!(!stale.message.contains("--fix"), "{}", stale.message);
    }
    let two = "{name: verifies, from: [test, bench], to: [req], require_incoming: {severity: error, any_of: [covers]}}\n  - {name: covers, from: [test], to: [req]}";
    let model = MODEL
        .replace(rule, two)
        .replace("  - name: test\n", "  - name: test\n  - name: bench\n");
    d.write("p/tyr-model.yaml", &model);
    d.list(&[
        entry(
            "incoming covers or verifies from bench or test",
            "Later.",
            &[1, 2, 3],
        ),
        entry("field wants", "New.", &[1]),
    ]);
    let r = d.check();
    assert!(r.ok, "{:?}", r.diagnostics);
}

/// <tyr-item id="2d2f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c03" type="unittest">
/// A list with any mistake in it accepts none of its gaps, and each mistake is an error at
/// its line: text that is not YAML, a key it does not take, a merge conflict, no reason, no
/// items, a short id, a key or an id with a letter too few, an item twice for one gap, this
/// project's own id, another project's item under a field, bytes that are not UTF-8, a
/// folder in its place.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// </tyr-item>
#[test]
fn a_mistake_in_the_list_accepts_nothing() {
    let good = format!(
        "gaps:\n{}",
        entry("incoming verifies from test", "Later.", &[1, 2, 3])
    );
    let one = id(1);
    let d = Dir::new();
    let refused = |text: &[u8], line: usize, says: &str| {
        std::fs::write(d.root().join(FILE), text).unwrap();
        let r = d.check();
        let shown = String::from_utf8_lossy(text).into_owned();
        assert_eq!(count(&r), 0, "{shown}");
        let bad: Vec<_> = (r.diagnostics.iter().flatten())
            .filter(|d| d.code == Code::InvalidKnownGaps)
            .collect();
        assert!(!bad.is_empty() && !r.ok, "{shown}");
        assert!(
            bad.iter()
                .any(|d| d.line == line && d.message.contains(says)),
            "{shown}\n{bad:#?}"
        );
        let rest: Vec<String> = found(&r)
            .into_iter()
            // The scan reads YAML too, and says it of its own.
            .filter(|l| !l.starts_with("invalid-known") && !l.starts_with("not-utf8"))
            .collect();
        assert_eq!(rest, all(), "{shown}");
    };
    for (from, to, line, says) in [
        ("reason: Later.", "reason:", 3, "say why"),
        ("reason: Later.", "reason: \"  \"", 3, "say why"),
        ("reason: Later.", "reason: \"a\\nb\"", 3, "one line"),
        ("    reason: Later.\n", "", 3, "reason"),
        (
            "reason: Later.",
            "reason: Later.\n    until: 2027",
            4,
            "until",
        ),
        ("gaps:", "extra: 1\ngaps:", 1, "extra"),
        ("gaps:", "gaps: [", 2, ""),
        (
            "missing: incoming",
            "missing: ingoing",
            2,
            "'ingoing verifies from test'",
        ),
        (" from test", " from", 2, "is not"),
        (" from test", " or from test", 2, "is not"),
        (" from test", " from test analysis", 2, "is not"),
        (
            one.as_str(),
            "00000001",
            5,
            "'00000001' is not an item's full id",
        ),
        (one.as_str(), "R-1", 5, "'R-1' is not"),
        (one.as_str(), &one[..35], 5, "is not"),
        (one.as_str(), &one.replace('-', ""), 5, "is not"),
        (one.as_str(), &id(2), 6, "listed twice"),
        (
            one.as_str(),
            &format!("t/lamp:{one}"),
            5,
            "this project's own",
        ),
    ] {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, good, "{from}");
        refused(text.as_bytes(), line, says);
    }
    refused(
        format!("gaps:\n{}", entry("incoming verifies from test", "x", &[]))
            .replace("items:\n", "items: []\n")
            .as_bytes(),
        4,
        "at least one item",
    );
    // The same item for the same gap in another entry, the names in another order.
    let twice = good.clone() + &entry("incoming verifies from test", "Other.", &[3]);
    refused(twice.as_bytes(), 11, "first on line 7");
    let other = good.clone()
        + "  - missing: field wants\n    reason: x\n    items: [\"t/up:"
        + &one
        + "\"]\n";
    refused(other.as_bytes(), 10, "in this project's items only");
    let conflict = good.replace(
        "    items:\n",
        "    items:\n<<<<<<< ours\n=======\n>>>>>>> theirs\n",
    );
    refused(conflict.as_bytes(), 5, "merge conflict");
    let mut bytes = good.clone().into_bytes();
    bytes.extend(b"# \xff\n");
    refused(&bytes, 8, "UTF-8");
    refused(format!("{good}---\ngaps:\n").as_bytes(), 9, "");
    std::fs::remove_file(d.root().join(FILE)).unwrap();
    std::fs::create_dir(d.root().join(FILE)).unwrap();
    let r = d.check();
    assert_eq!(count(&r), 0);
    assert!(found(&r).contains(&"invalid-known-gaps -".to_string()));
    std::fs::remove_dir(d.root().join(FILE)).unwrap();
    // Right again, and with nothing on it: no mistake, and no gap accepted by the second.
    for (text, accepted) in [
        (good.replace('\n', "\r\n"), 3),
        (format!("\u{feff}{good}"), 3),
        (good.replace(&one, &one.to_uppercase()), 3),
        ("gaps:\n".to_string(), 0),
        ("# Nothing yet.\n".to_string(), 0),
        (String::new(), 0),
    ] {
        d.write(&format!("p/{FILE}"), &text);
        let r = d.check();
        assert_eq!(count(&r), accepted, "{text}");
        assert!(!found(&r).iter().any(|l| l.contains("known-gap")), "{text}");
    }
}

/// <tyr-item id="3e3f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c04" type="unittest">
/// An id that two items have accepts the gap of neither, and is not told as closed. An id
/// of another project's item is that one's only when the entry names the project; the lists
/// of other projects accept nothing here.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// </tyr-item>
#[test]
fn no_other_item_is_taken_for_the_one_named() {
    let d = Dir::new();
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 3])]);
    let text = std::fs::read_to_string(d.root().join("r.md")).unwrap();
    d.write("p/copy.md", &item(3, "req", &field("wants", "x")));
    let r = d.check();
    assert_eq!(count(&r), 2);
    let of = |r: &CheckResult, code: &str| found(r).iter().filter(|l| l.starts_with(code)).count();
    assert_eq!(of(&r, "missing-incoming-link"), 1, "{:?}", found(&r));
    assert_eq!((of(&r, "duplicate-id"), of(&r, "stale-known-gap")), (1, 0));
    std::fs::remove_file(d.root().join("copy.md")).unwrap();
    d.write("p/r.md", &text);

    // Another project, whose items a rule here is about; one has the id of an item here.
    let up = "id: t/up\nitems:\n  - name: need\nlinks:\n  - {name: verifies, from: [need], to: [need], require_incoming: error}\n";
    d.write("up/tyr-model.yaml", up);
    d.write("up/n.md", &(item(1, "need", "") + &item(7, "need", "")));
    let theirs = entry("incoming verifies from test", "Theirs.", &[1, 2, 3]);
    d.write(&format!("up/{FILE}"), &format!("gaps:\n{theirs}"));
    d.write(
        "p/tyr-model.yaml",
        &MODEL.replace(
            "to: [req], require_incoming: error",
            "to: [req, \"t/up:need\"], require_incoming: error",
        ),
    );
    let r = d.check();
    let missing = |r: &CheckResult| -> Vec<String> {
        (found(r).into_iter())
            .filter(|l| l.starts_with("missing-i"))
            .collect()
    };
    assert_eq!(
        missing(&r),
        [
            "missing-incoming-link t/up:00000001",
            "missing-incoming-link t/up:00000007"
        ]
    );
    let theirs = format!("      - t/up:{}\n", id(7));
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 3]) + &theirs]);
    let r = d.check();
    assert_eq!(missing(&r), ["missing-incoming-link t/up:00000001"]);
    assert_eq!(count(&r), 4);
    // Without this project's own list, theirs excuses nothing.
    std::fs::remove_file(d.root().join(FILE)).unwrap();
    assert_eq!((missing(&d.check()).len(), count(&d.check())), (5, 0));
    // The project not there: the entry of its item is no closed one.
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 3]) + &theirs]);
    std::fs::remove_dir_all(d.d.path().join("up")).unwrap();
    let r = d.check();
    assert_eq!(
        (of(&r, "stale-known-gap"), count(&r)),
        (0, 3),
        "{:?}",
        found(&r)
    );
}

/// The lines `check` says of entries that are no gaps any more.
fn stale(r: &CheckResult) -> Vec<String> {
    (r.diagnostics.iter().flatten())
        .filter(|d| d.code == Code::StaleKnownGap)
        .map(|d| {
            format!(
                "{}: {}: {}",
                d.line,
                d.item.as_deref().unwrap_or("-"),
                d.message
            )
        })
        .collect()
}

/// <tyr-item id="7c7f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c08" type="unittest">
/// An entry whose item has the link or the field now, is obsolete, excepted or gone is a
/// warning at its line with the command that takes it out, and fails `--strict`; one that
/// still lacks it is not told, also an obsolete item without a required field, which it needs
/// too. So a gap that is closed and opened again is never forgiven
/// unseen. An item the rule is not about, or of a project the model does not list, is told
/// without that command.
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn a_closed_gap_is_told() {
    let d = Dir::new();
    let except = "{severity: error, except: [{items: 'key == \"R-3\"', reason: Seen.}]}";
    let model = MODEL.replace(
        "to: [req], require_incoming: error",
        &format!("to: [req], require_incoming: {except}"),
    );
    d.write("p/tyr-model.yaml", &model);
    d.items(&[1]);
    let text = std::fs::read_to_string(d.root().join("r.md")).unwrap();
    let obsolete = item(4, "req", &(field("key", "R-4") + &field("wants", "x")))
        .replace("type=\"req\"", "type=\"req\" obsolete=\"true\"");
    let open = item(6, "req", &(field("key", "R-6") + &field("wants", "x")));
    let bare = item(7, "req", &field("key", "R-7"))
        .replace("type=\"req\"", "type=\"req\" obsolete=\"true\"");
    d.write(
        "p/r.md",
        &(text + &obsolete + &open + &bare + &item(95, "analysis", &link("studies", 6))),
    );
    let elsewhere = format!("      - t/gone:{}\n", id(1));
    d.list(&[
        entry(
            "incoming verifies from test",
            "Later.",
            &[1, 2, 3, 4, 5, 6, 90],
        ) + &elsewhere,
        entry("field wants", "New.", &[1, 2, 7]),
    ]);
    let r = d.check();
    let fix = "`tyr check --fix` takes it off the list";
    let gap = "known gap 'incoming verifies from test'";
    assert_eq!(
        stale(&r),
        [
            format!("5: R-1: {gap}: it has the link now; {fix}"),
            format!("7: R-3: {gap}: an exception of the rule excuses it; {fix}"),
            format!("8: R-4: {gap}: it is obsolete; {fix}"),
            format!("9: -: known gap of 00000005 'incoming verifies from test': no item has this id; {fix}"),
            format!("11: 00000090: {gap}: the rule is not about items of type 'analysis'; take the line out"),
            "12: -: known gap of 00000001 'incoming verifies from test': the model lists no project 't/gone' under externals; take the line out".to_string(),
            format!("17: R-2: known gap 'field wants': the field has a value now; {fix}"),
        ]
    );
    // Of R-2 and R-6 the test, of R-1 and the obsolete R-7 the field.
    assert_eq!((r.errors, count(&r), r.ok), (0, 4, false));

    // What a merge conflict, a broken tag or a file not read may hide is not called gone.
    d.list(&[entry("incoming verifies from test", "Later.", &[2, 5, 6])]);
    assert_eq!(stale(&d.check()).len(), 1);
    d.write("p/b.md", "<tyr-item id=\"x\n");
    assert_eq!(stale(&d.check()), Vec::<String>::new());
    d.write("p/b.md", "");
    assert_eq!(stale(&d.check()).len(), 1);
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 6])]);
    assert_eq!(stale(&d.check()).len(), 1);
    let side = |n: usize| item(n, "test", &link("verifies", 2));
    d.write(
        "p/b.md",
        &format!(
            "<<<<<<< ours\n{}=======\n{}>>>>>>> theirs\n",
            side(60),
            side(61)
        ),
    );
    assert_eq!(stale(&d.check()), Vec::<String>::new());
}

/// <tyr-item id="8d8f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c09" type="unittest">
/// A gap that is closed only where another project is there stays on the list: covered by a
/// link of a project that uses this one, or its link going into a project that is not
/// available. A file that a sparse checkout leaves out is not taken for deleted.
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn what_another_machine_may_lack_closes_no_gap() {
    let d = Dir::new();
    let model = MODEL.to_string()
        + "  - {name: needs, from: [req], to: [\"t/up:need\"], require_outgoing: error}\n";
    d.write("p/tyr-model.yaml", &model);
    d.write(
        "up/tyr-model.yaml",
        "id: t/up\nexternals:\n  - {id: t/lamp, path: ../p, uses: {items: [test], links: [verifies]}}\n\
         items:\n  - name: need\n",
    );
    let into = format!(
        "<tyr-link type=\"verifies\" project=\"t/lamp\" target=\"{}\"/>\n",
        id(1)
    );
    let up = item(7, "need", "") + &item(8, "test", &into);
    d.write("up/n.md", &up);
    let text = std::fs::read_to_string(d.root().join("r.md")).unwrap();
    let need = format!(
        "<tyr-link type=\"needs\" project=\"t/up\" target=\"{}\"/>\n",
        id(7)
    );
    d.write(
        "p/r.md",
        &text.replace(&field("key", "R-2"), &(field("key", "R-2") + &need)),
    );
    let list = |needs: &[usize]| {
        d.list(&[
            entry("incoming verifies from test", "Later.", &[1, 2, 3]),
            entry("outgoing needs to t/up:need", "Later.", needs),
            entry("field wants", "New.", &[1]),
        ])
    };
    list(&[1, 2, 3]);
    let r = d.check();
    // The link of R-2 is written here: that gap is closed. R-1 is covered from there.
    assert_eq!(stale(&r).len(), 1, "{:?}", r.diagnostics);
    assert!(stale(&r)[0].starts_with("12: R-2: "), "{:?}", stale(&r));
    assert_eq!(count(&r), 5);
    std::fs::rename(d.d.path().join("up"), d.d.path().join("away")).unwrap();
    let r = d.check();
    assert_eq!((stale(&r).len(), count(&r)), (0, 6), "{:?}", r.diagnostics);

    if !has_git() {
        return;
    }
    let root = d.root();
    let rest = std::fs::read_to_string(root.join("tyr-model.yaml")).unwrap();
    d.write("p/tyr-model.yaml", &format!("vcs: git\n{rest}"));
    d.write("p/more.md", &item(9, "req", &field("wants", "x")));
    d.list(&[entry("incoming verifies from test", "Later.", &[9])]);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "all"]);
    git(&root, &["update-index", "--skip-worktree", "more.md"]);
    std::fs::remove_file(root.join("more.md")).unwrap();
    assert_eq!(stale(&d.check()), Vec::<String>::new());
    git(&root, &["update-index", "--no-skip-worktree", "more.md"]);
    assert_eq!(stale(&d.check()).len(), 1);
    // A submodule recorded in the commit and not checked out.
    let head = "160000,1111111111111111111111111111111111111111,sub";
    git(&root, &["update-index", "--add", "--cacheinfo", head]);
    git(&root, &["commit", "-q", "-m", "sub"]);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    assert_eq!(stale(&d.check()), Vec::<String>::new());
    std::fs::create_dir_all(root.join("sub/.git")).unwrap();
    assert_eq!(stale(&d.check()).len(), 1);
}

/// <tyr-item id="9d8f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c18" type="unittest">
/// What another project's copy says closes no gap for good: `check --fix` leaves an entry whose
/// item the copy does not have, with a warning, and says nothing of one while a file there
/// holds a merge conflict.
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn an_older_copy_of_a_project_takes_nothing_off() {
    let d = Dir::new();
    let model = concat!(
        "id: t/lamp\nexternals:\n  - {id: t/up, path: ../up}\nitems:\n  - name: test\n",
        "links:\n  - {name: covers, from: test, to: \"t/up:need\", require_incoming: error}\n",
    );
    d.write("p/tyr-model.yaml", model);
    d.write("p/r.md", "# R\n");
    d.write("up/n.md", &item(7, "need", ""));
    let list = format!(
        "gaps:\n  - missing: incoming covers from test\n    reason: Later.\n    items:\n      - t/up:{}\n",
        id(7)
    );
    d.write(&format!("p/{FILE}"), &list);
    assert_eq!((count(&d.check()), stale(&d.check()).len()), (1, 0));
    // Obsolete there, in a file with a conflict.
    let gone = item(7, "need", "").replace(" type=", " obsolete=\"true\" type=");
    let conflict = format!("<<<<<<< a\nOne.\n=======\nTwo.\n>>>>>>> b\n\n{gone}");
    d.write("up/n.md", &conflict);
    assert_eq!(stale(&d.check()), Vec::<String>::new());
    assert_eq!(fix(&d, &[]).0, 0);
    // The copy is from before the item.
    d.write("up/n.md", "# N\n");
    let told = stale(&d.check());
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("copy at hand"), "{told:?}");
    let (took, _, text) = fix(&d, &[]);
    assert_eq!((took, text), (0, list));
}

/// `check --fix`: what it took off the list, its notes, and the list after it.
fn fix(d: &Dir, paths: &[&str]) -> (usize, Vec<String>, String) {
    let args = CheckArgs {
        fix: true,
        paths: paths.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    };
    let r = check::run(&mut d.open(), &args).unwrap();
    let text = std::fs::read_to_string(d.root().join(FILE)).unwrap();
    let took = r.fixed.iter().map(|f| f.known_gaps).sum();
    let notes = r.notes.iter().filter(|n| n.contains(FILE)).cloned();
    (took, notes.collect(), text)
}

/// <tyr-item id="9e9f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c10" type="unittest">
/// `check --fix` takes the closed gaps off the list and keeps every other byte: CRLF,
/// comments, a file without a last newline; an entry left without items goes with its three
/// lines, the comments of the next one stay, and the last one leaves `gaps:`. A second run
/// writes nothing. It never adds a gap, leaves entries of no rule, a list with a mistake,
/// one written in another form (with a note) and one outside the paths given.
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn fix_takes_only_closed_gaps_off() {
    let d = Dir::new();
    d.items(&[1, 2]);
    let (a, b, c) = (id(1), id(2), id(3));
    let list = format!(
        "# Ours.\ngaps:\n  # First.\n  - missing: incoming verifies from test\n    reason: \"Later: soon\"\n    \
         items:\n      # One.\n      - {a}  # R-1\n\n      - {c}   # R-3, ours\n      - {b}\n\n  \
         # Second.\n  - missing: field wants\n    reason: New.\n    items:\n    - {b} # R-2\n  \
         # Third.\n  - missing: field wants\n    reason: Newer.\n    items:\n    - {a}"
    );
    let kept = |text: &str| {
        text.replace(&format!("      - {a}  # R-1\n"), "")
            .replace(&format!("      - {b}\n"), "")
            .replace(
                &format!(
                    "  - missing: field wants\n    reason: New.\n    items:\n    - {b} # R-2\n"
                ),
                "",
            )
    };
    for (from, to) in [("\n", "\n"), ("\n", "\r\n")] {
        let text = list.replace(from, to);
        d.write(&format!("p/{FILE}"), &text);
        assert_eq!(fix(&d, &["r.md"]), (0, vec![], text.clone()));
        let wanted = kept(&list).replace(from, to);
        assert_eq!(fix(&d, &[]), (3, vec![], wanted.clone()));
        assert_eq!(fix(&d, &[]), (0, vec![], wanted));
        assert_eq!(stale(&d.check()), Vec::<String>::new());
    }
    // The last item of the last entry; and with the list named.
    d.items(&[1, 2, 3]);
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 3])]);
    assert_eq!(fix(&d, &[FILE]), (3, vec![], "gaps:\n".into()));
    assert!(found(&d.check()) == [NO_FIELD]);

    // Nothing that is written otherwise, asks for nothing here, or is wrong.
    d.items(&[1]);
    let flow = format!(
        "gaps:\n  - missing: incoming verifies from test\n    reason: x\n    items: [{a}, {c}]\n"
    );
    for (text, notes) in [
        (flow, 1),
        (
            format!(
                "gaps:\n{}",
                entry("incoming verifies from bench", "x", &[1])
            ),
            0,
        ),
        (
            format!(
                "gaps:\n{}  - x\n",
                entry("incoming verifies from test", "x", &[1])
            ),
            0,
        ),
    ] {
        d.write(&format!("p/{FILE}"), &text);
        let (took, said, now) = fix(&d, &[]);
        assert_eq!((took, said.len(), now), (0, notes, text), "{said:?}");
        assert!(!d.check().ok);
    }
}

/// <tyr-item id="4f4f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c05" type="unittest">
/// The list follows the disk while a front end runs: one that appears, changes, breaks and
/// goes is read at the next look, with every item's file as it was.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// </tyr-item>
#[test]
fn a_running_front_end_reads_the_list_again() {
    use crate::disk::DiskState;
    let d = Dir::new();
    let mut ws = d.open().watched();
    let mut now = DiskState::walk(ws.snapshot());
    let mut look = |ws: &mut Workspace| {
        // What a look at the known paths and, where it says so, a walk find.
        let seen = now.look(&|_| true).expect("something changed");
        let changes = now.changes(&seen);
        assert!(changes.walk || changes.model, "{changes:?}");
        let walked = DiskState::walk(ws.snapshot());
        let changes = now.changes(&walked);
        assert!(changes.model && changes.files.is_empty(), "{changes:?}");
        ws.refresh_files(&walked, &changes).unwrap();
        now = walked;
        count(&checked(ws))
    };
    let pause = || std::thread::sleep(std::time::Duration::from_millis(20));
    pause();
    d.list(&[entry("incoming verifies from test", "Later.", &[1])]);
    assert_eq!(look(&mut ws), 1);
    pause();
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2])]);
    assert_eq!(look(&mut ws), 2);
    pause();
    d.write(&format!("p/{FILE}"), "gaps: [\n");
    assert_eq!(look(&mut ws), 0);
    pause();
    std::fs::remove_file(d.root().join(FILE)).unwrap();
    assert_eq!(look(&mut ws), 0);
    assert_eq!(found(&checked(&mut ws)), all());
}

/// <tyr-item id="5a5f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c06" type="unittest">
/// A revision is read with the list it has, never with the one here: before it was there,
/// after it, and whole from version control; a stamp calls a project with a list that is not
/// committed changed, also where an ignore file hides the list.
/// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
/// </tyr-item>
#[test]
fn a_revision_has_its_own_list() {
    if !has_git() {
        return;
    }
    let d = Dir::new();
    let root = d.root();
    d.write("p/tyr-model.yaml", &format!("vcs: git\n{MODEL}"));
    git(&root, &["init", "-q"]);
    let commit = |what: &str| {
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", what]);
    };
    commit("none");
    d.list(&[entry("incoming verifies from test", "Later.", &[1])]);
    let dirty = || {
        let s = crate::api::stamp::stamp(&d.open()).unwrap();
        s.vcs.unwrap().dirty
    };
    assert!(dirty());
    commit("one");
    assert!(!dirty());
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2])]);
    assert!(dirty());
    commit("two");
    let ws = d.open();
    let vcs = ws.vcs().unwrap();
    let model = &ws.project().model;
    let known = |ws: &Workspace, rev: &str, beside: bool| {
        let at = crate::api::version::at(ws, &*vcs, rev, beside).unwrap();
        crate::check::check_known(&at.snapshot.unwrap().world())
            .1
            .len()
    };
    for beside in [true, false] {
        assert_eq!(known(&ws, "HEAD~2", beside), 0);
        assert_eq!(known(&ws, "HEAD~1", beside), 1);
        assert_eq!(known(&ws, "HEAD", beside), 2);
    }
    assert_eq!(
        KnownGaps::at(model, &*vcs, "HEAD~1").unwrap().entries.len(),
        1
    );
    for (rev, n) in [("HEAD~2", 0), ("HEAD~1", 1)] {
        let mut whole = crate::api::version::AtVersion::read(&ws, rev).unwrap();
        assert_eq!(count(&checked(&mut whole.ws)), n, "{rev}");
    }
    // Gone here, and there at the revision.
    std::fs::remove_file(root.join(FILE)).unwrap();
    assert!(dirty());
    assert_eq!(known(&d.open(), "HEAD", false), 2);
    // Ignored by a setting of the user's, not told by git, and read all the same.
    git(&root, &["rm", "-q", "--cached", FILE]);
    git(&root, &["commit", "-q", "-m", "gone"]);
    std::fs::write(root.join(".git/info/exclude"), format!("{FILE}\n")).unwrap();
    assert!(!dirty());
    d.list(&[entry("incoming verifies from test", "Later.", &[1])]);
    assert!(dirty());
    assert_eq!(known(&d.open(), "HEAD", true), 0);
    assert_eq!(known(&d.open(), "HEAD~1", true), 2);
    // Changed where git was told to take it as unchanged.
    std::fs::write(root.join(".git/info/exclude"), "").unwrap();
    commit("back");
    git(&root, &["update-index", "--assume-unchanged", FILE]);
    assert!(!dirty());
    d.list(&[entry("incoming verifies from test", "Later.", &[1, 2, 3])]);
    assert!(dirty());
    assert_eq!(known(&d.open(), "HEAD", true), 1);
}

/// <tyr-item id="6b6f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c07" type="unittest">
/// A list of 8,000 gaps is checked and measured in steps and allocations that grow with its
/// length, not with its square.
/// <tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_list_is_judged_in_linear_time() {
    let setup = |n: usize| {
        let d = Dir::new();
        let text: String = (1..=n).map(|k| item(k, "req", "")).collect();
        d.write("p/r.md", &text);
        let all: Vec<usize> = (1..=n).collect();
        d.list(&[
            entry("incoming verifies from test", "Later.", &all),
            entry("field size", "Later.", &all),
        ]);
        d.write(
            "p/tyr-model.yaml",
            &MODEL.replace("type: int}", "type: int, required: true}"),
        );
        let ws = d.open();
        (d, ws)
    };
    let (small, large) = (setup(500), setup(8000));
    let run = |(_, ws): &(Dir, Workspace), n: usize| {
        assert_eq!(
            crate::check::check_known(&ws.snapshot().world()).1.len(),
            2 * n
        );
    };
    let g = crate::growth::growth(500, || run(&small, 500), || run(&large, 8000));
    assert!(g.ratio() < crate::growth::LIMIT, "{g}");
}

/// <tyr-item id="af9f6a1c-9e1d-4c55-8f7e-3d1f7a2b6c11" type="unittest">
/// Every reader of one project says the same of its gaps: `check` leaves out the known ones
/// and counts them; `coverage` keeps them in the total and among the items without the link,
/// not covered and by reason; `info` and how far the project is name them; `events` and the
/// rule's query know no list. Paths count what is in them. Without the list, no result has
/// a field about it.
/// <tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"></tyr-link>
/// </tyr-item>
#[test]
fn every_reader_agrees() {
    use crate::api::coverage::{self, CoverageArgs};
    use crate::api::info;
    let d = Dir::new();
    let events = "event_sources:\n  - {name: run, default_event: result}\nevents:\n  - name: result\n    \
                  targets: test\n    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n    \
                  outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n";
    d.write("p/tyr-model.yaml", &(MODEL.to_string() + events));
    d.items(&[1]);
    let log = format!(
        "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
        id(51)
    );
    d.write("p/run.log", &log);
    d.write("p/more.md", &item(4, "req", &field("wants", "x")));
    let json = |v: Result<serde_json::Value, serde_json::Error>| v.unwrap();
    let cov = |strict_types: &[&str], paths: &[&str], summary| {
        let args = CoverageArgs {
            paths: paths.iter().map(|p| p.to_string()).collect(),
            rules: strict_types.iter().map(|p| p.to_string()).collect(),
            summary,
            ..Default::default()
        };
        coverage::run(&d.open(), &args).unwrap()
    };
    let in_run = || {
        let args = serde_json::json!({"paths": ["run.log"]});
        let r = crate::api::events::run(&d.open(), &serde_json::from_value(args).unwrap());
        json(serde_json::to_value(r.unwrap()))
    };
    let before = in_run();
    let info = || {
        json(serde_json::to_value(
            info::run(&d.open(), &Default::default()).unwrap(),
        ))
    };
    for v in [
        json(serde_json::to_value(d.check())),
        json(serde_json::to_value(cov(&[], &[], false))),
        info(),
    ] {
        assert!(!v.to_string().contains("known_gap"), "{v}");
    }

    d.list(&[
        entry("incoming verifies from test", "Later.", &[2, 3]),
        entry("field wants", "New.", &[1]),
    ]);
    assert_eq!(count(&d.check()), 3);
    assert_eq!(in_run(), before);
    // The row of a project on the page of one it uses.
    let ws = d.open();
    let r = info::run(&d.open(), &Default::default()).unwrap();
    let row = crate::api::how_far::short(&ws, &r).text();
    assert!(row.contains("3 known gaps"), "{row}");
    let r = cov(&["verifies"], &[], false);
    let rule = &r.rules[0];
    assert_eq!((rule.covered, rule.total, rule.known()), (1, 4, 2));
    assert_eq!(rule.uncovered.len(), 3);
    assert_eq!(
        rule.unknown().map(|i| i.id.clone()).collect::<Vec<_>>(),
        [id(4)]
    );
    assert_eq!(
        rule.known_lines(),
        ["known gaps, 2 items: Later.", "  R-2, R-3"]
    );
    assert!(!r.complete());
    let v = info();
    assert_eq!(v["check"]["known_gaps"], 3);
    assert_eq!(v["coverage"][0]["known_gaps"][0]["count"], 2);
    let parts = |of: &str| -> Vec<String> {
        let r = info::run(&d.open(), &Default::default()).unwrap();
        (r.how_far.lines.iter())
            .filter(|l| l.kind.name() == of)
            .flat_map(|l| &l.rows)
            .flat_map(|r| &r.parts)
            .map(|p| format!("{:?} {}", p.tone, p.text))
            .collect()
    };
    let linked = parts("Linked");
    assert_eq!(linked[0], "Failed 1 of 4 req has a test");
    assert_eq!(linked[1], "Plain 2 known gaps");
    let repair = parts("To repair");
    assert_eq!(
        repair.last().unwrap(),
        "Plain 1 known gap in required fields"
    );

    // No other left: the command passes, and nothing reads as covered.
    d.list(&[
        entry("incoming verifies from test", "Later.", &[2, 3]),
        entry("incoming verifies from test", "Never.", &[4]),
    ]);
    let r = cov(&["verifies"], &[], true);
    let rule = &r.rules[0];
    assert!(r.complete());
    assert_eq!((rule.covered, rule.total, rule.known()), (1, 4, 3));
    assert_eq!(
        rule.known_lines(),
        ["known gaps, 2 items: Later.", "known gaps, 1 item: Never."]
    );
    assert_eq!(parts("Linked")[0], "Warn 1 of 4 req has a test");
    let one = cov(&["verifies"], &["more.md"], false);
    assert_eq!((one.rules[0].total, one.rules[0].known()), (1, 1));
    let args = CheckArgs {
        paths: vec!["more.md".into()],
        ..Default::default()
    };
    assert_eq!(count(&check::run(&mut d.open(), &args).unwrap()), 1);

    // One gap among many is never all of them.
    let text: String = (1..=1000).map(|k| item(k, "req", "")).collect();
    let tests: String = (2..=1000)
        .map(|k| item(5000 + k, "test", &link("verifies", k)))
        .collect();
    d.write("p/r.md", &text);
    d.write("p/more.md", &tests);
    d.list(&[entry("incoming verifies from test", "Later.", &[1])]);
    assert_eq!(cov(&["verifies"], &[], false).rules[0].percent, Some(99.9));
    // The text says 99 for what is left, whatever it rounds to.
    assert_eq!(coverage::whole_percent(99.9), "99");
    assert_eq!(coverage::whole_percent(98.6), "99");
    assert_eq!(coverage::whole_percent(100.0), "100");
    // So it is for one that is no known gap, and all of them are 100.
    d.list(&[]);
    let rule = |tests: &str| {
        d.write("p/more.md", tests);
        let found = cov(&["verifies"], &[], false);
        (found.rules[0].percent, found.rules[0].whole_percent())
    };
    assert_eq!(rule(&tests), (Some(99.9), Some("99".into())));
    let all = tests + &item(6001, "test", &link("verifies", 1));
    assert_eq!(rule(&all), (Some(100.0), Some("100".into())));
}
