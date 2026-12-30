//! The tests of a project in one row, for the page of one it uses.

use super::*;
use crate::api::info::{CheckCounts, ReviewCounts};
use crate::api::{Access, info};

const MODEL: &str = concat!(
    "files: [{name: markdown, tags: hidden}]\n",
    "field_types:\n",
    "  - {name: status, type: enum, values: [draft, approved], done: [approved]}\n",
    "items:\n",
    "  - {name: req, fields: [{name: status, type: status}]}\n",
    "  - {name: test}\n",
    "links:\n",
    "  - {name: verifies, from: test, to: req, require_incoming: true, review: true}\n",
);

fn of(model: &str, text: &str) -> (Workspace, InfoResult) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    std::fs::write(d.path().join("a.md"), text).unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let info = info::run(&ws, &Default::default()).unwrap();
    (ws, info)
}

fn said(row: &Row) -> Vec<(Tone, &str)> {
    let parts = row.parts.iter();
    parts.map(|p| (p.tone, p.text.as_str())).collect()
}

/// <tyr-item id="e6d8b0cf-656c-47d3-80c2-eeb74391c71d" type="unittest">
/// A project in one row says what its own lines do: how many are decided, how many links the
/// model asks for are there, what is left to review, and its errors, there also with none. With
/// several rules it counts links, not items; what could not be looked at is said, never left
/// out; of more than three fields counted it says how many more there are.
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_in_one_row() {
    let text = concat!(
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" status=\"approved\">\nA\n</tyr-item>\n\n",
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002\" type=\"req\" status=\"draft\">\nB\n</tyr-item>\n\n",
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000003\" type=\"test\">\nC\n",
        "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"/>\n</tyr-item>\n",
    );
    let (ws, mut info) = of(MODEL, text);
    assert_eq!(
        said(&short(&ws, &info)),
        [
            (Tone::Plain, "req 1 of 2 approved"),
            (Tone::Failed, "1 of 2 linked"),
            (Tone::Warn, "1 to review"),
            (Tone::Failed, "1 error"),
            (Tone::Warn, "1 warning"),
        ]
    );
    info.check = CheckCounts {
        only_strict: 0,
        errors: 0,
        warnings: 0,
        known_gaps: 0,
        known_fields: 0,
    };
    info.review = Some(ReviewCounts {
        suspect: 0,
        unreviewed: 0,
    });
    info.progress = vec![info.progress[0].clone(); 5];
    let mut other = info.coverage[0].clone();
    other.severity = Severity::Warning;
    info.coverage[0].covered = 2;
    info.coverage[0].unavailable = vec!["x/away".into()];
    info.coverage[0].unchecked = 3;
    other.may_be_in = vec!["x/gone".into(), "x/away".into()];
    info.coverage.push(other);
    let row = short(&ws, &info);
    assert_eq!(
        said(&row)[3..],
        [
            (Tone::Plain, "and 2 more"),
            (Tone::Warn, "3 of 4 links in place"),
            (Tone::Warn, "3 not checked"),
            (Tone::Warn, "x/away and x/gone not available"),
            (Tone::Plain, "0 to review"),
            (Tone::Plain, "0 errors"),
        ]
    );
    // A model that asks for nothing, and a project without items, which `check` warns of.
    let (ws, info) = of(
        "items: [{name: note}]\nfiles: [{name: markdown, tags: hidden}]\n",
        "",
    );
    assert_eq!(
        said(&short(&ws, &info)),
        [(Tone::Plain, "0 errors"), (Tone::Warn, "1 warning")]
    );
}

/// <tyr-item id="2a45f6e1-1fb3-4a64-a6e9-49a96de59a29" type="unittest">
/// The rows are read back from their JSON as they were, a project whose state is not known
/// without any number. Those come first, then those with errors, then the others, each by id.
/// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
/// </tyr-item>
#[test]
fn projects_not_known_and_with_errors_come_first() {
    let row = |id: &str, said: Result<Tone, &str>| UsingRow {
        id: id.into(),
        name: format!("The {id}"),
        said: match said {
            Ok(tone) => Ok(Row {
                parts: vec![part(tone, "x".into())],
            }),
            Err(why) => Err(not_available(why)),
        },
    };
    let mut rows = vec![
        row("a", Ok(Tone::Plain)),
        row("c", Ok(Tone::Failed)),
        row("b", Ok(Tone::Failed)),
        row("d", Err("not found")),
        row("e", Ok(Tone::Warn)),
    ];
    in_order(&mut rows);
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["d", "b", "c", "a", "e"]);
    let using = Using {
        total: 12,
        rows,
        next: Some(10),
    };
    let v = using.to_json();
    assert_eq!(v["rows"][0].get("parts"), None);
    assert_eq!(
        v["rows"][0]["problem"],
        "not available: not found; it may use this project"
    );
    assert_eq!(Using::read(&v), Some(using));
    assert_eq!(
        Using::read(&json!({"total": 1, "rows": [{"id": "a", "name": "A"}]})),
        None
    );
}
