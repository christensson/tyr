//! What `tyr model` says of taken item types and link types.

use super::*;

/// <tyr-item id="49bd662a-af5d-4959-bbab-b00bea0e14b7" type="unittest">
/// `tyr model` shows where a taken item type and each taken link rule come from, a rule
/// written here under the same name without it; the field added here and the key whose
/// type is given here are marked; and what was left out of a link type is a line of its
/// own, in text and JSON. A model that takes nothing has none of these.
/// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
/// </tyr-item>
#[test]
fn taken_types_are_shown() {
    let d = tempfile::tempdir().unwrap();
    let pump = "id: acme/pump
items:
  - name: prd_req
  - name: sw_req
    fields: [{name: key, type: string, unique: true}]
  - name: test
  - name: hw_test
links:
  - {name: verifies, from: [test, hw_test], to: sw_req}
  - {name: verifies, from: hw_test, to: prd_req}
";
    project(&d.path().join("pump"), pump);
    let a = d.path().join("controller");
    project(
        &a,
        "id: acme/controller
externals:
  - {id: acme/pump, path: ../pump, uses: {items: [test], links: [verifies]}}
items:
  - name: sw_req
    from: acme/pump
    fields:
      - {name: key, type: {type: pattern, regex: 'C-[0-9]+'}}
      - {name: bus, type: string}
  - name: inspection
links:
  - {name: verifies, from: inspection, to: sw_req}
",
    );
    let m = load(&a).unwrap();
    let text = m.describe();
    for want in [
        "  sw_req  taken from acme/pump\n",
        "  test  taken from acme/pump\n",
        "  inspection\n",
        "    key: pattern C-[0-9]+ (unique, type set here)\n",
        "    bus: string (added here)\n",
        "  verifies: test → sw_req (target upstream)  taken from acme/pump\n",
        "  verifies: inspection → sw_req (target upstream)\n",
        "  left out of verifies, taken from acme/pump: hw_test → sw_req (it is not taken)\n",
        "  left out of verifies, taken from acme/pump: hw_test → prd_req (it is not taken)\n",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    let j = m.to_json();
    assert_eq!(
        j["items"][0]["taken_from"],
        serde_json::json!(["acme/pump"])
    );
    assert_eq!(j["items"][0]["fields"][0]["type_here"], true);
    assert_eq!(j["items"][0]["fields"][1]["added_here"], true);
    assert!(j["items"][1].get("taken_from").is_none());
    assert_eq!(
        j["links"][0]["taken_from"],
        serde_json::json!(["acme/pump"])
    );
    assert!(j["links"][1].get("taken_from").is_none());
    assert_eq!(
        j["externals"][0]["left_out"],
        serde_json::json!(m.left_out("acme/pump"))
    );
    assert_eq!(m.left_out("acme/pump").len(), 2);

    let p = load(&d.path().join("pump")).unwrap();
    assert!(!p.describe().contains("taken from") && !p.describe().contains("left out"));
    assert!(!p.to_json().to_string().contains("taken_from"));
}
