//! `tyr unlink`: every link asked for goes, or none does.

use super::*;

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-0000000000aa")
}

fn item(n: usize, ty: &str, key: &str, links: &str) -> String {
    let key = match key {
        "" => String::new(),
        k => format!(" key=\"{k}\""),
    };
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\"{key}>\n\nText {n}.\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

fn link(ty: &str, target: &str) -> String {
    format!("<tyr-link type=\"{ty}\" target=\"{target}\"/>\n")
}

fn in_project(target: &str, project: &str) -> String {
    link("verifies", target).replace("/>", &format!(" project=\"{project}\"/>"))
}

/// `app` with the requirements R-1 (1), R-2 (2, obsolete), one without a key (3) and R 4 (4),
/// and `lib` with L-1 (257) and L-2 (258, obsolete); a third project, `away`, is not there.
/// `tests` are the items of `app/t.md`.
fn project(tests: &[String]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let field = "fields: [{name: key, type: string, unique: true}]";
    let files = "files:\n  - {name: markdown, tags: hidden}\n";
    write_file(
        d.path(),
        "app/tyr-model.yaml",
        &format!(
            "id: demo/app\nexternals:\n  - {{id: demo/lib, path: ../lib}}\n  - {{id: demo/away, path: ../away}}\n{files}items:\n  - {{name: req, {field}}}\n  - {{name: test, {field}}}\nlinks:\n  - {{name: verifies, from: test, to: [req, 'demo/lib:req']}}\n  - {{name: relates}}\n"
        ),
    );
    write_file(
        d.path(),
        "lib/tyr-model.yaml",
        &format!("id: demo/lib\n{files}items:\n  - {{name: req, {field}}}\n"),
    );
    let obsolete = |s: String| s.replace(" type=", " obsolete=\"true\" type=");
    let reqs = [
        item(1, "req", "R-1", ""),
        obsolete(item(2, "req", "R-2", "")),
        item(3, "req", "", ""),
        item(4, "req", "R 4", ""),
    ];
    write_file(d.path(), "app/r.md", &reqs.concat());
    let lib = [
        item(257, "req", "L-1", ""),
        obsolete(item(258, "req", "L-2", "")),
    ];
    write_file(d.path(), "lib/l.md", &lib.concat());
    write_file(d.path(), "app/t.md", &tests.concat());
    d
}

/// <tyr-item id="1a3ee26a-1bfe-43d9-a7a1-d3b3e10406c2" type="integrationtest">
/// `tyr unlink T-1 T-2 R-1`, meant as both tests' link to R-1, is refused with the pair that
/// has no link and the command that removes the links meant, which then does; the file stays
/// byte for byte as it was. So is one good TO beside a bad one, in either order, a link type
/// after several items, and a link that goes the other way; nothing is offered where no TO has
/// such a link. A call without a TO, or with a link type alone, is refused as before.
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn unlink_removes_every_link_named_or_none() {
    let r1 = link("verifies", &id(1));
    let d = project(&[
        item(16, "test", "T-1", &(r1.clone() + &link("relates", &id(1)))),
        item(17, "test", "T-2", &r1),
        item(18, "test", "", &r1),
        item(19, "test", "T 4", &link("verifies", &id(4))),
        item(20, "test", "T-5", &(r1.clone() + &link("verifies", &id(4)))),
    ]);
    let p = &d.path().join("app");
    let was = read(p, "t.md");
    for (args, says) in [
        (
            &["T-1", "T-2", "R-1"][..],
            "nothing was changed: T-1 has no link to T-2; but T-2 links to R-1. If that was meant: \
             `tyr unlink --query 'key in [\"T-1\", \"T-2\"]' R-1`",
        ),
        (
            &["T-1", "verifies", "T-2", "00000012", "R-1"],
            "nothing was changed: T-1 has no 'verifies' link to T-2; T-1 has no 'verifies' link \
             to 00000012; but T-2, 00000012 link to R-1. If that was meant: `tyr unlink \
             --query 'key in [\"T-1\", \"T-2\", \"00000012\"]' verifies R-1`",
        ),
        (
            &["T-1", "T-2", "verifies", "R-1"],
            "nothing was changed: 'verifies' is a link type, and stands after the one item whose \
             links are removed: `tyr unlink --query 'key in [\"T-1\", \"T-2\"]' verifies R-1`",
        ),
        (
            &["T-1", "R-1", "R-2"],
            "nothing was changed: T-1 has no link to R-2",
        ),
        (
            &["T-1", "R-2", "R-1"],
            "nothing was changed: T-1 has no link to R-2",
        ),
        (
            &["T-1", "T 4", "R 4"],
            "nothing was changed: T-1 has no link to T 4; T-1 has no link to R 4; but T 4 links \
             to R 4. If that was meant: `tyr unlink \"T 4\" \"R 4\"`",
        ),
        (
            &["R-1", "T-1", "T-2"],
            "nothing was changed: R-1 has no link to T-1; R-1 has no link to T-2; but T-1, T-2 \
             link to R-1. If that was meant: `tyr unlink --query 'key in [\"T-1\", \"T-2\"]' R-1`",
        ),
        (
            &["T-1", "T-5", "R-1", "R 4"],
            "nothing was changed: T-1 has no link to T-5; T-1 has no link to R 4; but T-5 links \
             to R-1, R 4. If that was meant: `tyr unlink T-1 R-1`, `tyr unlink T-5 R-1 \"R 4\"`",
        ),
        (
            &["T-1", "T 4", "verifies", "R-1"],
            "nothing was changed: 'verifies' is a link type, and stands after the one item whose \
             links are removed: `tyr unlink T-1 verifies R-1`; without such a link: T 4",
        ),
        (&["T-1"], "expected FROM [LINKTYPE] TO…"),
        (&["T-1", "verifies"], "no item matches 'verifies'"),
    ] {
        let r = tyr(p, &[&["unlink"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        let says = tyr_core::shell::commands_here(says);
        assert_eq!(r.stderr, format!("error: {says}\n"), "{args:?}");
        assert_eq!(read(p, "t.md"), was, "{args:?}");
    }
    // The command of the first refusal.
    let r = tyr(
        p,
        &["unlink", "--query", "key in [\"T-1\", \"T-2\"]", "R-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(read(p, "t.md").matches(&id(1)).count(), 2);
}

/// <tyr-item id="f9da88be-2a7b-4785-9446-f5a9135af949" type="integrationtest">
/// A link that `tyr unlink` does not find is refused naming both items by key, or as the user
/// did without one (a whole id cut), another project's with its project; with the types it
/// has instead when one was given.
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_not_there_is_named_as_the_user_did() {
    let d = project(&[
        item(16, "test", "T-1", &link("verifies", &id(1))),
        item(18, "test", "", &link("verifies", &id(99))),
    ]);
    let p = &d.path().join("app");
    let was = read(p, "t.md");
    let (three, gone) = (id(3), id(99));
    for (args, says) in [
        (&["T-1", "R-2"][..], "T-1 has no link to R-2"),
        (&["00000010", "00000002"], "T-1 has no link to R-2"),
        (
            &["00000012-0000", "R-1"],
            "00000012-0000 has no link to R-1",
        ),
        (&["T-1", three.as_str()], "T-1 has no link to 00000003"),
        (&["T-1", "L-1"], "T-1 has no link to demo/lib:L-1"),
        (
            &["T-1", "demo/lib:00000101"],
            "T-1 has no link to demo/lib:L-1",
        ),
        (
            &["T-1", gone.as_str()],
            "T-1 has no link to 00000063-0000-4000-8000-0000000000aa",
        ),
        (
            &["T-1", "relates", "R-1"],
            "T-1 has no 'relates' link to R-1 (it has: verifies)",
        ),
    ] {
        let r = tyr(p, &[&["unlink"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        let says = tyr_core::shell::commands_here(says);
        assert_eq!(r.stderr, format!("error: {says}\n"), "{args:?}");
        assert_eq!(read(p, "t.md"), was, "{args:?}");
    }
}

/// <tyr-item id="bca20866-24b2-42f0-a51e-b24b00901670" type="integrationtest">
/// `tyr unlink` removes what a project is repaired of, alone and beside another link: one to
/// an item that is gone, that is obsolete, in another project, there or not, one of a type
/// the model has not, one written as a key, and both copies of one written twice, with every
/// `tyr unlink` command that `tyr check` prints.
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn unlink_repairs_what_check_finds() {
    let r1 = link("verifies", &id(1));
    let elsewhere = |n: usize, project: &str| in_project(&id(n), project);
    let (gone, lost, away) = (id(99), id(300), id(400));
    // A broken link, and the TO that names it.
    let cases = [
        (link("verifies", &gone), gone.as_str()),
        (link("verifies", &id(2)), "R-2"),
        (elsewhere(257, "demo/lib"), "demo/lib:L-1"),
        (elsewhere(257, " demo/lib "), "demo/lib:L-1"),
        (elsewhere(4, ""), "R 4"),
        (elsewhere(4, "demo/app"), "R 4"),
        (elsewhere(258, "demo/lib"), "demo/lib:L-2"),
        (elsewhere(300, "demo/lib"), lost.as_str()),
        (elsewhere(400, "demo/away"), away.as_str()),
        (
            elsewhere(400, "demo/away"),
            "demo/away:00000190-0000-4000-8000-0000000000aa",
        ),
        (
            elsewhere(300, "demo/lib"),
            "lib:0000012c-0000-4000-8000-0000000000aa",
        ),
        (in_project("R 4", "demo/away"), "R 4"),
        (in_project("R-2", "demo/lib"), "demo/lib:R-2"),
        (link("dropped", &id(4)), "R 4"),
        (link("verifies", "00000003"), "00000003"),
        (link("verifies", "NO-SUCH"), "NO-SUCH"),
        (link("relates", &id(4)).repeat(2), "R 4"),
        (link("relates", &id(4)) + &link("relates", "R 4"), "R 4"),
    ];
    let mut followed = 0;
    for (broken, to) in &cases {
        let whole = item(16, "test", "T-1", &(r1.clone() + broken));
        let d = project(std::slice::from_ref(&whole));
        let p = &d.path().join("app");
        let without = item(16, "test", "T-1", &r1);
        let check = tyr(p, &["check"]).stdout;
        for (args, left) in [
            (vec!["T-1", *to], &without),
            (vec!["T-1", to, "R-1"], &item(16, "test", "T-1", "")),
            (vec!["T-1", "R-1", to], &item(16, "test", "T-1", "")),
        ] {
            write_file(p, "t.md", &whole);
            let r = tyr(p, &[&["unlink"], args.as_slice()].concat());
            assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
            assert_eq!(read(p, "t.md"), *left, "{args:?}");
        }
        for hint in check.split("`tyr unlink ").skip(1) {
            write_file(p, "t.md", &whole);
            let args: Vec<&str> = hint.split_once('`').unwrap().0.split(' ').collect();
            let r = tyr(p, &[&["unlink"], args.as_slice()].concat());
            assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
            assert_eq!(read(p, "t.md"), without, "{args:?}");
            followed += 1;
        }
    }
    assert_eq!(followed, 7);
}

/// <tyr-item id="2b358487-c9ad-444a-802e-ed3372f94614" type="integrationtest">
/// Of links written with the same key or id for items of two projects, `tyr unlink` removes
/// the one named and no other, and counts each once; the command that `tyr check` gives for
/// the one that leads nowhere leaves the one beside it that is right.
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// </tyr-item>
#[test]
fn unlink_removes_no_link_but_the_one_named() {
    // R-1 is in both projects, with two ids; id 2 in both, with two keys.
    let (here, there) = (link("verifies", "R-1"), in_project("R-1", "demo/lib"));
    let (id_here, id_there) = (link("verifies", &id(2)), in_project(&id(2), "demo/lib"));
    let lost = in_project("R-2", "demo/lib");
    for (links, args, left, says) in [
        ([&here, &there], &["T-1", "R-1"][..], &there, "unlinked"),
        ([&here, &there], &["T-1", "lib:R-1"], &here, "unlinked"),
        (
            [&id_here, &id_there],
            &["T-1", "R-2"],
            &id_there,
            "unlinked",
        ),
        (
            [&id_here, &id_there],
            &["T-1", "lib:L-X"],
            &id_here,
            "unlinked",
        ),
        (
            [&id_here, &id_there],
            &["T-1", "R-2", "lib:L-X"],
            &String::new(),
            "removed 2 links in 1 item",
        ),
        (
            [&id_here, &lost],
            &["T-1", "verifies", "demo/lib:R-2"],
            &id_here,
            "unlinked",
        ),
    ] {
        let d = project(&[item(16, "test", "T-1", &(links[0].clone() + links[1]))]);
        let p = &d.path().join("app");
        let lib = item(259, "req", "R-1", "") + &item(2, "req", "L-X", "");
        write_file(d.path(), "lib/more.md", &lib);
        if links[1] == &lost {
            let check = tyr(p, &["check"]).stdout;
            assert!(
                check.contains("`tyr unlink T-1 verifies demo/lib:R-2`"),
                "{check}"
            );
        }
        let r = tyr(p, &[&["unlink"], args].concat());
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        assert!(r.stdout.starts_with(says), "{args:?}: {}", r.stdout);
        assert_eq!(read(p, "t.md"), item(16, "test", "T-1", left), "{args:?}");
    }
}
