//! Two projects whose models contradict each other on purpose, each listing items of both: what
//! an item is must be read from the model of its own project (ADR 0070). Tests of the core, the
//! command line and the terminal UI include this file, so it uses nothing but std.
//!
//! Both have a type `prd_req` with a `status`, a `grade`, `notes`, `test_field` and `site`:
//!
//! | | `vehicle` (t/vehicle) | `platform` (t/platform) |
//! |---|---|---|
//! | key | `site`, its only unique field | `key`; `site` names a place, not an item |
//! | `status: in_review` | Waiting for customer | Under review |
//! | `grade` | Paint grade, `asil_b` is Bee | Safety grade, `asil_b` is ASIL B |
//! | `notes` | Markdown | text |
//! | `test_field` | an enum | Markdown |
//! | a type of its own | `van_note` | `rig` |
//!
//! Each has a layout `full` for `prd_req` that differs from the other's, and `any` for every type.

#![allow(dead_code)]

use std::path::Path;

const VEHICLE: &str = "\
id: t/vehicle
externals:
  - {id: t/platform, path: ../platform}
items:
  - name: prd_req
    fields:
      - {name: site, type: string, unique: true}
      - {name: status, type: {type: enum, values: [draft, in_review], labels: {in_review: Waiting for customer}}}
      - {name: grade, label: Paint grade, type: {type: enum, values: [qm, asil_b], labels: {asil_b: Bee}}}
      - {name: notes, type: markdown}
      - {name: test_field, type: {type: enum, values: ['off', 'on'], labels: {'on': Switched on}}}
  - name: van_note
    fields:
      - {name: key, type: string, unique: true}
      - {name: status, type: {type: enum, values: [new], labels: {new: Just in}}}
layouts:
  - {name: any, items: {'*': {left: [status], right: [key]}}}
  - name: full
    items:
      prd_req: {left: [key], right: [status], before: [grade], after: [test_field, notes]}
";

const PLATFORM: &str = "\
id: t/platform
externals:
  - {id: t/vehicle, path: ../vehicle}
items:
  - name: prd_req
    fields:
      - {name: key, type: string, unique: true}
      - {name: site, type: string}
      - {name: status, type: {type: enum, values: [draft, in_review], labels: {in_review: Under review}}}
      - {name: grade, label: Safety grade, type: {type: enum, values: [qm, asil_b], labels: {asil_b: ASIL B}}}
      - {name: notes, type: text}
      - {name: test_field, type: markdown}
  - name: rig
    fields:
      - {name: code, type: string, unique: true}
      - {name: status, type: {type: enum, values: [new], labels: {new: Being built}}}
layouts:
  - {name: any, items: {'*': {left: [status], right: [key]}}}
  - name: full
    items:
      prd_req: {right: [grade], after: [key]}
";

pub const PRD: &str = "aaaaaaaa-0000-4000-8000-000000000001";
pub const RIG: &str = "aaaaaaaa-0000-4000-8000-000000000002";
pub const BAY: &str = "bbbbbbbb-0000-4000-8000-000000000001";
pub const NOTE: &str = "bbbbbbbb-0000-4000-8000-000000000002";

/// Write `vehicle` and `platform` into `top`. Each holds two items in `own.md`, where a list
/// shows the other's two, and lists all four in `list.md` and in `full.md` with its layout
/// `full`. In `found.md` a query finds the other's two, in a list with the layout `any`; in
/// `table.md` two queries find the other's `prd_req`, then the own one, in a table with the
/// columns of each and `code`, a field of `rig` alone.
pub fn contradicting(top: &Path) {
    let item = |id: &str, ty: &str, title: &str, fields: &[(&str, &str)]| {
        let fields: String = (fields.iter())
            .map(|(n, v)| match v.contains("**") {
                true => format!("<tyr-field name=\"{n}\">\n\n{v}\n\n</tyr-field>\n"),
                false => format!("<tyr-field name=\"{n}\">{v}</tyr-field>\n"),
            })
            .collect();
        format!(
            "<tyr-item id=\"{id}\" type=\"{ty}\">\n\n## {title}\n\nIt shall.\n\n{fields}</tyr-item>\n"
        )
    };
    let vehicle = [
        item(
            BAY,
            "prd_req",
            "Bay",
            &[
                ("site", "bay nine"),
                ("status", "in_review"),
                ("grade", "asil_b"),
                ("notes", "Own **bold** notes"),
                ("test_field", "on"),
            ],
        ),
        item(
            NOTE,
            "van_note",
            "Note",
            &[("key", "NOTE-1"), ("status", "new")],
        ),
    ];
    let platform = [
        item(
            PRD,
            "prd_req",
            "Interval",
            &[
                ("key", "PRD-4"),
                ("site", "bench two"),
                ("status", "in_review"),
                ("grade", "asil_b"),
                ("notes", "Plain **stars** kept"),
                ("test_field", "Some **bold** text"),
            ],
        ),
        item(RIG, "rig", "Rig", &[("code", "RIG-7"), ("status", "new")]),
    ];
    for (dir, model, items, other) in [
        ("vehicle", VEHICLE, vehicle, "t/platform"),
        ("platform", PLATFORM, platform, "t/vehicle"),
    ] {
        let p = top.join(dir);
        std::fs::create_dir_all(&p).unwrap();
        let write = |f: &str, t: &str| std::fs::write(p.join(f), t).unwrap();
        write("tyr-model.yaml", model);
        let is_own = |id: &str| id.starts_with('a') == (dir == "platform");
        let list_of = |ids: &[&str]| {
            let refs: String = (ids.iter())
                .map(|id| match is_own(id) {
                    true => format!("- <tyr-ref target=\"{id}\">x</tyr-ref>\n"),
                    false => {
                        format!("- <tyr-ref target=\"{id}\" project=\"{other}\">x</tyr-ref>\n")
                    }
                })
                .collect();
            format!("<tyr-list>\n\n{refs}\n</tyr-list>\n")
        };
        let all = [PRD, RIG, BAY, NOTE];
        let others: Vec<&str> = all.into_iter().filter(|id| !is_own(id)).collect();
        write(
            "own.md",
            &format!("# Own\n\n{}\n{}\n{}", items[0], items[1], list_of(&others)),
        );
        let list = list_of(&all);
        write("list.md", &format!("# List\n\n{list}"));
        write(
            "full.md",
            &format!("# Full\n\n<tyr-doc tyr-layout=\"full\"/>\n\n{list}"),
        );
        write(
            "table.md",
            &format!(
                "# Table\n\n<tyr-table columns=\"key, grade, status, site, code\">\n<tyr-query project=\"{other}\" q='type == \"prd_req\"'/>\n<tyr-query q='type == \"prd_req\"'/>\n</tyr-table>\n"
            ),
        );
        write(
            "found.md",
            &format!(
                "# Found\n\n<tyr-list layout=\"any\">\n\n<tyr-query project=\"{other}\" q='type != \"\"'>\n</tyr-query>\n\n</tyr-list>\n"
            ),
        );
    }
}
