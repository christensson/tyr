//! Item types taken from another project.

use super::*;
use crate::model::{FieldKind, TitleSource};

/// The product of the tests: its requirement types, a test type and what is local to it.
const PUMP: &str = "id: acme/pump
externals:
  - {id: acme/controller, path: ../controller}
  - {id: acme/display, path: ../display}
autolinks:
  - {name: bug, match: 'BUG-[0-9]+', url: 'https://bugs.example/$0'}
documents:
  fields: [{name: area, type: string}]
field_types:
  - {name: prd_key, type: pattern, regex: 'PRD-\\d+'}
  - {name: sw_key, type: pattern, regex: 'SW-\\d+'}
  - {name: status, type: enum, values: [draft, approved]}
  - {name: method, type: enum, values: [test, review]}
items:
  - name: prd_req
    files: [markdown]
    fields: [{name: key, type: prd_key, required: true, unique: true}]
  - name: sw_req
    files: [markdown]
    paths: [sw/**]
    title: {field: name}
    required_words: [shall]
    autolinks: [bug]
    fields:
      - {name: key, type: sw_key, required: true, unique: true, label: Key}
      - {name: name, type: string}
      - {name: note, type: markdown, autolinks: [bug]}
      - {name: status, type: status, required: true}
      - {name: verified_by, type: method}
  - name: test
    files: [py]
    test_function: true
  - name: scope
    selection: true
";

/// Write the product and `name` (`acme/NAME`), whose external is the product with `uses`
/// (`items: [test]`), followed by `rest`; load it.
fn taker(top: &Path, name: &str, uses: &str, rest: &str) -> crate::Result<Model> {
    let text = format!(
        "id: acme/{name}
externals:
  - {{id: acme/pump, path: ../pump, uses: {{{uses}}}}}
{rest}"
    );
    project(&top.join(name), &text);
    load(&top.join(name))
}

fn refused(r: crate::Result<Model>) -> String {
    r.unwrap_err().message
}

/// <tyr-item id="92faf033-69d5-41d7-8d48-47795410fa8b" type="unittest">
/// An item type taken with `uses:` has the source's fields with their field types, title,
/// wording rules, `selection` and `test_function`, and none of its files, paths and autolinks. Taken with
/// `from:`, the entry gives those as its own, adds a field, and gives the key's type: the
/// source's key pattern does not come along, so that its name is free here.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_type_is_taken_with_its_fields() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    project(&top.join("pump"), PUMP);
    let m = taker(top, "display", "items: [sw_req, test, scope]", "").unwrap();
    let t = m.item_type("sw_req").unwrap();
    assert!(t.files.is_empty() && t.paths.is_empty() && t.autolinks.is_none());
    assert!(t.field("note").unwrap().autolinks.is_none());
    assert!(matches!(&t.title, Some(TitleSource::Field(f)) if f == "name"));
    assert_eq!(t.required_words, ["shall"]);
    assert!(
        matches!(&t.field("status").unwrap().kind, FieldKind::Enum(v) if v == &["draft", "approved"])
    );
    assert!(m.item_type("scope").unwrap().selection);
    let test = m.item_type("test").unwrap();
    assert!(test.files.is_empty() && test.test_function && !t.test_function);
    assert!(m.item_type("prd_req").is_none(), "named nowhere, not taken");
    let types: Vec<&str> = (m.taken.iter())
        .filter(|t| t.kind == Kind::FieldType)
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(types, ["method", "status", "sw_key"]);

    let m = taker(
        top,
        "controller",
        "items: [test]",
        "field_types:
  - {name: sw_key, type: pattern, regex: 'CTL-SW-\\d+'}
items:
  - name: sw_req
    from: acme/pump
    paths: [requirements/**]
    fields:
      - {name: key, type: sw_key}
      - {name: bus, type: {type: enum, values: [can, lin]}, required: true}
",
    )
    .unwrap();
    let t = m.item_type("sw_req").unwrap();
    assert_eq!(t.paths, ["requirements/**"]);
    let names: Vec<&str> = t.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["key", "name", "note", "status", "verified_by", "bus"]
    );
    let key = t.key_field().unwrap();
    assert!(key.required && key.unique && key.label.as_deref() == Some("Key"));
    assert!(matches!(&key.kind, FieldKind::Pattern(r) if r.as_str().contains("CTL-SW-")));
    let took = m.taken(Kind::Item, "sw_req").unwrap();
    assert_eq!(took.fields_added, ["bus"]);
    assert_eq!(took.key_type_here.as_deref(), Some("key"));
    assert!(m.taken(Kind::FieldType, "sw_key").is_none());
}

/// <tyr-item id="cf2f01e6-d125-4125-95bd-e860c4f83a2c" type="unittest">
/// The key whose type an entry may give is the field `key`, else the first unique field
/// that is neither derived nor of fixed values. No field added takes its place, and its new
/// type is given once and is one a key can have.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// </tyr-item>
#[test]
fn the_key_is_the_first_unique_field_typed() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    project(
        &top.join("pump"),
        "id: acme/pump
field_types:
  - {name: slot, type: enum, values: [a, b]}
items:
  - name: part
    fields:
      - {name: full, derive: 'P-{no}', unique: true}
      - {name: slot, type: slot, unique: true}
      - {name: no, type: string, unique: true}
      - {name: serial, type: string, unique: true}
",
    );
    let part = |field: &str| {
        taker(
            top,
            "controller",
            "",
            &format!(
                "items:
  - name: part
    from: acme/pump
    fields: [{{name: {field}, type: {{type: pattern, regex: 'N-[0-9]+'}}}}]
"
            ),
        )
    };
    let m = part("no").unwrap();
    let key = m.item_type("part").unwrap().key_field().unwrap();
    assert!(key.name == "no" && matches!(key.kind, FieldKind::Pattern(_)));
    for field in ["full", "slot", "serial"] {
        let e = refused(part(field));
        assert!(
            e.contains("only the key can be given another type ('no')"),
            "{field}: {e}"
        );
    }
    // Nor can a field added take its place, or the type given be one no key has.
    let entry = |fields: &str| {
        refused(taker(
            top,
            "controller",
            "",
            &format!(
                "field_types:\n  - {{name: side, type: enum, values: [l, r]}}\nitems:\n  - {{name: part, from: acme/pump, fields: [{fields}]}}\n"
            ),
        ))
    };
    for (fields, want) in [
        (
            "{name: key, type: string, unique: true}",
            "field 'key': it would be the item's key in place of acme/pump's 'no'; give it another name",
        ),
        (
            "{name: no, type: side}",
            "field 'no': an enum or a bool cannot be a key",
        ),
        (
            "{name: no, type: bool}",
            "field 'no': an enum or a bool cannot be a key",
        ),
        (
            "{name: no, type: string}, {name: no, type: int}",
            "field 'no' is defined twice",
        ),
    ] {
        let e = entry(fields);
        assert!(e.contains(want), "{want}\n{e}");
    }
}

/// <tyr-item id="2e9425d7-b62e-4dee-bf72-fe26ed747b1e" type="unittest">
/// What an entry may not say of a taken item type is refused, all in one message: a type
/// the source lacks, one defined here too, one in both `uses:` and `from:`, a setting of the
/// source's, a field the source has, more than the key's type. An error in what is taken
/// names the project it comes from, and one source that fails gives no errors about the
/// types it would have brought.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// </tyr-item>
#[test]
fn what_an_entry_may_not_say_of_an_item_type() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    project(&top.join("pump"), PUMP);
    let e = refused(taker(
        top,
        "controller",
        "items: [test, sw_rq, prd_req]",
        "items:
  - {name: test}
  - {name: prd_req, from: acme/pump}
  - name: sw_req
    from: acme/pump
    required_words: [must]
    fields:
      - {name: key, type: string, unique: true}
      - {name: status, type: string}
",
    ));
    for want in [
        "acme/pump has no item type 'sw_rq' (it has: prd_req, scope, sw_req, test)",
        "items 'test' is defined here and taken from acme/pump; remove one of them",
        "items 'prd_req': taken with `from: acme/pump` and under externals 'acme/pump': uses; keep one of them",
        "items 'sw_req': taken from acme/pump: give only name, from, fields, files, paths, template and autolinks",
        "items 'sw_req' field 'key': give only name and type; the rest of the key (required, unique, show, label, …) is acme/pump's",
        "items 'sw_req' field 'status': acme/pump's type has it; remove it here: fields added need new names, and of the type's own fields only the key can be given another type ('key')",
    ] {
        assert!(e.contains(want), "{want}\n{e}");
    }

    // An error in the source's text says whose it is.
    let p = PUMP.replace(
        "{name: name, type: string}",
        "{name: name, derive: '{doc.area}'}",
    );
    project(&top.join("pump"), &p);
    let e = refused(taker(top, "controller", "items: [sw_req]", ""));
    assert!(
        e.contains("items 'sw_req' (taken from acme/pump) field 'name': {doc.area} reads doc.area, which documents do not have")
            && e.ends_with("; add it here under `documents: fields:`"),
        "{e}"
    );

    // One error for a type that is gone, none about its uses here.
    project(
        &top.join("pump"),
        &PUMP.replace("name: sw_req", "name: swr"),
    );
    let e = refused(taker(
        top,
        "controller",
        "items: [sw_req]",
        "items:
  - {name: note}
links:
  - {name: about, from: note, to: sw_req}
layouts:
  - {name: l, items: {sw_req: {left: [key]}}}
",
    ));
    assert!(
        e.contains("acme/pump has no item type 'sw_req' (it has: "),
        "{e}"
    );
    assert!(!e.contains("problems"), "{e}");
}

/// <tyr-item id="a6b029f8-0806-41a7-a217-0ddd8ab9c464" type="unittest">
/// The product and two projects that list each other, each taking its item types, read in
/// each of the three. A type taken through a project that takes it itself has that
/// project's added field and key, not its paths; one whose way leads back to itself is
/// refused.
/// <tyr-link type="verifies" target="6b46c0ce-eacf-441a-bfe6-7d6df74043f7"></tyr-link>
/// <tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_type_through_another_project() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    project(&top.join("pump"), PUMP);
    let controller = "field_types:
  - {name: ctl_key, type: pattern, regex: 'CTL-\\d+'}
  - {name: bus, type: enum, values: [can, lin]}
items:
  - name: sw_req
    from: acme/pump
    paths: [requirements/**]
    fields:
      - {name: key, type: ctl_key}
      - {name: bus, type: bus}
";
    taker(top, "controller", "items: [test]", controller).unwrap();
    taker(top, "display", "items: [sw_req]", "").unwrap();
    load(&top.join("pump")).unwrap();

    let part = top.join("part");
    project(
        &part,
        "id: acme/part
externals:
  - {id: acme/controller, path: ../controller, uses: {items: [sw_req]}}
",
    );
    let m = load(&part).unwrap();
    let t = m.item_type("sw_req").unwrap();
    assert!(t.paths.is_empty());
    assert!(matches!(&t.field("bus").unwrap().kind, FieldKind::Enum(_)));
    assert!(
        matches!(&t.field("key").unwrap().kind, FieldKind::Pattern(r) if r.as_str().contains("CTL"))
    );
    let took = m.taken(Kind::Item, "sw_req").unwrap();
    assert_eq!(
        (took.from.as_str(), took.home.as_str()),
        ("acme/controller", "acme/pump")
    );
    assert!(took.fields_added.is_empty() && took.key_type_here.is_none());
    let types: Vec<&str> = (m.taken.iter())
        .filter(|t| t.kind == Kind::FieldType)
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(types, ["bus", "ctl_key", "method", "status"]);

    project(
        &top.join("pump"),
        "id: acme/pump
externals:
  - {id: acme/controller, path: ../controller, uses: {items: [sw_req]}}
",
    );
    let e = refused(load(&top.join("controller")));
    assert!(
        e.contains("item type 'sw_req' leads back to itself: acme/controller takes it from acme/pump, which takes it from acme/controller"),
        "{e}"
    );
}

/// <tyr-item id="d0522361-df64-4032-9812-288898acfc5e" type="unittest">
/// The changes of a taken item type are the source's fields, wording and field types; its
/// files and paths, the key pattern replaced here, and what this model adds are none.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn changes_of_a_taken_item_type() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let take = |pump: &str, fields: &str| {
        project(&top.join("pump"), pump);
        let rest = format!(
            "items:
  - name: sw_req
    from: acme/pump
    fields: [{{name: key, type: {{type: pattern, regex: 'CTL-[0-9]+'}}}}{fields}]
"
        );
        taker(top, "controller", "", &rest).unwrap().taken
    };
    let was = take(PUMP, "");
    let own = take(PUMP, ", {name: bus, type: string}");
    assert_eq!(taken_changes(&was, &own), Vec::<String>::new());
    let local = PUMP
        .replace("sw/**", "software/**")
        .replace("'SW-", "'PSW-")
        .replace("    files: [markdown]\n", "");
    assert_ne!(local, PUMP);
    assert_eq!(taken_changes(&was, &take(&local, "")), Vec::<String>::new());
    let theirs = PUMP.replace("[shall]", "[shall, must]").replace(
        "{name: verified_by, type: method}",
        "{name: verified_by, type: method, required: true}",
    );
    assert_eq!(
        taken_changes(&was, &take(&theirs, "")),
        [
            "items[sw_req] (from acme/pump).fields[verified_by].required: false → true",
            "items[sw_req] (from acme/pump).required_words: [\"shall\"] → [\"shall\",\"must\"]",
        ]
    );
}
