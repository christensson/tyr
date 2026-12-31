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
  - name: htmlish
    extensions: [.hx]
    comments: {block: [["<!--", "-->"]]}
  - name: asm
    extensions: [.asm]
    comments: {line: [";"]}
items:
  - name: req
    files: [markdown]
  - name: impl
    fields:
      - {name: status, type: string}
      - {name: asil, type: string}
      - {name: owner, type: string}
      - {name: note, type: string, show: true}
      - {name: source, type: url, show: true}
      - {name: spec, type: url}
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
    model_with(dir, name, &format!("comment: '{style}'"))
}

/// The conformance model with `setting` (`key: value`) added to file type `name`.
fn model_with(dir: &Path, name: &str, setting: &str) -> Model {
    let set = format!("\n    {setting}");
    let decl = format!("  - name: {name}\n    extensions: ");
    let text = if let Some(at) = MODEL.find(&decl) {
        // A declared format: after its extensions line.
        let at = at + decl.len();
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
/// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"></tyr-link>
/// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"></tyr-link>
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
            let title = f.title("Range \\+4 [°C], 2 * *3*\n\nmore");
            assert_eq!(title.as_deref(), Some("Range +4 [°C], 2 * 3"), "{name}");
        }
    }
}

/// <tyr-item id="734745de-be20-4e5c-b965-0ae231d52b14" type="unittest">
/// In every format, an unknown tag of tyr's form in a comment is an `unknown-tag` error at its
/// place, and one in a string literal, in a code span within a line or in a code fence is
/// none.
/// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
/// </tyr-item>
#[test]
fn unknown_tags_in_every_format() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    for (name, f, ext) in &file_types(&m) {
        let s = sample(f.as_ref(), f.comments());
        let mut lines = vec![
            (s.comment)("see `<tyr-lnik/>` and Vec<tyr_item>"),
            (s.comment)("```text"),
            (s.comment)("<tyr-lnik/>"),
            (s.comment)("```"),
            (s.comment)("ö <tyr-lnik/>"),
        ];
        lines.extend(s.string.as_ref().map(|string| string("<tyr-lnik/>")));
        let path = d.path().join(format!("f{ext}"));
        for nl in ["\n", "\r\n"] {
            let text = lines.join(nl) + nl;
            let fs = crate::scan::scan_text(&m, &path, "f", &text).unwrap();
            let found: Vec<_> = (fs.diagnostics.iter())
                .map(|d| (d.line, d.col, d.code, d.severity))
                .collect();
            let at = lines[4].find("<tyr").unwrap();
            let col = lines[4][..at].chars().count() + 1;
            assert_eq!(
                found,
                [(
                    5,
                    col,
                    crate::diagnostic::Code::UnknownTag,
                    crate::diagnostic::Severity::Error
                )],
                "{name}: {text}"
            );
        }
    }
}

/// <tyr-item id="7f619ea5-41c0-4ce9-810e-bca7d57e8444" type="unittest">
/// In every format, a code fence never closed (in a comment, or in Markdown) before an
/// item is an `unclosed-code` error at the fence naming the item's line, and the item is
/// not read; with the fence closed, the item is read and nothing is reported.
/// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
/// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
/// </tyr-item>
#[test]
fn unclosed_region_in_every_format() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    for (name, f, ext) in &file_types(&m) {
        let s = sample(f.as_ref(), f.comments());
        let lines = |close: bool| {
            let mut lines = vec!["```text", "example"];
            if close {
                lines.push("```");
            }
            lines.extend([
                "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"impl\">",
                "Text.",
                "</tyr-item>",
            ]);
            let body: String = lines.iter().map(|l| (s.comment)(l) + "\n").collect();
            format!("code\n{body}")
        };
        let path = d.path().join(format!("f{ext}"));
        for close in [false, true] {
            let text = lines(close);
            let fs = crate::scan::scan_text(&m, &path, "f", &text).unwrap();
            let found: Vec<(usize, usize, crate::diagnostic::Code, String)> =
                (fs.diagnostics.iter())
                    .map(|d| (d.line, d.col, d.code, d.message.clone()))
                    .collect();
            if close {
                assert_eq!(found, [], "{name}: {text}");
                assert_eq!(fs.items.len(), 1, "{name}: {text}");
            } else {
                let col = text.lines().nth(1).unwrap().find("```").unwrap() + 1;
                let message = "this code fence is never closed: the `<tyr-item` at line 4 and \
                               any after it are not read; close the fence";
                assert_eq!(
                    found,
                    [(
                        2,
                        col,
                        crate::diagnostic::Code::UnclosedCode,
                        message.to_string()
                    )],
                    "{name}: {text}"
                );
                assert_eq!(fs.items.len(), 0, "{name}");
            }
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
/// markers, the file parses back, unlink after link restores it byte for byte, fields set,
/// changed and removed again restore it too (a link in a field tag as plain title <url>, a
/// value with backticks as given), and CRLF is kept.
/// <tyr-link type="verifies" target="d9b4400a-fca1-413a-ac37-9f2eb8d19554"></tyr-link>
/// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"></tyr-link>
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"></tyr-link>
/// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"></tyr-link>
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="98528988-7c72-4855-aa67-73ae704a90df"></tyr-link>
/// </tyr-item>
#[test]
fn edits_round_trip_in_every_format() {
    let base = tempfile::tempdir().unwrap();
    let cases = comment_cases(&model(base.path()));
    let runs = cases.len();
    in_parallel(cases, |(name, f, ext, style)| {
        let what = format!("{name} {}", style.name());
        let d = tempfile::tempdir().unwrap();
        model_with_style(d.path(), &name, style.name());
        round_trip(d.path(), &what, f.as_ref(), &ext, &style);
    });
    assert!(runs >= 40, "{runs}");
}

/// <tyr-item id="2541ee63-ef9b-47b5-b8d4-052b962163ff" type="unittest">
/// In every format and every comment style it offers, an item moved out of a source file
/// leaves its bytes as they were without it, CRLF kept, and moved back it stands as before;
/// deleted it leaves them so too. One with code between its tags stays in both, and nothing is
/// written.
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_keeps_the_code_in_every_format() {
    let base = tempfile::tempdir().unwrap();
    let cases = comment_cases(&model(base.path()));
    let runs = cases.len();
    in_parallel(cases, |(name, f, ext, style)| {
        let what = format!("{name} {}", style.name());
        let d = tempfile::tempdir().unwrap();
        model_with_style(d.path(), &name, style.name());
        let (file, other) = (format!("impl{ext}"), format!("other{ext}"));
        let path = d.path().join(&file);
        let read = || std::fs::read_to_string(&path).unwrap();
        let s = sample(f.as_ref(), f.comments());
        let bare = format!("{}\r\n\r\ncode\r\n", (s.comment)("header"));
        std::fs::write(&path, &bare).unwrap();
        let new = json!({"type": "impl", "file": file, "title": "T"});
        let id = op(d.path(), "create", new).unwrap()["id"].clone();
        let with_item = read();
        let go = |to: &str| op(d.path(), "move", json!({"items": [id], "to": to}));
        go(&other).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(read(), bare, "{what}");
        let back = go(&file).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(read(), with_item, "{what}");
        assert_eq!(back["files_empty"], json!([other]), "{what}: {back}");
        let delete = || op(d.path(), "delete", json!({"items": [id]}));
        delete().unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(read(), bare, "{what}");
        std::fs::write(&path, &with_item).unwrap();

        let id = id.as_str().unwrap();
        let line = |t: &str| match &style {
            CommentStyle::Line { marker } => format!("{marker} {t}\n"),
            CommentStyle::Block { open, close, .. } => format!("{open} {t} {close}\n"),
        };
        let open = line(&format!("<tyr-item id=\"{id}\" type=\"impl\">"));
        let text = format!("{open}{}code\n{}", line("T"), line("</tyr-item>"));
        std::fs::write(&path, &text).unwrap();
        let e = go("new.md")
            .or_else(|_| go(&other))
            .unwrap_err()
            .to_string();
        let why = "code stands between its tags, on line 3";
        assert!(e.contains(why), "{what}: {e}");
        let e = delete().unwrap_err().to_string();
        assert!(e.contains(why), "{what}: {e}");
        assert_eq!(read(), text, "{what}");
        assert_eq!(std::fs::read(d.path().join(&other)).unwrap(), b"", "{what}");
    });
    assert!(runs >= 40, "{runs}");
}

/// <tyr-item id="ba78b101-cb4a-491c-8bc8-2fbda4f4515d" type="unittest">
/// The comment lexer of every format skips only bytes that nothing starts with: wherever a
/// block opener, a line marker or a string literal starts, in probes of every byte before
/// each kind of literal and in tyr's own sources and examples, its first byte is one the
/// lexer stops at.
/// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
/// </tyr-item>
#[test]
fn the_lexer_skips_only_bytes_nothing_starts_with() {
    let d = tempfile::tempdir().unwrap();
    let m = model(d.path());
    // Every byte, alone and after a space, before the rest of each kind of literal.
    let rests: [&[u8]; 14] = [
        b"\"a\"",
        b"'a'",
        b"\"\"a\"\"\"",
        b"''a'''",
        b"#\"a\"#",
        b"r\"a\"",
        b"r#\"a\"#",
        b"\"(a)\"",
        b"8R\"(a)\"",
        b"R\"(a)\"",
        b"b\"a\"",
        b"'\\n'",
        b"* a */",
        b"-- a -->",
    ];
    let mut texts: Vec<Vec<u8>> = Vec::new();
    for c in 0..=255u8 {
        for rest in rests {
            texts.push([&[c][..], rest].concat());
            texts.push([&[b' ', c][..], rest].concat());
        }
    }
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs = vec![
        top.join("crates/tyr-core/src/formats"),
        top.join("examples"),
    ];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                texts.push(std::fs::read(&p).unwrap());
            }
        }
    }
    let mut specs = 0;
    for (name, f, _) in file_types(&m) {
        let Some(spec) = f.comments() else { continue };
        specs += 1;
        let table = comment::starts(spec);
        for b in &texts {
            for i in (0..b.len()).filter(|&i| !table[b[i] as usize]) {
                let at = &b[i..];
                assert!(
                    !spec
                        .block
                        .iter()
                        .any(|bc| at.starts_with(bc.open.as_bytes()))
                        && !spec
                            .line
                            .iter()
                            .any(|l| at.starts_with(l.marker.as_bytes()))
                        && !spec
                            .strings
                            .iter()
                            .any(|r| comment::string(r, b, i).is_some()),
                    "{name}: something starts at {:?}",
                    String::from_utf8_lossy(&at[..at.len().min(20)])
                );
            }
        }
    }
    assert!(specs >= 18, "{specs}");
}

/// A file type of the conformance model with one of its comment styles.
type Case = (String, Arc<dyn Format>, String, CommentStyle);

/// Every file type but Markdown, once per comment style it offers.
fn comment_cases(m: &Model) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, f, ext) in file_types(m) {
        if name == "markdown" {
            continue;
        }
        let styles = f.comment_styles();
        assert!(!styles.is_empty(), "{name}: no comment styles");
        for style in styles {
            cases.push((name.clone(), f.clone(), ext.clone(), style));
        }
    }
    cases
}

/// Runs `case` on every one of `cases`, as many at once as `RUST_TEST_THREADS` says, else
/// as the machine has cores (one by one they took 20 s; each works in a directory of its
/// own). Each case runs on a thread named after it, so that its panic names it; a case
/// that panics fails the test.
fn in_parallel(cases: Vec<Case>, case: impl Fn(Case) + Sync) {
    let workers = std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get()))
        .unwrap_or(1)
        .min(cases.len());
    let queue = std::sync::Mutex::new(cases.into_iter());
    let failed = std::sync::Mutex::new(Vec::new());
    let case = &case;
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let Some(c) = queue.lock().unwrap().next() else {
                        break;
                    };
                    let name = format!("{} {}", c.0, c.3.name());
                    let run = std::thread::Builder::new()
                        .name(name.clone())
                        .spawn_scoped(s, move || case(c))
                        .unwrap();
                    if run.join().is_err() {
                        failed.lock().unwrap().push(name);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "failed: {}", failed.join(", "));
}

/// <tyr-item id="09a4d77a-6b1d-4b03-808e-33c5e4ecc487" type="unittest">
/// In Markdown, with `tags: fenced` and `tags: hidden`, create, create after, unlink and link
/// round-trip with CRLF kept, write the tags in the model's style, and leave `check` clean;
/// so do fields set as attributes and as nodes, changed and removed, backticks in them too.
/// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"></tyr-link>
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
/// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
/// <tyr-link type="verifies" target="98528988-7c72-4855-aa67-73ae704a90df"></tyr-link>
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
            json!({"type": "req", "file": "r.md", "title": "R", "text": "Text."}),
        )
        .unwrap();
        let req = req["id"].as_str().unwrap().to_string();
        let path = dir.join("i.md");
        std::fs::write(&path, "# Impl\r\n\r\nIntro.\r\n").unwrap();
        let created = op(
            dir,
            "create",
            json!({"type": "impl", "file": "i.md", "title": "T", "text": "Text.", "link": [format!("implements={req}")]}),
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
            json!({"type": "impl", "after": id, "title": "U", "text": "Text."}),
        )
        .unwrap();
        let show = op(dir, "show", json!({"item": after["id"]})).unwrap();
        assert_eq!(show["title"], "U", "{style}");
        let check = op(dir, "check", json!({})).unwrap();
        assert_eq!(check["ok"], true, "{style}: {check}");
        assert_eq!(check["warnings"], 0, "{style}: {check}");
        std::fs::write(&path, &after_create).unwrap();
        set_fields_round_trip(dir, style, &path, &id, &after_create);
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

/// <tyr-item id="5a288dd1-24a5-4756-b285-c52c94b3425d" type="unittest">
/// In every format and comment style, built in or declared (`--`, `;`, `/* */`, `<!-- -->`):
/// a tag tyr writes past `line_width` is wrapped with the style's line prefix and reads back;
/// `obsolete` and its undo give back the file byte for byte; a one-line tag written without
/// the setting gets `long-tag`, and `check --fix` wraps it the way `create` does.
/// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
/// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
/// <tyr-link type="verifies" target="48fc231b-f20e-4fac-aa00-41744680c545"></tyr-link>
/// </tyr-item>
#[test]
fn wrapped_tags_in_every_format() {
    let base = tempfile::tempdir().unwrap();
    let cases = comment_cases(&model(base.path()));
    let runs = cases.len();
    in_parallel(cases, |(name, f, ext, style)| {
        let what = format!("{name} {}", style.name());
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let file = format!("impl{ext}");
        let path = dir.join(&file);
        let s = sample(f.as_ref(), f.comments());
        let header = format!("{}\r\ncode\r\n", (s.comment)("header"));
        let fields = json!([
            "status=approved",
            "asil=D",
            "owner=someone-with-a-long-name"
        ]);
        let create = |after: Option<&str>| {
            let mut args = json!({"type": "impl", "title": "T", "field": fields});
            match after {
                Some(a) => args["after"] = json!(a),
                None => args["file"] = json!(file),
            }
            op(dir, "create", args).unwrap_or_else(|e| panic!("{what}: {e}"))
        };

        // Without a line width: one line; with it, the check asks for a wrap.
        model_with_style(dir, &name, style.name());
        std::fs::write(&path, &header).unwrap();
        let id = create(None)["id"].as_str().unwrap().to_string();
        let one_line = std::fs::read_to_string(&path).unwrap();
        let open_line = one_line.lines().find(|l| l.contains("<tyr-item")).unwrap();
        assert!(
            open_line.contains("owner=\"someone-with-a-long-name\"")
                && open_line.contains("status="),
            "{what}: {one_line}"
        );
        let listed = op(dir, "list", json!({"full": true})).unwrap();
        let set = format!("comment: '{}'\n    line_width: 80", style.name());
        model_with(dir, &name, &set);
        let check = op(dir, "check", json!({})).unwrap();
        assert_eq!(check["warnings"], 1, "{what}: {check}");
        assert_eq!(check["diagnostics"][0]["code"], "long-tag", "{what}");
        let fixed = op(dir, "assign_ids", json!({})).unwrap();
        assert_eq!(fixed["warnings"], 0, "{what}: {fixed}");
        let wrapped = std::fs::read_to_string(&path).unwrap();
        assert!(
            !wrapped.replace("\r\n", "").contains('\n'),
            "{what}: CRLF kept"
        );
        assert!(
            wrapped.lines().all(|l| l.chars().count() <= 80),
            "{what}: {wrapped}"
        );
        let mut again = op(dir, "list", json!({"full": true})).unwrap();
        // Wrapping moves the closing tag, nothing else.
        again["items"][0]["line"] = listed["items"][0]["line"].clone();
        again["items"][0]["end_line"] = listed["items"][0]["end_line"].clone();
        assert_eq!(again["items"], listed["items"], "{what}");

        // `create` writes the same layout as the fix.
        std::fs::write(&path, &header).unwrap();
        let created = create(None);
        let new_id = created["id"].as_str().unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert_eq!(written.replace(new_id, &id), wrapped, "{what}");
        let line = created["line"].as_u64().unwrap() as usize;
        assert!(
            written
                .lines()
                .nth(line - 1)
                .unwrap()
                .contains("<tyr-item id="),
            "{what}"
        );
        let show = op(dir, "show", json!({"item": new_id})).unwrap();
        assert_eq!(
            show["fields"]["owner"], "someone-with-a-long-name",
            "{what}: {show}"
        );
        assert_eq!(show["data"], "T", "{what}: {written}");

        // `obsolete` and back: the same bytes; a second item after it is wrapped too.
        op(dir, "obsolete", json!({"item": new_id})).unwrap();
        let marked = std::fs::read_to_string(&path).unwrap();
        assert!(marked.contains("obsolete=\"true\""), "{what}");
        assert!(
            marked.lines().all(|l| l.chars().count() <= 80),
            "{what}: {marked}"
        );
        op(dir, "obsolete", json!({"item": new_id, "undo": true})).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), written, "{what}");
        create(Some(new_id));
        let check = op(dir, "check", json!({})).unwrap();
        assert_eq!(check["warnings"], 0, "{what}: {check}");
        assert_eq!(check["ok"], true, "{what}: {check}");
    });
    assert!(runs >= 40, "{runs}");
}

fn round_trip(dir: &Path, what: &str, f: &dyn Format, ext: &str, style: &CommentStyle) {
    round_trip_inner(dir, what, f, ext, style)
}

/// `set` in the item `id` of `path` (which holds `before`): an attribute changed, added and
/// removed, and a `<tyr-field>` node added beside the links, changed, and removed; each
/// field reads back, and removing what was added gives back the file byte for byte.
fn set_fields_round_trip(dir: &Path, what: &str, path: &Path, id: &str, before: &str) {
    let set = |fields: &[&str]| {
        op(dir, "set", json!({"item": id, "fields": fields}))
            .unwrap_or_else(|e| panic!("{what}: {e}"))
    };
    let field = |name: &str| {
        let show = op(dir, "show", json!({"item": id})).unwrap();
        show["fields"][name].as_str().map(str::to_string)
    };
    let r = set(&["owner=ann", "note=hello there"]);
    assert_eq!(r["changed"].as_array().unwrap().len(), 2, "{what}: {r}");
    assert_eq!(field("owner").as_deref(), Some("ann"), "{what}");
    assert_eq!(field("note").as_deref(), Some("hello there"), "{what}");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(
        text.contains("owner=\"ann\""),
        "{what}: an attribute: {text}"
    );
    assert!(
        text.contains("<tyr-field name=\"note\">hello there</tyr-field>"),
        "{what}: a node: {text}"
    );
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "{what}: CRLF kept"
    );
    let check = op(dir, "check", json!({})).unwrap();
    assert_eq!(check["ok"], true, "{what}: {check}");
    // Links: a node written as plain `title <url>`, an attribute escaped, both read back.
    set(&[
        "source=ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262>",
        "spec=[Spec](https://example.com/a?x=1&y=2)",
    ]);
    let text = std::fs::read_to_string(path).unwrap();
    assert!(
        text.contains(
            "<tyr-field name=\"source\">ISO 26262 <https://en.wikipedia.org/wiki/ISO_26262></tyr-field>"
        ),
        "{what}: {text}"
    );
    assert!(
        text.contains("spec=\"[Spec](https://example.com/a?x=1&amp;y=2)\""),
        "{what}: {text}"
    );
    let show = op(dir, "show", json!({"item": id})).unwrap();
    assert_eq!(
        show["fields"]["source"]["url"], "https://en.wikipedia.org/wiki/ISO_26262",
        "{what}"
    );
    assert_eq!(show["fields"]["source"]["title"], "ISO 26262", "{what}");
    assert_eq!(
        show["fields"]["spec"]["url"], "https://example.com/a?x=1&y=2",
        "{what}"
    );
    let check = op(dir, "check", json!({})).unwrap();
    assert_eq!(check["ok"], true, "{what}: {check}");
    assert!(
        op(
            dir,
            "set",
            json!({"item": id, "fields": ["source=see the standard"]})
        )
        .is_err()
    );
    set(&["source=", "spec="]);
    set(&["owner=`b` and \"`ob\"`", "note=a < b & `c`"]);
    let owner = "`b` and \"`ob\"`";
    assert_eq!(field("owner").as_deref(), Some(owner), "{what}");
    assert_eq!(field("note").as_deref(), Some("a < b & `c`"), "{what}");
    let r = set(&["owner=`b` and \"`ob\"`"]);
    assert_eq!(
        r["changed"].as_array().unwrap().len(),
        0,
        "{what}: unchanged"
    );
    set(&["owner=", "note="]);
    assert_eq!(std::fs::read_to_string(path).unwrap(), before, "{what}");
}

fn round_trip_inner(dir: &Path, what: &str, f: &dyn Format, ext: &str, style: &CommentStyle) {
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
    set_fields_round_trip(dir, what, &path, &id, &after_create);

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

/// <tyr-item id="7d3f2b64-0c0f-4f0e-9d0a-5e4a1c6f7b21" type="unittest">
/// Changes to several items in one pass write the bytes that the same changes one by one
/// write, in every format and comment style and in Markdown with either tag style, with and
/// without `line_width`: fields added, changed and removed as attributes and as nodes,
/// links added, removed and marked reviewed, several changes of one item, CRLF line endings
/// and a byte order mark; and doing it again changes nothing.
/// <tyr-link type="verifies" target="a4ea218a-3234-45ff-bd8f-a68d6407150e"></tyr-link>
/// </tyr-item>
#[test]
fn many_changes_write_what_one_by_one_does() {
    use crate::edit::{Change, ItemChanges, NewLink};
    let base = tempfile::tempdir().unwrap();
    let m = model(base.path());
    let mut cases = comment_cases(&m);
    let (_, markdown, ext) = (file_types(&m).into_iter())
        .find(|(n, ..)| n == "markdown")
        .unwrap();
    for style in ["fenced", "hidden"] {
        let marker = style.to_string();
        let style = CommentStyle::Line { marker };
        cases.push(("markdown".into(), markdown.clone(), ext.clone(), style));
    }
    in_parallel(cases, |(name, f, ext, style)| {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let setting = match (&style, name.as_str()) {
            (CommentStyle::Line { marker }, "markdown") => format!("tags: {marker}"),
            _ => format!("comment: '{}'", style.name()),
        };
        for width in ["", "\n    line_width: 80"] {
            let m = model_with(dir, &name, &format!("{setting}{width}"));
            let what = format!("{name} {setting}{width}");
            let mut reqs = Vec::new();
            for title in ["R", "Q"] {
                let args = json!({"type": "req", "file": "r.md", "title": title});
                let id = op(dir, "create", args).unwrap()["id"].clone();
                reqs.push(id.as_str().unwrap().to_string());
            }
            let file = format!("impl{ext}");
            let path = dir.join(&file);
            let s = sample(f.as_ref(), f.comments());
            let header = format!("\u{feff}{}\r\ncode\r\n", (s.comment)("header"));
            std::fs::write(&path, header).unwrap();
            let mut ids = Vec::new();
            for title in ["One", "Two", "Three", "Four"] {
                let args = json!({"type": "impl", "file": file, "title": title,
                    "fields": ["status=draft", "asil=A"], "link": [format!("implements={}", reqs[0])]});
                let made = op(dir, "create", args).unwrap_or_else(|e| panic!("{what}: {e}"));
                ids.push(made["id"].as_str().unwrap().to_string());
            }
            let field = |name: &str, value: &str| Change::Field {
                name: name.into(),
                value: (!value.is_empty()).then(|| value.to_string()),
                node: name == "note",
            };
            let link = || {
                Change::Link(NewLink {
                    link_type: "implements".into(),
                    target: reqs[1].clone(),
                    project: None,
                    reviewed: Some("v2:sha256:0123456789abcdef".into()),
                    text: None,
                    unknown: Vec::new(),
                })
            };
            let unlink = || Change::Unlink {
                link_type: None,
                target: reqs[0].clone(),
                project: None,
            };
            let print = || Change::Reviewed(vec![(0, "v2:sha256:00112233445566".into())]);
            // Not in the order of the file, and several of one item.
            let changes: Vec<ItemChanges> = [
                (1, vec![field("status", "approved"), field("asil", "")]),
                (
                    0,
                    vec![
                        field("owner", "someone-with-a-long-name"),
                        field("note", "a & b"),
                        link(),
                        print(),
                    ],
                ),
                (3, vec![field("status", "draft")]),
                (
                    2,
                    vec![
                        unlink(),
                        field("asil", ""),
                        field("status", ""),
                        link(),
                        field("note", "x"),
                        field("note", ""),
                        Change::Unreviewed(vec![0]),
                    ],
                ),
            ]
            .into_iter()
            .map(|(n, changes): (usize, _)| ItemChanges {
                id: ids[n].clone(),
                changes,
            })
            .collect();
            let before = std::fs::read(&path).unwrap();
            for it in &changes {
                for c in &it.changes {
                    let one = [ItemChanges {
                        id: it.id.clone(),
                        changes: vec![c.clone()],
                    }];
                    crate::edit::change_items(&m, &path, &one)
                        .unwrap_or_else(|e| panic!("{what}: {e}"));
                }
            }
            let one_by_one = std::fs::read_to_string(&path).unwrap();
            assert!(
                !one_by_one.replace("\r\n", "").contains('\n'),
                "{what}: {one_by_one:?}"
            );
            std::fs::write(&path, &before).unwrap();
            let done = crate::edit::change_items(&m, &path, &changes).unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                one_by_one,
                "{what}"
            );
            assert_eq!(
                done,
                [
                    vec![1, 1],
                    vec![1, 1, 1, 1],
                    vec![0],
                    vec![1, 1, 1, 1, 1, 1, 1]
                ],
                "{what}"
            );
            let done = crate::edit::change_items(&m, &path, &changes[..1]).unwrap();
            assert_eq!(done, [[0, 0]], "{what}");
            std::fs::remove_file(&path).unwrap();
        }
    });
}
