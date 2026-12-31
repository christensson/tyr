//! Every call of the browser app that writes says what the person saw, or why it need not
//! (SW-WEB-6): tests over the source, in which each such call is found. They show that a hash
//! is sent, not that it is the right one; for a link the server then takes none for reviewed.

use tyr_core::api::ops;

/// Operations that only the browser calls, not among the core's [`ops`]: these read.
const READS: &str = "affected chapter deleting downstream files find groups how_far images judged like \
    links may_undo_split model_lines narrow pins places results reviewed shown split_look \
    still_lost users";

/// How a call that does not name a hash itself is covered.
enum Says {
    /// This stands in the file, for the arguments made there.
    There(&'static str, &'static str),
    /// Each of these stands there, for the ways the arguments are made; the rest compares
    /// nothing, since…
    Each(&'static [(&'static str, &'static str)], &'static str),
    /// Nothing is compared, since…
    Not(&'static str),
    /// It writes nothing: it asks what would change, or reads.
    Reads(&'static str),
}
use Says::{Each, Not, Reads, There};

/// Where the core makes the call that points links at another item.
const ASKING: &str = "../../tyr-core/src/api/link/asking.rs";

/// The calls that don't name a hash themselves, by file and operation (or what stands in its
/// place), each once per call.
const CALLS: &[(&str, &str, Says)] = &[
    (
        "build.rs",
        "ref",
        Each(
            &[("build.rs", r#"a["expected"] = json!(e);"#)],
            "a document has no hash, and a reference put into one takes nothing away",
        ),
    ),
    ("change.rs", "set", Reads("a.args(true)")),
    (
        "change.rs",
        "op",
        Each(
            &[
                ("change.rs", r#""unreviewed": true,"#),
                (
                    "change.rs",
                    r#""link_type": c.link.get_untracked(), "expected": hashes}"#,
                ),
                (ASKING, "expected_to: hash(to),"),
            ],
            "nothing: one of these for each kind of change",
        ),
    ),
    ("change_key.rs", "set", Reads("\"check\": true")),
    ("change_key.rs", "set", Reads("\"check\": true")),
    (
        "change_key.rs",
        "set",
        There("edit.rs", r#"args["expected"] = v["hash"].clone();"#),
    ),
    (
        "edit.rs",
        "assign_ids",
        Not("writes the words tyr keeps, as `check --fix`"),
    ),
    (
        "edit.rs",
        "set",
        There("edit.rs", r#"args["expected"] = v["hash"].clone();"#),
    ),
    (
        "edit.rs",
        "unlink",
        Not("the one link is named: it goes, or is gone"),
    ),
    (
        "edit.rs",
        "obsolete",
        There("edit.rs", r#""undo": obsolete, "expected": h1}"#),
    ),
    (
        "edit.rs",
        "set",
        There(
            "edit.rs",
            r#""text": text.get_untracked(), "expected": expected}"#,
        ),
    ),
    (
        "edit.rs",
        "review",
        There("views/review.rs", r#""expected_item": item_read"#),
    ),
    (
        "edit.rs",
        "review",
        Reads(r#"still["list"] = json!(true);"#),
    ),
    (
        "itemize/form.rs",
        "create",
        There("itemize/form.rs", r#"a["links_read"] = "#),
    ),
    (
        "model.rs",
        "edit_model",
        There("model.rs", r#""content": text, "expected": hash}"#),
    ),
    (
        "model.rs",
        "edit_model",
        Reads(r#""content": text, "check": true}"#),
    ),
    (
        "moving.rs",
        "move",
        There("moving.rs", r#"a["expected"] = json!(hashes);"#),
    ),
    (
        "pins.rs",
        "op",
        Not("the user's own pins, no file of the project"),
    ),
    ("pins.rs", "op", Not("the way of the calls listed here")),
    ("pins.rs", "op", Not("the way of the calls listed here")),
    (
        "pointing.rs",
        "op(&look)",
        There(ASKING, "expected_to: hash(to),"),
    ),
    (
        "shell/top_bar.rs",
        "let_go",
        Not("what the server kept of a folder that went, as shown"),
    ),
    (
        "splitting.rs",
        "undo_split",
        Not("the files as the split left them are compared by the server"),
    ),
    (
        "splitting.rs",
        "split",
        There(
            "../../tyr-core/src/api/split/form.rs",
            r#""expected": l.link.hash"#,
        ),
    ),
    (
        "state.rs",
        "review",
        Reads(r#"{"list": true, "reviewed_version": false}"#),
    ),
    (
        "views/check.rs",
        "assign_ids",
        Not("writes the words tyr keeps, as `check --fix`"),
    ),
    (
        "views/document.rs",
        "ref",
        There("views/document.rs", r#""line": line, "expected": hash}"#),
    ),
    ("views/review.rs", "review", Reads("version_read")),
    (
        "views/review/groups.rs",
        "review",
        There("views/review/groups.rs", r#"json!({"group": id})"#),
    ),
    (
        "views/review/no.rs",
        "op",
        Each(
            &[(ASKING, "expected_to: hash(to),")],
            "a link removed is named: it goes, or is gone",
        ),
    ),
    (
        "chapters/form.rs",
        "edit_doc",
        Each(
            &[(
                "chapters/form.rs",
                r#"args["expected"] = json!(look.expected);"#,
            )],
            "a new chapter or text goes beside a heading or item that is named, and takes \
             nothing away",
        ),
    ),
];

/// A call of `code` that sends an operation: the operation, or what stands in its place, and
/// all its arguments.
fn calls(code: &str) -> Vec<(String, String)> {
    let starts = [
        "write(",
        "write_in(",
        "write_in_form(",
        "write_text(",
        "write_boxed(",
    ];
    let sends = ["api::read(", "api::op(", "api::op_as"];
    let mut out = Vec::new();
    let mut each = |at: usize, with_project: bool| {
        let open = at + code[at..].find('(').unwrap();
        let mut depth = 0;
        let end = code[open..].find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth == 0
        });
        let args = &code[open + 1..open + end.unwrap()];
        let mut parts = args.split(',').map(str::trim);
        let op = parts.nth(usize::from(with_project)).unwrap_or_default();
        out.push((op.trim_matches('"').to_string(), args.to_string()));
    };
    for name in starts {
        for (at, _) in code.match_indices(name) {
            // By any path but the standard library's; not the end of a longer name, a method,
            // its definition, nor a text's `write_in`.
            let before =
                code[..at].trim_end_matches(|c: char| c.is_alphanumeric() || "_:".contains(c));
            let path = &code[before.len()..at];
            let own = !before.ends_with('.')
                && (path.is_empty() || path.ends_with("::"))
                && !["Write::", "io::", "fs::"]
                    .iter()
                    .any(|std| path.ends_with(std));
            if own && !before.ends_with("fn ") && !code[at..].starts_with("write_in(at") {
                // Pins' own `write_in` is told the project too.
                each(at, name == "write_in(");
            }
        }
    }
    for name in sends {
        for (at, _) in code.match_indices(name) {
            each(at, true);
        }
    }
    // Through `Latest`: `x.read(WAIT, OP, …)`, the wait a number or a constant.
    for (at, _) in code.match_indices(".read(") {
        let args = &code[at + 6..];
        let wait = args.split(',').next().unwrap_or_default().trim();
        let is_wait = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
        let op = args.split(',').nth(1).unwrap_or_default().trim_start();
        if op.starts_with('"') || !wait.is_empty() && wait.chars().all(is_wait) {
            each(at, true);
        }
    }
    out
}

/// Whether a call may write: of an operation of the core that does, or of one not known.
fn may_write(op: &str) -> bool {
    match ops::find(op) {
        // A pin is the user's own, in no file of the project.
        Ok(o) => o.kind != ops::Kind::Read && !o.personal(),
        Err(_) => !READS.split_whitespace().any(|r| r == op),
    }
}

/// What is wrong with the calls of `code` in `file`: `listed` are taken out of as they are
/// found. A link that is made says which text of its target was seen, or that none was.
fn unsaid<'a>(
    file: &str,
    code: &str,
    listed: &mut Vec<&'a (&'a str, &'a str, Says)>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (op, args) in calls(code) {
        // `edit::write` and its like pass on what their callers name.
        if (file, op.as_str()) == ("edit.rs", "name") || !may_write(&op) {
            continue;
        }
        let of_link = match op.as_str() {
            "link" => args.contains("\"to_read\"") || args.contains("\"unreviewed\": true"),
            "create" => args.contains("\"links_read\""),
            _ => true,
        };
        if args.contains("\"expected\":") && of_link {
            continue;
        }
        match listed.iter().position(|(f, o, _)| *f == file && *o == op) {
            Some(k) => {
                listed.remove(k);
            }
            None => out.push(format!("{file}: `{op}` names no hash of what was seen")),
        }
    }
    out
}

/// The app's code, tests left out, by file.
pub fn sources() -> Vec<(String, String)> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut left, mut out) = (vec![src.clone()], Vec::new());
    while let Some(dir) = left.pop() {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                left.push(path);
                continue;
            }
            let name = path.strip_prefix(&src).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            // `api.rs` and `latest.rs` send what they are given; the rest are tests.
            let not = ["api.rs", "latest.rs", "names.rs", "writes.rs"].contains(&&*name);
            if not || !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
            out.push((name, code.to_string()));
        }
    }
    out
}

/// <tyr-item id="bd87b607-23cf-40a4-b0b5-0bdafec2ba48" type="unittest">
/// Each call of the web app that writes to the project names the hash of what the person saw,
/// and one that makes a link that of its target or that nobody read it; or it stands in a list,
/// once a call, with where its hash is named or the reason why none is needed. A new call that
/// does neither fails, and so does a line of the list whose call or hash is gone.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn every_write_says_what_was_seen() {
    let mut listed: Vec<_> = CALLS.iter().collect();
    let all = sources();
    let mut wrong: Vec<String> = Vec::new();
    for (file, code) in &all {
        wrong.extend(unsaid(file, code, &mut listed));
    }
    wrong.extend(
        listed
            .iter()
            .map(|(f, op, _)| format!("{f}: no such call of `{op}` is left")),
    );
    let core = |file: &str| {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        std::fs::read_to_string(src.join(file)).unwrap()
    };
    for (file, op, says) in CALLS {
        let proofs = match says {
            There(at, words) => vec![(*at, *words)],
            Each(all, why) => {
                assert!(!why.is_empty());
                all.to_vec()
            }
            Reads(words) => vec![(*file, *words)],
            Not(why) => {
                assert!(!why.is_empty());
                continue;
            }
        };
        for (at, words) in proofs {
            let code = match all.iter().find(|(f, _)| f == at) {
                Some((_, code)) => code.clone(),
                None => core(at),
            };
            if !code.contains(words) {
                wrong.push(format!("{file}: `{op}`: {at} has no `{words}`"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "a call that writes names the hash of what was seen, or stands in CALLS with the \
         reason:\n{}",
        wrong.join("\n")
    );
}

/// <tyr-item id="0cf1d910-fb32-48d7-a813-06568db98def" type="unittest">
/// A call that writes and names no hash is found, however it is written, and one that reads,
/// pins, or names a hash is not; a link needs the hash of its target besides.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_without_a_hash_is_found() {
    let found = |code: &str| unsaid("x.rs", code, &mut Vec::new()).len();
    for code in [
        r#"write("ref", json!({"from": f, "remove": true, "line": 3}), "Removed", then)"#,
        r#"crate::edit::write("delete", json!({"items": ids}), "Deleted", then)"#,
        r#"write_boxed("create", json!({"expected": h}), done, true, false, then)"#,
        r#"write_in_form("link", json!({"to": to, "expected": hash()}), "Linked", then)"#,
        r#"api::read(&p, "set", args).await"#,
        r#"api::op_as::<Done>(&p, "something_new", args).await"#,
        "write(op, args, done, then)",
        r#"asks.read(0, "set", Some(a), then)"#,
        "asks.read(TEXT_MS, op, Some(a), then)",
        r#"edit::write("delete", json!({"items": ids}), "Deleted", then)"#,
        r#"super::edit::write_text("set", args, "Saved", fix, then)"#,
        "write(name, args, done, then)",
    ] {
        assert_eq!(found(code), 1, "{code}");
    }
    for code in [
        r#"write("ref", json!({"line": 3, "expected": hash}), "Removed", then)"#,
        r#"write("link", json!({"expected": hash(), "to_read": read}), "Linked", then)"#,
        r#"api::read(&p, "show", json!({"item": id})).await"#,
        r#"asks.read(0, "judged", a, then)"#,
        r#"write("pin", json!({"items": [i]}), true)"#,
        "pub fn write(name: &str, args: Value) {}",
        "std::io::Write::write(out, x)",
        "std::fs::write(path, x)",
        "out.write(x, y)",
        "lock.read(project)",
    ] {
        assert_eq!(found(code), 0, "{code}");
    }
}
