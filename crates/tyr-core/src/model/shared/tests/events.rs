//! Taken event types on this project's items.

use super::*;

const PUMP: &str = "id: acme/pump
items:
  - name: prd_req
  - name: sw_req
  - name: test
  - name: rig_test
links:
  - {name: verifies, from: [test, rig_test], to: [sw_req, prd_req]}
event_sources:
  - {name: ci, default_event: testrun}
events:
  - name: testrun
    sources: [ci]
    targets: [test]
    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]
    outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}
";

fn take(top: &Path, pump: &str, uses: &str, rest: &str) -> crate::Result<Model> {
    project(&top.join("pump"), pump);
    let a = top.join("controller");
    project(
        &a,
        &format!(
            "id: acme/controller
externals:
  - {{id: acme/pump, path: ../pump, uses: {{event_sources: [ci], events: [testrun]{uses}}}}}
{rest}"
        ),
    );
    load(&a)
}

/// The targets and `through` of `testrun`.
fn judged(m: &Model) -> (String, String) {
    let e = m.event_type("testrun").unwrap();
    let through = &e.outcome.as_ref().unwrap().through;
    (e.targets.join(" "), through.join(" "))
}

/// <tyr-item id="f1a1b493-d690-4183-a092-58db43dd8545" type="unittest">
/// A taken event type targets the source's items, judged through its links, until the model
/// takes the target type: then this project's, through this project's links. With one of
/// two target types taken, both are judged, each through its own project's links. The
/// change shows as one of the taken event type.
/// <tyr-link type="verifies" target="f5d0cf16-2250-4819-aedc-9acc4185d4ba"></tyr-link>
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn a_taken_event_type_judges_own_items_of_a_taken_type() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let note = "items:\n  - name: note\n";
    let theirs = take(top, PUMP, "", note).unwrap();
    assert_eq!(
        judged(&theirs),
        ("acme/pump:test".into(), "acme/pump:verifies".into())
    );
    let own = take(top, PUMP, ", items: [sw_req, test], links: [verifies]", "").unwrap();
    assert_eq!(judged(&own), ("test".into(), "verifies".into()));
    let lines = taken_changes(&theirs.taken, &own.taken);
    let want = "events[testrun] (from acme/pump).targets: [\"acme/pump:test\"] → [\"test\"]";
    assert!(lines.iter().any(|l| l == want), "{lines:?}");
    // The link type alone does not make the product's tests this project's.
    let links = take(top, PUMP, ", items: [rig_test], links: [verifies]", "").unwrap();
    assert_eq!(judged(&links), judged(&theirs));

    let both = PUMP.replace("targets: [test]", "targets: [test, rig_test]");
    let m = take(top, &both, ", items: [sw_req, test], links: [verifies]", "").unwrap();
    assert_eq!(
        judged(&m),
        (
            "test acme/pump:rig_test".into(),
            "verifies acme/pump:verifies".into()
        )
    );
}

/// <tyr-item id="025c2058-8b42-49ab-8360-df663bd90c8b" type="unittest">
/// An event type that judges this project's tests through a link type the model does not
/// take, or that is its own, is refused with what to take; so is one whose rule reads an
/// item type the model does not have.
/// <tyr-link type="verifies" target="f5d0cf16-2250-4819-aedc-9acc4185d4ba"></tyr-link>
/// </tyr-item>
#[test]
fn a_taken_event_type_needs_its_links() {
    let d = tempfile::tempdir().unwrap();
    let e =
        |pump: &str, uses: &str, rest: &str| take(d.path(), pump, uses, rest).unwrap_err().message;
    let has = |e: String, want: &str| assert!(e.contains(want), "{want}\n{e}");
    has(
        e(PUMP, ", items: [test]", ""),
        "event type 'testrun' taken from acme/pump judges this project's items through 'verifies', which this model does not have; take it too (`uses: {links: [verifies]}` under externals 'acme/pump')",
    );
    has(
        e(
            PUMP,
            ", items: [sw_req, test]",
            "links:\n  - {name: verifies, from: test, to: sw_req}\n",
        ),
        "'verifies' here is this model's own link type; take acme/pump's (`uses: {links: [verifies]}` under externals 'acme/pump'): rules written here under its name add to it",
    );
    let rule = PUMP.replace("to: [sw_req, prd_req]", "to: sw_req")
        + "    out_of_scope: [{items: 'type == \"prd_req\"', reason: Not now.}]\n";
    has(
        e(&rule, ", items: [sw_req, test], links: [verifies]", ""),
        "events 'testrun' (taken from acme/pump): out_of_scope (a): items: unknown item type 'prd_req'",
    );
}
