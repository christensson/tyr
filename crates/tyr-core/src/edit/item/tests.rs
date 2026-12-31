use super::*;

const A: &str = "11111111-0000-4000-8000-00000000000a";
const N: &str = "22222222-0000-4000-8000-00000000000b";

fn model(dir: &Path) -> Model {
    let yaml = concat!(
        "files:\n",
        "  - {name: tex, extensions: [.tex], comments: {line: ['%']}}\n",
        "items:\n  - name: test\n",
    );
    Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
}

/// `<A` as the opening tag of the item [`A`], `>>` as the closing one.
fn tags(t: &str) -> String {
    t.replace("<A", &format!("<tyr-item id=\"{A}\" type=\"test\">"))
        .replace(">>", "</tyr-item>")
}

/// `text` as `file` with the new item [`N`] put at `place`, or why not; refused, the file is as
/// it was.
fn with_new(
    m: &Model,
    file: &str,
    text: &str,
    place: impl Fn(PathBuf) -> Placement,
) -> Result<String> {
    let path = m.root.join(file);
    std::fs::write(&path, text).unwrap();
    let new = NewItem {
        id: N.into(),
        item_type: "test",
        body: "New".into(),
        attr_fields: Vec::new(),
        node_fields: Vec::new(),
        links: Vec::new(),
    };
    let done = insert_item(m, &place(path.clone()), &new);
    let now = std::fs::read_to_string(&path).unwrap();
    if done.is_err() {
        assert_eq!(now, text, "{file}: refused, and written");
    }
    done.map(|_| now)
}

fn after(path: PathBuf) -> Placement {
    let id = A.to_string();
    Placement::After { path, id }
}

fn before(path: PathBuf) -> Placement {
    let id = A.to_string();
    Placement::Before { path, id }
}

/// <tyr-item id="5d0a7c1e-3b52-4f0e-9a64-1f1f0d6c7a21" type="unittest">
/// A new item next to one in a C macro is refused with the line that ends in a backslash and the
/// first line of that code, with LF and CRLF, and the file stays, as above the code on such a
/// line of a shell or Python file. Next to an item above the macro, below it or below the empty line that ends it,
/// below one that ended the command already, within one comment of several lines in it, after a backslash that ends a comment, a path or a
/// line of TeX, it is written.
/// <tyr-link type="verifies" target="11831052-6c0e-42fe-a203-a6630f3103bc"></tyr-link>
/// </tyr-item>
#[test]
fn no_item_ends_a_macro() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    let inside = "int z;\n#define M(x) \\\n  a(x); \\\n  /* <A x >> */ \\\n  b(x)\nint y;\n";
    type Place = fn(PathBuf) -> Placement;
    let (a, b): (Place, Place) = (after, before);
    for (file, text, place, line, first) in [
        ("a.c", inside, a, 4, 2),
        ("a.c", inside, b, 3, 2),
        ("a.h", inside, a, 4, 2),
        ("a.c", "#define M \\\n  /* <A x >> */ \\ \n  b\n", a, 2, 1),
        (
            "a.c",
            "int z;\n#define M \\\n  /* <A x\n   * >> */ \\\n  b\n",
            a,
            4,
            2,
        ),
    ] {
        for nl in ["\n", "\r\n"] {
            let text = tags(text).replace('\n', nl);
            let e = with_new(&m, file, &text, place).unwrap_err().to_string();
            let said = [
                format!("(line {line} of {file} ends in \\)"),
                format!("`line` {first}"),
            ];
            assert!(said.iter().all(|s| e.contains(s)), "{text}: {e}");
        }
    }
    for (file, text, place) in [
        ("a.c", "#define M \\\n  b\n// <A x >>\nint y;\n", a),
        ("a.c", "#define M \\\n  b\n// <A x >>\nint y;\n", b),
        ("a.c", "// <A x >>\n#define M \\\n  b\n", a),
        ("a.c", "#define M \\\n  b \\\n\n// <A x >>\nint y;\n", b),
        (
            "a.c",
            "#define M \\\n  /*\n   * <A x >>\n   */ \\\n  b\n",
            a,
        ),
        (
            "a.c",
            "#define M \\\n  /*\n   * <A x >>\n   */ \\\n  b\n",
            b,
        ),
        ("a.c", "#define M \\\n  f() /* <A x >> */ \\\n\nint y;\n", a),
        // It ended the command before.
        ("a.sh", "run a \\\n# <A x >>\nb\n", b),
        ("a.py", "# C:\\\n# <A x >>\ny = 1\n", b),
        ("a.yaml", "dir: C:\\out\\\n# <A x >>\nb: 1\n", b),
        ("a.tex", "a & b \\\\\n% <A x >>\nc & d\n", b),
    ] {
        for nl in ["\n", "\r\n"] {
            let text = tags(text).replace('\n', nl);
            let now = with_new(&m, file, &text, place).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert!(now.contains(N), "{now}");
        }
    }
    let at = |line| {
        move |path| Placement::AtLine {
            path,
            line,
            code: None,
        }
    };
    for (file, text) in [("a.sh", "a \\\n  b\n"), ("a.py", "x = 1 \\\n  + 2\n")] {
        let e = with_new(&m, file, text, at(2)).unwrap_err();
        assert!(e.to_string().contains("ends in \\"), "{file}: {e}");
    }
    for (file, text) in [
        ("a.sh", "a\n\\cp -f a b\n"),
        ("a.ts", "x = [\n  \"a\",\n];\n"),
        ("a.tex", "a & b \\\\\nc\n"),
        ("a.yml", "a: C:\\o\\\nb: 1\n"),
    ] {
        assert!(with_new(&m, file, text, at(2)).is_ok(), "{file}");
    }
}

/// <tyr-item id="c4a86d1f-7f0b-4b0a-9f57-52a1b9b0c7e4" type="unittest">
/// In a YAML file a new item goes above a line, next to an item and to the end only where a reader
/// of YAML then reads the values as before: refused in a block text, in open quotes and in a
/// value over two lines, with the line and why; written between a list's entries, above a key,
/// below a text that keeps its blank lines and in a file with a quote that nothing closes. An
/// item in a `run: |` is changed and linked.
/// <tyr-link type="verifies" target="11831052-6c0e-42fe-a203-a6630f3103bc"></tyr-link>
/// </tyr-item>
#[test]
fn no_item_goes_into_a_yaml_text() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    let values = |t: &str| serde_saphyr::from_str::<serde_json::Value>(t).ok();
    let run = tags("run: |\n  ls\n  # <A x >>\n  cd\nb: 1\n");
    for (text, line, why) in [
        (run.as_str(), Some(2), "a block text"),
        (&run, None, "a block text"),
        ("a: >\n  x\n  y\n", Some(3), "a block text"),
        ("a: 'x\n  y'\n", Some(2), "quotes"),
        ("a: \"x\n\n  y\"\n", Some(3), "quotes"),
        ("a: foo\n  bar\n", Some(2), "a value"),
        ("- [a\n  b]\n", Some(2), "a value"),
    ] {
        for nl in ["\n", "\r\n"] {
            let text = text.replace('\n', nl);
            let place = |path: PathBuf| match line {
                Some(line) => Placement::AtLine {
                    path,
                    line,
                    code: None,
                },
                None => after(path),
            };
            let e = with_new(&m, "a.yml", &text, place).unwrap_err().to_string();
            assert!(e.contains("inside a text of") && e.contains(why), "{e}");
            assert!(
                line.is_none_or(|l| e.contains(&format!("line {l} of a.yml"))),
                "{e}"
            );
        }
    }
    let above = tags("# <A x >>\na: |\n  b\nc: 1\n");
    for (text, line) in [
        ("a: [1,\n  2]\n", Some(2)),
        ("a:\n  - foo\n  - bar\n", Some(3)),
        ("a: don't\nb: |\n  x\nc: 1\n", Some(4)),
        ("a: don't\nb: |\n  x\nc: 1\n", Some(2)),
        ("a: [\n  \"b\",\n  'c'\n  ]\n", Some(3)),
        ("\"a\": 1\n\"b\": 2\n", Some(2)),
        ("a: |+\n  x\n", None),
        ("a: |\n  x\n\n", None),
        ("a: foo\n  bar\n", None),
        (&above, Some(2)),
    ] {
        for (bom, nl) in [("", "\n"), ("", "\r\n"), ("\u{feff}", "\n")] {
            let text = format!("{bom}{}", text.replace('\n', nl));
            let place = |path: PathBuf| match line {
                Some(line) => Placement::AtLine {
                    path,
                    line,
                    code: None,
                },
                None => Placement::Append(path),
            };
            let now = with_new(&m, "a.yml", &text, place).unwrap();
            assert!(values(&text).is_some());
            assert_eq!(values(&now), values(&text), "{now}");
            assert_eq!(now.starts_with(bom), text.starts_with(bom));
            assert_eq!(
                now.matches("\r\n").count(),
                if nl == "\n" {
                    0
                } else {
                    now.matches('\n').count()
                }
            );
        }
    }
    // Not YAML: a quote that nothing closes hides nothing.
    let open = "a: \"x\nb: 1\n";
    let end = |path| Placement::AtLine {
        path,
        line: 2,
        code: None,
    };
    assert!(with_new(&m, "a.yml", open, end).is_ok());

    let path = m.root.join("a.yml");
    std::fs::write(&path, &run).unwrap();
    assert!(set_field(&m, &path, A, "status", Some("x"), false).unwrap());
    add_link(&m, &path, A, "verifies", N).unwrap();
    let now = std::fs::read_to_string(&path).unwrap();
    assert!(now.starts_with("run: |\n  ls\n  # <tyr-item") && now.ends_with("\n  cd\nb: 1\n"));
    assert!(now.contains("status=\"x\"") && now.contains(N), "{now}");
}
