//! Link types taken from another project.

use super::*;

/// The product of the tests: requirements, two kinds of test, a review, and their links.
const PUMP: &str = "id: acme/pump
externals:
  - {id: acme/controller, path: ../controller}
  - {id: acme/norms, path: ../norms}
items:
  - name: prd_req
  - name: hw_req
  - name: sw_req
    fields:
      - {name: verified_by, type: {type: enum, values: [test, review]}}
  - name: test
  - name: hw_test
links:
  - {name: satisfies, from: [sw_req, hw_req], to: prd_req, require_incoming: true, require_outgoing: true}
  - name: verifies
    from: [test, hw_test]
    to: [sw_req, prd_req]
    review: true
    require_incoming:
      except: [{items: 'verified_by == \"review\"', reason: Verified by a review.}]
    require_outgoing: warn
  - {name: verifies, from: hw_test, to: hw_req, review: true}
  - {name: complies, from: sw_req, to: ['acme/norms:clause', 'acme/controller:note'], require_incoming: true}
  - {name: relates, direction: down}
";

/// Write the product and `acme/controller`, which takes `uses` from it, with `rest`; load
/// the controller.
fn take(top: &Path, pump: &str, uses: &str, rest: &str) -> crate::Result<Model> {
    project(&top.join("pump"), pump);
    let a = top.join("controller");
    project(
        &a,
        &format!(
            "id: acme/controller
externals:
  - {{id: acme/pump, path: ../pump, uses: {{{uses}}}}}
  - {{id: acme/norms, path: ../norms}}
{rest}"
        ),
    );
    load(&a)
}

/// Each rule named `name`: `from → to`, what it requires, how many it excepts, `taken`.
fn rules(m: &Model, name: &str) -> Vec<String> {
    (m.links.iter())
        .filter(|l| l.name == name)
        .map(|l| {
            let mut s = format!("{} → {}", l.from.join("|"), l.to.join("|"));
            for (word, on) in [
                ("incoming", l.require_incoming.is_some()),
                ("outgoing", l.require_outgoing.is_some()),
                ("review", l.review),
                ("taken", l.taken),
            ] {
                if on {
                    s.push_str(&format!(" {word}"));
                }
            }
            if !l.incoming_except.is_empty() {
                s.push_str(&format!(" except {}", l.incoming_except[0].items));
            }
            s
        })
        .collect()
}

/// <tyr-item id="7bd965b4-f9ce-40f1-9735-a4a19100b39a" type="unittest">
/// In a taken rule the item types this model takes too are its own; the others are left out
/// as a source and the product's as a target. A rule into both becomes two, the required
/// outgoing link asked for once, and nothing is asked of the product's items, which
/// are all excepted. A target written with its project stays, this project's plain, and a
/// rule for any type stays one. What is left out is told.
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// </tyr-item>
#[test]
fn taken_rules_read_in_terms_of_this_project() {
    let d = tempfile::tempdir().unwrap();
    let m = take(
        d.path(),
        PUMP,
        "items: [sw_req, test], links: [satisfies, verifies, complies, relates]",
        "items:\n  - name: note\n",
    )
    .unwrap();
    assert_eq!(
        rules(&m, "satisfies"),
        ["sw_req → acme/pump:prd_req outgoing taken except true"]
    );
    assert_eq!(
        rules(&m, "verifies"),
        [
            "test → sw_req incoming outgoing review taken except verified_by == \"review\"",
            "test → acme/pump:prd_req review taken except true",
        ]
    );
    assert_eq!(
        rules(&m, "complies"),
        [
            "sw_req → note incoming taken",
            "sw_req → acme/norms:clause taken except true",
        ]
    );
    assert_eq!(rules(&m, "relates"), [" →  taken"]);
    assert_eq!(
        m.direction("relates", "note", "note"),
        crate::model::Direction::Down
    );
    let left = |n: &str| m.taken(Kind::Link, n).unwrap().left_out.clone();
    assert_eq!(left("satisfies"), ["hw_req → prd_req (it is not taken)"]);
    assert_eq!(
        left("verifies"),
        [
            "hw_test → sw_req, prd_req (it is not taken)",
            "hw_test → hw_req (it is not taken)",
        ]
    );
    // `check` and `coverage` measure what is asked of this project's items only.
    let asked: Vec<String> = m.obligations().iter().map(|o| o.sentence()).collect();
    assert!(
        !asked.iter().any(|s| s.starts_with("Every acme/")),
        "{asked:?}"
    );
    assert_eq!(asked.len(), 4, "{asked:?}");
}

/// <tyr-item id="520870e6-86a9-4a31-aa86-06d279024ba8" type="unittest">
/// What cannot be taken of a link type is refused with what to do: no rule starts at a type
/// taken, also where this model has a type of its own of that name; a link type that meets
/// a requirement is missing; a target's project is not listed; a rule here has another
/// direction or another `review`; an exception's query names a type not taken; a rule's
/// `from` names the project. A type that is gone gives one error.
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// </tyr-item>
#[test]
fn what_cannot_be_taken_of_a_link_type() {
    let d = tempfile::tempdir().unwrap();
    let e =
        |pump: &str, uses: &str, rest: &str| take(d.path(), pump, uses, rest).unwrap_err().message;
    let has = |e: String, want: &str| assert!(e.contains(want), "{want}\n{e}");
    has(
        e(PUMP, "items: [sw_req], links: [verifies]", ""),
        "link type 'verifies' taken from acme/pump: its rules start at test, hw_test, which this model does not take; take one too (`uses: {items: [test, hw_test]}` under externals 'acme/pump')",
    );
    has(
        e(
            PUMP,
            "items: [sw_req], links: [verifies]",
            "items:\n  - name: test\n",
        ),
        "'test' here is this model's own item type; take acme/pump's instead, or write the rule here",
    );
    has(
        e(PUMP, "items: [test], links: [verfies]", ""),
        "acme/pump has no link type 'verfies' (it has: complies, relates, satisfies, verifies)",
    );
    let any_of = PUMP.replace(
        "require_outgoing: true}",
        "require_outgoing: {any_of: [derives]}}\n  - {name: derives, from: sw_req, to: prd_req}",
    );
    has(
        e(&any_of, "items: [sw_req], links: [satisfies]", ""),
        "link type 'satisfies' taken from acme/pump: require_outgoing is also met by 'derives', which this model does not have; take it too (`uses: {links: [derives]}` under externals 'acme/pump')",
    );
    has(
        e(
            &PUMP.replace("acme/norms:clause", "acme/other:clause"),
            "items: [sw_req], links: [complies]",
            "",
        ),
        "link type 'complies' taken from acme/pump names acme/other:clause, of project 'acme/other', which this model does not list; add it under externals",
    );
    let own = |rule: &str| {
        format!(
            "items:\n  - name: rig\nlinks:\n  - {{name: verifies, from: rig, to: sw_req, {rule}}}\n"
        )
    };
    let uses = "items: [sw_req, test], links: [verifies]";
    has(
        e(PUMP, uses, &own("review: true, direction: down")),
        "links 'verifies': direction down, but acme/pump's is up; one name has one direction: write `direction: up`",
    );
    has(
        e(PUMP, uses, &own("review: false")),
        "links 'verifies': its rules disagree on `review` (acme/pump's says review: true); a link",
    );
    has(
        e(
            &PUMP.replace("verified_by == \"review\"", "type == \"hw_req\""),
            uses,
            "",
        ),
        "links 'verifies' (taken from acme/pump): require_incoming: except (a): items: unknown item type 'hw_req'",
    );
    has(
        e(
            PUMP,
            "items: [test]",
            "links:\n  - {name: verifies, from: acme/pump}\n",
        ),
        "links 'verifies': from: 'acme/pump' is a project, and a link rule's from names item types; take the link type with `uses: {links: [verifies]}` under externals 'acme/pump'",
    );
    let gone = e(
        &PUMP.replace("- name: test\n", "- name: tests\n"),
        "items: [sw_req, test], links: [verifies]",
        "links:\n  - {name: covers, from: sw_req, to: sw_req, require_outgoing: {any_of: [verifies]}}\n",
    );
    assert!(gone.contains("has no item type 'test'"), "{gone}");
    assert!(!gone.contains("problems"), "{gone}");
}

/// <tyr-item id="67823df3-885b-4f16-8b6c-55a201043464" type="unittest">
/// Rules written here under the name of a taken link type add to it, after it. A link type
/// taken through a project that takes it has that project's rules too; a type is known by
/// the project that defines it, whichever project it comes through, and a type that only
/// the project on the way takes is that project's.
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// </tyr-item>
#[test]
fn rules_add_up_and_come_through_another_project() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let rig = "items:
  - name: rig
links:
  - {name: verifies, from: rig, to: sw_req, review: true}
";
    let m = take(
        top,
        PUMP,
        "items: [prd_req, sw_req, test], links: [satisfies, verifies]",
        rig,
    )
    .unwrap();
    assert_eq!(
        rules(&m, "verifies"),
        [
            "test → sw_req|prd_req incoming outgoing review taken except verified_by == \"review\"",
            "rig → sw_req review",
        ]
    );
    let part = |uses: &str, pump: &str| {
        project(
            &top.join("part"),
            &format!(
                "id: acme/part
externals:
  - {{id: acme/controller, path: ../controller, uses: {{{uses}}}}}
  - {{id: acme/pump, path: ../pump, uses: {{{pump}}}}}
"
            ),
        );
        load(&top.join("part")).unwrap()
    };
    // The controller has product requirements of its own: the part satisfies those.
    let m = part("items: [sw_req, rig], links: [satisfies, verifies]", "");
    assert_eq!(
        rules(&m, "satisfies"),
        ["sw_req → acme/controller:prd_req outgoing taken except true"]
    );
    assert_eq!(rules(&m, "verifies"), ["rig → sw_req review taken"]);
    // Taken from the product itself, `sw_req` is still the one the controller's rules mean.
    let m = part("items: [rig], links: [verifies]", "items: [sw_req]");
    assert_eq!(rules(&m, "verifies"), ["rig → sw_req review taken"]);
}

/// <tyr-item id="701b6f07-9be2-4608-a146-5a3f09f585e6" type="unittest">
/// The changes of a taken link type are those of its rules as this model reads them, each
/// with its own earlier version: a flag set is one, a rule that does not hold here, and
/// one written here, is none.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn changes_of_a_taken_link_type() {
    let d = tempfile::tempdir().unwrap();
    let uses = "items: [sw_req, test], links: [satisfies, verifies]";
    let taken = |pump: &str, rest: &str| take(d.path(), pump, uses, rest).unwrap().taken;
    let was = taken(PUMP, "");
    let own = "items:\n  - name: rig\nlinks:\n  - {name: verifies, from: rig, to: sw_req, review: true}\n";
    assert_eq!(taken_changes(&was, &taken(PUMP, own)), Vec::<String>::new());
    let elsewhere = PUMP.replace(
        "from: hw_test, to: hw_req, review: true}",
        "from: hw_test, to: hw_req, review: true, require_incoming: true}",
    );
    assert_ne!(elsewhere, PUMP);
    assert_eq!(
        taken_changes(&was, &taken(&elsewhere, "")),
        Vec::<String>::new()
    );
    let theirs = PUMP
        .replace("require_outgoing: warn", "require_outgoing: true")
        .replace(
            "require_incoming: true, require_outgoing: true",
            "require_incoming: true",
        );
    assert_eq!(
        taken_changes(&was, &taken(&theirs, "")),
        [
            "links[satisfies] (from acme/pump).require_outgoing: true → false",
            "links[verifies] (from acme/pump)[#1].require_outgoing: warn → true",
        ]
    );
}

/// <tyr-item id="f4f43519-796b-4283-bbb4-77586465ca86" type="unittest">
/// A link type that meets a taken requirement, or that its exception asks for, is the
/// source's: with one of this model's own of that name the link type is refused, so that no
/// other link meets or excuses the requirement; taken too, also through another project, it
/// reads.
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// </tyr-item>
#[test]
fn a_requirement_is_met_by_the_link_types_it_means() {
    let d = tempfile::tempdir().unwrap();
    let pump = |require: &str| {
        format!(
            "id: acme/pump
items:
  - name: sw_req
  - name: test
links:
  - {{name: verifies, from: test, to: sw_req, require_incoming: {{{require}}}}}
  - {{name: analyses, from: test, to: sw_req}}
"
        )
    };
    let own = "items:\n  - name: note\nlinks:\n  - {name: analyses, from: note}\n";
    let uses = "items: [sw_req, test], links: [verifies]";
    let both = "items: [sw_req, test], links: [verifies, analyses]";
    for (require, how) in [
        ("any_of: [analyses]", "is also met by 'analyses'"),
        (
            "except: [{items: 'linked_from(\"analyses\")', reason: Analysed.}]",
            "except (a) asks for 'analyses'",
        ),
    ] {
        let pump = pump(require);
        let e = |rest: &str| take(d.path(), &pump, uses, rest).unwrap_err().message;
        let start = format!("link type 'verifies' taken from acme/pump: require_incoming {how}")
            .replace("incoming except", "incoming: except");
        let to_take = "(`uses: {links: [analyses]}` under externals 'acme/pump')";
        for (e, why) in [
            (
                e(own),
                "'analyses' here is this model's own link type; take acme/pump's",
            ),
            (e(""), "which this model does not have; take it too"),
        ] {
            assert!(
                e.contains(&start) && e.contains(why) && e.contains(to_take),
                "{start} {why}\n{e}"
            );
        }
        let m = take(d.path(), &pump, both, own).unwrap();
        assert_eq!(rules(&m, "analyses").len(), 2);

        // Through a project that takes both, they are that project's.
        project(
            &d.path().join("rig"),
            "id: acme/rig
externals:
  - {id: acme/pump, path: ../pump, uses: {items: [sw_req, test], links: [verifies, analyses]}}
",
        );
        let a = d.path().join("display");
        let through = |links: &str| {
            project(
                &a,
                &format!(
                    "id: acme/display
externals:
  - {{id: acme/rig, path: ../rig, uses: {{items: [sw_req, test], links: [{links}]}}}}
"
                ),
            );
            load(&a)
        };
        through("verifies, analyses").unwrap();
        let e = through("verifies").unwrap_err().message;
        assert!(e.contains("under externals 'acme/rig'"), "{e}");
    }
}

/// <tyr-item id="bdbf29b8-bde3-4678-8416-f40f67cb7924" type="unittest">
/// The error of a link type none of whose rules starts here names each item type under the
/// project to take it from, or the project the item type of that name here is taken from;
/// what is left out says why of each type.
/// <tyr-link type="verifies" target="3ded0bac-136f-4d69-b8f0-4ad8ec3aee38"></tyr-link>
/// </tyr-item>
#[test]
fn a_type_not_taken_is_named_with_its_project() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let rig = |uses: &str| {
        format!(
            "id: acme/rig
externals:
  - {{id: acme/pump, path: ../pump, uses: {{{uses}}}}}
items:
  - name: bench
"
        )
    };
    project(&top.join("pump"), PUMP);
    project(
        &top.join("rig"),
        &rig("items: [sw_req, test], links: [verifies]"),
    );
    let a = top.join("display");
    let display = |more: &str| {
        project(&a, &format!("id: acme/display\nexternals:\n{more}"));
        load(&a)
    };
    let e =
        display("  - {id: acme/rig, path: ../rig, uses: {items: [sw_req], links: [verifies]}}\n")
            .unwrap_err()
            .message;
    assert!(
        e.contains("take one too (`uses: {items: [test]}` under externals 'acme/rig', or `uses: {items: [hw_test]}` under externals 'acme/pump')"),
        "{e}"
    );

    project(&top.join("rig"), "id: acme/rig\nitems:\n  - name: test\n");
    let from_rig = "  - {id: acme/rig, path: ../rig, uses: {items: [test]}}\n";
    let pump =
        |uses: &str| format!("{from_rig}  - {{id: acme/pump, path: ../pump, uses: {{{uses}}}}}\n");
    let e = display(&pump("items: [sw_req], links: [verifies]"))
        .unwrap_err()
        .message;
    assert!(
        e.contains("'test' here is taken from acme/rig; take acme/pump's instead"),
        "{e}"
    );
    let mixed = PUMP.replace(
        "  - {name: relates,",
        "  - {name: checks, from: [sw_req, test, hw_test], to: hw_req}\n  - {name: relates,",
    );
    project(&top.join("pump"), &mixed);
    let m = display(&pump("items: [sw_req], links: [checks]")).unwrap();
    assert_eq!(
        m.left_out("acme/pump"),
        [
            "left out of checks: test, hw_test → hw_req (test here is taken from acme/rig; hw_test is not taken)"
        ]
    );
}
