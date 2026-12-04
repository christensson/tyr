//! Conformance tests that every format, built in or declared in a model, must pass: views
//! keep byte offsets, tags are found in comments and ignored in string literals, and tyr's
//! edits round-trip through the format with line endings kept. A new built-in format needs
//! no new test: it is picked up from the registry.

use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::api::ops::find;
use crate::api::{Access, Workspace};
use crate::model::Model;

/// A model declaring formats of its own, next to the built-in ones.
const MODEL: &str = r#"
name: conformance
version: 1
files:
  - name: vhdl
    extensions: [.vhd]
    comments: {line: ["--"], strings: ['"']}
  - name: css
    extensions: [.css]
    comments: {block: [["/*", "*/"]], strings: ['"', "'"]}
items:
  - name: req
    files: [markdown]
  - name: impl
links:
  - name: implements
    from: impl
    to: req
"#;

fn model(dir: &Path) -> Model {
    std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
    Model::discover(dir).unwrap()
}

/// The conformance model with file type `name` writing new items in comment style `style`.
fn model_with_style(dir: &Path, name: &str, style: &str) -> Model {
    let set = format!("\n    comment: '{style}'");
    let text = if ["vhdl", "css"].contains(&name) {
        let decl = format!(
            "  - name: {name}\n    extensions: [.{}]\n",
            if name == "vhdl" { "vhd" } else { "css" }
        );
        let at = MODEL.find(&decl).unwrap() + decl.len();
        let eol = at + MODEL[at..].find('\n').unwrap();
        format!("{}{set}{}", &MODEL[..eol], &MODEL[eol..])
    } else {
        MODEL.replace("files:\n", &format!("files:\n  - name: {name}{set}\n"))
    };
    std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
    Model::discover(dir).unwrap()
}

/// How to write a comment and a string literal in a format, for the samples.
type Wrap = Box<dyn Fn(&str) -> String>;

struct Sample {
    comment: Wrap,
    string: Option<Wrap>,
}

fn sample(f: &dyn Format, spec: Option<&CommentSpec>) -> Sample {
    let Some(spec) = spec else {
        // Markdown: everything is text, code spans are the "strings".
        return Sample {
            comment: Box::new(|t| t.to_string()),
            string: Some(Box::new(|t| format!("see `{t}` here"))),
        };
    };
    let comment: Wrap = match (spec.line.first(), spec.block.first()) {
        (Some(l), _) => {
            let m = l.marker.clone();
            Box::new(move |t| format!("{m} {t}"))
        }
        (None, Some(b)) => {
            let (o, c) = (b.open.clone(), b.close.clone());
            Box::new(move |t| format!("{o} {t} {c}"))
        }
        (None, None) => panic!("{}: no comments", f.name()),
    };
    let string = spec.strings.first().map(|r| -> Wrap {
        let q = match r {
            StringRule::Quoted { quote, .. } => (*quote as char).to_string(),
            StringRule::Triple { quote, .. } => (*quote as char).to_string().repeat(3),
            _ => "\"".to_string(),
        };
        Box::new(move |t| format!("x = {q}{t}{q};"))
    });
    Sample { comment, string }
}

/// Every file type of the conformance model: all built-in formats and the declared ones.
fn file_types(m: &Model) -> Vec<(String, Arc<dyn Format>, String)> {
    m.files
        .iter()
        .map(|ft| (ft.name.clone(), ft.format.clone(), ft.extensions[0].clone()))
        .collect()
}

/// <tyr-item id="78132af9-a07f-49ac-b4f8-ced40c76dd1b" type="unittest">
/// Every format keeps views byte-aligned with the file (LF and CRLF), finds tags in comments
/// and ignores tags in string literals; every format gives items a title.
/// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"/>
/// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"/>
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"/>
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"/>
/// </tyr-item>
#[test]
fn views_of_every_format() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    let types = file_types(&m);
    assert!(types.len() >= 18, "{}", types.len());
    for (name, f, _) in &types {
        let s = sample(f.as_ref(), f.comments());
        let mut text = String::from("code ä\n");
        text += &(s.comment)("<tyr-item id=\"a\" type=\"impl\"> ö");
        text += "\n";
        if let Some(string) = &s.string {
            text += &string("<tyr-item id=\"in-string\">");
            text += "\n";
        }
        text += &(s.comment)("</tyr-item>");
        text += "\n";
        for nl in ["\n", "\r\n"] {
            let t = text.replace('\n', nl);
            let v = f.views(&t);
            assert_eq!(v.scan.len(), t.len(), "{name}");
            assert_eq!(v.data.len(), t.len(), "{name}");
            for (i, b) in t.bytes().enumerate() {
                if b == b'\n' || b == b'\r' {
                    assert_eq!(v.scan.as_bytes()[i], b, "{name}: line ends kept");
                }
            }
            assert!(
                v.scan.contains("<tyr-item id=\"a\" type=\"impl\">"),
                "{name}: {:?}",
                v.scan
            );
            assert!(v.scan.contains("</tyr-item>"), "{name}");
            assert!(
                !v.scan.contains("in-string"),
                "{name}: tag in a string: {:?}",
                v.scan
            );
            assert!(!f.layout().markdown || name == "markdown");
            assert_eq!(f.title("Title\n\nmore").as_deref(), Some("Title"), "{name}");
        }
    }
}

fn op(dir: &Path, name: &str, args: Value) -> crate::Result<Value> {
    let mut ws = Workspace::open(dir, Access::ReadWrite)?.at_root();
    Ok(find(name)?.run(&mut ws, args)?.to_json())
}

/// <tyr-item id="d12c20bf-0023-46f5-875b-906fb1a4b49c" type="unittest">
/// In every format and every comment style it offers, create, link, unlink and id
/// assignment round-trip: the new item is written in the style, its text has no comment
/// markers, the file parses back, unlink after link restores it byte for byte, and CRLF is
/// kept.
/// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"/>
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"/>
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"/>
/// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"/>
/// </tyr-item>
#[test]
fn edits_round_trip_in_every_format() {
    let base = tempfile::tempdir().unwrap();
    let mut runs = 0;
    for (name, f, ext) in file_types(&model(base.path())) {
        if name == "markdown" {
            continue;
        }
        let styles = f.comment_styles();
        assert!(!styles.is_empty(), "{name}: no comment styles");
        for style in styles {
            let what = format!("{name} {}", style.name());
            let d = tempfile::tempdir().unwrap();
            model_with_style(d.path(), &name, style.name());
            round_trip(d.path(), &what, f.as_ref(), &ext, &style);
            runs += 1;
        }
    }
    assert!(runs >= 40, "{runs}");
}

/// <tyr-item id="09a4d77a-6b1d-4b03-808e-33c5e4ecc487" type="unittest">
/// In Markdown, with `tags: fenced` and `tags: hidden`, create, create after, unlink and link
/// round-trip with CRLF kept, write the tags in the model's style, and leave `check` clean.
/// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"/>
/// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
/// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"/>
/// </tyr-item>
#[test]
fn markdown_edits_round_trip_in_both_tag_styles() {
    for style in ["fenced", "hidden"] {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let text = MODEL.replace(
            "files:\n",
            &format!("files:\n  - {{name: markdown, tags: {style}}}\n"),
        );
        std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
        let req = op(
            dir,
            "create",
            json!({"type": "req", "file": "r.md", "title": "R"}),
        )
        .unwrap();
        let req = req["id"].as_str().unwrap().to_string();
        let path = dir.join("i.md");
        std::fs::write(&path, "# Impl\r\n\r\nIntro.\r\n").unwrap();
        let created = op(
            dir,
            "create",
            json!({"type": "impl", "file": "i.md", "title": "T", "link": [format!("implements={req}")]}),
        )
        .unwrap();
        let id = created["id"].as_str().unwrap().to_string();
        let after_create = std::fs::read_to_string(&path).unwrap();
        assert!(
            !after_create.replace("\r\n", "").contains('\n'),
            "{style}: CRLF kept"
        );
        let line = created["line"].as_u64().unwrap() as usize;
        assert!(
            after_create
                .lines()
                .nth(line - 1)
                .unwrap()
                .starts_with("<tyr-item id="),
            "{style}"
        );
        assert_eq!(
            after_create.contains("```xml tyr"),
            style == "fenced",
            "{style}: {after_create}"
        );
        assert!(!after_create.contains("`<"), "{style}: no code spans");
        let after = op(
            dir,
            "create",
            json!({"type": "impl", "after": id, "title": "U"}),
        )
        .unwrap();
        let show = op(dir, "show", json!({"item": after["id"]})).unwrap();
        assert_eq!(show["title"], "U", "{style}");
        let check = op(dir, "check", json!({})).unwrap();
        assert_eq!(check["ok"], true, "{style}: {check}");
        assert_eq!(check["warnings"], 0, "{style}: {check}");
        std::fs::write(&path, &after_create).unwrap();
        let show = op(dir, "show", json!({"item": id})).unwrap();
        assert_eq!(show["title"], "T", "{style}: {after_create}");
        assert!(
            show["data"].as_str().unwrap().starts_with("### T\n"),
            "{style}: {show}"
        );
        let link = json!({"from": id, "to": req});
        op(dir, "unlink", link.clone()).unwrap();
        assert!(
            !std::fs::read_to_string(&path).unwrap().contains(&req),
            "{style}"
        );
        op(dir, "link", link).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            after_create,
            "{style}"
        );
    }
}

fn round_trip(dir: &Path, what: &str, f: &dyn Format, ext: &str, style: &CommentStyle) {
    let req = op(
        dir,
        "create",
        json!({"type": "req", "file": "r.md", "title": "R"}),
    )
    .unwrap();
    let req = req["id"].as_str().unwrap().to_string();
    let file = format!("impl{ext}");
    let path = dir.join(&file);
    let s = sample(f, f.comments());
    std::fs::write(&path, format!("{}\r\ncode\r\n", (s.comment)("header"))).unwrap();
    let created = op(
        dir,
        "create",
        json!({"type": "impl", "file": file, "title": "T", "link": [format!("implements={req}")]}),
    )
    .unwrap_or_else(|e| panic!("{what}: {e}"));
    let id = created["id"].as_str().unwrap().to_string();
    let after_create = std::fs::read_to_string(&path).unwrap();
    assert!(
        !after_create.replace("\r\n", "").contains('\n'),
        "{what}: CRLF kept"
    );
    let line = created["line"].as_u64().unwrap() as usize;
    let open_line = after_create.lines().nth(line - 1).unwrap();
    assert!(
        open_line.contains("<tyr-item id="),
        "{what}: line {line}: {after_create}"
    );
    match style {
        CommentStyle::Line { marker } => {
            assert!(
                open_line.starts_with(&format!("{marker} <tyr-item")),
                "{what}: {open_line}"
            )
        }
        CommentStyle::Block { open, .. } => {
            let prev = after_create.lines().nth(line - 2).unwrap();
            assert_eq!(prev, open, "{what}: {after_create}");
        }
    }
    let check = op(dir, "check", json!({})).unwrap();
    assert_eq!(check["ok"], true, "{what}: {check}");
    let show = op(dir, "show", json!({"item": id})).unwrap();
    assert_eq!(show["links_out"][0]["target"], req.as_str(), "{what}");
    assert_eq!(show["data"], "T", "{what}: {after_create}");

    // A second item after the first continues in the same style.
    let after = op(
        dir,
        "create",
        json!({"type": "impl", "after": id, "title": "U"}),
    )
    .unwrap_or_else(|e| panic!("{what}: {e}"));
    let show = op(dir, "show", json!({"item": after["id"]})).unwrap();
    assert_eq!(show["data"], "U", "{what}");
    let check = op(dir, "check", json!({})).unwrap();
    assert_eq!(check["ok"], true, "{what}: {check}");
    std::fs::write(&path, &after_create).unwrap();

    let unlink = json!({"from": id, "to": req});
    op(dir, "unlink", unlink.clone()).unwrap();
    let unlinked = std::fs::read_to_string(&path).unwrap();
    op(dir, "link", unlink.clone()).unwrap();
    assert!(
        std::fs::read_to_string(&path).unwrap().contains(&req),
        "{what}"
    );
    op(dir, "unlink", unlink).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), unlinked, "{what}");

    // An item written by hand without an id gets one.
    let mut t = unlinked.clone();
    for l in ["<tyr-item type=\"impl\">", "by hand", "</tyr-item>"] {
        t += &(s.comment)(l);
        t += "\r\n";
    }
    std::fs::write(&path, &t).unwrap();
    let fixed = op(dir, "assign_ids", json!({})).unwrap();
    assert_eq!(fixed["ok"], true, "{what}: {fixed}");
    let t = std::fs::read_to_string(&path).unwrap();
    assert!(!t.contains("<tyr-item type="), "{what}: {t}");
    assert!(!t.replace("\r\n", "").contains('\n'), "{what}: CRLF kept");
}
