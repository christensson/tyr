//! `tyr link` and `tyr unlink`, links by key and link text.

use super::*;

/// <tyr-item id="8f98a9b5-1af0-48c7-9d7a-c8c916260093" type="integrationtest">
/// `create`, `link` and `unlink` round trip, with refused invalid requests.
/// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"></tyr-link>
/// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// </tyr-item>
#[test]
fn create_link_unlink_round_trip() {
    let d = example();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "Brake release",
            "-f",
            "key=SW-BRK-3",
            "-f",
            "asil=C",
            "-l",
            "SYS-BRK-1",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let id = r.json()["id"].as_str().unwrap().to_string();
    assert!(
        read(p, "requirements/software/brake-sw.md").contains(&format!(
            "<tyr-item id=\"{id}\" type=\"sw_req\" asil=\"C\">"
        ))
    );

    // Not verified yet.
    let c = tyr(p, &["check"]);
    assert_eq!(c.code, 1);
    assert!(c.stdout.contains("missing-incoming-link"), "{}", c.stdout);

    // A test verifying it; the link type is inferred (verifies beats the catch-all relates).
    let r = tyr(
        p,
        &[
            "create",
            "test",
            "tests/test_release.py",
            "--title",
            "Release test",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let test_id = r.stdout.split_whitespace().next().unwrap().to_string();
    let r = tyr(p, &["link", &test_id, "SW-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("linked:"));
    // `verifies` is reviewed in the example: the link records SW-BRK-3 as it is.
    let release = read(p, "tests/test_release.py");
    assert!(
        release.contains(&format!(
            "# <tyr-link type=\"verifies\" target=\"{id}\" reviewed=\"v2:sha256:"
        )),
        "{release}"
    );
    assert!(
        tyr(p, &["review", "--list", &test_id])
            .stdout
            .contains("nothing to review")
    );
    assert!(
        tyr(p, &["link", &test_id, "SW-BRK-3"])
            .stdout
            .starts_with("already linked:")
    );
    let c = tyr(p, &["check"]);
    assert_eq!(c.code, 0, "{}", c.stdout);

    // Unlink restores the file exactly.
    let before = read(p, "requirements/software/brake-sw.md");
    assert_eq!(
        tyr(p, &["link", "SW-BRK-2", "refines", "SYS-BRK-1"]).code,
        0
    );
    assert_ne!(read(p, "requirements/software/brake-sw.md"), before);
    assert_eq!(tyr(p, &["unlink", "SW-BRK-2", "SYS-BRK-1"]).code, 0);
    assert_eq!(read(p, "requirements/software/brake-sw.md"), before);

    // Refusals.
    let r = tyr(p, &["link", "SW-BRK-1", "verifies", "SYS-BRK-1"]);
    assert!(r.stderr.contains("not allowed"), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/system/x.md",
            "-f",
            "key=SW-X-1",
            "-f",
            "asil=A",
        ],
    );
    assert!(
        r.stderr.contains("may not be in requirements/system/x.md"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/x.md",
            "-f",
            "key=SW-BRK-1",
            "-f",
            "asil=A",
        ],
    );
    assert!(r.stderr.contains("must be unique"), "{}", r.stderr);
    let r = tyr(p, &["create", "note", "../outside.md"]);
    assert!(
        r.stderr.contains("outside the project root"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="1d0c1f0e-4f65-4c43-9a59-0b1f6a3f4c21" type="integrationtest">
/// A link whose target is written by key, local or of the external project, is a
/// `link-by-key` error naming the id, with no missing-link error for the rule it would meet,
/// and `check --fix` writes the id (and the project); so for an external item's id written
/// without its project; an empty target says so.
/// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
/// </tyr-item>
#[test]
fn links_written_by_key() {
    let d = example();
    let p = d.path();
    let sw = p.join("requirements/software/brake-sw.md");
    let sys = p.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let local = "<tyr-link type=\"relates\" target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"/>";
    assert!(text.contains(local));
    let refines = "target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"";
    assert!(text.contains(refines));
    std::fs::write(
        &sw,
        text.replace(local, "<tyr-link type=\"relates\" target=\"SW-BRK-1\"/>")
            .replace(refines, "target=\"SYS-BRK-1\""),
    )
    .unwrap();
    let text = std::fs::read_to_string(&sys).unwrap();
    let external =
        "target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\"";
    assert!(text.contains(external));
    std::fs::write(&sys, text.replace(external, "target=\"CUS-BRK-2\"")).unwrap();

    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains(concat!(
            "error[link-by-key]: 224333b9: link 'relates' names SW-BRK-1 by key or short id, but a link ",
            "holds its target's id: 8b8e724f-75cb-4fca-b665-e6c6a4643fa8; `tyr check --fix` writes it"
        )) && r.stdout.contains(concat!(
            "error[link-by-key]: SYS-BRK-1: link 'satisfies' names CUS-BRK-2 by key or short id, but a link ",
            "holds its target's id: e2e3234d-4cbb-4936-83b5-cc2eb1bcea83 in project ",
            "'tyr/brake-customer-reqs'; `tyr check --fix` writes it"
        )) && r.stdout.contains("3 errors, 0 warnings"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains(
            "requirements/software/brake-sw.md: wrote the target's id in 2 links written by key"
        ),
        "{}",
        r.stdout
    );
    assert!(std::fs::read_to_string(&sw).unwrap().contains(local));
    assert!(std::fs::read_to_string(&sys).unwrap().contains(external));

    // An id of the external project without its project attribute.
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(
        &sys,
        text.replace(external, "target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\""),
    )
    .unwrap();
    assert!(tyr(p, &["check"]).stdout.contains(concat!(
        "error[link-by-key]: SYS-BRK-1: link 'satisfies' points to e2e3234d, an item of ",
        "project 'tyr/brake-customer-reqs', but does not name the project; ",
        "`tyr check --fix` writes project=\"tyr/brake-customer-reqs\""
    )));
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert!(std::fs::read_to_string(&sys).unwrap().contains(external));

    let text = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(
        &sw,
        text.replace(local, "<tyr-link type=\"relates\" target=\"\"/>"),
    )
    .unwrap();
    assert!(
        tyr(p, &["check"])
            .stdout
            .contains("error[dangling-link]: 224333b9: link 'relates' has an empty target")
    );
}

/// <tyr-item id="5b7e2d64-0c3a-4f0e-8d7b-6a1e9c2f4b83" type="integrationtest">
/// With `link_text: true`, links without their target's key as text are `stale-link-text`
/// warnings, `check --fix` writes the keys (in Markdown and in comments) without making any
/// link suspect, `link` writes the text, and so does `set` with a new key; a key changed by
/// hand makes the text stale again.
/// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
/// </tyr-item>
#[test]
fn link_text() {
    let d = example();
    let p = d.path();
    // Without link_text, text a person wrote is kept and not checked.
    let sw = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let relates = "<tyr-link type=\"relates\" target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"";
    std::fs::write(
        &sw,
        text.replace(
            &format!("{relates}/>"),
            &format!("{relates}>latency</tyr-link>"),
        ),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);

    let model = p.join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("{m}link_text: true\n")).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "warning[stale-link-text]: 224333b9: 'relates' link to SW-BRK-1 has the text ",
            "'latency', but its target's key is SW-BRK-1 (link_text: true; `tyr check --fix` ",
            "writes it)"
        )) && r.stdout.contains(concat!(
            "warning[stale-link-text]: SW-BRK-2: 'refines' link to SYS-BRK-2 has no text; it is ",
            "to carry its target's key, SYS-BRK-2"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains(
            "requirements/software/brake-sw.md: wrote the target's key as the text of 3 links"
        ) && r.stdout.contains("0 errors, 0 warnings"),
        "{}",
        r.stdout
    );
    let text = std::fs::read_to_string(&sw).unwrap();
    assert!(
        text.contains(&format!("{relates}>SW-BRK-1</tyr-link>")),
        "{text}"
    );
    let cpp = read(p, "tests/test_latency.cpp");
    assert!(
        cpp.contains("reviewed=\"v2:sha256:90dfb4dbfa5e8ad1\">SW-BRK-1</tyr-link>"),
        "{cpp}"
    );
    assert!(
        tyr(p, &["review", "--list"])
            .stdout
            .contains("nothing to review")
    );

    assert_eq!(tyr(p, &["link", "SW-BRK-2", "relates", "SW-BRK-1"]).code, 0);
    let text = std::fs::read_to_string(&sw).unwrap();
    assert_eq!(
        text.matches(&format!("{relates}>SW-BRK-1</tyr-link>"))
            .count(),
        2
    );

    // A key changed by hand waits for the fix; `set` writes the texts with it.
    let text = read(p, "requirements/software/brake-sw.md");
    let by_hand = text.replacen(">SW-BRK-1</tyr-field>", ">SW-BRK-9</tyr-field>", 1);
    std::fs::write(&sw, by_hand).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "'relates' link to SW-BRK-9 has the text 'SW-BRK-1', but its target's key is SW-BRK-9"
        ),
        "{}",
        r.stdout
    );
    tyr(p, &["check", "--fix"]);
    assert_eq!(tyr(p, &["set", "SW-BRK-9", "-f", "key=SW-BRK-10"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("[stale-"), "{}", r.stdout);
    let text = std::fs::read_to_string(&sw).unwrap();
    assert_eq!(text.matches(">SW-BRK-10</tyr-link>").count(), 2, "{text}");
}

/// <tyr-item id="81620f4f-2097-44c4-8caf-0ba452ade6e4" type="integrationtest">
/// `link --unreviewed` writes a link of a reviewed type without a fingerprint, says so with
/// the `tyr review` that confirms it, and `check` reports it unreviewed until `review`; the default writes the
/// fingerprint; it has no effect on a type without review nor on an existing link.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn link_unreviewed() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let r = tyr(
        p,
        &["link", "--unreviewed", "SW-BRK-2", "refines", "SYS-BRK-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("Brake on pedal press (unreviewed)")
            && r.stdout.contains("warning[unreviewed-link]: 'refines' link to SYS-BRK-1 has not been reviewed: read both items, then confirm it (`tyr review SW-BRK-2 --to SYS-BRK-1`)"),
        "{}",
        r.stdout
    );
    let sys1 = "7712bd70-d5e9-4d9f-92a2-e1c40e5490e6";
    let tag = format!("<tyr-link type=\"refines\" target=\"{sys1}\"/>");
    assert!(read(p, f).contains(&tag), "{}", read(p, f));
    let j = tyr(
        p,
        &[
            "link",
            "--unreviewed",
            "SW-BRK-2",
            "refines",
            "SYS-BRK-1",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["changed"], false, "{j}");
    assert!(
        j.get("unreviewed").is_none(),
        "an existing link stays as it is: {j}"
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("warning[unreviewed-link]: SW-BRK-2: 'refines' link to SYS-BRK-1"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["review", "SW-BRK-2", "--to", "SYS-BRK-1"]).code, 0);
    assert!(!tyr(p, &["check"]).stdout.contains("unreviewed-link"));

    // The default records the target; a type without review is the same either way.
    let r = tyr(
        p,
        &[
            "link",
            "SW-BRK-1",
            "refines",
            "SYS-BRK-2",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(r["reviewed"], true, "{r}");
    let r = tyr(
        p,
        &[
            "link",
            "--unreviewed",
            "SW-BRK-2",
            "relates",
            "SW-BRK-1",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(r["changed"], true, "{r}");
    assert!(
        r.get("unreviewed").is_none() && r.get("reviewed").is_none(),
        "{r}"
    );
}

/// <tyr-item id="6b55275b-0102-463d-9629-7ad1c37ecb10" type="integrationtest">
/// A link by key to an item that has no id yet is a `link-by-key` error saying so, not one with
/// an empty id, and `check --fix` writes both ids; for an item of an external project it says
/// where the id is to be given.
/// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_by_key_to_an_item_without_an_id() {
    let d = tempfile::tempdir().unwrap();
    let p = &d.path().join("a");
    let q = &d.path().join("b");
    let model = |id: &str, more: &str| {
        format!(
            "id: x/{id}\n{more}items:\n  - name: req\n    fields: [{{name: key, type: string, unique: true}}]\n\
             links:\n  - {{name: refines, from: req, to: [req, 'x/b:req']}}\n"
        )
    };
    for dir in [p, q] {
        std::fs::create_dir(dir).unwrap();
    }
    let externals = "externals:\n  - {id: x/b, path: ../b}\n";
    std::fs::write(p.join("tyr-model.yaml"), model("a", externals)).unwrap();
    let plain = model("b", "").replace("[req, 'x/b:req']", "req");
    std::fs::write(q.join("tyr-model.yaml"), plain).unwrap();
    std::fs::write(
        q.join("b.md"),
        "<tyr-item type=\"req\" key=\"B-1\">\n\n### B\n\n</tyr-item>\n",
    )
    .unwrap();
    let link = |to: &str| format!("<tyr-link type=\"refines\" target=\"{to}\"/>\n");
    let text = format!(
        "<tyr-item type=\"req\" key=\"A-1\">\n\n### One\n\n</tyr-item>\n\n\
         <tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\" key=\"A-2\">\n\
         {}{}\n### Two\n\n</tyr-item>\n",
        link("A-1"),
        link("B-1")
    );
    std::fs::write(p.join("a.md"), text).unwrap();
    let r = tyr(p, &["check"]);
    let says = "by key or short id, but a link holds its target's id, and it has none yet";
    for want in [
        format!("names A-1 {says}; `tyr check --fix` writes both"),
        format!(
            "names B-1 {says} in project 'x/b'; `tyr check --fix` there gives it one, then \
             `tyr check --fix` here writes it"
        ),
    ] {
        assert!(r.stdout.contains(&want), "{want}\n{}", r.stdout);
    }
    // As it says: there, then here.
    tyr(q, &["check", "--fix"]);
    tyr(p, &["check", "--fix"]);
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("link-by-key"), "{}", r.stdout);
    assert!(!read(p, "a.md").contains("target=\"A-1\""));
}
