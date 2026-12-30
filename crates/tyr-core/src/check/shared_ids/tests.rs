//! The tests of [`super`].

use std::path::Path;

use super::*;
use crate::api::{Access, Workspace};

fn write(top: &Path, p: &str, text: &str) {
    let p = top.join(p);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A project in the folder `id` that lists `externals`, with an item for each of `items`.
fn project(top: &Path, id: &str, externals: &[&str], items: impl Iterator<Item = usize>) {
    let mut model = format!("id: {id}\nfiles:\n  - {{name: markdown, tags: hidden}}\n");
    model += if externals.is_empty() {
        ""
    } else {
        "externals:\n"
    };
    for x in externals {
        model += &format!("  - {{id: {x}, path: ../{x}}}\n");
    }
    write(
        top,
        &format!("{id}/tyr-model.yaml"),
        &(model + "items:\n  - name: req\n"),
    );
    let items: String = items
        .map(|n| {
            format!("<tyr-item id=\"{n:08x}-0000-4000-8000-00000000000A\" type=\"req\">\nT\n</tyr-item>\n")
        })
        .collect();
    write(top, &format!("{id}/r.md"), &items);
}

fn told(top: &Path, id: &str) -> Vec<(usize, String)> {
    let ws = Workspace::open(&top.join(id), Access::ReadOnly).unwrap();
    (crate::check::check(&ws.snapshot().world()).into_iter())
        .filter(|d| d.code == Code::SharedIds)
        .map(|d| (d.line, d.message.split(':').next().unwrap().to_string()))
        .collect()
}

/// <tyr-item id="74801d87-f962-4f9c-be66-ddc4fd64b39a" type="unittest">
/// Two projects with the same ids are told once, at the second one's entry in the model, with
/// how many: the opened project and one it lists, and two that it lists, also of three copies.
/// Projects with ids of their own are not told; nor is a customer's project of another customer
/// that only the product lists, though it has the same ids as that one.
/// <tyr-link type="verifies" target="5add034e-8efa-410a-8149-4c09e477bf25"></tyr-link>
/// </tyr-item>
#[test]
fn projects_with_the_same_ids_are_told_once() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    project(top, "lamp", &["copy", "own", "part"], 1..8);
    project(top, "copy", &[], 1..8);
    project(top, "own", &[], 20..30);
    project(top, "part", &[], (7..8).chain(29..32));
    let at = |line, text: &str| (line, text.to_string());
    let of_lamp = [
        at(5, "7 of the 7 items of copy have ids of items of lamp"),
        at(7, "1 of the 4 items of part has the id of an item of lamp"),
        at(7, "1 of the 4 items of part has the id of an item of own"),
    ];
    assert_eq!(told(top, "lamp"), of_lamp);
    // From elsewhere: once for each two that hold an id the first does not.
    project(top, "all", &["own", "copy", "lamp"], 100..101);
    let of_all = [at(7, "7 of the 7 items of lamp have ids of items of copy")];
    assert_eq!(told(top, "all"), of_all);
    // A product and two customers, who don't list each other.
    project(top, "product", &["one", "two"], 200..203);
    project(top, "one", &["product"], 300..303);
    project(top, "two", &["product"], 300..303);
    let of_product = [at(6, "3 of the 3 items of two have ids of items of one")];
    assert_eq!(told(top, "product"), of_product);
    assert_eq!(told(top, "one"), []);
    assert_eq!(told(top, "two"), []);
}

/// <tyr-item id="421f2e44-761a-480c-96f4-be3f128e16f7" type="unittest">
/// A product with 24 projects using it, all of them copies of one, looks at each item of
/// theirs once, however many share an id, and at none of its own.
/// <tyr-link type="verifies" target="5add034e-8efa-410a-8149-4c09e477bf25"></tyr-link>
/// </tyr-item>
#[test]
fn many_projects_are_compared_in_one_pass() {
    let d = tempfile::tempdir().unwrap();
    let ids: Vec<String> = (0..24).map(|i| format!("u{i}")).collect();
    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
    for id in &names {
        project(d.path(), id, &["product"], 100..150);
    }
    project(d.path(), "product", &names, 1000..1500);
    let ws = Workspace::open(&d.path().join("product"), Access::ReadOnly).unwrap();
    let snapshot = ws.snapshot();
    let world = snapshot.world();
    LOOKED.with(|n| n.set(0));
    let told = shared(&world);
    assert_eq!(told.len(), 23);
    assert!(told.values().all(|n| *n == 50));
    assert_eq!(LOOKED.with(|n| n.get()), 24 * 50);
}
