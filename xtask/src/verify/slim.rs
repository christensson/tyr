//! Which tests of the command line can end differently in a tyr built without its optional
//! front ends: the only ones of the tests in `crates/tyr/tests/cli/` that a plain `verify`
//! runs a second time there (CI's `no-default-features` lane and `verify --full` run all).
//!
//! The features cut whole modules out, which the compiler checks, and change a few places
//! that a command reaches in both builds: [`GATES`], held to the code by a test. A command
//! reaches one of those only by a word: the name of a front end's command (`tui`, `mcp`,
//! `webui`, `point`), `--tui` or `--rendered`. So a test that has none of them, asks for no
//! feature (`cfg!(feature = "tui")`) and calls no helper that does either sees the same
//! tyr twice.
//!
//! The rest are left out by name (`--skip`), not the others chosen: a test this file cannot
//! read runs.

use std::collections::BTreeSet;
use std::path::Path;

/// Words by which a command line reaches a place that the features change. Whole words of a
/// test's code, so `--tui` and `"tyr tui"` are both `tui`.
const WORDS: &[&str] = &["tui", "mcp", "webui", "rendered"];
/// The same, as the start of a string only: an ordinary word otherwise.
const COMMANDS: &[&str] = &["point"];

const TESTS: &str = "crates/tyr/tests/cli";

/// A `fn` at the left margin, as rustfmt writes it.
struct Fn {
    /// Its path in the test binary: `doc::doc_command`, or `git` in `main.rs`.
    path: String,
    name: String,
    test: bool,
    /// Its attributes and lines, without comment lines.
    code: String,
}

/// The tests of the binary `cli` that end the same without the optional front ends, by
/// their names there.
pub fn same_tests(root: &Path) -> Vec<String> {
    let mut files: Vec<(Vec<Fn>, String)> = Vec::new();
    let read = |file: &Path, module: Option<&str>| {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        fns(&text, module)
    };
    let dir = root.join(TESTS);
    let mut entries: Vec<_> = (std::fs::read_dir(&dir).into_iter().flatten())
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    entries.sort();
    for file in &entries {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        files.push(read(file, (stem != "main").then_some(&*stem)));
    }
    files.push(read(
        &root.join("crates/tyr/tests/common/mod.rs"),
        Some("common"),
    ));
    same(&files)
}

/// [`same_tests`] of `files`: each file's functions and the rest of its code.
fn same(files: &[(Vec<Fn>, String)]) -> Vec<String> {
    let all: Vec<(usize, &Fn)> = (files.iter().enumerate())
        .flat_map(|(n, (fns, _))| fns.iter().map(move |f| (n, f)))
        .collect();
    // A constant or a macro with such a word: any function of its file may use it.
    let whole: Vec<bool> = files.iter().map(|(_, rest)| differs(rest)).collect();
    let mut out: Vec<bool> = (all.iter())
        .map(|(n, f)| whole[*n] || differs(&f.code))
        .collect();
    // Whoever names one of them, by the name alone: two of the same name count as one.
    loop {
        let names: BTreeSet<&str> = (all.iter().zip(&out))
            .filter(|(_, o)| **o)
            .map(|((_, f), _)| f.name.as_str())
            .collect();
        let more: Vec<usize> = (0..all.len())
            .filter(|&i| !out[i] && words(&all[i].1.code).any(|w| names.contains(w)))
            .collect();
        if more.is_empty() {
            break;
        }
        for i in more {
            out[i] = true;
        }
    }
    (all.iter().zip(&out))
        .filter(|((_, f), o)| f.test && !**o)
        .map(|((_, f), _)| f.path.clone())
        .collect()
}

/// Whether `code` asks for a feature or has a word that reaches what they change.
fn differs(code: &str) -> bool {
    code.contains("feature = ")
        || words(code).any(|w| WORDS.contains(&w))
        || (COMMANDS.iter()).any(|c| code.contains(&format!("\"{c}")))
}

fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
}

/// The functions at the left margin of `text`, in `module`, and the code outside of them
/// (without `mod` lines and comments).
fn fns(text: &str, module: Option<&str>) -> (Vec<Fn>, String) {
    let (mut out, mut rest) = (Vec::new(), String::new());
    let (mut head, mut lines) = (String::new(), text.lines());
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        if line.starts_with("#[") {
            head += line;
            head += "\n";
            continue;
        }
        let name = (line.strip_prefix("pub(crate) "))
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line)
            .strip_prefix("fn ")
            .and_then(|r| r.split(['(', '<']).next());
        let Some(name) = name else {
            if !(line.starts_with("mod ") && line.ends_with(';')) {
                rest += &std::mem::take(&mut head);
                rest += line;
                rest += "\n";
            }
            head.clear();
            continue;
        };
        let test = head.lines().any(|l| l == "#[test]");
        let mut code = std::mem::take(&mut head) + line + "\n";
        if !line.ends_with('}') {
            for line in lines.by_ref() {
                if !line.trim_start().starts_with("//") {
                    code += line;
                    code += "\n";
                }
                if line == "}" {
                    break;
                }
            }
        }
        out.push(Fn {
            path: module.map_or(name.to_string(), |m| format!("{m}::{name}")),
            name: name.to_string(),
            test,
            code,
        });
    }
    (out, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the code that both builds of tyr have differs by a feature: the file, how the
    /// line below the gate starts (or the gate's own, for `cfg!`), and by which of [`WORDS`]
    /// and [`COMMANDS`] a command reaches it; none where no test does.
    const GATES: &[(&str, &str, &[&str])] = &[
        ("main.rs", "Command::Mcp(", &["mcp"]),
        ("main.rs", "Command::Webui(", &["webui"]),
        ("main.rs", "Command::Point(", &["point"]),
        ("main.rs", "Command::Tui(", &["tui"]),
        // `tyr tui --mcp`, inside `Command::Tui`.
        ("main.rs", "{", &["tui"]),
        ("main.rs", "Command::Show(ShowCli {", &["tui"]),
        ("main.rs", "Command::Doc(DocCli {", &["tui"]),
        (
            "main.rs",
            "Command::List(cli::ListCli { tui: true",
            &["tui"],
        ),
        ("main.rs", "Command::List(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Trace(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Check(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Events(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Coverage(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Review(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Model(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Impact(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Diff(a) if a.tui", &["tui"]),
        ("main.rs", "Command::Log(a) if a.tui", &["tui"]),
        // `show_mode`: refuses --rendered; without it only a terminal gets rendered text.
        (
            "main.rs",
            "if cfg!(not(feature = \"tui\")) {",
            &["rendered"],
        ),
        // The width of a terminal: the output of a test is none.
        ("render.rs", "if let Ok((w, _)) = ratatui", &[]),
        ("render/document.rs", "TextMode::Rendered {", &["rendered"]),
        (
            "render/show.rs",
            "if let (TextMode::Rendered {",
            &["rendered"],
        ),
        (
            "render/show.rs",
            "for l in rendered_markdown(",
            &["rendered"],
        ),
        // No renderer, below the arm `TextMode::Rendered`.
        ("render/show.rs", "{", &["rendered"]),
    ];

    /// The places of `text` where a feature changes code that both builds have: every line
    /// that names a feature but for the gates of whole items (whose users the compiler
    /// finds) and of lints.
    fn gates(text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("feature = \"") || line.starts_with("//") {
                continue;
            }
            if !line.starts_with("#[") {
                out.push(line.to_string());
                continue;
            }
            let lint = line.starts_with("#[cfg_attr(") && line.contains(", allow(");
            let below = (lines[i + 1..].iter())
                .find(|l| !l.starts_with("#[") && !l.starts_with("//"))
                .unwrap_or(&"");
            let word = (below.strip_prefix("pub(crate) "))
                .or_else(|| below.strip_prefix("pub "))
                .unwrap_or(below)
                .split_whitespace()
                .next()
                .unwrap_or("");
            let items = [
                "mod", "use", "fn", "type", "struct", "enum", "const", "static",
            ];
            // An item for a build without the feature may stand beside another one of its name.
            if lint || (items.contains(&word) && !line.contains("not(")) {
                continue;
            }
            out.push(below.to_string());
        }
        out
    }

    fn sources(dir: &Path, below: &str, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let name = format!("{below}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                sources(&e.path(), &format!("{name}/"), out);
            } else if name.ends_with(".rs") {
                out.push((name, std::fs::read_to_string(e.path()).unwrap()));
            }
        }
    }

    /// <tyr-item id="4a01305b-4458-4363-92c5-19638c29d111" type="unittest">
    /// Every place where a feature changes code that tyr has with and without its optional
    /// front ends is known with the word by which a command reaches it, so that `verify`
    /// finds the tests that can end differently without them; and the two libraries, whose
    /// tests it does not run again, have no feature.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_place_a_feature_changes_is_reached_by_a_known_word() {
        let root = crate::root();
        let mut files = Vec::new();
        sources(&root.join("crates/tyr/src"), "", &mut files);
        // Modules only a build with a feature has: `mod` lines of main.rs, by their gates.
        let main = (files.iter()).find(|(f, _)| f == "main.rs");
        let main = main.unwrap().1.clone();
        let lines: Vec<&str> = main.lines().collect();
        let gated: Vec<&str> = (lines.windows(2))
            .filter(|w| w[0].starts_with("#[cfg(") && w[0].contains("feature = "))
            .filter(|w| !w[0].contains("not("))
            .filter_map(|w| w[1].strip_prefix("mod ")?.strip_suffix(';'))
            .collect();
        for m in ["tui", "mcp", "webui"] {
            assert!(gated.contains(&m), "{m} in {gated:?}");
        }
        files.retain(|(f, _)| {
            let module = f.split(['/', '.']).next().unwrap();
            !gated.contains(&module)
        });
        let mut used = BTreeSet::new();
        for (file, text) in &files {
            for gate in gates(text) {
                let known = (GATES.iter()).position(|(f, s, _)| f == file && gate.starts_with(s));
                used.insert(known.unwrap_or_else(|| {
                    panic!(
                        "crates/tyr/src/{file}: `{gate}` differs by a feature; add it to GATES \
                         in xtask/src/verify/slim.rs with the word by which a command reaches it"
                    )
                }));
            }
        }
        assert_eq!(used.len(), GATES.len(), "a gate that is gone");
        for (file, gate, by) in GATES {
            for w in *by {
                assert!(
                    WORDS.contains(w) || COMMANDS.contains(w),
                    "{file}: {gate}: {w}"
                );
            }
        }
        for krate in ["tyr-core", "tyr-server"] {
            let dir = root.join("crates").join(krate);
            let toml = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
            assert!(!toml.contains("[features]"), "{krate} has features");
            assert!(!toml.contains("optional = true"), "{krate}");
        }
    }

    /// <tyr-item id="5b74eaae-67a4-4983-aae1-aab8aa26c661" type="unittest">
    /// Without the optional front ends `verify` runs a test of the command line again when
    /// it asks for a feature, has a front end's command, `--tui` or `--rendered`, or uses a
    /// function or constant that does, and every test it cannot read; it leaves out the
    /// others by their names in the test binary.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_tests_that_can_differ_run_without_the_front_ends() {
        let text = concat!(
            "use super::*;\n\n",
            "/// Opens the tui.\n#[test]\nfn plain() {\n    tyr(&[\"list\"]); // tui\n    helper();\n}\n\n",
            "#[test]\nfn flag() {\n    tyr(&[\"list\", \"--tui\"]);\n}\n\n",
            "#[test]\nfn asks() {\n    if cfg!(feature = \"x\") {}\n}\n\n",
            "#[cfg(not(feature = \"x\"))]\n#[test]\nfn only_there() {\n    a();\n}\n\n",
            "#[test]\nfn pointed() {\n    tyr(&[\"point\", \"A\"]);\n}\n\n",
            "#[test]\nfn at_a_point() {\n    // at the \"point\"\n    point();\n}\n\n",
            "fn helper() {}\n\n",
            "fn opens() {\n    tyr(&[\"mcp\"]);\n}\n\n",
            "fn between() {\n    opens();\n}\n\n",
            "#[test]\nfn by_helpers() {\n    between();\n}\n\n",
            "mod inner {\n    #[test]\n    fn unread() {}\n}\n",
        );
        let main = "mod tui;\n#[test]\nfn top() {\n    x();\n}\n";
        assert_eq!(
            same(&[fns(text, Some("a")), fns(main, None)]),
            ["a::at_a_point", "top"]
        );
        let text = text.replace(" // tui", "");
        assert_eq!(
            same(&[fns(&text, Some("a")), fns(main, None)]),
            ["a::plain", "a::at_a_point", "top"]
        );
        let constant = "const ALL: &[&str] = &[\"webui\"];\n#[test]\nfn t() {\n    x(ALL);\n}\n";
        assert!(same(&[fns(constant, Some("b"))]).is_empty());

        let same = same_tests(&crate::root());
        for t in ["doc::doc_command", "tui::tui_needs_a_terminal"] {
            assert!(!same.iter().any(|s| s == t), "{t}");
        }
        assert!(same.iter().any(|s| s.starts_with("list::")), "{same:?}");
    }
}
