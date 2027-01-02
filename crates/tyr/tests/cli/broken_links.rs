//! Links between documents that lead nowhere, where the model asks for them (ADR 0067).

use super::*;

const MODEL: &str = concat!(
    "id: t/lamp\nbroken_links: warn\nfiles:\n  - {name: markdown, tags: hidden}\n",
    "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
);

/// An item with `text`.
fn item(n: usize, text: &str) -> String {
    format!(
        "<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"req\">\n\n### Lamp {n}\n\n{text}\n\n<tyr-field name=\"key\">L-{n}</tyr-field>\n</tyr-item>\n"
    )
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), "tyr-model.yaml", MODEL);
    for (f, text) in files {
        write_file(d.path(), f, text);
    }
    d
}

/// A project whose document `docs/a.md` holds `text` before an item.
fn with(text: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = project(files);
    let doc = format!("# A\n\n{text}\n\n{}", item(1, "It lights."));
    write_file(d.path(), "docs/a.md", &doc);
    d
}

/// The broken links told: `FILE:LINE:COL: MESSAGE`.
fn told(dir: &std::path::Path) -> Vec<String> {
    told_by(dir, &["check"])
}

fn told_by(dir: &std::path::Path, args: &[&str]) -> Vec<String> {
    let r = tyr(dir, args);
    assert!(r.code < 2, "{}", r.stderr);
    (r.stdout.lines())
        .filter(|l| l.contains("[broken-link]"))
        .map(|l| l.replace(" warning[broken-link]:", ""))
        .collect()
}

/// The words of a command as a shell reads them.
fn words(command: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quote = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        let word = out.last_mut().unwrap();
        match (quote, c) {
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, '\\') => word.extend(chars.next()),
            (None, ' ') => out.push(String::new()),
            _ => word.push(c),
        }
    }
    out
}

/// <tyr-item id="21d8a6d4-0f6d-4b5e-9a3c-7a1f3b8e5c01" type="integrationtest">
/// A link or picture whose file or anchor is gone is told at its line and column with what is
/// missing: in prose, in an item, by a label and in HTML. Each command named changes that link
/// and no other text, also where the same address stands twice, in a document whose name begins
/// with `-` or has a space, and in an item without a key; where none can, the line is said.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_leads_nowhere_is_told_with_its_command() {
    let doc = concat!(
        "# A\n\n[one](b.md#warning) [two](b.md#warning)\n\n",
        "![p](p.png) [r][L] <a class=\"x\" href='gone.md'>g</a>\n\n",
        "[moved](pump.md#flow) [sp](<no way.md>) [s](www.example.org) [m](a@example.org)\n\n",
        "It isn't ['q'](q.md)\n\n[l]: gone.md#x \"T\"\n\n",
    );
    let text = "See [one](b.md#warning), [again](b.md#warning) and\n[own](#nothing), [it](x.md) [it](x.md).";
    let plain = item(2, "See [x](y.md).").replace("<tyr-field name=\"key\">L-2</tyr-field>\n", "");
    let files = [
        ("a.md", doc.to_string() + &item(1, text) + "\n" + &plain),
        (
            "- b c.md",
            format!("# T\n\n[n](nowhere.md)\n\n{}", item(3, "T.")),
        ),
        ("b.md", "# B\n\n## Warnings\n".to_string()),
        (
            "sub/pump.md",
            format!("# Pump\n\n## Flow\n\n{}", item(4, "T.")),
        ),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
    let d = project(&files);
    let all = told(d.path());
    let starts = [
        "- b c.md:3:1: the link nowhere.md leads nowhere: there is no file nowhere.md;",
        "a.md:3:1: the link b.md#warning leads nowhere: b.md has no anchor #warning; did you mean #warnings? Mend",
        "a.md:3:21: the link b.md#warning leads nowhere: b.md has no anchor #warning; did you mean #warnings? Mend",
        "a.md:5:1: the picture p.png is not there: there is no file p.png;",
        "a.md:5:20: the link gone.md leads nowhere: there is no file gone.md;",
        "a.md:7:1: the link pump.md#flow leads nowhere: there is no file pump.md, but there is sub/pump.md;",
        "a.md:7:23: the link <no way.md> leads nowhere: there is no file no way.md;",
        "a.md:7:41: the link www.example.org leads nowhere: a web address starts with https://;",
        "a.md:7:62: the link a@example.org leads nowhere: a mail address starts with mailto:;",
        "a.md:9:10: the link q.md leads nowhere: there is no file q.md;",
        "a.md:11:1: the link gone.md#x leads nowhere: there is no file gone.md;",
        "a.md:17:5: L-1: the link b.md#warning leads",
        "a.md:17:26: L-1: the link b.md#warning leads",
        "a.md:18:1: L-1: the link #nothing leads nowhere: this document has no anchor #nothing (`tyr doc a.md --outline` lists its headings);",
        "a.md:18:18: L-1: the link x.md leads nowhere: there is no file x.md; change it on line 18",
        "a.md:18:29: L-1: the link x.md leads nowhere: there is no file x.md; change it on line 18",
        "a.md:27:5: 00000002: the link y.md leads nowhere: there is no file y.md; mend it with `tyr set 00000002 ",
    ];
    assert_eq!(all.len(), starts.len(), "{all:#?}");
    for (told, start) in all.iter().zip(starts) {
        assert!(told.starts_with(start), "{told}\n{start}");
    }
    let mut commands = 0;
    for one in &all {
        let Some(command) = one.split("end it with `tyr ").nth(1) else {
            assert!(one.contains("on line "), "{one}");
            continue;
        };
        commands += 1;
        let d = project(&files);
        let args = words(command.trim_end_matches('`'));
        // What is left to say stands for something that is there.
        let args: Vec<String> = (args.into_iter())
            .map(|a| a.replace("PATH", "b.md").replace("#ANCHOR", "#a"))
            .collect();
        let r = tyr(
            d.path(),
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let left: Vec<String> = told(d.path());
        assert_eq!(left.len(), all.len() - 1, "{args:?}: {left:#?}");
        let place = one.split(": ").next().unwrap();
        assert!(
            !left.iter().any(|l| l.starts_with(&format!("{place}: "))),
            "{left:#?}"
        );
        // Every other byte stays.
        for (f, was) in &files {
            let now = read(d.path(), f);
            let differ = was.lines().zip(now.lines()).filter(|(a, b)| a != b).count();
            assert_eq!(was.lines().count(), now.lines().count());
            assert_eq!(
                differ,
                usize::from(place.starts_with(&format!("{f}:"))),
                "{args:?}"
            );
        }
    }
    assert_eq!(commands, all.len() - 2, "{all:#?}");
    // `--fix` changes none.
    let before = read(d.path(), "a.md");
    tyr(d.path(), &["check", "--fix"]);
    assert_eq!(read(d.path(), "a.md"), before);
}

/// <tyr-item id="5b7e0a53-8f0c-4a41-9b1f-2f4f0d6f8a02" type="integrationtest">
/// A link that works on a code host or on a site, or that nobody can tell to lead nowhere, is not
/// called broken: anchors of HTML, explicit ids, both hosts' rules, equal headings, templates, a
/// bare word, a folder, a page made from a text beside it, lines of a file, paths out of the
/// project, definitions that no link uses, and links in code, a formula, a comment and tyr's tags.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_that_may_work_is_not_called_broken() {
    let there = [
        (
            "docs/b.md",
            "# B & C\n\n<a id=\"own\"></a>\n\n## Set up {#install}\n\n## Set up\n\n## Größe\n\n<h2 name=\"n\">In HTML</h2>\n\n- ## In a list\n",
        ),
        ("docs/t.md", "# T\n\n{% include 'more.md' %}\n"),
        ("docs/b.html.txt", ""),
        ("docs/made.md", "# M\n"),
        ("docs/two words.md", "# T\n"),
        ("docs/README.md", "# R\n"),
        ("src/x.rs", "fn main() {}\n"),
        ("nested/tyr-model.yaml", "items:\n  - name: req\n"),
        ("nested/n.md", "# N\n"),
        // A link to a file, as git writes it where it makes none.
        ("docs/w.md", "b.md"),
        ("docs/bom.md", "\u{feff}# Bom ![CI](b.svg)\n"),
        ("docs/sub/.git", "gitdir: ../../.git/modules/sub\n"),
    ];
    for address in [
        "b.md#own",
        "b.md#install",
        "b.md#set-up",
        "b.md#set-up-1",
        "b.md#b--c",
        "b.md#b-c",
        "b.md#gr%C3%B6%C3%9Fe",
        "b.md#größe",
        "b.md#Größe",
        "b.md#in-html",
        "b.md#n",
        "b.md#in-a-list",
        "b.md#top",
        "b.md#:~:text=Set",
        "b.md#user-content-own",
        "b.md?plain=1",
        "t.md#anything",
        "made.html",
        "made.html#x",
        "index.html",
        "word",
        "fix(core)",
        "../src",
        "../src/",
        "gone",
        "v1.2",
        "../src/x.rs#L1-L4",
        "../src/x.rs#main",
        "../../out.md",
        "/root/x.md",
        "https://x.org/a.md",
        "ftp:x.md",
        "mailto:x@example.org",
        "{{ url }}/x.md",
        "%7B%7Burl%7D%7D/x.md",
        "${base}/x.md",
        "two%20words.md",
        "<two words.md>",
        "../nested/n.md#x",
        ".hidden/x.md",
        "tel:1.md",
        "#a",
        "#lamp-1",
        "",
        "#",
        "*.md",
        "with space.md",
        "./b.md",
        "../docs/./b.md",
        "bom.md#bom-",
        "sub/x.md",
        "w.md#install",
        "w.md#nothing",
    ] {
        let d = with(&format!("[x]({address})"), &there);
        assert_eq!(told(d.path()), [""; 0], "{address}");
    }
    for text in [
        "`[x](gone.md)`",
        "```\n[x](gone.md)\n```",
        "$[x](gone.md)$",
        "<!-- [x](gone.md) -->",
        "[unused]: gone.md",
        "\\[x](gone.md)",
        "- a\n  - b\n\n  c\n\n      [x](gone.md)",
        "<tyr-ref to=\"L-1\">[L-1](gone.md)</tyr-ref>",
    ] {
        let d = with(text, &there);
        assert_eq!(told(d.path()), [""; 0], "{text}");
    }
    // A submodule that is not checked out is an empty folder.
    let d = with("[x](empty/x.md) [y](full/x.md)", &[("docs/full/a.txt", "")]);
    std::fs::create_dir(d.path().join("docs/empty")).unwrap();
    let only = told(d.path());
    assert_eq!(only.len(), 1, "{only:?}");
    assert!(only[0].contains("full/x.md"), "{only:?}");
    // What stands beside them is told.
    let d = with("[x](b.md#nothing) [y](gone.html) [z](../src/y.rs)", &there);
    assert_eq!(told(d.path()).len(), 3, "{:?}", told(d.path()));
}

/// <tyr-item id="0c9f7d1e-3a5b-4c86-8e27-6d5b1a9c4e03" type="integrationtest">
/// Only documents that hold items are looked at: a link that leads nowhere in a Markdown file
/// without items, and in the comment of a source file, is not told, while a document's link to such
/// a file is judged by that file's headings. The model's words say so, and without the key nothing
/// is told or said.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// <tyr-link type="verifies" target="13140b9d-c4c2-4f8b-ab10-c4906235a050"></tyr-link>
/// </tyr-item>
#[test]
fn only_documents_with_items_are_looked_at() {
    let files = [
        ("README.md", "# R\n\n[x](gone.md) [y](#nowhere)\n"),
        (
            "list.md",
            "# L\n\n<tyr-ref to=\"L-1\"></tyr-ref> [x](gone.md)\n",
        ),
    ];
    let d = with("[r](../README.md#r) [s](../README.md#s)", &files);
    let all = told(d.path());
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(
        all[0].starts_with("docs/a.md:3:21: the link ../README.md#s"),
        "{all:?}"
    );
    let model = tyr(d.path(), &["model"]).stdout;
    let says = "broken links: check warns about links that lead nowhere, in Markdown files that hold items and in no other\n";
    assert!(model.contains(says), "{model}");
    let json = |d: &std::path::Path| tyr(d, &["model", "--format", "json"]).json();
    assert_eq!(json(d.path())["broken_links"], "warn");
    change(d.path(), "tyr-model.yaml", "broken_links: warn\n", "");
    assert_eq!(told(d.path()), [""; 0]);
    assert!(!tyr(d.path(), &["model"]).stdout.contains("broken"));
    assert!(json(d.path()).get("broken_links").is_none());
    // Another value is refused with the one there is.
    change(
        d.path(),
        "tyr-model.yaml",
        "id: t/lamp\n",
        "id: t/lamp\nbroken_links: fix\n",
    );
    let r = tyr(d.path(), &["check"]);
    let why = "broken_links: 'fix' is not one of warn (leave it out to not look";
    assert!(r.code == 2 && r.stderr.contains(why), "{}", r.stderr);
}

/// <tyr-item id="7a40b1d9-62ce-4f1a-b5c3-1e8d0f7b2a04" type="integrationtest">
/// The report does not depend on the copy or the system: a name in other capitals is told
/// everywhere, one that an ignore file leaves out never, there or not; nor is a file that a sparse
/// checkout leaves out, or one in a nested repository.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// </tyr-item>
#[test]
fn the_same_links_are_told_in_every_copy() {
    let text = concat!(
        "[c](B.md) [d](../Docs/b.md#b)\n\n",
        "[i](../build/api.md#x) [j](../build/deep/y.md) [g](z.gen.md) [k](../out/z.gen.md) [n](kept.gen.md)\n\n",
        "[s](../left/out.md#x) [t](../left/none.md) [m](../sub/x.md#x)",
    );
    let files = [
        ("docs/b.md", "# B\n"),
        ("left/out.md", "# O\n"),
        (".gitignore", "/build/\n*.gen.md\n!kept.gen.md\n"),
    ];
    let d = with(text, &files);
    change(
        d.path(),
        "tyr-model.yaml",
        "id: t/lamp\n",
        "id: t/lamp\nvcs: git\n",
    );
    if !git(d.path(), &["init", "-q"]) {
        return;
    }
    let git = |args: &[&str]| assert!(git(d.path(), args), "{args:?}");
    git(&["add", "-A"]);
    let link = "160000,1111111111111111111111111111111111111111,sub";
    git(&["update-index", "--add", "--cacheinfo", link]);
    git(&["commit", "-q", "-m", "a"]);
    let all = told(d.path());
    let starts = [
        "docs/a.md:3:1: the link B.md leads nowhere on systems that tell capitals from small letters: the file is written docs/b.md; mend it with `tyr doc docs/a.md --line 3 --replace '(B.md)' --with '(b.md)'`",
        "docs/a.md:3:11: the link ../Docs/b.md#b leads nowhere on systems",
        "docs/a.md:5:83: the link kept.gen.md leads",
        "docs/a.md:7:1: the link ../left/out.md#x leads",
        "docs/a.md:7:23: the link ../left/none.md leads",
    ];
    assert_eq!(all.len(), starts.len(), "{all:#?}");
    for (told, start) in all.iter().zip(starts) {
        let start = tyr_core::shell::commands_here(start);
        assert!(told.starts_with(&start), "{told}\n{start}");
    }
    // Built here, and the nested repository there: the same.
    write_file(d.path(), "build/api.md", "# Api\n");
    write_file(d.path(), "docs/z.gen.md", "# Z\n");
    write_file(d.path(), "sub/x.md", "# X\n");
    assert_eq!(told(d.path()), all);
    // Left out by a sparse checkout: what is not known is not told, what is in no version is.
    git(&["config", "core.sparseCheckout", "true"]);
    write_file(d.path(), ".git/info/sparse-checkout", "/*\n!/left/\n");
    git(&["read-tree", "-mu", "HEAD"]);
    assert!(!d.path().join("left/out.md").exists());
    let sparse = told(d.path());
    assert_eq!(sparse[..3], all[..3]);
    assert_eq!(sparse[3..], all[4..], "{sparse:#?}");
}

/// <tyr-item id="3d6e9b42-1f58-4c07-a9d4-c2b80e5f7a05" type="integrationtest">
/// A report of another version judges its links by the files of that version: a heading renamed and
/// a picture deleted since then are there in it, and what they broke is new since that version,
/// told once, also when the project is in a folder of its repository, whose ignore files count, and
/// when an ignore file of the project changed. A line moved is no new finding.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// </tyr-item>
#[test]
fn links_are_judged_in_the_version_asked_for() {
    for ignore_files_differ in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let top = common::real_path(d.path());
        let p = top.join("app");
        write_file(&p, "tyr-model.yaml", &format!("vcs: git\n{MODEL}"));
        write_file(&top, ".gitignore", "*.built.md\n");
        let doc = |lead: &str| {
            let links = "[b](b.md#one) ![p](p.png) [x](x.built.md#x) [g](gone.md)";
            format!("# A\n\n{lead}{links}\n\n{}", item(1, "T."))
        };
        write_file(&p, "a.md", &doc(""));
        write_file(&p, "b.md", "# B\n\n## One\n");
        write_file(&p, "p.png", "");
        if !git(&top, &["init", "-q"]) {
            return;
        }
        let release = |tag: &str| {
            assert!(git(&top, &["add", "-A"]) && git(&top, &["commit", "-qm", tag]));
            assert!(git(&top, &["tag", tag]));
        };
        release("v1");
        write_file(&p, "a.md", &doc("New.\n\n"));
        write_file(&p, "b.md", "# B\n\n## Two\n");
        std::fs::remove_file(p.join("p.png")).unwrap();
        if ignore_files_differ {
            write_file(&p, ".tyrignore", "*.old.md\n");
        }
        release("v2");
        let told = |args: &[&str]| -> Vec<String> {
            let mut all = vec!["report", "--format", "json"];
            all.extend(args);
            let r = tyr(&p, &all);
            assert!(r.code < 2, "{}", r.stderr);
            let v = r.json();
            let list = match args.contains(&"--base") {
                true => &v["findings"]["introduced"],
                false => &v["open"]["findings"],
            };
            assert!(list["count"].is_u64(), "{v:#}");
            (list["rows"].as_array().into_iter().flatten())
                .filter(|f| f["code"] == "broken-link")
                .map(|f| {
                    let m = f["message"].as_str().unwrap();
                    let place = format!("{}:{}", f["file"].as_str().unwrap(), f["line"]);
                    format!("{place} {}", m.split([':', ';']).next().unwrap())
                })
                .collect()
        };
        let new = [
            "a.md:5 the link b.md#one leads nowhere",
            "a.md:5 the picture p.png is not there",
        ];
        let old = "the link gone.md leads nowhere";
        let now = [
            new[0].to_string(),
            new[1].to_string(),
            format!("a.md:5 {old}"),
        ];
        assert_eq!(told(&[]), now);
        assert_eq!(told(&["--head", "v2"]), now);
        assert_eq!(told(&["--head", "v1"]), [format!("a.md:3 {old}")]);
        assert_eq!(told(&["--base", "v1"]), new);
        assert_eq!(told(&["--base", "v1", "--head", "v2"]), new);
        assert_eq!(told(&["--base", "v2"]), [""; 0]);
    }
}

/// <tyr-item id="b7c9e2f4-6d18-4a35-9e0b-2f4a7c1d8e60" type="integrationtest">
/// Where no command can change a broken link alone, the message names the line its address is on,
/// also when the link starts above it and in an item in a quote, where tyr refuses an edit; the
/// column is counted without a byte order mark. A name with an apostrophe is quoted so that the
/// command reads the same over MCP.
/// <tyr-link type="verifies" target="03c3dcf4-cbe0-48ce-9213-a5bb83ea6a2c"></tyr-link>
/// </tyr-item>
#[test]
fn a_broken_link_no_command_changes_names_its_line() {
    let d = with("[y](\ngone.md)", &[]);
    let one = told(d.path());
    assert!(one[0].starts_with("docs/a.md:3:1: "), "{one:?}");
    assert!(one[0].ends_with("; change it on line 4"), "{one:?}");
    let d = project(&[]);
    let quoted: String = (item(1, "[z](gone.md)").lines())
        .map(|l| format!("> {l}\n"))
        .collect();
    write_file(d.path(), "a.md", &format!("# A\n\n{quoted}"));
    let one = told(d.path());
    assert!(one[0].ends_with("; change it on line 7"), "{one:?}");
    let d = project(&[]);
    let text = format!("\u{feff}[x](it's.md)\n\n{}", item(1, "T."));
    write_file(d.path(), "a.md", &text);
    let one = told(d.path());
    assert!(one[0].starts_with("a.md:1:1: "), "{one:?}");
    assert!(
        one[0].contains(&tyr_core::shell::command_here(
            "--replace \"(it's.md)\" --with '(PATH)'"
        )),
        "{one:?}"
    );
    // Two `%`, which `cmd.exe` could take for a variable.
    let text = text.replace("it's.md", "my%20old%20name.md");
    write_file(d.path(), "a.md", &text);
    let one = told(d.path());
    let command = "--replace '(my%20old%20name.md)' --with '(PATH)'";
    let command = tyr_core::shell::command_here(command);
    assert!(one[0].contains(&command), "{one:?}");
    assert!(!one[0].contains(tyr_core::shell::NOT_SHOWN), "{one:?}");
}

/// <tyr-item id="d3e8a1b5-90c7-4f26-8b4d-5e7f1a2c6d93" type="integrationtest">
/// A write says each link that leads nowhere because of it, also one to a place that another link
/// of the document named in vain before, and one written in the call that renames the heading.
/// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_names_another_link_to_the_same_place() {
    let d = with("[a](gone.md)\n\nText here.", &[]);
    let args = [
        "doc",
        "docs/a.md",
        "--line",
        "5",
        "--replace",
        "Text here.",
        "--with",
    ];
    let write = |with: &str| tyr(d.path(), &[&args[..], &[with]].concat()).stdout;
    let said = write("Text [n](gone.md) here.");
    assert_eq!(said.matches("[broken-link]").count(), 1, "{said}");
    assert!(said.contains("--line 5"), "{said}");

    let text = "[a](q.md#heat)\n\nText here.";
    let rename =
        serde_json::json!({"file": "docs/q.md", "replace": "## Heat", "with": "## Warmth"});
    let add = serde_json::json!({"file": "docs/a.md", "replace": "here", "with": "[z](q.md#heat)"});
    for (k, edits) in [[&rename, &add], [&add, &rename]].iter().enumerate() {
        let d = with(text, &[("docs/q.md", "# Q\n\n## Heat\n")]);
        let args: tyr_core::api::document::EditDocArgs =
            serde_json::from_value(serde_json::json!({ "edits": edits })).unwrap();
        let mut ws =
            tyr_core::api::Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        let r = tyr_core::api::document::run_edit_doc(&mut ws, &args).unwrap();
        let lost: Vec<usize> = r.links.iter().map(|l| l.line).collect();
        let found: Vec<&String> = r
            .findings
            .iter()
            .filter(|f| f.contains("[broken-link]"))
            .collect();
        let lines = |n: usize| {
            lost.contains(&n) as usize
                + found
                    .iter()
                    .filter(|f| f.contains(&format!("--line {n} ")))
                    .count()
        };
        assert_eq!((lines(3), lines(5)), (1, 1), "{k}: {lost:?} {found:?}");
    }
}
