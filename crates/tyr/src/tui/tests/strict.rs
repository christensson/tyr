//! What Check says beside the problems: what only `tyr check --strict` finds, and what a write
//! cut off left.

use super::*;
use crate::tui::check::{Kind, Options, Row};
use ratatui::style::Color;

const MODEL: &str = concat!(
    "files:\n  - {name: markdown, tags: hidden}\n",
    "items:\n",
    "  - name: req\n",
    "    fields: [{name: key, type: string, unique: true}]\n",
);

const RULES: &str = concat!(
    "    required_words: [shall]\n",
    "    forbidden_words: [easily]\n",
    "    required_paragraphs: [\"Acceptance:\"]\n",
    "    one_requirement: true\n",
);

fn item(n: usize, key: &str, text: &str) -> String {
    format!(
        "<tyr-item id=\"{n}{n}{n}{n}{n}{n}{n}{n}-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n\
         {text}<tyr-field name=\"key\">{key}</tyr-field>\n</tyr-item>\n\n"
    )
}

/// A project of two files whose items pass `tyr check`; `rules`: with wording rules, of which
/// each is broken once.
fn doors(rules: &str) -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), format!("{MODEL}{rules}")).unwrap();
    let doors = [
        item(1, "R-1", ""),
        item(
            2,
            "R-2",
            "\n### Latch\n\nIt closes easily.\n\nAcceptance: seen.\n\n",
        ),
    ];
    let lids = [
        item(3, "R-3", "\n### Lid\n\nIt shall open. It shall close.\n\n"),
        item(
            4,
            "R-4",
            "\n### Hinge\n\nIt shall hold.\n\nAcceptance: seen.\n\n",
        ),
    ];
    std::fs::write(d.path().join("doors.md"), doors.concat()).unwrap();
    std::fs::write(d.path().join("lids.md"), lids.concat()).unwrap();
    let app = opened(d.path());
    (d, app)
}

fn opened(root: &Path) -> App {
    let ws = Workspace::open(root, tyr_core::api::Access::ReadWrite).unwrap();
    App::new(ws, Some("R-4")).unwrap()
}

fn codes(app: &App) -> Vec<&'static str> {
    (app.check.only_strict.iter())
        .map(|p| p.diagnostic.code.as_str())
        .collect()
}

fn head(app: &App) -> String {
    screen(app, 160, 30).lines().next().unwrap().to_string()
}

/// <tyr-item id="0c8f4a4e-7a7e-4f0f-8f43-1f0d8e6f2a11" type="unittest">
/// Check in a project that passes `tyr check` and not `--strict`: no problems, and how many
/// findings fail only the strict one, listed below one heading in the words of `tyr check
/// --strict`, one of each of its five codes, dim. The tab and the header count no problem, no
/// item is marked, and the header says how many there are beside its ✓. Moving goes from one to
/// the next with its item, whose pane says them last. All of it whole at 160, 100 and 70
/// columns.
/// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
/// </tyr-item>
#[test]
fn what_only_strict_finds_is_listed_apart() {
    let (_d, mut app) = doors(RULES);
    app.fit(160);
    let s = head(&app);
    assert!(s.contains("4 Check ") && !s.contains("4 Check ("), "{s}");
    assert!(s.contains("✓ no problems  7 only with --strict  "), "{s}");
    assert_eq!(app.check.found().total(), 0);
    assert!((0..4).all(|i| app.check.mark(i).is_none()));
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(
        app.status,
        "no problems; 7 findings fail only `tyr check --strict`"
    );
    let mut found = codes(&app);
    let strict = tyr_core::api::check::diagnostics(&app.ws, &app.scope, true, false);
    let said: Vec<_> = strict.iter().map(|d| (d.line, &d.message)).collect();
    let here = app.check.only_strict.iter().map(|p| &p.diagnostic);
    assert_eq!(here.map(|d| (d.line, &d.message)).collect::<Vec<_>>(), said);
    found.sort();
    found.dedup();
    let all = tyr_core::diagnostic::ONLY_STRICT.iter();
    let mut all: Vec<_> = all.map(|c| c.as_str()).collect();
    all.sort();
    assert_eq!(found, all);
    for (w, h) in [(160, 40), (100, 40), (70, 40)] {
        app.fit(w);
        let s = screen(&app, w, h);
        let at = |t: &str| s.find(t).unwrap_or_else(|| panic!("{w}: no {t:?}\n{s}"));
        assert!(at("✓ No problems.") < at("7 findings fail only"), "{s}");
        assert!(at("7 findings fail only") < at("Only with --strict"), "{s}");
        assert!(
            !s.contains('✗') && !s.contains("Every item is valid"),
            "{s}"
        );
    }
    // From one to the next: R-1's three, R-2's two, R-3's two.
    let rows = app.check.rows();
    assert_eq!(rows[0], Row::OnlyStrict(7));
    press(&mut app, KeyCode::Char('g'));
    assert_eq!((app.check_sel, focused_key(&app).as_str()), (1, "R-1"));
    press(&mut app, KeyCode::Char('G'));
    assert_eq!((app.check_sel, focused_key(&app).as_str()), (7, "R-3"));
    let s = screen(&app, 160, 40);
    let of = |l: &str| l.split('│').nth(5).unwrap_or_default().trim().to_string();
    let pane: String = s.lines().map(|l| of(l) + " ").collect();
    let last = "Only with --strict: · no paragraph starts";
    assert!(pane.contains(last), "{pane}\n{s}");
    assert!(
        pane.contains("· 2 sentences hold one of the words shall"),
        "{s}"
    );
    // Dim, but for the row selected, whose ground is as dark.
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 40)).unwrap();
    t.draw(|f| ui::draw(f, &app)).unwrap();
    let buf = t.backend().buffer();
    let looks = |line: usize| {
        let cells = (4..46).map(move |x| &buf[(x, line as u16)]);
        cells.filter(|c| c.symbol() != " ").map(|c| (c.fg, c.bg))
    };
    let (dark, plain) = (Color::DarkGray, Color::Reset);
    let at = |t: &str| s.lines().position(|l| l.contains(t)).unwrap();
    assert!(looks(at("Lid  no para")).all(|c| c == (dark, plain)));
    assert!(looks(at("▶")).all(|(fg, bg)| bg == dark && fg != dark));
}

/// <tyr-item id="5a1de1a7-4b51-4f0d-b0b2-8d7a0f7b6c22" type="unittest">
/// Beside problems, what only `--strict` finds is the last group, with what it is below the
/// rows, and the counts are of the problems alone. A change on disk that mends one takes it
/// away, and one that adds such a finding is not said to make the check worse. Paths limit
/// them. Started as `tyr check --strict --tui`, they are errors and no group of their own.
/// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
/// </tyr-item>
#[test]
fn only_strict_follows_the_problems() {
    let (d, mut app) = doors(RULES);
    let lids = d.path().join("lids.md");
    let text = std::fs::read_to_string(&lids).unwrap();
    // R-3 mended, R-4 with a problem.
    let mended = text
        .replace("It shall close.\n", "\n\nAcceptance: seen.\n")
        .replace(
            "R-4</tyr-field>",
            "R-4</tyr-field>\n<tyr-field name=\"colour\">red</tyr-field>",
        );
    assert_ne!(text, mended);
    std::fs::write(&lids, mended).unwrap();
    app.rescan().unwrap();
    app.load();
    assert_eq!(codes(&app).len(), 5, "{:?}", codes(&app));
    let s = head(&app);
    assert!(s.contains("4 Check (1)"), "{s}");
    assert!(s.contains("1 error  5 only with --strict  "), "{s}");
    press(&mut app, KeyCode::Char('4'));
    let rows = app.check.rows();
    assert!(matches!(&rows[0], Row::Group { label, count: 1 } if label == "Errors"));
    assert_eq!(rows[2], Row::OnlyStrict(5));
    let s = screen(&app, 160, 40);
    let below = s.find("`tyr check` doesn't report these.");
    assert!(below > s.find("Only with --strict"), "{s}");
    // Worse for the strict check alone: no more problems.
    let before = app.check.found();
    let doors = d.path().join("doors.md");
    let text = std::fs::read_to_string(&doors).unwrap();
    std::fs::write(&doors, text.replace("Acceptance: seen.", "Seen.")).unwrap();
    app.rescan().unwrap();
    app.load();
    assert_eq!(codes(&app).len(), 6);
    assert_eq!(app.check.found().more_than(&before), None);

    app.set_scope(&["lids.md".to_string()]).unwrap();
    assert_eq!((codes(&app).len(), app.check.problems.len()), (0, 1));
    assert!(!screen(&app, 160, 40).contains("--strict"));

    let mut app = opened(d.path());
    let options = Options {
        strict: true,
        ..Options::default()
    };
    begin(&mut app, Start::Check(options));
    assert_eq!(app.check.count(Kind::Error), 7);
    assert!(app.check.only_strict.is_empty());
    let s = screen(&app, 160, 40);
    assert!(s.contains("4 Check (7)") && !s.contains("--strict"), "{s}");
}

/// The rows of Check's own pane, without its frame.
fn pane(s: &str) -> Vec<String> {
    (s.lines().skip_while(|l| !l.contains("Check: what tyr")))
        .skip(1)
        .take_while(|l| l.starts_with('│'))
        .map(|l| l.split('│').nth(1).unwrap().trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// <tyr-item id="c4e7f0b2-93cf-4c1d-a5de-3b9d2a6e8f33" type="unittest">
/// A project without wording rules and with a title for each item is drawn as before the
/// strict check was shown: nothing in Check, the header or the item's pane names it, with
/// problems and without one.
/// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_without_strict_findings_looks_as_before() {
    let (_d, mut app) = example();
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(app.status, "no problems: check finds nothing");
    let s = screen(&app, 160, 30);
    assert!(!s.contains("strict"), "{s}");
    assert_eq!(
        pane(&s),
        [
            " ✓ No problems.",
            " Every item is valid and every required link",
            "is there."
        ]
    );
    let (_d, mut app) = broken();
    press(&mut app, KeyCode::Char('4'));
    let s = screen(&app, 160, 30);
    assert!(!s.contains("strict"), "{s}");
    let rows = pane(&s);
    assert_eq!(rows.len(), 4, "{s}");
    assert!(
        rows[0].starts_with(" Errors") && rows[0].ends_with('1'),
        "{s}"
    );
    assert!(rows[1].starts_with("▶  SYS-BRK-2 Brake light"), "{s}");
    assert!(rows[2].starts_with(" Gaps: needs at least one"), "{s}");
    assert!(rows[3].starts_with("   SW-BRK-2 "), "{s}");
}

/// <tyr-item id="91d3b6d8-2c5a-4e7b-8f64-6e1c0a9b7d44" type="unittest">
/// What a write cut off left stands above Check's rows and above the coverage, whole at 160,
/// 100 and 70 columns, also when the write is cut off while the terminal UI runs, which its
/// next look finds without a change of a file it reads. It stays while another write is under
/// way and goes, with nothing pressed, when the files are as they were.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_cut_off_stands_above_check() {
    let (d, mut app) = doors("");
    press(&mut app, KeyCode::Char('4'));
    assert!(!app.look_at_cut_off());
    let note = tyr_core::lock::cut_off::note_of(d.path()).unwrap();
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    let text = concat!(
        "{\"write\":1,\"pid\":1,\"what\":\"tyr move R-1 --to b.md\"}\n",
        "{\"path\":\"new.md\",\"was\":null,\"now\":\"00\"}\n",
        "{\"path\":\"gone.md\",\"was\":\"00\",\"now\":null}\n",
    );
    std::fs::write(&note, text).unwrap();
    assert!(app.look_at_cut_off());
    assert!(app.status.contains("was cut off"), "{}", app.status);
    let left = app.cut_off.clone().unwrap();
    for coverage in [false, true] {
        for w in [160, 100, 70] {
            app.fit(w);
            let s = screen(&app, w, 40);
            // Its lines joined again, whatever they were cut at.
            let rows: Vec<&str> = (s.lines())
                .skip_while(|l| !l.contains(": what tyr c"))
                .skip(1)
                .map(|l| l.split('│').nth(1).unwrap_or_default().trim())
                .collect();
            assert!(rows.join(" ").starts_with(&left), "{w}: {left}\n{s}");
        }
        assert_eq!(app.check.options.coverage, coverage);
        view(&mut app, 'c');
    }
    // A small window keeps rows to choose among, and says that the note goes on.
    let (_d, mut small) = doors(RULES);
    press(&mut small, KeyCode::Char('4'));
    small.cut_off = Some(left.clone());
    small.fit(70);
    let s = screen(&small, 70, 10);
    assert!(s.contains('…') && s.contains("▶  R-1"), "{s}");
    // Under way: what was found stays.
    let root = d.path().canonicalize().unwrap();
    let wait = std::time::Duration::from_secs(5);
    let held = tyr_core::lock::WriteLock::wait(&root, wait, &|_| {}).unwrap();
    assert!(!app.look_at_cut_off());
    assert_eq!(app.cut_off.as_ref(), Some(&left));
    drop(held);
    // As it was before the write: nothing is left of it, nor in the status line.
    app.status = left.clone();
    std::fs::write(&note, text.replace("\"was\":\"00\"", "\"was\":null")).unwrap();
    // A process another test starts holds the lock's file for a moment more.
    let start = std::time::Instant::now();
    while !app.look_at_cut_off() {
        assert!(start.elapsed().as_secs() < 30, "still {:?}", app.cut_off);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.cut_off, None);
    assert_eq!(app.status, "");
    assert!(!screen(&app, 160, 40).contains("cut off"));
}

/// <tyr-item id="8d2f5c16-e7b0-4a93-b6f8-30c94d1e7a52" type="unittest">
/// What the last merge did not keep stands above Check's rows in the words of `tyr check`,
/// from the start, and in the diff of that commit; the look that finds a merge made
/// meanwhile brings it, a change brought back in the files or the next commit takes it away.
/// The item's log marks the row of that merge.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_merge_did_not_keep_stands_above_check() {
    let (d, _) = doors("vcs: git\n");
    let p = d.path();
    if !git(p, &["init", "-q", "-b", "main"]) {
        return;
    }
    let sure = |args: &[&str]| assert!(git(p, args), "git {args:?}");
    let commit = |what: &str| {
        sure(&["add", "-A"]);
        sure(&["commit", "-q", "--allow-empty", "-m", what]);
    };
    let edit = |from: &str, to: &str| {
        let t = std::fs::read_to_string(p.join("lids.md")).unwrap();
        std::fs::write(p.join("lids.md"), t.replace(from, to)).unwrap();
    };
    commit("First");
    sure(&["switch", "-q", "-c", "side"]);
    edit("It shall open.", "It shall open at once.");
    commit("Side");
    sure(&["switch", "-q", "main"]);
    commit("Main");
    let mut app = opened(p);
    press(&mut app, KeyCode::Char('4'));
    app.look_at_merge();
    assert!(app.not_kept.is_empty());

    sure(&["merge", "-q", "-s", "ours", "-m", "Merge", "side"]);
    assert!(app.history_moved() && app.history_changed());
    let line = app.not_kept.join(" ");
    assert!(
        line.starts_with("warning: the last commit, merge "),
        "{line}"
    );
    assert!(line.contains("does not keep what a branch changed: R-3; `tyr diff --commit "));
    for w in [160, 100, 70] {
        app.fit(w);
        let s = screen(&app, w, 40);
        let rows: Vec<&str> = (s.lines())
            .map(|l| l.split('│').nth(1).unwrap_or_default().trim())
            .collect();
        assert!(rows.join(" ").contains(&line), "{w}: {line}\n{s}");
    }
    let mut started = opened(p);
    started.look_at_merge();
    assert_eq!(started.not_kept, app.not_kept);
    use crate::tui::diff::{DiffView, Versions};
    let mut view = DiffView::new(None, Versions::Commit("HEAD".into()));
    let args = tyr_core::api::diff::DiffArgs {
        commit: Some("HEAD".into()),
        ..Default::default()
    };
    view.result = Some(tyr_core::api::diff::diff(&app.ws, &args).unwrap());
    let drawn: Vec<String> = (crate::tui::diff::lines(&view, 160).lines.iter())
        .map(|l| l.to_string())
        .collect();
    assert!(
        drawn
            .iter()
            .any(|l| l.starts_with("Not kept by this merge")),
        "{drawn:?}"
    );

    // Its row in the item's log.
    app.focus_key_for_test("R-3");
    press(&mut app, KeyCode::Char('7'));
    let s = screen(&app, 160, 40);
    let row = s.lines().find(|l| l.contains("Merge")).unwrap_or_default();
    assert!(row.contains("not kept · "), "{s}");
    press(&mut app, KeyCode::Char('4'));

    edit("It shall open.", "It shall open at once.");
    app.reload().unwrap();
    assert!(app.not_kept.is_empty());
    sure(&["checkout", "-q", "--", "."]);
    app.reload().unwrap();
    assert_eq!(app.not_kept.len(), 1);
    commit("Next");
    assert!(app.history_changed());
    assert!(app.not_kept.is_empty());
}

/// <tyr-item id="b93c73e7-cba5-40a3-bacc-4e6606717155" type="unittest">
/// An item that the last merge has agreed with a text which no branch had agreed is named above
/// Check's rows in the words of `tyr check`, until the files have it set back; the item's log
/// marks the merge as one that joined it, not as one that did not keep it.
/// <tyr-link type="verifies" target="6e498ef3-8136-4006-b290-28d1878a9c36"></tyr-link>
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_merge_joined_stands_above_check() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q", "-b", "main"]) {
        return;
    }
    let sure = |args: &[&str]| assert!(git(p, args), "git {args:?}");
    let model = concat!(
        "vcs: git\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: {type: enum, values: [draft, agreed], done: [agreed]}}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let write = |status: &str, text: &str| {
        let item = format!(
            "<tyr-item id=\"11111111-0000-4000-8000-000000000000\" type=\"req\" key=\"R-1\"\n  \
             status=\"{status}\">\n\n# Flaps\n\n{text}\n\n</tyr-item>\n"
        );
        std::fs::write(p.join("a.md"), item).unwrap();
    };
    let commit = |what: &str| {
        sure(&["add", "-A"]);
        sure(&["commit", "-q", "-m", what]);
    };
    write("draft", "One.");
    commit("First");
    sure(&["switch", "-q", "-c", "side"]);
    write("agreed", "One.");
    commit("Agreed");
    sure(&["switch", "-q", "main"]);
    write("draft", "Another.");
    commit("Reworded");
    sure(&["merge", "-q", "--no-ff", "-m", "Merge", "side"]);

    let ws = Workspace::open(p, tyr_core::api::Access::ReadWrite).unwrap();
    let mut app = App::new(ws, None).unwrap();
    press(&mut app, KeyCode::Char('4'));
    app.look_at_merge();
    let line = app.not_kept.join(" ");
    assert!(
        line.starts_with("warning: R-1 is agreed by the last commit, merge ")
            && line.ends_with("or set it back (`tyr set R-1 status=draft`)"),
        "{line}"
    );
    assert!(screen(&app, 160, 40).contains("warning: R-1 is agreed"));
    app.focus_key_for_test("R-1");
    press(&mut app, KeyCode::Char('7'));
    let s = screen(&app, 160, 40);
    let row = s.lines().find(|l| l.contains("Merge")).unwrap_or_default();
    assert!(row.contains("joined · "), "{s}");
    press(&mut app, KeyCode::Char('4'));
    write("draft", "Another.");
    app.reload().unwrap();
    assert!(app.not_kept.is_empty());
}
