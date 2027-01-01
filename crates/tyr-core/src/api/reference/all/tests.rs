use super::*;
use crate::review::LinkReview;

const MODEL: &str = concat!(
    "id: t/home\n",
    "externals:\n  - {id: t/other, path: ../other}\n",
    "items:\n",
    "  - name: req\n",
    "    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "links:\n",
    "  - {name: refines, from: req, to: req, review: true}\n",
);

/// The id of item `n`.
fn id(n: u32) -> String {
    format!("{n:08x}-1111-4111-8111-111111111111")
}

/// An item R-`n` with `text`, and links to the items `to` with the fingerprints given.
fn item(n: u32, text: &str, to: &[(u32, &str)]) -> String {
    let links: String = (to.iter())
        .map(|(t, mark)| {
            let mark = match mark.is_empty() {
                true => String::new(),
                false => format!(" reviewed=\"{mark}\""),
            };
            format!("<tyr-link type=\"refines\" target=\"{}\"{mark}/>\n", id(*t))
        })
        .collect();
    format!(
        "<tyr-item id=\"{}\" type=\"req\">\n\n{text}\n\n<tyr-field name=\"key\">R-{n}</tyr-field>\n{links}</tyr-item>\n",
        id(n)
    )
}

/// A project of `files` beside `t/other`, which has the key R-9.
fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let (home, other) = (d.path().join("home"), d.path().join("other"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let theirs = MODEL
        .replace("t/home", "t/other")
        .replace("externals:\n  - {id: t/other, path: ../other}\n", "");
    std::fs::write(other.join("tyr-model.yaml"), theirs).unwrap();
    std::fs::write(
        other.join("o.md"),
        item(9, "Theirs.", &[]).replace("00000009", "000000f9"),
    )
    .unwrap();
    std::fs::write(home.join("tyr-model.yaml"), MODEL).unwrap();
    for (name, text) in files {
        std::fs::write(home.join(name), text).unwrap();
    }
    (d, home)
}

fn args(from: &str) -> RefArgs {
    RefArgs {
        from: from.into(),
        all: true,
        ..RefArgs::default()
    }
}

fn open(home: &std::path::Path) -> Workspace {
    Workspace::open(home, crate::api::Access::ReadWrite).unwrap()
}

/// `text` with each reference that shows its item's key written `{R-n}`.
fn marked(text: &str) -> String {
    let mut out = text.to_string();
    for n in 1..20 {
        let open = format!("<tyr-ref target=\"{}\">", id(n));
        let mut from = 0;
        while let Some(at) = out[from..].find(&open).map(|k| from + k) {
            let end = at + out[at..].find("</tyr-ref>").unwrap() + "</tyr-ref>".len();
            if out[at..end].contains(&format!("R-{n}")) {
                out.replace_range(at..end, &format!("{{R-{n}}}"));
            }
            from = at + 1;
        }
    }
    out
}

/// A text as somebody typed it: `{R-n}` is R-n.
fn typed(marked: &str) -> String {
    marked.replace(['{', '}'], "")
}

/// Every file below the folder `d`, with its bytes.
fn files(d: &std::path::Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        match p.is_dir() {
            true => out.extend(files(&p)),
            false => {
                out.insert(p.clone(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

/// What each link of `home` is: its source's key, its target's, and where its review stands.
fn reviews(ws: &Workspace) -> Vec<(String, String, Option<LinkReview>)> {
    let p = ws.project();
    let mut out = Vec::new();
    for it in &p.items {
        for l in &it.links {
            let to = ws.item(ws.graph().by_id[&l.target]);
            let review = crate::review::link_review(&p.model, l, to, &p.model);
            let key = |it| item_key(p, it).unwrap();
            out.push((key(it), key(to), review));
        }
    }
    out
}

/// The fingerprint of R-`n` of `home` as it stands.
fn mark(home: &std::path::Path, n: u32, old: bool) -> String {
    let ws = open(home);
    let it = ws.item(ws.resolve(&id(n)).unwrap());
    match old {
        true => crate::review::older_fingerprint(&ws.project().model, it),
        false => crate::review::fingerprint(&ws.project().model, it),
    }
}

/// <tyr-item id="3de5732e-167f-44e9-be44-6c8b0cc59bae" type="unittest">
/// `ref` with `all` and a file turns every key in its prose and its items' texts into a
/// reference, without `plain_keys` in the model, and keeps every other byte, in a file with a
/// byte order mark and CRLF line ends too: keys in code, headings, links, attributes, addresses
/// and longer words (R-1 in R-10 and PR-1), an item's own key, the texts of obsolete items, and
/// a reference that was out of date before. In a source file it reads comments as such. With an item it writes only in that item's text.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
/// </tyr-item>
#[test]
fn every_key_and_no_other_byte() {
    let stale = format!("<tyr-ref target=\"{}\">old name</tyr-ref>", id(2));
    let prose = format!(
        concat!(
            "# About R-1\n\nSee {{R-1}}, {{R-2}} and again {{R-1}}; not R-10, PR-1, R-1a, R-1.2, `R-1`,\n",
            "[R-1](x.md), docs/R-1.md, <a title=\"R-1\">a</a> or {stale}, but ({{R-2}}).\n\n",
            "```\nR-1\n```\n\n    R-1 in code\n\n> ## Quoted R-1\n>\n> With {{R-1}}\n\n",
        ),
        stale = stale
    );
    let one = item(1, "Its own key R-1, then {R-2}-{R-3}: {R-3}.", &[]);
    let two = item(2, "After {R-1}.", &[(1, "")]);
    let three = item(3, "History: R-1.", &[]).replacen("type=", "obsolete=\"true\" type=", 1);
    // R-2-R-3 is one word, and the key of an obsolete item is left.
    let one = one.replace("{R-2}-{R-3}: {R-3}", "R-2-R-3: {R-2}, R-3");
    let text = format!("{prose}{one}\n{two}\n{three}");
    for (bom, crlf) in [(false, false), (true, true)] {
        let on_disk = |t: &str| {
            let t = if crlf {
                t.replace('\n', "\r\n")
            } else {
                t.into()
            };
            if bom { format!("\u{feff}{t}") } else { t }
        };
        let (_d, home) = project(&[("a.md", &on_disk(&typed(&text)))]);
        let r = run(&mut open(&home), &args("a.md")).unwrap();
        let now = std::fs::read_to_string(home.join("a.md")).unwrap();
        assert_eq!(marked(&now), on_disk(&text));
        let all = r.all.unwrap();
        assert_eq!((all.refs, all.items, all.document), (7, 2, true));
        assert!(all.left.is_empty(), "{:?}", all.left);
        let keys: Vec<_> = r.to.iter().map(|t| t.key.clone().unwrap()).collect();
        assert_eq!(keys, ["R-1", "R-2"]);
        assert_eq!((r.changed, r.line), (true, 3));
        // Nothing is left to do, and nothing is written.
        let again = run(&mut open(&home), &args("a.md")).unwrap();
        assert!(!again.changed);
        assert_eq!(std::fs::read_to_string(home.join("a.md")).unwrap(), now);

        // One item's text alone.
        let (_d, home) = project(&[("a.md", &on_disk(&typed(&text)))]);
        let r = run(&mut open(&home), &args("R-2")).unwrap();
        let want = format!("{}{one}\n{two}\n{}", typed(&prose), typed(&three));
        let want = want.replace(&one, &typed(&one));
        let now = std::fs::read_to_string(home.join("a.md")).unwrap();
        assert_eq!(marked(&now), on_disk(&want));
        assert_eq!(r.all.unwrap().refs, 1);
    }
    // Front matter after a byte order mark, which ends before the text does.
    let front = "\u{feff}---\nabout: R-1\n---\n\nSee {R-1}.\n";
    let (_d, home) = project(&[("a.md", &typed(&text)), ("f.md", &typed(front))]);
    run(&mut open(&home), &args("f.md")).unwrap();
    let now = std::fs::read_to_string(home.join("f.md")).unwrap();
    assert_eq!(marked(&now), front);
    // A comment without a marker on its lines, as deep as the class it stands in.
    for indent in ["", "    ", "\t"] {
        let lines = [
            "/*",
            "<tyr-item id=\"0000000c-1111-4111-8111-111111111111\" type=\"req\">",
            "Ä {R-1}.",
            "",
            "Uses {R-2}:",
            "",
            "    R-1 in code",
            "",
            "\tR-1 too",
            "",
            "and {R-1}",
            "</tyr-item>",
            "*/",
        ];
        let code: String = lines.iter().map(|l| format!("{indent}{l}\n")).collect();
        let (_d, home) = project(&[("a.md", &typed(&text)), ("c.c", &typed(&code))]);
        run(&mut open(&home), &args("c.c")).unwrap();
        let now = std::fs::read_to_string(home.join("c.c")).unwrap();
        assert_eq!(marked(&now), code);
    }
    // A file without an item, and the comments of a source file.
    // There a doc comment, also of a function in a module, is no indented code, but may hold it.
    let code = concat!(
        "mod m {\n\n",
        "    /// <tyr-item id=\"0000000b-1111-4111-8111-111111111111\" type=\"req\">\n",
        "    /// As {R-1} says, {R-2} and {R-1}.\n",
        "    ///\n",
        "    ///     let a = R-1;\n",
        "    ///\n",
        "    /// # By R-1\n",
        "    /// </tyr-item>\n",
        "    fn a() {} // R-1\n",
        "}\n",
    );
    let (_d, home) = project(&[
        ("a.md", &typed(&text)),
        ("plain.md", "Only R-1 here.\n"),
        (
            "a.rs",
            &code.replace("{R-1}", "R-1").replace("{R-2}", "R-2"),
        ),
    ]);
    let r = run(&mut open(&home), &args("plain.md")).unwrap();
    assert_eq!(r.all.unwrap().refs, 1);
    let now = std::fs::read_to_string(home.join("plain.md")).unwrap();
    assert_eq!(marked(&now), "Only {R-1} here.\n");
    let r = run(&mut open(&home), &args("a.rs")).unwrap();
    assert_eq!(r.all.unwrap().refs, 3);
    let now = std::fs::read_to_string(home.join("a.rs")).unwrap();
    assert_eq!(marked(&now), code);
}

/// <tyr-item id="a6542ab2-d10e-4ca7-9770-47b9d1c9e328" type="unittest">
/// `ref` with `all` keeps a link to a changed item reviewed when it was current before, in
/// another file and in the older form of the fingerprint too; a suspect link keeps its mark and
/// stays suspect, also beside a current one in the same item, and one never reviewed gets none.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// </tyr-item>
#[test]
fn reviews_stay_as_they_were() {
    let head = format!(
        "{}\n{}",
        item(1, "As R-2 says.", &[]),
        item(2, "Two, R-1.", &[])
    );
    let (_d, home) = project(&[("a.md", &head)]);
    let (now, old) = (mark(&home, 1, false), mark(&home, 1, true));
    let (two, wrong) = (mark(&home, 2, false), "v2:sha256:0123456789abcdef");
    let links = [
        item(3, "a", &[(1, &now), (2, wrong)]),
        item(4, "b", &[(1, wrong), (2, &two)]),
        item(5, "c", &[(1, &old)]),
        item(6, "d", &[(1, "")]),
    ]
    .join("\n");
    std::fs::write(home.join("b.md"), &links).unwrap();
    let before = reviews(&open(&home));
    let states = |r: &[(String, String, Option<LinkReview>)]| -> Vec<LinkReview> {
        r.iter().map(|r| r.2.unwrap()).collect()
    };
    use LinkReview::{Current, Suspect, Unreviewed};
    let want = [Current, Suspect, Suspect, Current, Current, Unreviewed];
    assert_eq!(states(&before), want);

    let mut ws = open(&home);
    let r = run(&mut ws, &args("a.md")).unwrap();
    assert_eq!(r.all.unwrap().reviewed, 3);
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(reviews(&ws), before);
    assert_eq!(reviews(&open(&home)), before);
    // The suspect ones, byte for byte; of the others only the mark.
    let text = std::fs::read_to_string(home.join("b.md")).unwrap();
    assert_eq!(text.matches(wrong).count(), 2);
    let (one, two_now) = (mark(&home, 1, false), mark(&home, 2, false));
    let want = (links.replace(&now, &one).replace(&old, &one)).replace(&two, &two_now);
    assert_eq!(text, want);
}

/// <tyr-item id="1dbb2658-839e-4057-a3f6-907825c4a489" type="unittest">
/// `ref` with `all` writes all of it or nothing: where the mark of a reviewed link cannot be
/// written again (its file is read-only, or its item is in a quote), every file stays as it was;
/// with `check` too, which also writes nothing where all is well and answers what the write then
/// does.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// </tyr-item>
#[test]
fn all_or_nothing() {
    let (d, home) = project(&[("a.md", &item(1, "As R-2 says.", &[]))]);
    std::fs::write(home.join("c.md"), item(2, "Two.", &[])).unwrap();
    let b = home.join("b.md");
    std::fs::write(&b, item(3, "a", &[(1, &mark(&home, 1, false))])).unwrap();
    let check = RefArgs {
        check: true,
        ..args("a.md")
    };
    let read_only = |on: bool| {
        let mut p = std::fs::metadata(&b).unwrap().permissions();
        p.set_readonly(on);
        std::fs::set_permissions(&b, p).unwrap();
    };
    let before = files(d.path());
    read_only(true);
    for args in [&check, &args("a.md"), &args("R-1")] {
        let e = run(&mut open(&home), args).unwrap_err();
        assert!(e.message.contains("cannot be kept reviewed"), "{e}");
        assert!(e.message.contains("b.md"), "{e}");
        assert_eq!(files(d.path()), before);
    }
    read_only(false);
    let would = run(&mut open(&home), &check).unwrap();
    assert_eq!(files(d.path()), before);
    let did = run(&mut open(&home), &args("a.md")).unwrap();
    assert_ne!(files(d.path()), before);
    assert!(would.checked && !did.checked);
    let json = |r: &RefResult| {
        let mut v = serde_json::to_value(r).unwrap();
        v.as_object_mut().unwrap().remove("checked");
        v
    };
    assert_eq!(json(&would), json(&did));

    // The link stands in a quote, where tyr writes nothing.
    let (d, home) = project(&[("a.md", &item(1, "As R-2 says.", &[]))]);
    std::fs::write(home.join("c.md"), item(2, "Two.", &[])).unwrap();
    let quoted = item(3, "a", &[(1, &mark(&home, 1, false))]);
    let quoted: String = quoted.lines().map(|l| format!("> {l}\n")).collect();
    std::fs::write(home.join("b.md"), quoted).unwrap();
    let before = files(d.path());
    let e = run(&mut open(&home), &args("a.md")).unwrap_err();
    assert!(e.message.contains("the link of R-3"), "{e}");
    assert_eq!(files(d.path()), before);
}

/// <tyr-item id="7cf4cfe4-6d64-4dcc-90fb-be603d9ac6c2" type="unittest">
/// `ref` with `all` leaves, and names with the reason, a key that a listed project has too, one
/// of two items and one of an item without an id; it is refused beside every argument that
/// shapes another reference, and for an obsolete item; `check` is refused without it. The
/// `plain-key` warning of a key that `all` leaves says how to write a reference by hand.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// </tyr-item>
#[test]
fn keys_left_and_calls_refused() {
    let text = [
        "R-9, R-1, R-7 and R-8.\n".to_string(),
        item(1, "One R-9, R-9.", &[]),
        item(9, "Nine, R-9 itself.", &[]),
        item(7, "Seven.", &[]),
        item(17, "Seven.", &[]).replace("R-17", "R-7"),
        item(8, "Eight, R-1.", &[]).replace(&format!("id=\"{}\" ", id(8)), ""),
        item(6, "Gone, R-1.", &[]).replacen("type=", "obsolete=\"true\" type=", 1),
    ]
    .join("\n");
    let (_d, home) = project(&[("a.md", &text)]);
    let mut ws = open(&home);
    let r = run(&mut ws, &args("a.md")).unwrap();
    let all = r.all.unwrap();
    assert_eq!((all.refs, all.items, all.document), (1, 0, true));
    assert_eq!(
        all.left,
        [
            "R-7: two items have this key, or its item's id (`tyr check` names them)",
            "R-8: its item has no id yet; `tyr check --fix` gives it one",
            "R-9: project t/other has an item with this key too; `tyr ref a.md R-9` refers to this project's, `tyr ref a.md t/other:R-9` to the other",
            "R-9 in R-1: project t/other has an item with this key too, and it stands 2 times there; write `<tyr-ref target=\"R-9\"/>` for this project's or `<tyr-ref project=\"t/other\" target=\"R-9\"/>` for the other in its place, and run `tyr check --fix`",
            "the text of the item on line 31: it has no id yet; `tyr check --fix` gives it one",
        ]
    );
    let now = std::fs::read_to_string(home.join("a.md")).unwrap();
    assert!(
        marked(&now).starts_with("R-9, {R-1}, R-7 and R-8.\n"),
        "{now}"
    );
    // Nor does the check send to `--all` for a key which that leaves.
    std::fs::write(
        home.join("tyr-model.yaml"),
        format!("{MODEL}plain_keys: warn\n"),
    )
    .unwrap();
    let warned = open(&home);
    let scope = crate::api::scope::Scope::resolve(&warned, &[]).unwrap();
    let said = crate::api::check::diagnostics(&warned, &scope, true, false);
    let said: Vec<&str> = (said.iter().map(|d| d.message.as_str()))
        .filter(|m| m.contains("stands 2 times"))
        .collect();
    assert_eq!(said.len(), 2, "{said:?}");
    for m in said {
        assert!(m.contains("t/other has an item with this key too"), "{m}");
        assert!(m.contains("`<tyr-ref target=\"R-9\"/>`"), "{m}");
    }
    std::fs::write(home.join("tyr-model.yaml"), MODEL).unwrap();
    // An item's own key is no key left.
    let r = run(&mut ws, &args("R-9")).unwrap();
    assert!(!r.changed && r.all.unwrap().left.is_empty());

    let refused = |ws: &mut Workspace, a: RefArgs| super::super::run(ws, &a).unwrap_err().message;
    assert!(refused(&mut ws, args("R-6")).contains("R-6 is obsolete"));
    let schema = serde_json::to_value(schemars::schema_for!(RefArgs)).unwrap();
    let mut names = 0;
    for (name, of) in schema["properties"].as_object().unwrap() {
        if ["from", "all", "check", "expected"].contains(&name.as_str()) {
            continue;
        }
        let value = match of.to_string() {
            t if t.contains("\"array\"") => serde_json::json!(["R-1"]),
            t if t.contains("\"boolean\"") => serde_json::json!(true),
            t if t.contains("\"integer\"") => serde_json::json!(1),
            _ => serde_json::json!("key"),
        };
        let mut a = serde_json::json!({"from": "a.md", "all": true});
        a[name] = value;
        let m = refused(&mut ws, serde_json::from_value(a).unwrap());
        assert!(m.ends_with(&format!("leave out `{name}`")), "{m}");
        names += 1;
    }
    assert!(names > 10);
    let alone = RefArgs {
        all: false,
        check: true,
        ..args("a.md")
    };
    assert!(refused(&mut ws, alone).contains("`check` goes with `all`"));
}

/// <tyr-item id="39ac46dc-ad6b-4b82-ad56-7ad7d65dea47" type="unittest">
/// What Markdown reads as code, as a link, as a heading or as HTML holds no plain key, however it
/// is written: a fence in a quote and in a list, indented code below a heading and with a dash,
/// code and a link over two lines, a tag over two lines, `<pre>`, `<code>` and `<script>`,
/// headings of several lines and in a quote. The text around each does, in tables, lists and
/// quotes too.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
/// </tyr-item>
#[test]
fn markdown_that_is_no_prose() {
    let shapes = [
        "> Quoted {R-1}:\n>\n> ```\n> R-1\n> ```\n>\n> and {R-1}\n",
        "- entry {R-1}\n\n  ```text\n  R-1\n  ```\n\n  more {R-1}\n- {R-2}\n",
        "Code `over\nR-1 two` lines, {R-1}.\n",
        "### Head\n    R-1 below it\n\nText {R-1}.\n",
        "Text {R-1}.\n\n    - R-1 in code\n    1 R-1\n\nAnd {R-1}.\n",
        "See [many R-1\nwords](b.md) and {R-1}.\n",
        "See [many R-1\nwords][lab] and {R-1}.\n\n[lab]: b.md \"R-1\"\n",
        "A <span\n title=\"x R-1 y\">word</span>, {R-1}.\n",
        "<div\n title=\"x R-1 y\">\n</div>\n\n{R-1}\n",
        "<pre>\nR-1\n</pre>\n\n{R-1}\n",
        "<script>\nlet a = R-1;\n</script>\n\n{R-1}\n",
        "<pre>\nx\n\nR-1\n</pre>\n\n{R-1}\n",
        "> <PRE class=\"x\">\n>\n> R-1\n> </PRE>\n>\n> {R-1}\n",
        "```html\n<pre>\n```\n\n{R-1}\n\n```html\n</pre>\n```\n",
        "An <a href=\"b.md\"><abbr>x</abbr> R-1</A>, {R-1}.\n",
        "Inline <code>a R-1</CODE>, <a href=\"b.md\">to R-1 there</a>, {R-1}.\n",
        "R-1 over\ntwo lines\n===\n\n{R-1}\n",
        "> R-1 quoted\n> ---\n>\n> {R-1}\n",
        "| a | b |\n|---|---|\n| {R-1} | `R-1` |\n| x {R-2} | {R-1} |\n",
        "1. {R-1}\n   - {R-2}, **{R-1}**\n\n{R-1}\n",
        "<!-- R-1\n\nR-1 -->\n\n{R-1}\n",
        "Costs $R-1$ and {R-1}.\n\n$$\nR-1\n$$\n\n{R-1}\n",
        "Ä {R-1}, åR-1 – {R-2}…\n",
    ];
    let items = item(1, "One.", &[]) + "\n" + &item(2, "Two.", &[]);
    for shape in shapes {
        let text = typed(shape);
        // In a document's prose, and in an item's text.
        let of = |t: &str| format!("# Doc\n\n{t}\n{}", item(3, t, &[]));
        let (_d, home) = project(&[("i.md", &items), ("a.md", &of(&text))]);
        run(&mut open(&home), &args("a.md")).unwrap();
        let now = std::fs::read_to_string(home.join("a.md")).unwrap();
        assert_eq!(marked(&now), of(shape));
    }
}

/// <tyr-item id="e4e5fa0a-9125-4974-ab32-f5f20d831499" type="unittest">
/// `ref` with `all` and `check` refuses what the write refuses: a file that an ignore file leaves
/// out, one in a folder with its own model and one of no type the model reads. An item in a quote
/// is refused too, and named when its file is given, where the rest is written.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// </tyr-item>
#[test]
fn what_tyr_does_not_write() {
    let quoted = item(3, "After R-1.", &[]);
    let quoted: String = quoted.lines().map(|l| format!("> {l}\n")).collect();
    let text = format!("{}\n{quoted}\nAnd R-1.\n", item(1, "One.", &[]));
    let (d, home) = project(&[
        ("a.md", &text),
        (".tyrignore", "left.md\n"),
        ("left.md", "R-1\n"),
        ("b.bin", "R-1\n"),
    ]);
    std::fs::create_dir(home.join("own")).unwrap();
    std::fs::write(home.join("own").join("tyr-model.yaml"), "id: t/own\n").unwrap();
    std::fs::write(home.join("own").join("c.md"), "R-1\n").unwrap();
    let before = files(d.path());
    for (from, why) in [
        ("left.md", "tyr does not read left.md"),
        ("own/c.md", "tyr does not read own/c.md"),
        ("b.bin", "no file type that the model reads"),
        ("R-3", "in a blockquote"),
    ] {
        for check in [false, true] {
            let args = RefArgs {
                check,
                ..args(from)
            };
            let e = run(&mut open(&home), &args).unwrap_err();
            assert!(e.message.contains(why), "{e}");
        }
    }
    assert_eq!(files(d.path()), before);
    let all = run(&mut open(&home), &args("a.md")).unwrap().all.unwrap();
    assert_eq!((all.refs, all.items, all.document), (1, 0, true));
    assert_eq!(
        all.left,
        ["the text of the item on line 8: it is in a quote, where tyr writes nothing"]
    );
    let now = std::fs::read_to_string(home.join("a.md")).unwrap();
    assert_eq!(marked(&now), text.replace("And R-1.", "And {R-1}."));
}
