//! The tests of the line that says how much of a project is tested, by a run.

use super::super::{HowFar, lines};
use super::*;
use crate::api::cases;
use crate::api::events::results::{
    FILES_CHANGED, Kept, NONE_NAMED, PROJECT_UNREAD, Results, ResultsArgs, results,
};
use crate::api::events::{EventsArgs, run};
use crate::api::{Access, info};

/// The case `name`, opened, and `tyr info` of it with the files of a run.
fn case(
    name: &str,
    paths: &[&str],
    events: &[&str],
) -> (Workspace, crate::Result<info::InfoResult>) {
    let ws = Workspace::open(&cases::cases_dir().join(name), Access::ReadOnly).unwrap();
    let texts = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    let args = info::InfoArgs {
        paths: texts(paths),
        events: texts(events),
        ..Default::default()
    };
    let r = info::run(&ws, &args);
    (ws, r)
}

/// The rows of the Tested line, each part in the tones that are not plain marked: `!` failed,
/// `?` a warning, `-` muted, and those that lead to Review and not to the results.
fn said(h: &HowFar) -> Vec<String> {
    let part = |p: &Part| {
        let review = p.open == Some(Open::Review);
        assert!(review || matches!(p.open, Some(Open::Results(_))), "{p:?}");
        let to = if review { " → Review" } else { "" };
        let mark = match p.tone {
            Tone::Plain => "",
            Tone::Muted => "-",
            Tone::Warn => "?",
            Tone::Failed => "!",
            Tone::Strong => panic!("no part says that all is well: {p:?}"),
        };
        format!("{mark}{}{to}", p.text)
    };
    (h.lines
        .iter()
        .filter(|l| l.kind == super::super::Kind::Tested))
    .flat_map(|l| &l.rows)
    .map(|r| r.parts.iter().map(part).collect::<Vec<_>>().join(", "))
    .collect()
}

/// <tyr-item id="a2e38e4f-2d9b-4d50-875a-691307cb0b63" type="unittest">
/// The Tested line counts each status of the items apart, the pass first and also when there is
/// none, in the words of `tyr events` but for `not run`: an outdated pass, one that is partly
/// or not concluded and an item without a link are no pass; items out of scope or that need no
/// link stand beside them unmarked. A type without `through` counts its targets, those without a
/// result too; several types or links have a row each, named; a type without an outcome has
/// none; a run whose items pass while another result does not says so.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// </tyr-item>
#[test]
fn the_words_of_what_a_run_says() {
    for (name, files, want) in [
        (
            "events-outcomes",
            "*.log",
            &["6 req: 1 pass, !1 fail, ?1 not concluded, ?1 partly, ?1 not run, ?1 no link"][..],
        ),
        (
            "events-outdated",
            "run.log",
            &[
                "5 req: 2 pass, ?1 of them over a link with no review recorded → Review, !1 fail, ?1 outdated pass, 1 out of scope, ?1 outdated pass below these items",
            ],
        ),
        (
            "events-except-strict",
            "run.log",
            &["2 req: 1 pass, 1 no link needed"],
        ),
        (
            "events-group-by-targets",
            "run.log",
            &["5 part: 2 pass, !1 fail, ?1 not concluded, ?1 not run"],
        ),
        (
            "events-runs-missing",
            "*.log",
            &[
                "Test results: 1 req: 0 pass, ?1 partly",
                "Audits: 1 req: 1 pass",
            ],
        ),
        (
            "events-query-fails",
            "run.log",
            &[
                "through product:verifies: 1 product:req: 1 pass",
                "through verifies: 2 items: 1 pass, !1 fail",
            ],
        ),
        (
            "event-target-obsolete",
            "run.log",
            &["1 req: 1 pass, !1 fail outside these items"],
        ),
        (
            "event-no-type",
            "bench.log",
            &["?no event type has an outcome"],
        ),
        (
            "events-runs-unlinked",
            "*.log",
            &["1 req: 1 pass, ?1 not run outside these items"],
        ),
    ] {
        let (_, r) = case(name, &[], &[files]);
        let rows = said(&r.unwrap().how_far);
        assert_eq!(rows[..rows.len() - 1], *want, "{name}");
    }
    // What the counts were made of.
    let last = |name: &str, paths: &[&str]| {
        let (_, r) = case(name, paths, &["run.log"]);
        said(&r.unwrap().how_far).pop().unwrap()
    };
    assert_eq!(
        last("event-target-missing", &[]),
        "commit 0123abc, !3 errors in the events"
    );
    assert_eq!(
        last("event-target-obsolete", &["r.md"]),
        "commit 0123abc, ?1 warning in the events, ?the whole run, also outside the paths given"
    );
    assert_eq!(last("events-outdated", &[]), "-commit not named");
}

/// <tyr-item id="8c7947e6-48e4-45c5-8f2f-02bd1a1231d8" type="unittest">
/// `tyr info --events` refuses what `tyr events` refuses, with its words: files that are not
/// there and a model without event types; and a result file a shell put among its paths. An
/// empty file has no pass. Without files the run is left out.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// </tyr-item>
#[test]
fn files_no_run_is_read_from() {
    for (name, file) in [("events-outcomes", "gone.log"), ("missing-links", "r.md")] {
        let (ws, r) = case(name, &[], &[file]);
        let args = EventsArgs {
            paths: vec![file.into()],
            ..Default::default()
        };
        let why = run(&ws, &args).unwrap_err().message;
        assert_eq!(r.unwrap_err().message, why, "{name}");
    }
    let (_, r) = case("events-outcomes", &["rerun.log"], &["run.log"]);
    let why = r.unwrap_err().message;
    assert!(why.contains("tyr info --events"), "{why}");
    let (_, r) = case("events-outcomes", &[], &[]);
    let r = r.unwrap();
    assert!(r.tested.is_none() && said(&r.how_far).is_empty());
    // One of two without an event is named, as `tyr events` names it.
    let (_, r) = case("events-outcomes", &[], &["run.log", "r.md"]);
    let rows = said(&r.unwrap().how_far);
    let last = "commit 0123abc, ?no event in 1 of 2 files: r.md";
    assert_eq!(rows.last().unwrap(), last);
    let (_, r) = case("events-outcomes", &[], &["r.md"]);
    let rows = said(&r.unwrap().how_far);
    assert_eq!(rows[0], "?no events in the files");
}

/// <tyr-item id="45825d0c-aa7a-4188-b825-d0c198464b84" type="unittest">
/// The commits of a run are named in short, at most three, with those of sources that name none
/// and those made on another commit than the project's counted.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// </tyr-item>
#[test]
fn the_commits_of_a_run() {
    let (_, r) = case("events-outcomes", &[], &["run.log"]);
    let tested = r.unwrap().tested.unwrap();
    let of = |sources: &[(Option<&str>, bool, usize)]| {
        let t = Tested {
            sources: (sources.iter())
                .map(|(commit, other_commit, count)| TestedSources {
                    source_type: "run".into(),
                    commit: commit.map(str::to_string),
                    other_commit: *other_commit,
                    count: *count,
                })
                .collect(),
            ..tested.clone()
        };
        let parts = made_of(&t, false);
        Row { parts }.text()
    };
    let (a, b) = (Some("aaaaaaaaaaaa"), Some("bbbbbbbbbbbb"));
    let (c, d) = (Some("cccccccccccc"), Some("20261228"));
    assert_eq!(
        of(&[(a, true, 1)]),
        "commit aaaaaaa, made on another commit"
    );
    assert_eq!(
        of(&[(a, false, 2), (b, true, 1), (d, false, 1), (c, false, 1)]),
        "commits aaaaaaa, bbbbbbb, 20261228 and 1 more, 1 of 5 sources made on another commit"
    );
    assert_eq!(of(&[]), "", "no source holds an event");
    assert_eq!(
        of(&[(a, false, 2), (None, false, 1)]),
        "commit aaaaaaa, 1 of 3 sources name no commit"
    );
}

/// <tyr-item id="27d925d8-0e7c-4646-b223-1c9de3160452" type="unittest">
/// A run that a UI keeps has the same counts as one judged for the answer; it says first that
/// they may be out of date and why, and last when it was judged and that the view is not the
/// evidence. A refusal, a project that can't be read and a run not judged yet show no number;
/// where nobody named files there is no line.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn the_run_a_ui_keeps() {
    let (ws, r) = case("events-outcomes", &[], &["*.log"]);
    let r = r.unwrap();
    let kept = |files: &str| {
        let args = ResultsArgs {
            paths: vec![files.into()],
            head: None,
        };
        results(&ws, &args, &Kept::default())
    };
    let of = |none: Option<&str>, at: u64, stale: Option<&str>, results: Results| {
        let shown = Shown {
            none: none.map(str::to_string),
            at,
            stale: stale.map(str::to_string),
            results,
        };
        let run = Run::Kept {
            shown: &shown,
            now: 1180,
        };
        said(&lines(&ws, &r, run))
    };
    let judged = said(&r.how_far);
    let end = "-judged 3 min ago; this view is not the evidence".to_string();
    let all = [&judged[..], std::slice::from_ref(&end)].concat();
    assert_eq!(of(None, 1000, None, kept("*.log")), all);
    let doubt = ["?may be out of date: the result files changed".to_string()];
    let stale = of(None, 1000, Some(FILES_CHANGED), kept("*.log"));
    assert_eq!(stale, [&doubt[..], &all].concat());
    let gone = kept("gone.log");
    let why = format!("?{}", gone.refused.clone().unwrap());
    let stale = of(None, 1000, Some(FILES_CHANGED), gone.clone());
    assert_eq!(stale, [doubt[0].clone(), why.clone()]);
    assert_eq!(of(None, 1000, None, gone), [why]);
    assert_eq!(of(None, 0, None, Results::default()), ["-judging…"]);
    assert_eq!(
        of(None, 0, Some(PROJECT_UNREAD), kept("*.log")),
        [format!("?{PROJECT_UNREAD}")]
    );
    assert!(of(Some(NONE_NAMED), 0, None, Results::default()).is_empty());
}

/// <tyr-item id="a0710dd0-51f9-44a0-9467-80fdab76b477" type="unittest">
/// The lines a browser has say, as time goes on, how long ago the run was judged, and first
/// that it may be out of date once the browser knows of a change: in place of the server's
/// reason, never beside it, and also for files that were refused. Without a doubt of its own
/// that of the server stays; a run not judged yet has the doubt alone, and the other lines stay
/// as they are.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_shown_for_a_while() {
    let (ws, r) = case("events-outcomes", &[], &["*.log"]);
    let r = r.unwrap();
    let of = |at: u64, stale: Option<&str>, files: &str| {
        let args = ResultsArgs {
            paths: vec![files.into()],
            head: None,
        };
        let shown = Shown {
            none: None,
            at,
            stale: stale.map(str::to_string),
            results: results(&ws, &args, &Kept::default()).without_rows(),
        };
        let run = Run::Kept {
            shown: &shown,
            now: at,
        };
        lines(&ws, &r, run)
    };
    let first = of(1000, None, "*.log");
    let now = said(&first);
    assert_eq!(
        now.last().unwrap(),
        "-judged now; this view is not the evidence"
    );
    let later = said(&first.clone().later(1000, 1180, None));
    assert_eq!(
        later.last().unwrap(),
        "-judged 3 min ago; this view is not the evidence"
    );
    assert_eq!(later[..later.len() - 1], now[..now.len() - 1]);
    let doubted = |h: HowFar, why| said(&h.later(1000, 1180, why));
    let old = doubted(first, Some("x"));
    assert_eq!(
        old,
        [&["?may be out of date: x".to_string()], &later[..]].concat()
    );
    let stale = of(1000, Some(FILES_CHANGED), "*.log");
    assert_eq!(doubted(stale.clone(), Some("x")), old);
    assert_eq!(
        doubted(stale, None)[0],
        "?may be out of date: the result files changed"
    );
    let gone = doubted(of(1000, None, "gone.log"), Some("x"));
    assert_eq!((gone.len(), &gone[0]), (2, &old[0]));
    // Nothing is judged yet.
    let shown = Shown::default();
    let run = Run::Kept {
        shown: &shown,
        now: 5,
    };
    let waits = lines(&ws, &r, run);
    assert_eq!(waits.clone().later(0, 1180, None), waits);
    let given_up = said(&waits.later(0, 1180, Some("x")));
    assert!(given_up.contains(&"?x".to_string()), "{given_up:?}");
    assert!(!given_up.iter().any(|r| r.contains("judging")));
    // Where nobody named files.
    let none = lines(&ws, &r, Run::None);
    assert_eq!(none.clone().later(0, 1180, Some("x")), none);
}

/// <tyr-item id="b7c9e1d3-0f52-4a68-9d14-3e8f6a2b5c70" type="unittest">
/// The number of items that pass over a link with no review recorded stands right after the
/// number that passes, marked, and leads to Review; where only links written in another project
/// are among them, which Review does not list, to the results. Of links that are not reviewed
/// nothing is said, and a run whose items pass while another result does not says that too.
/// <tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"></tyr-link>
/// </tyr-item>
#[test]
fn a_pass_over_a_link_without_review_leads_there() {
    let (_, r) = case("events-link-unreviewed", &[], &["run.log"]);
    assert_eq!(
        said(&r.unwrap().how_far)[..2],
        [
            "through exercises: 3 req: 1 pass, ?2 no link",
            "through verifies: 3 req: 2 pass, ?1 of them over a link with no review recorded → Review, !1 fail",
        ]
    );

    // A part whose test verifies its requirement, and a product that judges the part's run.
    let d = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let p = d.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write(
        "part/tyr-model.yaml",
        concat!(
            "id: demo/part\n",
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n  - name: test\n",
            "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
        ),
    );
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    write(
        "part/a.md",
        &format!(
            concat!(
                "<tyr-item id=\"{}\" type=\"req\">\n### R\n</tyr-item>\n\n",
                "<tyr-item id=\"{}\" type=\"test\">\n### T\n",
                "<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
            ),
            id(1),
            id(2),
            id(1)
        ),
    );
    write(
        "product/tyr-model.yaml",
        concat!(
            "id: demo/product\nexternals:\n  - {id: demo/part, path: ../part}\n",
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: note\n",
            "event_sources:\n  - {name: run}\nevents:\n  - name: result\n",
            "    targets: [\"demo/part:test\"]\n",
            "    fields: [{name: status, type: string}]\n",
            "    outcome: {field: status, pass: [ok], fail: [no], through: [\"demo/part:verifies\"]}\n",
        ),
    );
    write(
        "product/run.log",
        &format!(
            "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" type=\"result\" status=\"ok\"/>\n",
            id(2)
        ),
    );
    let ws = Workspace::open(&d.path().join("product"), Access::ReadOnly).unwrap();
    let args = info::InfoArgs {
        events: vec!["run.log".into()],
        ..Default::default()
    };
    let r = info::run(&ws, &args).unwrap();
    assert_eq!(
        said(&r.how_far)[0],
        "1 demo/part:req: 1 pass, ?over a link with no review recorded"
    );
}

/// <tyr-item id="324df30a-63d0-4750-9fa2-366196e2d43f" type="unittest">
/// The first page says beside the passing tests of an event type that goes through no link how
/// many of them are outdated, and of one that goes through links, where the counts are of items,
/// how many outdated passes stand below none of them, or below one that is no outdated pass; in the counts of Results both stand
/// beside the tests. Without an outdated pass neither says a word of it.
/// <tyr-link type="verifies" target="6da6b174-017f-439c-ba38-9b5de7eec5a1"></tyr-link>
/// </tyr-item>
#[test]
fn outdated_passes_no_item_tells() {
    let d = tempfile::tempdir().unwrap();
    let work = crate::store::canonical(d.path()).unwrap();
    let case = cases::cases_dir().join("events-change-reworded");
    let args = ["--events", "run.log"].map(String::from);
    if cases::events_change_report(&case, &work, &args).is_err() {
        // No git here.
        return;
    }
    let first_page = || {
        let ws = Workspace::open(&work, Access::ReadOnly).unwrap();
        let info_args = info::InfoArgs {
            events: vec!["run.log".into()],
            ..Default::default()
        };
        let args = ResultsArgs {
            paths: vec!["run.log".into()],
            head: None,
        };
        let first = said(&info::run(&ws, &info_args).unwrap().how_far).remove(0);
        (
            first,
            results(&ws, &args, &Kept::default()).counts.remove(0),
        )
    };
    let rewrite = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(work.join(file)).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::write(work.join(file), text.replace(from, to)).unwrap();
    };
    // T-3 reads otherwise now than in the run, and is below no requirement any more.
    let link = "\n<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000003\"/>";
    rewrite("r.md", link, "");
    let (first, counts) = first_page();
    assert!(
        first.ends_with("?1 outdated pass outside these items"),
        "{first}"
    );
    assert!(
        counts.starts_with("4 targets: 1 fail, 3 pass, 2 of them outdated; "),
        "{counts}"
    );
    // Beside a failed test its requirement is a fail, and tells nothing of T-1's pass.
    let log = std::fs::read_to_string(work.join("run.log")).unwrap();
    let failed = "00b\" status=\"passed\"";
    rewrite("run.log", failed, &failed.replace("passed", "failed"));
    let second = "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000002\"/>";
    let both = second.replace("000002", "000001");
    rewrite("r.md", second, &format!("{second}\n{both}"));
    let (first, _) = first_page();
    assert!(
        first.contains(", ?1 outdated pass below these items"),
        "{first}"
    );
    std::fs::write(work.join("run.log"), log).unwrap();
    rewrite("tyr-model.yaml", ", through: [verifies]", "");
    let (first, counts) = first_page();
    assert_eq!(first, "4 test: 3 pass, ?1 of them outdated, !1 fail");
    assert_eq!(counts, "4 targets: 1 fail, 3 pass, 1 of them outdated");
    rewrite(
        "r.md",
        "Reads the voltage ten times.",
        "Reads the voltage once.",
    );
    let (first, counts) = first_page();
    assert_eq!(first, "4 test: 3 pass, !1 fail");
    assert_eq!(counts, "4 targets: 1 fail, 3 pass");
}
