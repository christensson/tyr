//! What became of an item, told the same by every front end (SW-REP-11).

use super::*;
use tyr_core::api::became::Became;
use tyr_core::api::diff::{DiffArgs, ItemChange, ItemDiff, diff};
use tyr_core::api::history::{Change, ChangedItem, ImpactArgs, LogArgs, impact, log};
use tyr_core::api::report::{Change as Told, ReportArgs, report};
use tyr_core::api::{Access, ItemSummary, Workspace};

fn item(n: usize, ty: &str, more: &str, text: &str) -> String {
    let key = match more.contains("key=") {
        true => String::new(),
        false => format!(" key=\"R-{n}\""),
    };
    format!(
        "<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"{ty}\"{key}{more}>\n\n### Item {n}\n\n{text}\n</tyr-item>\n\n"
    )
}

/// A project whose items changed since its last commit, each in one way; `None` without git.
fn changed() -> Option<(tempfile::TempDir, Workspace)> {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let write = |rel: &str, text: String| std::fs::write(root.join(rel), text).unwrap();
    let field = "fields: [{name: key, type: string, unique: true}, {name: class, type: {type: enum, values: [\"1\", \"2\"]}}, {name: tags, type: string, multiple: true}, {name: why, type: string}]";
    write(
        "tyr-model.yaml",
        format!(
            "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - {{name: req, {field}}}\n  - {{name: sys, {field}}}\n"
        ),
    );
    let it = |n, more: &str| item(n, "req", more, "It does.");
    let obsolete = " obsolete=\"true\"";
    let long = |end: &str| format!(" why=\"{}{end}\"", "because ".repeat(8));
    write(
        "a.md",
        [
            it(1, ""),
            it(2, obsolete),
            it(3, ""),
            it(4, ""),
            it(5, ""),
            it(6, ""),
            it(7, " class=\"2\""),
            it(8, " class=\"2\""),
            it(10, obsolete),
            it(11, obsolete),
            it(12, &long("a")),
            it(13, " obsolete=\"false\""),
        ]
        .concat(),
    );
    if !(git(&root, &["init", "-q"])
        && git(&root, &["add", "-A"])
        && git(&root, &["commit", "-qm", "First"]))
    {
        eprintln!("git is not installed: skipped");
        return None;
    }
    write(
        "a.md",
        [
            it(1, obsolete),
            it(2, ""),
            it(5, " key=\"R-50\""),
            item(6, "sys", "", "It does."),
            it(7, " class=\"1\""),
            item(8, "req", " class=\"1\" obsolete=\"true\"", "It does more."),
            it(9, obsolete),
            item(10, "req", obsolete, "Otherwise."),
            it(12, &long("b")),
            it(13, ""),
        ]
        .concat(),
    );
    write("b.md", it(4, ""));
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    Some((d, ws))
}

const NOW: &str = "now obsolete";
const FORCE: &str = "in force again";

/// What became of each item of [`changed`], by the number of its id.
const TOLD: [(&str, &str); 13] = [
    ("1", NOW),
    ("2", FORCE),
    ("3", "removed"),
    ("4", "modified"),
    ("5", "modified"),
    ("6", "modified"),
    ("7", "modified"),
    ("8", NOW),
    ("9", "added"),
    ("10", "modified"),
    ("11", "removed"),
    ("12", "modified"),
    ("13", "modified"),
];

fn number(i: &ItemSummary) -> String {
    i.id[..8].trim_start_matches('0').to_string()
}

fn sorted(mut all: Vec<(String, String)>) -> Vec<(String, String)> {
    all.sort_by_key(|(n, _)| n.parse::<usize>().unwrap());
    all
}

/// <tyr-item id="8f8a0aa1-0f8c-4a54-9c1c-6cbb9ae0a5d1" type="unittest">
/// Over one change in which items are made obsolete, put in force again, deleted, moved, added
/// obsolete, changed while obsolete, or given another key, type, value or text, both reports,
/// `impact`, `log`, `diff`, the release notes and the terminal UI's Impact and diff say of each
/// item the same, in JSON and in their text: `now obsolete` and `in force again` of these alone.
/// <tyr-link type="verifies" target="bc8707c7-512d-4ea0-82f8-b40a69f61bde"></tyr-link>
/// </tyr-item>
#[test]
fn every_front_end_tells_the_same_of_an_item() {
    let Some((_d, ws)) = changed() else { return };
    let s = crate::render::Styles::PLAIN;
    let told: Vec<(String, String)> = (TOLD.iter())
        .map(|(n, w)| (n.to_string(), w.to_string()))
        .collect();
    let base = || Some("HEAD".to_string());
    let plain = |b: Option<Became>, c: &str| b.map_or(c.to_string(), |b| b.words().to_string());

    // Both reports, whose `change` of the first is `retired`.
    let since = report(
        &ws,
        &ReportArgs {
            since: base(),
            ..Default::default()
        },
    )
    .unwrap();
    let change = report(
        &ws,
        &ReportArgs {
            base: base(),
            ..Default::default()
        },
    )
    .unwrap();
    let word = |c: Told, b: Option<Became>| {
        assert_eq!(c == Told::Retired, b == Some(Became::NowObsolete));
        plain(
            b,
            match c {
                Told::Added => "added",
                Told::Removed => "removed",
                _ => "modified",
            },
        )
    };
    let rows = &since.since.as_ref().unwrap().changed.rows;
    let rows = rows
        .iter()
        .map(|c| (number(&c.item), word(c.change, c.became)));
    assert_eq!(sorted(rows.collect()), told, "report --since");
    let rows = &change.changed.as_ref().unwrap().rows;
    let rows = rows
        .iter()
        .map(|c| (number(&c.item), word(c.change, c.became)));
    assert_eq!(sorted(rows.collect()), told, "report --base");

    // Their text, in the order of what a reader must see first.
    let text = crate::render::Text::text(&since, &s);
    let table: Vec<&str> = (text.lines().skip_while(|l| !l.contains("Since HEAD")))
        .filter(|l| l.starts_with("| R-"))
        .collect();
    let cells = |l: &str| -> Vec<String> { l.split('|').map(|c| c.trim().to_string()).collect() };
    let told_in: Vec<[String; 3]> = (table.iter())
        .map(|l| {
            let c = cells(l);
            [c[1].clone(), c[2].clone(), c[3].clone()]
        })
        .collect();
    let expected = [
        ["R-1 Item 1", NOW, ""],
        ["R-8 Item 8", NOW, "class: 2 → 1, text"],
        ["R-3 Item 3", "removed", "text"],
        ["R-11 Item 11", "removed", "text"],
        ["R-2 Item 2", FORCE, ""],
        ["R-9 Item 9", "added", "text"],
        ["R-50 Item 5", "modified", "key: R-5 → R-50"],
        ["R-6 Item 6", "modified", "type: req → sys"],
        ["R-7 Item 7", "modified", "class: 2 → 1"],
        ["R-10 Item 10", "modified", "text"],
        ["R-12 Item 12", "modified", "why changed"],
        ["R-13 Item 13", "modified", ""],
        ["R-4 Item 4", "modified", "file"],
    ];
    assert_eq!(told_in, expected.map(|r| r.map(str::to_string)), "{text}");
    assert!(
        text.contains("(13 items changed (2 now obsolete, 1 in force again),"),
        "{text}"
    );
    let text = crate::render::Text::text(&change, &s);
    for (n, w) in TOLD {
        let title = format!("Item {n} (");
        let line = text
            .lines()
            .find(|l| l.starts_with("#### ") && l.contains(&title));
        let line = line.unwrap_or_else(|| panic!("{title}: {text}"));
        assert!(line.contains(&format!("({w}, ")), "{line}");
    }
    assert!(!text.contains("retired"), "{text}");

    // impact and log: `modified`, with what became of it beside the row.
    let changed_row = |c: &ChangedItem| {
        assert!(c.became.is_none() || c.change == Change::Modified);
        (number(&c.item), plain(c.became, c.change.word()))
    };
    let r = impact(
        &ws,
        &ImpactArgs {
            base: base(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(sorted(r.changed.iter().map(changed_row).collect()), told);
    let first: Vec<String> = r.changed.iter().take(3).map(|c| number(&c.item)).collect();
    assert_eq!(first, ["1", "8", "2"]);
    let l = log(&ws, &LogArgs::default()).unwrap();
    assert_eq!(
        sorted(l.working_tree.iter().map(changed_row).collect()),
        told
    );
    let texts = [
        crate::render::Text::text(&r, &s),
        crate::render::Text::text(&l, &s),
    ];
    for text in &texts {
        for (n, w) in TOLD {
            let title = format!("Item {n} ");
            let line = text.lines().find(|l| l.contains(&title)).unwrap();
            for b in [NOW, FORCE] {
                assert_eq!(line.contains(&format!("({b}")), w == b, "{line}");
            }
        }
    }
    let of = |n: &str| {
        let line = texts[0].lines().find(|l| l.contains(&format!("Item {n} ")));
        line.unwrap().rsplit("  ").next().unwrap().to_string()
    };
    assert_eq!(of("1"), "(now obsolete)");
    assert_eq!(of("8"), "(now obsolete, fields, text)");
    assert_eq!(of("2"), "(in force again)");

    // diff, its text, and the terminal UI's lines of it.
    let d = diff(&ws, &DiffArgs::default()).unwrap();
    let diffed = |d: &ItemDiff| {
        let c = match d.change {
            ItemChange::Added => "added",
            ItemChange::Removed => "removed",
            ItemChange::Modified => "modified",
            ItemChange::Unchanged => "unchanged",
        };
        (number(&d.item), plain(d.became, c))
    };
    assert_eq!(sorted(d.items.iter().map(diffed).collect()), told);
    let text = crate::render::Text::text(&d, &s);
    for i in &d.items {
        let title = format!("{}  {}", i.item.item_type, i.item.title);
        let line = text.lines().find(|l| l.contains(&title)).unwrap();
        let shown = super::super::ui::compared_row(i).to_string();
        for b in [Became::NowObsolete, Became::InForce] {
            let is = i.became == Some(b);
            assert_eq!(line.contains(b.words()), is, "{line}");
            assert_eq!(shown.contains(b.words()), is, "{shown}");
        }
    }

    // The release notes, of what a query for each kind finds.
    let notes = |q: &str| {
        let args = DiffArgs {
            query: Some(q.into()),
            ..Default::default()
        };
        let d = diff(&ws, &args).unwrap();
        crate::render::release_notes(&d, &"tyr diff".into(), ("v1", "v2"))
    };
    // Whether a query for obsolete items too keeps an item in, or one without drops it.
    for text in [notes("true"), notes("!obsolete || obsolete")] {
        for (n, w) in TOLD {
            let Some((_, rest)) = text.split_once(&format!("### Item {n} (")) else {
                // Obsolete in both, or only moved: nothing to tell of.
                assert!(["4", "9", "10", "11", "13"].contains(&n), "{n}: {text}");
                continue;
            };
            let part = rest.split("### Item").next().unwrap();
            for b in [NOW, FORCE] {
                assert_eq!(part.contains(&format!("- {b}\n")), w == b, "{n}: {part}");
            }
            assert_eq!(part.contains("- removed"), w == "removed", "{n}: {part}");
            // Said once: not as a field with its values too.
            let twice = [NOW, FORCE].contains(&w) && part.contains("obsolete`");
            assert!(!twice, "{part}");
        }
    }

    // The terminal UI's Impact: a group of each, the first above the others.
    let i = super::super::impact::Impact::compute(&ws, None, &[]);
    let mut group = String::new();
    let mut groups: Vec<String> = Vec::new();
    let mut shown = Vec::new();
    for r in &i.rows {
        match r {
            super::super::impact::Row::Group { label, .. } => {
                group = label.to_lowercase();
                groups.push(label.clone());
            }
            super::super::impact::Row::Item { item, note, .. } => {
                // Said by the heading, not of each again.
                assert!(!note.contains(NOW) && !note.contains(FORCE), "{note}");
                shown.push((number(item), group.clone()));
            }
            super::super::impact::Row::Said(_) => {}
        }
    }
    assert_eq!(sorted(shown), told);
    assert!(i.rows.iter().any(
        |r| matches!(r, super::super::impact::Row::Item { note, .. } if note == "(fields, text)")
    ));
    let all = [
        "Now obsolete",
        "In force again",
        "Modified",
        "Added",
        "Removed",
    ];
    assert_eq!(groups, all);
    assert_eq!(i.changes(), 13);
}
