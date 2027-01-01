//! The tests of the model: what `tyr-model.yaml` may say and what is read from it.

use super::*;

fn load(text: &str) -> Result<Model> {
    Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
}

/// <tyr-item id="e2b7c4a9-3f1d-4c68-a05e-9d8b6f2e1c47" type="unittest">
/// `text` and `markdown` fields keep a value's line breaks, without trailing space,
/// blank lines at the ends or shared indentation; the model refuses one that is unique,
/// a document's, or placed in a layout's margin.
/// <tyr-link type="verifies" target="facde0d9-ebe5-428a-b4e6-bf24f666afb5"></tyr-link>
/// </tyr-item>
#[test]
fn fields_of_several_lines() {
    let m = load(concat!(
        "items:\n  - name: a\n    fields:\n",
        "      - {name: why, type: markdown}\n",
        "      - {name: notes, type: text}\n",
        "layouts:\n  - name: x\n    items:\n      a: {after: [why, notes]}\n",
    ))
    .unwrap();
    let t = m.item_type("a").unwrap();
    let why = t.field("why").unwrap();
    assert_eq!(why.kind.describe(), "markdown (several lines)");
    assert_eq!(
        why.parse("\r\n\n    first   \r\n\n\n      - indented\n    last\n\n")
            .unwrap(),
        serde_json::json!("first\n\n  - indented\nlast")
    );
    assert_eq!(
        why.apply(FieldOp::Set, None, "  \n \n").unwrap(),
        None,
        "a value of blank lines removes the field"
    );
    assert_eq!(
        t.field("notes").unwrap().kind.describe(),
        "text (several lines)"
    );

    let err = |text: &str| load(text).unwrap_err().to_string();
    let e =
        err("items:\n  - name: a\n    fields:\n      - {name: why, type: text, unique: true}\n");
    assert!(
        e.contains("a text field holds several lines; it cannot be unique"),
        "{e}"
    );
    let e = err("items:\n  - name: a\ndocuments:\n  fields:\n    - {name: why, type: markdown}\n");
    assert!(
        e.contains("documents field 'why': a document's fields are attributes"),
        "{e}"
    );
    let e = err(concat!(
        "items:\n  - name: a\n    fields:\n      - {name: why, type: markdown}\n",
        "layouts:\n  - name: x\n    items:\n      a: {right: [why]}\n",
    ));
    assert!(
        e.contains("right: 'why' holds several lines: place it before or after the text"),
        "{e}"
    );
}

/// <tyr-item id="f8bbafdb-c634-4b7b-9a89-b0b729c31f65" type="unittest">
/// Layouts: an unknown item type, a field no type has for `"*"`, a bad glob and a name
/// used twice are refused; the built-in id, type, file and line are accepted as fields
/// are, and found in any place; paths pick the first matching layout.
/// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
/// </tyr-item>
#[test]
fn layouts() {
    let base = "items:\n  - name: a\n    fields:\n      - {name: k, type: string}\n";
    let err = |l: &str| {
        load(&format!("{base}layouts:\n{l}"))
            .unwrap_err()
            .to_string()
    };
    assert!(
        err("  - name: x\n    items:\n      b: {left: [k]}\n")
            .contains("layouts 'x': unknown item type 'b'")
    );
    assert!(
        err("  - name: x\n    items:\n      \"*\": {after: [z]}\n")
            .contains("'z' is not a field of any item type")
    );
    assert!(err("  - name: x\n    paths: ['a[']\n").contains("invalid path glob"));
    assert!(err("  - name: x\n  - name: x\n").contains("layouts 'x': defined twice"));
    assert!(err("  - name: x\n    items:\n      a: {middle: [k]}\n").contains("middle"));
    assert!(
        err("  - name: x\n    items:\n      a: {left: [nope]}\n")
            .contains("'nope' is not a field of 'a' (nor one of key, id, type, file, line)")
    );
    let m = load(&format!(
        "{base}layouts:\n  - name: x\n    items:\n      a: {{before: [id, type], left: [file, line]}}\n      \"*\": {{after: [id]}}\n"
    ))
    .unwrap();
    let a = m.item_layout(&LayoutChoice::Tag("x".into()), &m, "a");
    assert_eq!(a.before, ["id", "type"]);
    assert!(a.names("id") && a.names("line") && !a.names("k"));
    let m = load(&format!(
        "{base}layouts:\n  - name: x\n    paths: [docs/**]\n  - name: y\n    paths: ['**']\n"
    ))
    .unwrap();
    assert_eq!(
        m.layout_choice("docs/a.md", None),
        LayoutChoice::Paths("x".into())
    );
    assert_eq!(
        m.layout_choice("b.md", None),
        LayoutChoice::Paths("y".into())
    );
    assert_eq!(
        m.layout_choice("b.md", Some("x")),
        LayoutChoice::Tag("x".into())
    );
    assert_eq!(
        m.layout_choice("b.md", Some("nope")),
        LayoutChoice::Paths("y".into())
    );
}

/// <tyr-item id="6b0f3e9a-2c5d-4a7e-9f1b-8d4c2e6a0f93" type="unittest">
/// Link rules of one name that disagree on `review` are refused, naming the link; rules
/// of one name that agree are accepted.
/// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
/// </tyr-item>
#[test]
fn rules_of_one_name_agree_on_review() {
    let base = "items:\n  - name: a\n  - name: b\n  - name: c\nlinks:\n";
    let load = |links: &str| {
        Model::from_str(
            &format!("{base}{links}"),
            Path::new("/proj"),
            Path::new("/proj/tyr-model.yaml"),
        )
    };
    let e = load(
        "  - {name: refines, from: a, to: b, review: true}\n  - {name: refines, from: b, to: c}\n",
    )
    .err()
    .unwrap()
    .message;
    assert!(
        e.contains("links 'refines': its rules disagree on `review`"),
        "{e}"
    );
    assert!(load("  - {name: refines, from: a, to: b, review: true}\n  - {name: refines, from: b, to: c, review: true}\n").is_ok());
}

/// <tyr-item id="8e2d5c1a-4b7f-4d9e-a3c6-1f0b9e8d7a52" type="unittest">
/// Model validation reports every problem in one run, and leaves out the errors that
/// only say a broken item type is unknown.
/// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
/// </tyr-item>
#[test]
fn every_model_problem_at_once() {
    let text = "items:
  - name: a
    files: [nope]
  - name: b
    fields: [{name: k, type: wat}]
links:
  - {name: x, from: a, to: b}
  - {name: y, from: c, to: b}
vcs: svn
";
    let e = Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml"))
        .err()
        .unwrap()
        .message;
    assert!(e.starts_with("4 problems:"), "{e}");
    for want in [
        "unknown file type 'nope'",
        "unknown type 'wat'",
        "unknown item type 'c'",
        "vcs:",
    ] {
        assert!(e.contains(want), "{want}: {e}");
    }
    assert!(!e.contains("unknown item type 'a'"), "{e}");
}

/// <tyr-item id="c38d8407-ef56-4b1f-b4f3-e55d45cbca98" type="unittest">
/// The JSON Schema of the model file describes every key of every object, covers the
/// keys the loader accepts (a key it lacks is refused by the loader too), and documents
/// external item types and key numbering.
/// <tyr-link type="verifies" target="c8780942-eb32-4a32-92d7-b1e92b21a086"></tyr-link>
/// </tyr-item>
#[test]
fn file_schema_describes_every_key() {
    let schema = file_schema();
    let mut objects = vec![("model".to_string(), schema.clone())];
    for (name, def) in schema["$defs"].as_object().unwrap() {
        objects.push((name.clone(), def.clone()));
    }
    let mut keys = 0;
    for (name, obj) in &objects {
        let Some(props) = obj["properties"].as_object() else {
            continue;
        };
        assert_eq!(obj["additionalProperties"], false, "{name}");
        for (key, p) in props {
            let d = p["description"].as_str().unwrap_or_default();
            assert!(!d.is_empty(), "{name}.{key} has no description");
            keys += 1;
        }
    }
    assert!(keys > 50, "{keys}");
    let all = schema.to_string();
    for needle in [
        "<project id>:<type>",
        "SW-BRK-#",
        "require_incoming",
        "review",
    ] {
        assert!(all.contains(needle), "{needle}");
    }
    // Every top-level key of the schema loads, and one it lacks does not.
    for key in schema["properties"].as_object().unwrap().keys() {
        let text = match key.as_str() {
            "id" => "id: a/b\n".to_string(),
            "vcs" => "vcs: none\n".to_string(),
            "name" | "description" | "author" => format!("{key}: x\n"),
            "version" => "version: 1\n".to_string(),
            "write_results" => "write_results: false\n".to_string(),
            "link_text" => "link_text: true\n".to_string(),
            "plain_keys" => "plain_keys: warn\n".to_string(),
            "broken_links" => "broken_links: warn\n".to_string(),
            "line_width" => "line_width: 80\n".to_string(),
            "documents" => "documents: {fields: []}\n".to_string(),
            "display" => "display: {names: title}\n".to_string(),
            "items" => String::new(),
            other => format!("{other}: []\n"),
        };
        let text = format!("{text}items:\n  - name: x\n");
        load(&text).unwrap_or_else(|e| panic!("{key}: {e}"));
    }
    assert!(load("frobnicate: 1\nitems:\n  - name: x\n").is_err());
}

/// <tyr-item id="dfaf4cdd-b44c-4628-8802-ba2d24261903" type="unittest">
/// The starter model written by `tyr init` loads; `required_words` is validated.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
/// </tyr-item>
#[test]
fn starter_model_is_valid() {
    let m = load(STARTER_MODEL).unwrap();
    assert_eq!(m.items.len(), 3);
    assert_eq!(m.links_between("sw_req", "sys_req"), vec!["refines"]);
    assert!(m.links_between("sys_req", "sw_req").is_empty());
    assert!(m.item_type("sw_req").unwrap().field("key").unwrap().unique);
    assert_eq!(
        m.item_type("sw_req").unwrap().required_words,
        ["shall", "should", "must"]
    );
    let e = load("items:\n  - name: a\n    required_words: []\n").unwrap_err();
    assert!(e.to_string().contains("give at least one word"), "{e}");
    let e = load("items:\n  - name: a\n    required_words: [shall not]\n").unwrap_err();
    assert!(e.to_string().contains("not a single word"), "{e}");
}

/// <tyr-item id="9c101e15-2688-4bbb-ac05-bbbf35519984" type="unittest">
/// The wording rules load, forbidden phrases kept as written, and the model refuses empty
/// lists, an entry without a word,
/// and `one_requirement` without `required_words`; the starter lists forbidden words.
/// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
/// </tyr-item>
#[test]
fn wording_rules_load() {
    let m = load(STARTER_MODEL).unwrap();
    assert!(
        m.item_type("sys_req")
            .unwrap()
            .forbidden_words
            .contains(&"easily".into())
    );
    let m = load(concat!(
        "items:\n  - name: a\n    required_words: [shall]\n",
        "    forbidden_words: [Easily, \"as  appropriate\", user-friendly]\n",
        "    required_paragraphs: [\" Acceptance: \"]\n    one_requirement: true\n",
    ))
    .unwrap();
    let a = m.item_type("a").unwrap();
    assert_eq!(
        a.forbidden_words,
        ["Easily", "as  appropriate", "user-friendly"]
    );
    assert_eq!(a.required_paragraphs, ["Acceptance:"]);
    assert!(a.one_requirement);
    for (yaml, says) in [
        ("forbidden_words: []", "give at least one word"),
        ("forbidden_words: [\"...\"]", "has no word in it"),
        ("required_paragraphs: []", "give at least one start"),
        ("required_paragraphs: [\" \"]", "is not the start of a line"),
        (
            "one_requirement: true",
            "one_requirement needs required_words",
        ),
    ] {
        let e = load(&format!("items:\n  - name: a\n    {yaml}\n")).unwrap_err();
        assert!(e.to_string().contains(says), "{yaml}: {e}");
    }
}

/// <tyr-item id="dff09428-2880-4a3f-97f8-db6be96bbef8" type="unittest">
/// Built-in file types exist and a model entry overrides or extends them; an extension
/// a new file type declares is taken from the built-in that had it.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// </tyr-item>
#[test]
fn builtin_files_and_override() {
    let m = load(
        "files:\n  - name: cpp\n    syntax: cpp\n    extensions: [cu, .CC]\nitems:\n  - name: a\n",
    )
    .unwrap();
    assert_eq!(m.file_type("cpp").unwrap().extensions, vec![".cu", ".cc"]);
    assert_eq!(
        m.file_type_for(Path::new("x/y.MD")).unwrap().name,
        "markdown"
    );
    assert!(m.file_type_for(Path::new("x/y.cpp")).is_none());

    // An extension a new file type declares is taken from the built-in that had it.
    let m = load(
        "files:\n  - name: myinl\n    syntax: py\n    extensions: [.inl]\nitems:\n  - name: a\n",
    )
    .unwrap();
    assert_eq!(m.file_type_for(Path::new("y.inl")).unwrap().name, "myinl");
    assert_eq!(m.file_type_for(Path::new("y.ipp")).unwrap().name, "cpp");
}

/// <tyr-item id="bda9e5db-0c83-4b5d-83ce-06d340d42550" type="unittest">
/// A file type sets the comment style of new items with `comment:`; it must be one of
/// the format's styles, and documents have none.
/// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"></tyr-link>
/// </tyr-item>
#[test]
fn comment_style_setting() {
    let m = load("files:\n  - name: rust\n    comment: '///'\nitems:\n  - name: a\n").unwrap();
    let ft = m.file_type("rust").unwrap();
    assert_eq!(ft.comment.as_ref().unwrap().name(), "///");
    assert_eq!(ft.extensions, vec![".rs"]);
    let names: Vec<String> = ft
        .format
        .comment_styles()
        .iter()
        .map(|s| s.name().to_string())
        .collect();
    assert_eq!(names, ["//", "///", "//!", "/*", "/**", "/*!"]);
    assert!(m.file_type("cpp").unwrap().comment.is_none());

    let m = load(
        "files:\n  - name: css\n    extensions: [css]\n    comments: {block: [[\"/*\", \"*/\"]]}\n    comment: '/*'\nitems:\n  - name: a\n",
    )
    .unwrap();
    assert!(matches!(
        m.file_type("css").unwrap().comment,
        Some(CommentStyle::Block { star: true, .. })
    ));

    let e = load("files:\n  - name: py\n    comment: '//'\nitems:\n  - name: a\n")
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("unknown comment style '//' (expected one of: #)"),
        "{e}"
    );
    let e = load("files:\n  - name: markdown\n    comment: '#'\nitems:\n  - name: a\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("only applies to comment formats"), "{e}");
}

/// <tyr-item id="0d26772d-bfbd-4494-a486-3951107a04fe" type="unittest">
/// `title:` takes titles from a regex or a field; the item type's setting wins over the
/// file type's, a source that finds nothing falls back to the format, and mistakes are
/// model errors.
/// <tyr-link type="verifies" target="b9200e18-02dc-49a5-954d-1a727beb29ca"></tyr-link>
/// </tyr-item>
#[test]
fn title_sources() {
    let m = load(
        "files:\n  - name: markdown\n    title: {regex: '^Summary:\\s*(?P<title>.+)$'}\nitems:\n  - name: req\n    fields:\n      - {name: name, type: string}\n  - name: hazard\n    title: {field: name}\n    fields:\n      - {name: name, type: string}\n  - name: t\n    files: [rust]\n    title: {regex: '@brief (.+)'}\n",
    )
    .unwrap();
    let d = tempfile::tempdir().unwrap();
    let titles = |file: &str, text: &str| -> Vec<String> {
        let path = d.path().join(file);
        crate::scan::scan_text(&m, &path, file, text)
            .unwrap()
            .items
            .iter()
            .map(|i| i.title.clone())
            .collect()
    };
    let md = "<tyr-item id=\"a\" type=\"req\" name=\"N\">\n\n# Heading\n\nSummary:  The  summary\n\n</tyr-item>\n\
                  <tyr-item id=\"b\" type=\"req\">\n\n# Heading\n\n</tyr-item>\n\
                  <tyr-item id=\"c\" type=\"hazard\" name=\"Brake fails\">\n\nSummary: s\n\n</tyr-item>\n\
                  <tyr-item id=\"d\" type=\"hazard\">\n\n# Fallback\n\n</tyr-item>\n";
    assert_eq!(
        titles("r.md", md),
        ["The summary", "Heading", "Brake fails", "Fallback"]
    );
    let rs = "/// <tyr-item id=\"e\" type=\"t\">\n/// Runs. @brief Brief title\n/// </tyr-item>\n";
    assert_eq!(titles("t.rs", rs), ["Brief title"]);

    let err = |yaml: &str| load(yaml).unwrap_err().to_string();
    let e = err("items:\n  - name: a\n    title: {regex: '('}\n");
    assert!(e.contains("title: invalid regex"), "{e}");
    let e = err("items:\n  - name: a\n    title: {regex: 'no group'}\n");
    assert!(e.contains("needs a group"), "{e}");
    let e = err("items:\n  - name: a\n    title: {field: x}\n");
    assert!(e.contains("unknown field 'x'"), "{e}");
    let e = err("files:\n  - name: rust\n    title: {field: x}\nitems:\n  - name: a\n");
    assert!(e.contains("only allowed on item types"), "{e}");
    let e = err("items:\n  - name: a\n    title: {}\n");
    assert!(e.contains("either 'regex' or 'field'"), "{e}");
}

/// <tyr-item id="f7192825-c3a5-4c55-9377-b523c3be7d7e" type="unittest">
/// A model declares comment formats with `comments:`; mistakes are model errors.
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"></tyr-link>
/// </tyr-item>
#[test]
fn declared_comment_formats() {
    let m = load(
        "files:\n  - name: vhdl\n    extensions: [vhd]\n    comments: {line: [\"--\"], block: [[\"/*\", \"*/\"]], strings: ['\"', '\"\"\"']}\nitems:\n  - name: a\n",
    )
    .unwrap();
    let ft = m.file_type_for(Path::new("a.VHD")).unwrap();
    assert_eq!(ft.format.name(), "vhdl");
    assert_eq!(ft.layout().comment.unwrap().name(), "--");
    let spec = ft.format.comments().unwrap();
    assert_eq!(spec.strings.len(), 2);
    assert!(spec.block[0].star_continuation);
    let v = ft.format.views("x := \"-- <no>\"; -- <yes>\n");
    assert!(v.scan.contains("<yes>") && !v.scan.contains("<no>"));

    let err = |files: &str| {
        load(&format!("files:\n  - {files}\nitems:\n  - name: a\n"))
            .unwrap_err()
            .to_string()
    };
    assert!(
        err("{name: x, extensions: [.x], syntax: py, comments: {line: ['#']}}")
            .contains("not both")
    );
    assert!(err("{name: x, extensions: [.x], comments: {}}").contains("'line' and/or 'block'"));
    assert!(err("{name: x, extensions: [.x], comments: {line: ['']}}").contains("empty"));
    assert!(
        err("{name: x, extensions: [.x], comments: {line: ['#'], strings: [ab]}}")
            .contains("quote")
    );
    assert!(err("{name: x, extensions: [.x], comments: {line: ['#'], nope: 1}}").contains("nope"));
    let e = err("{name: x, extensions: [.x], syntax: cobol}");
    assert!(
        e.contains("unknown syntax 'cobol'") && e.contains("lua"),
        "{e}"
    );
    // Aliases and the new built-ins resolve.
    let m = load("files:\n  - {name: x, extensions: [.x], syntax: python}\nitems:\n  - name: a\n")
        .unwrap();
    assert_eq!(m.file_type("x").unwrap().format.name(), "py");
    assert_eq!(m.file_type("go").unwrap().extensions, vec![".go"]);
}

/// <tyr-item id="0a77d69d-daf8-4794-9d80-1e93f0286c1c" type="unittest">
/// Field values are parsed and validated per kind: ranges, enums (exactly, letter case
/// included, naming the value meant), patterns, and links written as title <url>,
/// [title](url) or the address alone, http and https only.
/// <tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"></tyr-link>
/// <tyr-link type="verifies" target="d9b4400a-fca1-413a-ac37-9f2eb8d19554"></tyr-link>
/// </tyr-item>
#[test]
fn field_kinds() {
    let m = load(
        r#"
field_types:
  - {name: key, type: pattern, regex: 'REQ-[A-Z]+-\d+'}
items:
  - name: a
    fields:
      - {name: k, type: key}
      - {name: n, type: {type: int, min: 1, max: 5}}
      - {name: f, type: float}
      - {name: b, type: bool}
      - {name: e, type: {type: enum, values: [x, y]}}
      - {name: n2, type: {type: enum, values: [1, 2, no]}}
      - {name: u, type: url}
      - {name: u2, type: {type: url}}
"#,
    )
    .unwrap();
    let it = m.item_type("a").unwrap();
    let p = |f: &str, v: &str| it.field(f).unwrap().kind.parse(v);
    assert!(p("k", "REQ-ABCD-10").is_ok());
    assert!(p("k", "REQ-10").is_err());
    assert!(p("k", "ABCD-10").is_err());
    assert!(p("k", "xREQ-ABCD-10").is_err());
    assert_eq!(p("n", "3").unwrap(), json!(3));
    assert!(p("n", "6").is_err());
    assert!(p("n", "x").is_err());
    assert_eq!(p("f", "1.5").unwrap(), json!(1.5));
    assert_eq!(p("b", "true").unwrap(), json!(true));
    assert!(p("b", "yes").is_err());
    assert!(p("e", "y").is_ok());
    assert!(p("e", "z").is_err());
    // Compared exactly, letter case included; the hint names the value meant.
    assert_eq!(
        p("e", "Y").unwrap_err(),
        "'Y' is not one of the allowed values: x, y; did you mean 'y'?"
    );
    assert!(p("n2", "2").is_ok());
    assert!(p("n2", "no").is_ok());

    // Links: title <url>, a Markdown link, <url> or a bare address; http(s) only.
    let iso = json!({"title": "ISO 26262", "url": "https://en.wikipedia.org/wiki/ISO_26262"});
    assert_eq!(
        p("u", "ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262>").unwrap(),
        iso
    );
    assert_eq!(
        p(
            "u2",
            " [ISO 26262](https://en.wikipedia.org/wiki/ISO_26262) "
        )
        .unwrap(),
        iso
    );
    let bare = json!({"title": "http://x.org/a?b=1#c", "url": "http://x.org/a?b=1#c"});
    assert_eq!(p("u", "http://x.org/a?b=1#c").unwrap(), bare);
    assert_eq!(p("u", "<http://x.org/a?b=1#c>").unwrap(), bare);
    for bad in [
        "see ISO 26262",
        "www.iso.org",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "x <ftp://host/file>",
        "https://",
        "https://exa mple.com",
        "intro [ISO](https://iso.org) more",
        "[ISO](https://iso.org) more",
        "[ISO](not a url)",
    ] {
        let e = p("u", bad).unwrap_err();
        assert!(e.contains("is not a link"), "{bad}: {e}");
    }
    // The text form is the written form; the model describes the type as url.
    let link = WebLink::from_json(&iso).unwrap();
    assert_eq!(
        link.text(),
        "ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262>"
    );
    assert_eq!(crate::graph::value_text(&bare), "http://x.org/a?b=1#c");
    assert_eq!(
        it.field("u").unwrap().kind.to_json(),
        json!({"type": "url"})
    );
    assert!(it.field("u").unwrap().kind.describe().starts_with("url"));
    // A field type of its own cannot be called url.
    let e = load("field_types:\n  - {name: url, type: string}\nitems:\n  - name: a\n").unwrap_err();
    assert!(e.to_string().contains("built-in type name"), "{e}");
}

/// <tyr-item id="3f59caaf-8a5c-4d4e-927d-f125eef4601b" type="unittest">
/// A field type named as one of the nine built-in ones is refused, each by name, and all
/// that a field may name without a definition, or that needs parameters, are among them.
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn built_in_field_types_keep_their_names() {
    let names = [
        "string", "int", "float", "bool", "url", "text", "markdown", "enum", "pattern",
    ];
    assert_eq!(shared::BUILT_IN, names);
    for name in names {
        let own = format!(
            "field_types:\n  - {{name: {name}, type: enum, values: [a]}}\nitems:\n  - name: a\n"
        );
        let e = load(&own).unwrap_err().to_string();
        assert!(
            e.contains(&format!("field_types: '{name}' is a built-in type name")),
            "{name}: {e}"
        );
        let used = format!("items:\n  - name: a\n    fields: [{{name: f, type: {name}}}]\n");
        match load(&used) {
            Ok(_) => {}
            Err(e) => assert!(e.to_string().contains("needs parameters"), "{name}: {e}"),
        }
    }
    load("field_types:\n  - {name: texts, type: string}\nitems:\n  - name: a\n").unwrap();
}

/// <tyr-item id="e5a9d440-6668-46ab-aa6b-3aa90c827aa6" type="unittest">
/// Link rules name item types of a listed external project as targets, one type or
/// any; a rule without targets allows only this project's types; an unlisted project
/// and an external type as source are rejected.
/// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
/// </tyr-item>
#[test]
fn link_rules_with_external_types() {
    let head = "id: a\nexternals: [{id: org/b}, {id: c}]\nitems:\n  - name: req\n  - name: test\n";
    let m = load(&format!(
        "{head}links:\n  - {{name: satisfies, from: req, to: ['org/b:cus_req', req]}}\n  - {{name: uses, to: 'c:*'}}\n  - {{name: relates}}\n"
    ))
    .unwrap();
    assert_eq!(qualified("org/b", "cus_req"), "org/b:cus_req");
    assert_eq!(split_qualified("org/b:cus_req"), Some(("org/b", "cus_req")));
    assert_eq!(split_qualified("req"), None);
    let allowed = |from: &str, to: &str| m.links_between(from, to);
    assert_eq!(allowed("req", "org/b:cus_req"), ["satisfies"]);
    assert_eq!(allowed("req", "req"), ["satisfies", "relates"]);
    assert!(allowed("req", "org/b:other").is_empty());
    assert!(allowed("test", "org/b:cus_req").is_empty());
    assert_eq!(allowed("test", "c:anything"), ["uses"]);
    // `relates` has no targets: any type of this project, none of another.
    assert!(!m.links[2].allows_to("c:x") && m.links[2].allows_to("test"));
    assert_eq!(m.links[0].external_projects(), ["org/b"]);
    assert_eq!(m.default_link("req", "org/b:cus_req").unwrap(), "satisfies");
    assert_eq!(
        m.direction("satisfies", "req", "org/b:cus_req"),
        Direction::Up
    );

    let bad = |links: &str, want: &str| {
        let e = load(&format!("{head}links:\n{links}"))
            .unwrap_err()
            .to_string();
        assert!(e.contains(want), "{e}");
    };
    bad(
        "  - {name: l, to: 'zz:req'}\n",
        "'zz' is not listed under externals",
    );
    bad(
        "  - {name: l, from: 'org/b:cus_req'}\n",
        "takes its own item types only",
    );
    bad(
        "  - {name: l, to: 'org/b:not a name'}\n",
        "is not an item type name",
    );
    bad("  - {name: l, to: nope}\n", "unknown item type 'nope'");
}

/// <tyr-item id="b274ea28-7e81-4368-87e3-c3da071f4078" type="unittest">
/// `id` and `externals`: read and shown, `readonly`, `url` and `version` too; invalid or repeated ids, the
/// project itself as an external, externals without an own id and a `readonly` that is
/// no boolean are rejected; the starter model proposes the directory's name.
/// <tyr-link type="verifies" target="dc40fe3d-50aa-4978-bd26-0b6c7328ad53"></tyr-link>
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn project_id_and_externals() {
    let m = load("items:\n  - name: a\n").unwrap();
    assert_eq!((m.id.as_deref(), m.externals.len()), (None, 0));
    let m = load(
        "id: org/prod\nexternals:\n  - id: org/cust-reqs\n    path: ../cust\n    url: https://example.com/cust.git\n    version: v2.0\n  - {id: other.one, readonly: true}\nitems:\n  - name: a\n",
    )
    .unwrap();
    assert_eq!(m.id.as_deref(), Some("org/prod"));
    assert_eq!(
        m.externals,
        [
            ExternalDecl {
                id: "org/cust-reqs".into(),
                path: Some("../cust".into()),
                url: Some("https://example.com/cust.git".into()),
                version: Some("v2.0".into()),
                readonly: false,
            },
            ExternalDecl {
                id: "other.one".into(),
                path: None,
                url: None,
                version: None,
                readonly: true,
            },
        ]
    );
    assert_eq!(m.to_json()["id"], "org/prod");
    assert_eq!(m.to_json()["externals"][0]["path"], "../cust");
    assert_eq!(m.to_json()["externals"][0]["readonly"], false);
    assert_eq!(
        m.to_json()["externals"][0]["url"],
        "https://example.com/cust.git"
    );
    assert!(m.to_json()["externals"][1].get("url").is_none());
    assert_eq!(m.to_json()["externals"][0]["version"], "v2.0");
    assert!(m.to_json()["externals"][1].get("version").is_none());
    // As written, also where YAML reads a number; one word that names no more than it says.
    for (given, want) in [
        ("2.0", Some("2.0")),
        ("1234567", Some("1234567")),
        ("12e4567", Some("12e4567")),
        ("rel/2.0-rc1", Some("rel/2.0-rc1")),
        ("''", None),
        ("'-v2'", None),
        ("'v2 0'", None),
        ("'v2~1'", None),
        ("'HEAD@{1}'", None),
        ("'v1..v2'", None),
    ] {
        let r = load(&format!(
            "id: a\nexternals:\n  - {{id: b, version: {given}}}\nitems:\n  - name: a\n"
        ));
        match (r, want) {
            (Ok(m), Some(w)) => assert_eq!(m.externals[0].version.as_deref(), Some(w)),
            (Err(e), None) => assert!(
                e.message
                    .contains("externals 'b': 'version' must name a tag or a commit"),
                "{}",
                e.message
            ),
            (r, _) => panic!("{given}: {:?}", r.map(|m| m.externals)),
        }
    }
    for bad in ["''", "'two\\nlines'", "\"two\\nlines\""] {
        let r = load(&format!(
            "id: a\nexternals:\n  - {{id: b, url: {bad}}}\nitems:\n  - name: a\n"
        ));
        assert_eq!(r.is_err(), bad != "'two\\nlines'", "{bad}");
    }
    assert_eq!(m.to_json()["externals"][1]["readonly"], true);
    assert!(m.readonly_external("other.one") && !m.readonly_external("org/cust-reqs"));
    let d = m.describe();
    assert!(
        d.contains("id: org/prod")
            && d.contains(
                "org/cust-reqs  at ../cust  from https://example.com/cust.git  at version v2.0\n"
            )
            && d.contains("other.one  read-only from here\n"),
        "{d}"
    );
    let e = load("id: a\nexternals:\n  - {id: b, readonly: yes}\nitems:\n  - name: a\n")
        .err()
        .unwrap();
    assert!(e.message.contains("readonly"), "{}", e.message);

    let bad = |text: &str, want: &str| {
        let e = load(text).unwrap_err().to_string();
        assert!(e.contains(want), "{e}");
    };
    let items = "items:\n  - name: a\n";
    for id in ["Org/x", "a//b", "/a", "a b", "-a", ""] {
        bad(&format!("id: '{id}'\n{items}"), "not a valid project id");
    }
    bad(
        &format!("id: a\nexternals: [{{id: 'B'}}]\n{items}"),
        "not a valid project id",
    );
    bad(
        &format!("id: a\nexternals: [{{id: a}}]\n{items}"),
        "is this project itself",
    );
    bad(
        &format!("id: a\nexternals: [{{id: b}}, {{id: b}}]\n{items}"),
        "listed twice",
    );
    bad(
        &format!("externals: [{{id: b}}]\n{items}"),
        "needs an id of its own",
    );
    bad(
        &format!("id: a\nexternals: [{{id: b, path: ''}}]\n{items}"),
        "'path' is empty",
    );

    assert_eq!(
        project_id_from("My Project!").as_deref(),
        Some("my-project")
    );
    assert_eq!(
        project_id_from("tyr_core.v2").as_deref(),
        Some("tyr_core.v2")
    );
    assert_eq!(project_id_from("  ***  "), None);
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Brake System");
    std::fs::create_dir(&dir).unwrap();
    let text = starter_model(&dir, None);
    assert!(text.contains("\nid: brake-system\n"), "{text}");
    assert!(Model::from_str(&text, &dir, &dir.join("tyr-model.yaml")).is_ok());
}

/// <tyr-item id="929dd6bd-9784-4357-8f76-1d6d16e60b3c" type="unittest">
/// `line_width` on any file type: read, 0 for off, too small rejected, and shown.
/// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn line_width_setting() {
    let m = load("items:\n  - name: a\n").unwrap();
    assert_eq!(m.file_type("markdown").unwrap().line_width, None);
    let m = load(
        "files:\n  - {name: markdown, line_width: 100}\n  - {name: py, line_width: 0}\nitems:\n  - name: a\n",
    )
    .unwrap();
    assert_eq!(m.file_type("markdown").unwrap().line_width, Some(100));
    assert_eq!(m.file_type("py").unwrap().line_width, None);
    assert_eq!(m.to_json()["files"][0]["line_width"], 100);
    assert!(m.describe().contains("line width 100"), "{}", m.describe());
    let bad = "files:\n  - {name: cpp, line_width: 20}\nitems:\n  - name: a\n";
    assert!(load(bad).unwrap_err().to_string().contains("too small"));
}

/// <tyr-item id="384fa3da-044a-446e-9bb0-baf82012a1e4" type="unittest">
/// `anchors` on a Markdown file type: github by default, gitlab when set, shown, and
/// refused on other file types or with another value.
/// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
/// </tyr-item>
#[test]
fn anchors_setting() {
    let m = load("items:\n  - name: a\n").unwrap();
    assert_eq!(
        m.file_type("markdown").unwrap().anchors,
        AnchorStyle::Github
    );
    let m = load("files:\n  - {name: markdown, anchors: gitlab}\nitems:\n  - name: a\n").unwrap();
    assert_eq!(
        m.file_type("markdown").unwrap().anchors,
        AnchorStyle::Gitlab
    );
    assert_eq!(m.to_json()["files"][0]["anchors"], "gitlab");
    assert!(m.describe().contains("gitlab anchors"), "{}", m.describe());
    let err = |t: &str| load(t).unwrap_err().to_string();
    assert!(
        err("files:\n  - {name: py, anchors: github}\nitems:\n  - name: a\n")
            .contains("only applies to markdown")
    );
    assert!(
        err("files:\n  - {name: markdown, anchors: x}\nitems:\n  - name: a\n")
            .contains("expected github or gitlab")
    );
}

/// <tyr-item id="c7e1a9d3-4b6f-4e28-9a05-2d8f3b7c1e94" type="unittest">
/// The model's JSON leaves out keys at their default (but a link's direction) and names
/// the built-in file types no item type uses in `other_files` only; what is set stays.
/// <tyr-link type="verifies" target="a344d500-84f2-4726-95b0-42d107391ea1"></tyr-link>
/// </tyr-item>
#[test]
fn model_json_without_defaults() {
    let m = load(
        "items:\n  - name: a\n    files: [markdown]\n    fields:\n      - {name: k, type: string, unique: true}\n      - {name: s, type: string}\nlinks:\n  - {name: l, from: a, to: a, require_incoming: warn}\n",
    )
    .unwrap();
    let j = m.to_json();
    let files: Vec<&str> = j["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["markdown"]);
    assert!(
        j["other_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "rust")
    );
    assert_eq!(j["vcs"], "none");
    let k = &j["items"][0]["fields"][0];
    assert_eq!(
        (k["unique"].clone(), k.get("required")),
        (json!(true), None)
    );
    let s = &j["items"][0]["fields"][1];
    assert!(s.get("unique").is_none() && s.get("show").is_none() && s.get("suspect").is_none());
    assert!(j["items"][0].get("paths").is_none() && j["items"][0].get("template").is_none());
    let l = &j["links"][0];
    assert_eq!(l["require_incoming"], "warn");
    assert!(l.get("require_outgoing").is_none() && l.get("review").is_none());
    // A link's direction is always given: its default is not obvious.
    assert!(l["direction"] == "up" && j.get("externals").is_none());
}

/// <tyr-item id="78b0a5e9-2ebd-469b-9ba6-0191fb0745af" type="unittest">
/// The `tags` option of file types, and built-in overrides that inherit.
/// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn tag_styles() {
    let m = load("items:\n  - name: a\n").unwrap();
    assert_eq!(m.file_type("markdown").unwrap().tags, TagStyle::Fenced);
    // `visible`, the name before fences, means fenced.
    let m = load("files:\n  - {name: markdown, tags: visible}\nitems:\n  - name: a\n").unwrap();
    assert_eq!(m.file_type("markdown").unwrap().tags, TagStyle::Fenced);
    // Overriding a built-in inherits its syntax and extensions.
    let m = load("files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: a\n").unwrap();
    let md = m.file_type("markdown").unwrap();
    assert_eq!(md.tags, TagStyle::Hidden);
    assert_eq!(md.extensions, vec![".md"]);
    assert_eq!(m.to_json()["files"][0]["tags"], "hidden");
    for bad in [
        "files:\n  - {name: cpp, tags: hidden}\nitems:\n  - name: a\n",
        "files:\n  - {name: markdown, tags: shown}\nitems:\n  - name: a\n",
        "files:\n  - {name: notes, extensions: [.txt]}\nitems:\n  - name: a\n",
        "files:\n  - {name: notes, syntax: markdown}\nitems:\n  - name: a\n",
    ] {
        assert!(load(bad).is_err(), "{bad}");
    }
}

/// <tyr-item id="89555746-4495-497a-91bb-9d9bd4242567" type="unittest">
/// Invalid models are rejected with a message naming the problem.
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn rejects_bad_models() {
    let bad = [
        "items: []",
        "items:\n  - name: a\n    files: [nope]",
        "items:\n  - name: a\n    fields:\n      - {name: id, type: string}",
        "items:\n  - name: a\n    fields:\n      - {name: x, type: nope}",
        "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: enum}}",
        "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: int, min: 5, max: 1}}",
        "items:\n  - name: a\n    fields:\n      - {name: x, type: {type: pattern, regex: '('}}",
        "items:\n  - name: a\nlinks:\n  - {name: l, from: b}",
        "items:\n  - name: a\nlinks:\n  - {name: l, direction: sideways}",
        "items:\n  - name: a\n  - name: a",
        "items:\n  - name: a\nbogus: 1",
        "items:\n  - name: a\n    template: missing.j2",
    ];
    for b in bad {
        assert!(load(b).is_err(), "should be rejected: {b}");
    }
}

/// <tyr-item id="5b0e33c1-8f8e-4a57-9d55-2f6a3d1c7e40" type="unittest">
/// An item type named `any` is refused, since coverage says `any` for a rule over every
/// item type; another project's type of that name, written `project:any`, is not
/// ambiguous.
/// <tyr-link type="verifies" target="20770f89-fb25-44a2-94f9-9e8cddede19d"></tyr-link>
/// </tyr-item>
#[test]
fn item_type_any_is_reserved() {
    let e = load("items:\n  - name: any\n").unwrap_err().to_string();
    assert!(
        e.contains("items 'any': the name is reserved: coverage says 'any'"),
        "{e}"
    );
    assert!(load("items:\n  - name: any_req\n").is_ok());
}

/// <tyr-item id="7549cb93-0053-4804-9244-c18b099abd8f" type="unittest">
/// Link rules: allowed types, direction and link type inference.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// </tyr-item>
#[test]
fn link_rules() {
    let m = load(
        "items:\n  - name: a\n  - name: b\nlinks:\n  - {name: l, from: a, to: [b], direction: down}\n  - {name: any}\n",
    )
    .unwrap();
    assert_eq!(m.links_between("a", "b"), vec!["l", "any"]);
    assert_eq!(m.links_between("b", "a"), vec!["any"]);
    assert_eq!(m.direction("l", "a", "b"), Direction::Down);
    assert_eq!(m.direction("any", "a", "b"), Direction::Up);
    assert_eq!(m.default_link("a", "b"), Ok("l".to_string()));
    assert_eq!(m.default_link("b", "a"), Ok("any".to_string()));
}

/// <tyr-item id="7a670fbe-0a76-4cbd-84da-66ce032fa20d" type="unittest">
/// Multiple fields: only enum, pattern and string, not unique, no comma in an enum
/// value; values read with any spacing, without duplicates, in the enum's order; `=`,
/// `+=` and `-=` give the written value, refused on a single field.
/// <tyr-link type="verifies" target="cc795d23-362b-4ae5-963b-8ad5aa21415e"></tyr-link>
/// <tyr-link type="verifies" target="7c2584fc-10f7-47f2-9ec7-5fe171caa675"></tyr-link>
/// </tyr-item>
#[test]
fn multiple_fields() {
    let field = |t: &str| {
        load(&format!(
            "items:\n  - name: r\n    fields:\n      - {{name: f, type: {t}, multiple: true}}\n"
        ))
    };
    let e = |t: &str| field(t).unwrap_err().to_string();
    assert!(e("int").contains("only enum, pattern and string fields can be multiple"));
    assert!(e("bool").contains("not bool"));
    assert!(e("url").contains("can be multiple"));
    assert!(e("{type: enum, values: ['a,b', c]}").contains("cannot hold one"));
    let e = load("items:\n  - name: r\n    fields:\n      - {name: k, type: string, unique: true, multiple: true}\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("cannot be multiple"), "{e}");
    let e = load("items:\n  - name: r\n    fields:\n      - {name: a-, type: string}\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("cannot end in '-'"), "{e}");
    assert!(field("string").is_ok() && field("{type: pattern, regex: 'T\\d'}").is_ok());

    let m = field("{type: enum, values: [eu, uk, us]}").unwrap();
    let f = m.item_type("r").unwrap().field("f").unwrap();
    assert!(m.describe().contains("multiple"));
    assert_eq!(f.parse("us,eu ,  eu").unwrap(), json!(["eu", "us"]));
    assert_eq!(f.parse("").unwrap(), json!([]));
    assert!(
        f.parse("eu, xx")
            .unwrap_err()
            .contains("'xx' is not one of")
    );
    assert_eq!(f.repeated("eu, us, eu"), ["eu"]);
    use FieldOp::*;
    assert_eq!(f.apply(Set, Some("eu"), "us,uk"), Ok(Some("uk, us".into())));
    assert_eq!(f.apply(Add, Some("us"), "eu"), Ok(Some("eu, us".into())));
    assert_eq!(f.apply(Add, Some("eu"), "eu"), Ok(Some("eu".into())));
    assert_eq!(
        f.apply(Remove, Some("eu, us"), "us,uk"),
        Ok(Some("eu".into()))
    );
    assert_eq!(f.apply(Remove, Some("eu"), "eu"), Ok(None));
    assert_eq!(f.apply(Add, None, "uk"), Ok(Some("uk".into())));

    let m = load("items:\n  - name: r\n    fields:\n      - {name: s, type: string}\n").unwrap();
    let s = m.item_type("r").unwrap().field("s").unwrap();
    assert!(
        s.apply(Add, None, "x")
            .unwrap_err()
            .contains("holds one value")
    );
    assert_eq!(s.parse("a, b").unwrap(), json!("a, b"));
    // Other kinds are sorted, so that the order written never matters.
    let m = field("{type: pattern, regex: 'T\\d'}").unwrap();
    let p = m.item_type("r").unwrap().field("f").unwrap();
    assert_eq!(p.parse("T7, T5").unwrap(), json!(["T5", "T7"]));
    // `=` and `-=` repair a value the model refuses; `+=` names it.
    let f = m.item_type("r").unwrap().field("f").unwrap();
    assert_eq!(f.apply(Set, Some("T1, X"), "T2"), Ok(Some("T2".into())));
    assert_eq!(f.apply(Remove, Some("T1, X"), "X"), Ok(Some("T1".into())));
    assert!(f.apply(Add, Some("T1, X"), "T2").is_err());
    assert!(p.parse("T7, X").is_err());
}

/// <tyr-item id="4e6e9297-9975-40ba-9c39-2096ad0ae5e2" type="unittest">
/// The model describes an item type's wording rules in one line, those set only, and
/// none for a type without any; its JSON gives them and every link's direction.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// </tyr-item>
#[test]
fn wording_rules_described() {
    let m = load(concat!(
        "items:\n  - name: a\n    required_words: [shall]\n    one_requirement: true\n",
        "  - name: b\n    forbidden_words: [easily]\n  - name: c\n",
        "links:\n  - {name: r, from: a, to: c}\n",
    ))
    .unwrap();
    let w = |n: &str| describe::wording(m.item_type(n).unwrap());
    assert_eq!(w("a").as_deref(), Some("one of shall; one requirement"));
    assert_eq!(w("b").as_deref(), Some("not easily"));
    assert_eq!(w("c"), None);
    assert!(
        m.describe()
            .contains("    wording (--strict): not easily\n")
    );
    let j = m.to_json();
    assert_eq!(j["items"][0]["one_requirement"], true);
    assert!(j["items"][0].get("forbidden_words").is_none());
    assert!(j["items"][2].get("required_words").is_none());
    assert_eq!(j["links"][0]["direction"], "up");
}

/// <tyr-item id="c4c6265f-eb4f-45d8-a96e-9cab8744d810" type="unittest">
/// The model says of an item type marked `test_function: true` that its items stand at a
/// test function, in text and JSON, and nothing of a type without; the starter's line for
/// it loads.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
/// </tyr-item>
#[test]
fn test_function_in_the_model() {
    let m = load("items:\n  - {name: a, test_function: true}\n  - name: b\n").unwrap();
    assert!(m.items[0].test_function && !m.items[1].test_function);
    let text = m.describe();
    let said = "  a  test_function (in source code each stands at a test function)\n";
    assert!(text.contains(said), "{text}");
    assert_eq!(text.matches("test_function").count(), 1);
    let j = m.to_json();
    assert_eq!(j["items"][0]["test_function"], true);
    assert!(j["items"][1].get("test_function").is_none());
    let on = STARTER_MODEL.replace("    # test_function:", "    test_function:");
    let starter = load(&on).unwrap();
    assert!(starter.item_type("test").unwrap().test_function);
}

/// <tyr-item id="bacadc35-fffe-4add-8673-01910de2ef1b" type="unittest">
/// The model's autolinks load and are described in text and JSON; an item type and a
/// `text` or `markdown` field pick rules by name (`[]`: none; absent: every rule on
/// texts and `markdown` fields, none on `text`); an unknown or repeated name and a list
/// on a one-line field are refused, every problem reported; the starter's rule loads.
/// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_in_the_model() {
    use crate::autolink::Which;
    let rules = concat!(
        "autolinks:\n",
        "  - name: tracker\n    match: 'BUG-(\\d+)'\n",
        "    url: https://issues.example.com/browse/BUG-$1\n",
        "  - name: wiki\n    match: 'WIKI:(\\w+)'\n    url: https://wiki.example.com/$1\n",
        "    text: 'wiki $1'\n",
    );
    let m = load(&format!(
        "{rules}{}",
        concat!(
            "items:\n  - name: a\n    autolinks: [wiki]\n    fields:\n",
            "      - {name: why, type: markdown, autolinks: [wiki, tracker]}\n",
            "      - {name: notes, type: markdown, autolinks: []}\n",
            "      - {name: more, type: markdown}\n",
            "      - {name: plain, type: text}\n",
            "      - {name: comment, type: text, autolinks: [tracker]}\n",
            "  - name: b\n",
        )
    ))
    .unwrap();
    let a = m.item_type("a").unwrap();
    assert_eq!(a.autolinks_here(), Which::Only(&[1]));
    assert_eq!(m.item_type("b").unwrap().autolinks_here(), Which::All);
    let f = |n: &str| a.field(n).unwrap().autolinks_here();
    assert_eq!(f("why"), Which::Only(&[1, 0]));
    assert_eq!(f("notes"), Which::NONE);
    assert_eq!(f("more"), Which::All);
    assert_eq!(f("plain"), Which::NONE);
    assert_eq!(f("comment"), Which::Only(&[0]));
    let d = m.describe();
    for line in [
        "autolinks:\n  tracker  BUG-(\\d+) → https://issues.example.com/browse/BUG-$1\n",
        "  wiki  WIKI:(\\w+) → https://wiki.example.com/$1  (text wiki $1)\n",
        "  a  autolinks: wiki\n",
        "    why: markdown (several lines) (autolinks: wiki, tracker)\n",
        "    notes: markdown (several lines) (autolinks: none)\n",
        "    more: markdown (several lines)\n",
    ] {
        assert!(d.contains(line), "{line}\n{d}");
    }
    let j = m.to_json();
    assert_eq!(j["autolinks"][0]["match"], "BUG-(\\d+)");
    assert_eq!(j["autolinks"][1]["text"], "wiki $1");
    assert!(j["autolinks"][0].get("text").is_none());
    assert_eq!(j["items"][0]["autolinks"], serde_json::json!(["wiki"]));
    assert!(j["items"][1].get("autolinks").is_none());
    let fields = &j["items"][0]["fields"];
    assert_eq!(
        fields[0]["autolinks"],
        serde_json::json!(["wiki", "tracker"])
    );
    assert_eq!(fields[1]["autolinks"], serde_json::json!([]));
    assert!(fields[2].get("autolinks").is_none());
    // Without rules, the JSON has no key and the text no section.
    let plain = load("items:\n  - name: a\n").unwrap();
    assert!(plain.to_json().get("autolinks").is_none());
    assert!(!plain.describe().contains("autolinks"));

    let e = load(&format!(
        "{rules}{}",
        concat!(
            "items:\n  - name: a\n    autolinks: [jira]\n",
            "  - name: b\n    fields:\n",
            "      - {name: why, type: markdown, autolinks: [wiki, wiki]}\n",
            "  - name: c\n    fields:\n",
            "      - {name: n, type: int, autolinks: [wiki]}\n",
            "  - name: d\n    fields:\n",
            "      - {name: s, type: string, autolinks: []}\n",
        )
    ))
    .unwrap_err()
    .to_string();
    for says in [
        "4 problems:",
        "- items 'a': autolinks: no autolink named 'jira' (rules: tracker, wiki)",
        "- items 'b' field 'why': autolinks: 'wiki' is listed twice",
        "- items 'c' field 'n': autolinks: only text and markdown fields take autolinks; int values are one line, shown in rows and tables",
        "- items 'd' field 's': autolinks: only text and markdown fields take autolinks; string values are one line, shown in rows and tables",
    ] {
        assert!(e.contains(says), "{says}\n{e}");
    }
    // A broken rule is reported once, not again by every list naming it.
    let e = load(concat!(
        "autolinks:\n  - {name: t, match: 'x*', url: 'https://example.com/'}\n",
        "items:\n  - name: a\n    autolinks: [t]\n",
    ))
    .unwrap_err()
    .to_string();
    assert_eq!(
        e,
        "autolinks 't': match: 'x*' matches empty text; it must match at least one character"
    );
    // The starter's commented rule, uncommented, loads.
    let starter = STARTER_MODEL
        .lines()
        .skip_while(|l| !l.starts_with("# autolinks:"))
        .map(|l| l.strip_prefix("# ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n");
    let m = load(&format!("{starter}\nitems:\n  - name: a\n")).unwrap();
    assert_eq!(m.autolinks.len(), 1);
    // `diff` and `log` name a rule's change by the rule, and a field's list.
    let old =
        format!("{rules}items:\n  - name: a\n    fields:\n      - {{name: w, type: markdown}}\n");
    let new = old
        .replace(
            "https://wiki.example.com/$1",
            "https://wiki.example.com/page/$1",
        )
        .replace("type: markdown}", "type: markdown, autolinks: [wiki]}");
    assert_eq!(
        model_changes(Some(&old), Some(&new)),
        [
            "autolinks[wiki].url: https://wiki.example.com/$1 → https://wiki.example.com/page/$1",
            "items[a].fields[w].autolinks: (none) → [\"wiki\"]",
        ]
    );
}

/// <tyr-item id="9f2c6d1e-4b7a-4e3c-8d5f-1a6b2c9e7d40" type="unittest">
/// The model's event sources and event types: a type's label is its `label`, else its
/// name in the display style; its sources (any when left out), its targets (a type of
/// an external project too), its outcome, the source's default event and commit field;
/// `tyr model` describes them. A model whose event sections name what it does not
/// define, a field that cannot be an attribute, an outcome value that is not the
/// field's, a value both passing and failing, two commit fields, or a role outside an
/// event source is refused.
/// <tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"></tyr-link>
/// </tyr-item>
#[test]
fn event_types() {
    let base = concat!(
        "id: a/b
externals: [{id: c/d}]
",
        "items:
  - name: test
  - name: req
",
        "links:
  - {name: verifies, from: test, to: req}
",
        "field_types:
  - {name: verdict, type: enum, values: [passed, failed, skipped]}
",
    );
    let m = load(&format!(
        "{base}{}",
        concat!(
            "event_sources:
  - name: ci-run
    default_event: test_run
    fields:
",
            "      - {name: commit, type: string, required: true, role: commit}
",
            "      - {name: tool, type: string}
",
            "events:
  - name: test_run
    sources: ci-run
    targets: [test, 'c/d:*']
",
            "    fields: [{name: status, type: verdict, required: true}]
",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}
",
            "  - name: review
    label: Reviews
    targets: req
",
        )
    ))
    .unwrap();
    let run = m.event_type("test_run").unwrap();
    assert_eq!(run.label, "Test run");
    assert!(run.from_source("ci-run") && !run.from_source("other"));
    assert!(run.targets_type("test") && run.targets_type("c/d:x") && !run.targets_type("req"));
    let o = run.outcome.as_ref().unwrap();
    assert_eq!(
        (o.pass.clone(), o.fail.clone(), o.through.clone()),
        (
            vec!["passed".to_string()],
            vec!["failed".to_string()],
            vec!["verifies".to_string()]
        )
    );
    let review = m.event_type("review").unwrap();
    assert_eq!(review.label, "Reviews");
    assert!(review.from_source("anything") && review.outcome.is_none());
    let ci = m.event_source("ci-run").unwrap();
    assert_eq!(
        (ci.default_event.as_deref(), ci.commit.as_deref()),
        (Some("test_run"), Some("commit"))
    );
    let text = m.describe();
    assert!(
        text.contains("event sources:\n  ci-run  default event test_run  commit in commit\n"),
        "{text}"
    );
    assert!(
        text.contains("  test_run (Test run): targets test, c/d:*  from ci-run\n"),
        "{text}"
    );
    assert!(
        text.contains("    outcome by status: pass passed; fail failed; through verifies\n"),
        "{text}"
    );
    let json = m.to_json();
    assert_eq!(
        json["events"][1],
        serde_json::json!({
            "name": "review", "label": "Reviews", "targets": ["req"], "fields": [],
        })
    );

    let refused = |extra: &str| load(&format!("{base}{extra}")).unwrap_err().to_string();
    for (extra, want) in [
        (
            "events:\n  - {name: e, targets: [nope]}\n",
            "unknown item type 'nope'",
        ),
        ("events:\n  - {name: e}\n", "targets: give the item types"),
        (
            "events:\n  - {name: e, targets: 'x/y:t'}\n",
            "'x/y' is not listed under externals",
        ),
        (
            "events:\n  - {name: e, targets: test, sources: [s]}\n",
            "'s' is not an event source type",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: target, type: string}]}\n",
            "the name is the tag's own attribute",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: n, type: text}]}\n",
            "fields here are attributes, one line each",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: x, pass: [passed]}}\n",
            "field 'x' is not one of its fields",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [ok]}}\n",
            "'ok' is not a value of field 's'",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [passed], fail: [passed]}}\n",
            "'passed' both passes and fails",
        ),
        (
            "events:\n  - {name: e, targets: test, fields: [{name: s, type: verdict}], outcome: {field: s, pass: [passed], through: [refines]}}\n",
            "'refines' is not a link name",
        ),
        (
            "event_sources:\n  - {name: s, default_event: nope}\n",
            "default_event: 'nope' is not an event type",
        ),
        (
            "event_sources:\n  - {name: s, fields: [{name: a, type: string, role: commit}, {name: b, type: string, role: commit}]}\n",
            "one field names the commit",
        ),
        (
            "event_sources:\n  - {name: s, fields: [{name: a, type: string, role: version}]}\n",
            "'version' is not a role",
        ),
        (
            "event_sources:\n  - {name: s, fields: [{name: type, type: string}]}\n",
            "the name is",
        ),
        (
            "documents:\n  fields: [{name: a, type: string, role: commit}]\n",
            "only the fields of an event source",
        ),
    ] {
        let e = refused(extra);
        assert!(e.contains(want), "{extra}: {e}");
    }
}

/// <tyr-item id="173b6580-17c8-46bd-8e04-c3aeb5a8244c" type="unittest">
/// `expect_each` names fields of its event source whose values the model fixes, an enum's
/// or a bool's, and gives a run for each combination, in the model's order; `tyr model` says
/// so in text and JSON. A string, a field of several values, a name that is no field (with
/// the likely one), one given twice and more than 100 runs are refused; 100 are not.
/// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
/// <tyr-link type="verifies" target="ec0e1584-383f-403a-b729-7cde8cefa507"></tyr-link>
/// </tyr-item>
#[test]
fn expected_runs_are_checked() {
    let big = |n: usize| {
        (0..n)
            .map(|k| format!("v{k}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let source = |each: &str| {
        format!(
            concat!(
                "field_types:\n  - {{name: machine, type: enum, values: [b2, b1]}}\n",
                "  - {{name: ten, type: enum, values: [{}]}}\n  - {{name: eleven, type: enum, values: [{}]}}\n",
                "items:\n  - name: test\nevent_sources:\n  - name: run\n    expect_each: {}\n    fields:\n",
                "      - {{name: machine, type: machine}}\n      - {{name: winter, type: bool}}\n",
                "      - {{name: tool, type: string}}\n      - {{name: rigs, type: machine, multiple: true}}\n",
                "      - {{name: a, type: ten}}\n      - {{name: b, type: ten}}\n      - {{name: c, type: eleven}}\n",
            ),
            big(10),
            big(11),
            each
        )
    };
    let m = load(&source("[machine, winter]")).unwrap();
    let s = m.event_source("run").unwrap();
    let runs: Vec<String> = (s.expected_runs().iter())
        .map(|r| format!("{} {}", r["machine"], r["winter"]))
        .collect();
    assert_eq!(
        runs,
        ["\"b2\" false", "\"b2\" true", "\"b1\" false", "\"b1\" true"]
    );
    let says = "    a result is expected in each machine, winter (4 runs)";
    assert!(m.describe().contains(says), "{}", m.describe());
    assert_eq!(
        m.to_json()["event_sources"][0]["expect_each"],
        serde_json::json!(["machine", "winter"])
    );
    assert_eq!(
        load(&source("[a, b]")).unwrap().event_sources[0]
            .expected_runs()
            .len(),
        100
    );
    let without = load(&source("[]")).unwrap();
    assert!(without.event_sources[0].expected_runs().is_empty());
    assert!(
        without.to_json()["event_sources"][0]
            .get("expect_each")
            .is_none()
    );
    assert!(!without.describe().contains("a result is expected"));
    for (each, want) in [
        ("tool", "'tool' is of type string: give it an enum type"),
        ("[rigs]", "'rigs' holds several values"),
        ("[machin]", "'machin' is not one of its fields"),
        ("[machin]", "did you mean 'machine'"),
        ("[machine, machine]", "'machine' is given twice"),
        ("[a, c]", "110 runs (a 10 × c 11), 100 at most"),
    ] {
        let e = load(&source(each)).unwrap_err().to_string();
        assert!(
            e.contains("event_sources 'run': expect_each: ") && e.contains(want),
            "{each}: {e}"
        );
    }
}

/// <tyr-item id="8bb1acea-e606-4ab9-b51a-4b677a24a271" type="unittest">
/// `outside_selection: true` at a link rule holds for the types that rule names, not for
/// another rule of the name; `tyr model` shows it at that rule in text and JSON; a rule without
/// a target in another project is refused with it.
/// <tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"></tyr-link>
/// </tyr-item>
#[test]
fn links_that_leave_the_selection() {
    let model = |to: &str| {
        load(&format!(
            "id: p/own\nexternals: [{{id: p/x, path: ../x}}]\nitems: [{{name: a}}, {{name: b}}]\nlinks:\n  - {{name: replaces, from: a, to: {to}, outside_selection: true}}\n  - {{name: replaces, from: b, to: 'p/x:req'}}\n"
        ))
    };
    let m = model("'p/x:req'").unwrap();
    assert!(m.leaves_selection("replaces", "a", "p/x:req"));
    for (name, from, to) in [
        ("replaces", "b", "p/x:req"),
        ("replaces", "a", "p/x:test"),
        ("uses", "a", "p/x:req"),
    ] {
        assert!(!m.leaves_selection(name, from, to), "{name} {from} {to}");
    }
    let marked: Vec<bool> = (m.to_json()["links"].as_array().unwrap().iter())
        .map(|l| l["outside_selection"] == true)
        .collect();
    assert_eq!(marked, [true, false]);
    let text = m.describe();
    assert!(
        text.contains("replaces: a → p/x:req (target upstream, outside selection)\n"),
        "{text}"
    );
    assert!(
        text.contains("replaces: b → p/x:req (target upstream)\n"),
        "{text}"
    );
    for to in ["b", "[]"] {
        let e = model(to).unwrap_err().to_string();
        assert!(
            e.contains("replaces") && e.contains("outside_selection"),
            "{e}"
        );
    }
}

/// <tyr-item id="ba0fee35-6f21-43cd-bc45-234b0559ecff" type="unittest">
/// `with_results` is taken at a field of an event source and of an event, shown by `tyr model` in
/// text and JSON and nowhere else, and refused at a field of an item type and of documents.
/// <tyr-link type="verifies" target="7c851fbb-b225-46c8-8b36-788000df25c9"></tyr-link>
/// </tyr-item>
#[test]
fn fields_that_stand_beside_a_result() {
    let d = tempfile::tempdir().unwrap();
    let at = d.path().join("tyr-model.yaml");
    let load = |item: &str, rest: &str| {
        let yaml = format!(
            concat!(
                "items:\n  - name: test\n    fields: [{{name: a, type: string{}}}]\n{}",
                "event_sources:\n  - name: run\n    fields:\n",
                "      - {{name: date, type: string, with_results: true}}\n",
                "      - {{name: tester, type: string}}\n",
                "events:\n  - name: result\n    targets: test\n",
                "    fields: [{{name: sheet, type: string, with_results: true}}]\n",
            ),
            item, rest
        );
        std::fs::write(&at, yaml).unwrap();
        Model::load(&at)
    };
    let m = load("", "").unwrap();
    let text = m.describe();
    for want in [
        "date: string (beside results)\n",
        "tester: string\n",
        "sheet: string (beside results)\n",
    ] {
        assert!(text.contains(want), "{text}");
    }
    let json = m.to_json().to_string();
    assert_eq!(json.matches("\"with_results\":true").count(), 2, "{json}");
    let documents = "documents:\n  fields: [{name: owner, type: string, with_results: true}]\n";
    for (item, rest) in [(", with_results: true", ""), ("", documents)] {
        let why = load(item, rest).unwrap_err().to_string();
        assert!(
            why.contains("with_results: only the fields of an event source"),
            "{why}"
        );
    }
}
