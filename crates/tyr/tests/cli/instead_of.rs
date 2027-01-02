//! `tyr link --instead-of`: links that lead to one item point at another (ADR 0064).

use super::*;

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-0000000000aa")
}

fn item(n: usize, ty: &str, key: &str, links: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n\nThe pump shall stop.\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

fn link(ty: &str, target: &str) -> String {
    format!("<tyr-link type=\"{ty}\" target=\"{target}\"/>\n")
}

/// `app` with the requirements R-1 (1), R-2 (2) and R-3 (3), all of one text, and the test
/// type `other`, which no `verifies` may leave; and `lib` with L-1 (257) and L-2 (258).
/// `verifies` is reviewed, `relates` is not. `tests` is `app/t.md`; `more` goes to the model.
fn project(tests: &str, more: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let field = "fields: [{name: key, type: string, unique: true}]";
    let files = "files:\n  - {name: markdown, tags: hidden}\n  - {name: rust}\n  - {name: c}\n  - {name: py}\n";
    let model = format!(
        "id: demo/app\n{more}externals:\n  - {{id: demo/lib, path: ../lib}}\n{files}items:\n  - {{name: req, {field}}}\n  - {{name: test, {field}}}\n  - {{name: other, {field}}}\nlinks:\n  - {{name: verifies, from: test, to: [req, 'demo/lib:req'], review: true}}\n  - {{name: relates}}\n"
    );
    write_file(d.path(), "app/tyr-model.yaml", &model);
    let lib = format!("id: demo/lib\n{files}items:\n  - {{name: req, {field}}}\n");
    write_file(d.path(), "lib/tyr-model.yaml", &lib);
    let reqs: String = (1..=3)
        .map(|n| item(n, "req", &format!("R-{n}"), ""))
        .collect();
    write_file(d.path(), "app/r.md", &reqs);
    let lib = item(257, "req", "L-1", "") + &item(258, "req", "L-2", "");
    write_file(d.path(), "lib/l.md", &lib);
    write_file(d.path(), "app/t.md", tests);
    d
}

fn ok(p: &std::path::Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stdout
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a51" type="integrationtest">
/// A link that `tyr link --instead-of` points at another item carries no fingerprint, whether
/// the old one was reviewed, suspect or never reviewed, and though both targets read the same,
/// for one item, for several and for those of a query: `check` warns of each, `tyr review
/// --list --to` lists it, and the answer says so. Each file changes in the links' tags alone.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_pointed_elsewhere_waits_for_a_review() {
    let to_1 = link("verifies", &id(1));
    let tests: String = (16..19)
        .map(|n| item(n, "test", &format!("T-{}", n - 15), &to_1))
        .collect();
    for (args, says) in [
        (
            &["T-1", "R-2"][..],
            "pointed: T-1 00000010 test  The pump shall stop.\n  verifies → R-2 00000002 req  \
             The pump shall stop. (unreviewed)\n  was R-1 00000001 req  The pump shall stop.\n  \
             warning[unreviewed-link]: 'verifies' link to R-2 has not been reviewed: read both \
             items, then confirm it (`tyr review T-1 --to R-2`)\n",
        ),
        (
            &["T-1", "T-2", "T-3", "R-2"],
            "pointed 3 links in 3 items, 1 file\n  verifies → R-2 (was R-1)  3: T-1, T-2, T-3\n  \
             3 links to review: read both items, then `tyr review --list --to R-2`\n",
        ),
        (
            &["-q", "type == \"test\"", "verifies", "R-2", "--unreviewed"],
            "pointed 3 links in 3 items, 1 file\n",
        ),
    ] {
        let d = project(&tests, "");
        let p = &d.path().join("app");
        // T-1 reviewed, T-2 suspect, T-3 never reviewed.
        ok(p, &["review", "T-1"]);
        let was = read(p, "t.md");
        let at = was.find("T-2").unwrap();
        let print = was.split("reviewed=\"").nth(1).unwrap();
        let print = print.split('"').next().unwrap();
        let old = format!("v2:sha256:{}", "0".repeat(16));
        let suspect = to_1.replace("/>", &format!(" reviewed=\"{old}\"/>"));
        let was = was[..at].to_string() + &was[at..].replacen(&to_1, &suspect, 1);
        write_file(p, "t.md", &was);
        let check = tyr(p, &["check"]).stdout;
        assert!(
            check.contains("suspect-link]: T-2") && check.contains("unreviewed-link]: T-3"),
            "{check}"
        );

        let out = ok(p, &[&["link", "--instead-of", "R-1"], args].concat());
        assert!(out.starts_with(says), "{args:?}: {out}");
        let pointed = if args.len() == 2 { 1 } else { 3 };
        let mut left = was.clone();
        for l in [
            to_1.replace("/>", &format!(" reviewed=\"{print}\"/>")),
            suspect,
            to_1.clone(),
        ]
        .iter()
        .take(pointed)
        {
            left = left.replacen(l, &link("verifies", &id(2)), 1);
        }
        assert_eq!(read(p, "t.md"), left, "{args:?}");
        let check = tyr(p, &["check"]).stdout;
        let list = ok(p, &["review", "--list", "--to", "R-2"]);
        for n in 1..=pointed {
            assert!(
                check.contains(&format!("unreviewed-link]: T-{n}: 'verifies' link to R-2")),
                "{check}"
            );
            assert!(list.contains(&format!("T-{n} ")), "{list}");
        }
    }
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a52" type="integrationtest">
/// Without LINKTYPE every link to OLD keeps its own type; with it only those of that type go
/// along, and no link to another item. For a type that is not reviewed the answer says to read
/// both items. The items that a query finds without such a link are counted, as obsolete ones are.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn only_the_links_meant_are_pointed() {
    let (v, r) = (|n| link("verifies", &id(n)), |n| link("relates", &id(n)));
    let old = [
        item(16, "test", "T-1", &(r(3) + &v(1) + &r(1) + &v(3))),
        item(17, "test", "T-2", &v(3)),
        item(18, "test", "T-3", &r(1))
            .replace(" type=\"test\"", " obsolete=\"true\" type=\"test\""),
        item(19, "other", "O-1", &r(1)),
    ];
    let d = project(&old.concat(), "");
    let p = &d.path().join("app");
    let was = read(p, "t.md");
    let first = |links: String| was.replacen(&old[0], &item(16, "test", "T-1", &links), 1);

    let out = ok(
        p,
        &["link", "T-1", "verifies", "R-2", "--instead-of", "R-1"],
    );
    assert!(!out.contains("read both items: links of type"), "{out}");
    assert_eq!(read(p, "t.md"), first(r(3) + &v(2) + &r(1) + &v(3)));

    write_file(p, "t.md", &was);
    let out = ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
    assert!(
        out.contains("  verifies,relates → R-2 ")
            && out.contains("  read both items: links of type 'relates' are not reviewed\n"),
        "{out}"
    );
    assert_eq!(read(p, "t.md"), first(r(3) + &v(2) + &r(2) + &v(3)));

    write_file(p, "t.md", &was);
    let args = ["link", "-q", "type != \"req\"", "relates", "R-2"];
    let out = ok(p, &[&args[..], &["--instead-of", "R-1"]].concat());
    assert_eq!(
        out,
        "pointed 2 links in 2 items, 1 file\n  relates → R-2 (was R-1)  2: T-1, O-1\n  \
         1 obsolete item left out; 1 item without such a link\n  \
         read both items: links of type 'relates' are not reviewed\n"
    );
    let now = first(r(3) + &v(1) + &r(2) + &v(3));
    assert_eq!(
        read(p, "t.md"),
        now.replace(&old[3], &item(19, "other", "O-1", &r(2)))
    );
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a53" type="integrationtest">
/// Whatever `tyr link --instead-of` refuses leaves every file as it was, byte for byte: a source
/// without the link, named with whether it links to TO already; one whose link the model does not
/// allow; TO as a source or as OLD; a query that finds none; words that are no item, or a link
/// type in the wrong place; and a second TO, or a source left out.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn a_refusal_points_no_link() {
    let (v, r) = (|n| link("verifies", &id(n)), |n| link("relates", &id(n)));
    let tests = [
        item(16, "test", "T-1", &v(1)),
        item(17, "test", "T-2", &v(2)),
        item(18, "test", "T-3", &v(3)),
        item(19, "test", "T-4", &r(16)),
        item(20, "test", "T-5", &(r(1) + &v(3))),
    ];
    let d = project(&tests.concat(), "");
    let p = &d.path().join("app");
    write_file(p, "u.md", &item(21, "test", "T-6", &v(1)));
    let was = (read(p, "t.md"), read(p, "u.md"));
    let (to, usage) = (
        ["--instead-of", "R-1"],
        "expected FROM… [LINKTYPE] TO with --instead-of OLD",
    );
    for (args, says) in [
        (
            &["T-6", "T-1", "T-2", "T-3", "R-2"][..],
            "nothing was changed: 2 of 4 items cannot be: T-2: no link to R-1; it links to R-2 \
             already; T-3: no link to R-1",
        ),
        (&["T-3", "R-2"], "T-3 has no link to R-1"),
        (
            &["T-2", "R-2"],
            "T-2 has no link to R-1; it links to R-2 already",
        ),
        (
            &["T-6", "T-5", "verifies", "R-2"],
            "nothing was changed: 1 of 2 items cannot be: T-5: no 'verifies' link to R-1 (it has: \
             relates)",
        ),
        (
            &["T-6", "T-5", "T-2", "T-1"],
            "nothing was changed: 2 of 3 items cannot be: T-6: 'verifies' links from test to test are not ",
        ),
        (
            &["T-6", "R-1"],
            "R-1 is both the item to point the links at",
        ),
        (&["R-2", "R-2"], "an item cannot link to itself"),
        (
            &["-q", "key == \"T-3\"", "R-2"],
            "none of the items the query finds (1) has a link to R-1",
        ),
        (
            &["T-1", "verfies", "R-2"],
            "'verfies' is neither a link type",
        ),
        (
            &["verifies", "T-1", "R-2"],
            "'verifies' is a link type, and stands before the one",
        ),
        (
            &["T-1", "verifies", "R-2", "R-3"],
            "'verifies' is a link type, and stands before",
        ),
        (&["T-1", "R-9"], "no item matches 'R-9'"),
        (&["R-2"], usage),
        (&["verifies", "R-2"], usage),
        (
            &["-q", "true", "T-1", "R-2"],
            "expected [LINKTYPE] TO with --query",
        ),
    ] {
        let r = tyr(p, &[&["link"], args, &to].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
        assert!((read(p, "t.md"), read(p, "u.md")) == was, "{args:?}");
    }
    // T-4 is related to T-1, which no `verifies` could lead to.
    let e = tyr(p, &["link", "T-1", "T-4", "--instead-of", "R-1"]).stderr;
    assert!(
        e.contains("'verifies' links from test to test are not allowed"),
        "{e}"
    );
    let e = tyr(p, &["link", "T-1", "R-2", "--instead-of", "R-8"]).stderr;
    assert!(e.contains("no item matches 'R-8'"), "{e}");
    assert!((read(p, "t.md"), read(p, "u.md")) == was);
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a54" type="integrationtest">
/// An item that links to TO already keeps that link byte for byte, with its own review, and
/// loses the one to OLD, also when one is written by key; the answer counts it and warns of no
/// review. A link of another type to TO is no such link. One to OLD written twice is one link
/// to TO afterwards.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_is_there_stays_with_its_review() {
    let (v, r) = (|n| link("verifies", &id(n)), |n| link("relates", &id(n)));
    let d = project(&item(16, "test", "T-1", &(v(1) + &v(2))), "");
    let p = &d.path().join("app");
    ok(p, &["review", "T-1", "--to", "R-2"]);
    let was = read(p, "t.md");
    assert!(was.contains(" reviewed=\""), "{was}");
    let out = ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
    assert!(
        out.contains("  1 linked to R-2 already: only the link to R-1 went\n")
            && !out.contains("unreviewed"),
        "{out}"
    );
    assert_eq!(read(p, "t.md"), was.replace(&v(1), ""));

    for (links, left, says) in [
        (
            v(1) + &link("verifies", "R-2"),
            link("verifies", "R-2"),
            "1 linked to R-2 already",
        ),
        (
            link("verifies", "R-1") + &v(2),
            v(2),
            "1 linked to R-2 already",
        ),
        (v(1) + &r(2), v(2) + &r(2), "(unreviewed)"),
        (v(1).repeat(2) + &v(3), v(2) + &v(3), "(unreviewed)"),
        (
            link("verifies", "R-1") + &v(3) + &v(1),
            v(2) + &v(3),
            "(unreviewed)",
        ),
    ] {
        write_file(p, "t.md", &item(16, "test", "T-1", &links));
        let out = ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
        assert!(out.contains(says), "{links}: {out}");
        assert_eq!(read(p, "t.md"), item(16, "test", "T-1", &left), "{links}");
    }
    // One of two: what is pointed and what stays are counted apart.
    let two = [v(1), v(1) + &v(2)];
    let both = |a: &str, b: &str| item(16, "test", "T-1", a) + &item(17, "test", "T-2", b);
    write_file(p, "t.md", &both(&two[0], &two[1]));
    let out = ok(p, &["link", "T-1", "T-2", "R-2", "--instead-of", "R-1"]);
    assert!(
        out.starts_with("pointed 1 link in 2 items, 1 file\n  verifies → R-2 (was R-1)  1: T-1\n")
            && out.contains("  1 linked to R-2 already: only the link to R-1 went\n"),
        "{out}"
    );
    assert_eq!(read(p, "t.md"), both(&v(2), &v(2)));
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a55" type="integrationtest">
/// OLD may be an item that is gone, named by the id its links are written with, and OLD and TO
/// may each be in another project: the `project` attribute goes, comes or changes with the
/// target. A link to the item of another project that has the same id stays as it is.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn old_may_be_gone_and_either_elsewhere() {
    let v = |n| link("verifies", &id(n));
    let lib = |n| v(n).replace("/>", " project=\"demo/lib\"/>");
    let (gone, gone_lib) = (id(99), format!("demo/lib:{}", id(99)));
    for (links, old, to, left) in [
        (v(99) + &v(3), gone.as_str(), "R-2", v(2) + &v(3)),
        (lib(99) + &v(3), &gone_lib, "R-2", v(2) + &v(3)),
        (lib(257) + &v(3), "lib:L-1", "R-2", v(2) + &v(3)),
        (v(1) + &v(3), "R-1", "demo/lib:L-1", lib(257) + &v(3)),
        (lib(257) + &v(3), "L-1", "L-2", lib(258) + &v(3)),
        // R-1 and lib's L-X have one id.
        (lib(1) + &v(1), "R-1", "R-2", lib(1) + &v(2)),
        (lib(1) + &v(1), "lib:L-X", "R-2", v(2) + &v(1)),
        (lib(1) + &v(1), "lib:L-X", "R-1", v(1)),
    ] {
        let d = project(&item(16, "test", "T-1", &links), "");
        let p = &d.path().join("app");
        write_file(d.path(), "lib/more.md", &item(1, "req", "L-X", ""));
        ok(p, &["link", "T-1", to, "--instead-of", old]);
        assert_eq!(
            read(p, "t.md"),
            item(16, "test", "T-1", &left),
            "{old} {to}"
        );
    }
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a56" type="integrationtest">
/// A link is pointed in its place in every kind of tag: in a fence, plain, on a comment's line,
/// in `/** */`, with CRLF line endings and a byte order mark. No other byte changes; a paired
/// tag stays paired; the target's key is its text where the model asks for it. An attribute tyr
/// does not know and a text it did not write stay behind and are named. With code between the
/// tags of one link nothing is written.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
/// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
/// </tyr-item>
#[test]
fn every_kind_of_tag_keeps_its_place() {
    let (r1, r2, t) = (id(1), id(2), id(16));
    let open = format!("<tyr-item id=\"{t}\" type=\"test\" key=\"T-1\">");
    let empty = |n: &str| format!("<tyr-link type=\"verifies\" target=\"{n}\"/>");
    let paired = |n: &str, text: &str| {
        format!("<tyr-link type=\"verifies\" target=\"{n}\">{text}</tyr-link>")
    };
    let cases = [
        (
            "a.md",
            format!(
                "\u{feff}# T\r\n\r\n```xml tyr\r\n{open}\r\n```\r\n\r\nText.  \r\n\r\n```xml tyr\r\nLINK\r\n</tyr-item>\r\n```\r\n"
            ),
            false,
        ),
        (
            "a.rs",
            format!("/// {open}\n/// Text.\n/// LINK\n/// </tyr-item>\n#[test]\nfn a() {{}}\n"),
            true,
        ),
        (
            "a.c",
            format!(
                "/**\r\n * {open}\r\n * Text.\r\n * LINK\r\n * </tyr-item>\r\n */\r\nint a;\r\n"
            ),
            true,
        ),
        (
            "a.py",
            format!("# {open}\n# Text.\n# LINK\n# </tyr-item>\ndef test_a():\n    pass\n"),
            false,
        ),
    ];
    for text in [false, true] {
        for (file, whole, doc_comment) in &cases {
            let d = project("", if text { "link_text: true\n" } else { "" });
            let p = &d.path().join("app");
            for was in [empty(&r1), paired(&r1, ""), paired(&r1, "R-1")] {
                write_file(p, file, &whole.replace("LINK", &was));
                let out = ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
                let now = match (text, was.ends_with("/>") && !doc_comment) {
                    (true, _) => paired(&r2, "R-2"),
                    (false, true) => empty(&r2),
                    (false, false) => paired(&r2, ""),
                };
                assert_eq!(read(p, file), whole.replace("LINK", &now), "{file} {was}");
                let named = out.contains("  not taken over from what linked to R-1: text\n");
                assert_eq!(named, !text && was.contains("R-1<"), "{out}");
            }
            let was = paired(&r1, "").replace("\">", "\" reviewer=\"ana\">");
            write_file(p, file, &whole.replace("LINK", &was));
            let out = ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
            assert!(
                out.contains("  not taken over from what linked to R-1: reviewer\n"),
                "{out}"
            );
            assert!(!read(p, file).contains("reviewer"), "{file}");
        }
    }
    let d = project(&item(17, "test", "T-2", &link("verifies", &r1)), "");
    let p = &d.path().join("app");
    let code = paired(&r1, "\nfn x() {}\n/// ");
    let was = cases[1].1.replace("LINK", &code);
    write_file(p, "a.rs", &was);
    let r = tyr(p, &["link", "T-2", "T-1", "R-2", "--instead-of", "R-1"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("a.rs:4 holds code"), "{}", r.stderr);
    assert_eq!(read(p, "a.rs"), was);
    assert!(read(p, "t.md").contains(&r1));
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a57" type="integrationtest">
/// `tyr unlink -q` removes the links of the items a query finds, and counts those without one
/// and the obsolete ones; a TO that none of them links to is refused and nothing is written, as
/// are items named beside the query.
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn unlink_what_a_query_finds() {
    let (v, r) = (|n| link("verifies", &id(n)), |n| link("relates", &id(n)));
    let both = v(1) + &r(1);
    let tests = [
        item(16, "test", "T-1", &both),
        item(17, "test", "T-2", &both),
        item(18, "test", "T-3", &v(3)),
        item(19, "test", "T-4", &both).replace(" type=", " obsolete=\"true\" type="),
    ];
    let d = project(&tests.concat(), "");
    let p = &d.path().join("app");
    let was = read(p, "t.md");
    let q = "type == \"test\"";
    for (args, says) in [
        (
            &["verifies", "R-1", "R-2"][..],
            "nothing was changed: none of the items the query finds (3) has a 'verifies' link to R-2",
        ),
        (
            &["T-1", "verifies", "R-1"],
            "nothing was changed: 'verifies' is a link type",
        ),
        (&["nope", "R-1"], "'nope' is neither a link type"),
        (&["verifies"], "no item matches 'verifies'"),
    ] {
        let r = tyr(p, &[&["unlink", "-q", q], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
        assert_eq!(read(p, "t.md"), was, "{args:?}");
    }
    let out = ok(p, &["unlink", "-q", q, "relates", "R-1"]);
    assert_eq!(
        out,
        "removed 2 links in 2 items, 1 file\n  relates → R-1  2: T-1, T-2\n  \
         1 obsolete item left out; 1 item without such a link\n"
    );
    let left = [
        item(16, "test", "T-1", &v(1)),
        item(17, "test", "T-2", &v(1)),
        tests[2].clone(),
        tests[3].clone(),
    ];
    assert_eq!(read(p, "t.md"), left.concat());
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a58" type="integrationtest">
/// The commands that `check`, `obsolete` and a refused `unlink` give for items whose keys begin
/// with `-` or hold a space do what they say when they are pasted.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn the_commands_given_can_be_pasted() {
    let tests = item(16, "test", "-T 1", &link("verifies", &id(4)));
    let d = project(&tests, "");
    let p = &d.path().join("app");
    write_file(p, "more.md", &item(4, "req", "-R", ""));
    // As a shell reads the words.
    let paste = |text: &str, at: usize| {
        let command = text
            .split("`tyr ")
            .nth(at)
            .unwrap()
            .split_once('`')
            .unwrap()
            .0;
        let command = command.replace("NEW", "R-2");
        let mut words: Vec<String> = vec![String::new()];
        let mut quoted = false;
        for c in command.chars() {
            match c {
                '"' => quoted = !quoted,
                ' ' if !quoted => words.push(String::new()),
                c => words.last_mut().unwrap().push(c),
            }
        }
        ok(p, &words.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let out = ok(p, &["obsolete", "--", "-R"]);
    let given = "`tyr link --instead-of=-R -- \"-T 1\" NEW`";
    assert!(out.contains(given), "{out}");
    let was = read(p, "t.md");
    let check = tyr(p, &["check"]).stdout;
    for text in [&out, &check] {
        write_file(p, "t.md", &was);
        assert!(paste(text, 1).starts_with("pointed: "), "{text}");
        assert!(read(p, "t.md").contains(&id(2)), "{text}");
    }
    write_file(p, "t.md", &was);
    assert!(paste(&check, 2).starts_with("unlinked: "), "{check}");
    write_file(p, "t.md", &was);
    let e = tyr(p, &["unlink", "R-1", "--", "-T 1", "-R"]).stderr;
    assert!(e.contains("`tyr unlink -- \"-T 1\" -R`"), "{e}");
    assert!(paste(&e, 1).starts_with("unlinked: "), "{e}");
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a62" type="integrationtest">
/// A link into a project that is not available is no link to an item here of the same id or key:
/// it is neither pointed nor, by a query, removed, nor taken for the link to TO. An id that is gone means this project's, else
/// the one project that links write with it; with several nothing is written and each is named as
/// `PROJECT:ID`, which then points that one.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_leads_nowhere_is_not_taken_for_another() {
    let away = |target: &str, project: &str| {
        link("verifies", target).replace("/>", &format!(" project=\"{project}\"/>"))
    };
    let (v2, gone) = (link("verifies", &id(2)), id(99));
    for links in [away(&id(1), "demo/away"), away("R-1", "demo/away")] {
        let d = project(&item(16, "test", "T-1", &links), "");
        let p = &d.path().join("app");
        let was = read(p, "t.md");
        let q = ["-q", "key == \"T-1\""];
        for args in [
            &["link", "T-1", "R-2", "--instead-of", "R-1"][..],
            &["link", q[0], q[1], "R-2", "--instead-of", "R-1"],
            &["unlink", q[0], q[1], "R-1"],
        ] {
            let r = tyr(p, args);
            assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
            assert!(r.stderr.contains("link to R-1"), "{args:?}: {}", r.stderr);
            assert_eq!(read(p, "t.md"), was, "{args:?}");
        }
    }
    // Nor is it the link to R-2 that is there already.
    let (there, v1) = (away(&id(2), "demo/away"), link("verifies", &id(1)));
    let tests = |l: &str| item(16, "test", "T-1", &format!("{there}{l}"));
    let d = project(&tests(&v1), "");
    let p = &d.path().join("app");
    ok(p, &["link", "T-1", "R-2", "--instead-of", "R-1"]);
    assert_eq!(read(p, "t.md"), tests(&v2));
    let (lib, other) = (away(&gone, "demo/lib"), away(&gone, "demo/away"));
    let two = |a: &str, b: &str| item(16, "test", "T-1", a) + &item(17, "test", "T-2", b);
    let d = project(&two(&lib, &other), "");
    let p = &d.path().join("app");
    let q = ["link", "-q", "type == \"test\"", "R-2", "--instead-of"];
    let r = tyr(p, &[&q[..], &[&gone]].concat());
    assert_eq!(r.code, 2, "{}", r.stdout);
    let named = format!("name one: demo/away:{gone}, demo/lib:{gone}\n");
    assert!(r.stderr.ends_with(&named), "{}", r.stderr);
    assert_eq!(read(p, "t.md"), two(&lib, &other));
    ok(p, &[&q[..], &[&format!("demo/away:{gone}")]].concat());
    assert_eq!(read(p, "t.md"), two(&lib, &v2));
    // Now one project alone writes it.
    let own = link("verifies", &gone);
    ok(p, &[&q[..], &[&gone]].concat());
    assert_eq!(read(p, "t.md"), two(&v2, &v2));
    write_file(p, "t.md", &two(&lib, &own));
    ok(p, &[&q[..], &[&gone]].concat());
    assert_eq!(read(p, "t.md"), two(&lib, &v2));
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a63" type="integrationtest">
/// The answer names OLD when it lost its last test, also when TO, in the same file, lacked one
/// before and has it now: one missing link in place of another is a new one.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// </tyr-item>
#[test]
fn a_target_left_without_a_test_is_named() {
    let to_1 = link("verifies", &id(1));
    let d = project(
        &(item(16, "test", "T-1", &to_1) + &item(17, "test", "T-2", &to_1)),
        "",
    );
    let p = &d.path().join("app");
    let model = read(p, "tyr-model.yaml");
    write_file(
        p,
        "tyr-model.yaml",
        &model.replace("review: true}", "review: true, require_incoming: true}"),
    );
    for from in [&["T-1", "T-2"][..], &["T-2"]] {
        if from.len() == 1 {
            // T-2 alone holds R-1 now.
            ok(p, &["unlink", "T-1", "R-2"]);
            ok(p, &["link", "T-2", "R-1", "--instead-of", "R-2"]);
        }
        let out = ok(
            p,
            &[&["link"], from, &["R-2", "--instead-of", "R-1"]].concat(),
        );
        assert!(
            out.contains("error[missing-incoming-link]: R-1: needs at least one"),
            "{out}"
        );
    }
}

/// <tyr-item id="6e0a4b1c-52d7-4f3e-9b0a-7c1d2e3f4a64" type="integrationtest">
/// A word that is both a link type and an item is refused with the item's id where it could be
/// either, and points no link. A link of a type the model has not is refused with the item and
/// what to give. A refused `unlink` names an obsolete item in a command of its own, as a query
/// would leave it out.
/// <tyr-link type="verifies" target="79550e33-eb07-4dea-905d-6292ec243e36"></tyr-link>
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn a_word_with_two_meanings_points_no_link() {
    let to_1 = link("verifies", &id(1));
    let tests = item(16, "test", "T-1", &to_1)
        + &item(17, "test", "verifies", &to_1)
        + &item(
            18,
            "test",
            "T-3",
            &(to_1.clone() + &link("dropped", &id(1))),
        )
        + &item(19, "test", "T-4", &to_1).replace(" type=", " obsolete=\"true\" type=");
    let d = project(&tests, "");
    let p = &d.path().join("app");
    let instead = ["R-2", "--instead-of", "R-1"];
    for (args, says) in [
        (
            &["T-1", "verifies"][..],
            "'verifies' is a link type and an item: name the item by its id (00000011)",
        ),
        (
            &["T-3"],
            "T-3: its link of type 'dropped' cannot be pointed, as the model has no such type",
        ),
    ] {
        let r = tyr(p, &[&["link"], args, &instead].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    }
    let e = tyr(p, &["unlink", "T-1", "T-4", "R-1"]).stderr;
    assert!(
        e.contains("`tyr unlink T-1 R-1`, `tyr unlink T-4 R-1`"),
        "{e}"
    );
    assert_eq!(read(p, "t.md"), tests);
    let out = ok(p, &[&["link", "T-1", "00000011"], &instead[..]].concat());
    assert!(out.starts_with("pointed 2 links"), "{out}");
}
