//! The app's own source, for the tests that read all of it (tests only).

use std::collections::BTreeSet;
use std::path::Path;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Where the tests of a file begin, also those in a file of their own.
const TESTS: &str = "\n#[cfg(test)]\nmod tests";

/// The app's files without their tests, by name (below `src`, with `/`): each up to its
/// `mod tests`, and no file that only the tests are built with.
pub fn app() -> Vec<(String, String)> {
    let all = files();
    // A walk that reads nothing would find no fault.
    assert!(all.len() > 90, "{}", all.len());
    without_tests(all)
}

/// Every source file, whole, by name.
fn files() -> Vec<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut left, mut out) = (vec![src.clone()], Vec::new());
    while let Some(dir) = left.pop() {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                left.push(path);
                continue;
            }
            let name = path.strip_prefix(&src).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            if name.ends_with(".rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((name, text.replace("\r\n", "\n")));
            }
        }
    }
    out.sort();
    out
}

fn without_tests(mut all: Vec<(String, String)>) -> Vec<(String, String)> {
    let tests: Vec<String> = all
        .iter()
        .flat_map(|(f, text)| test_only(f, text))
        .collect();
    let of_tests = |file: &str| {
        let below = |m: &String| file.strip_prefix(&**m).is_some_and(|r| r.starts_with('/'));
        (tests.iter()).any(|m| file.strip_suffix(".rs") == Some(m) || below(m))
    };
    all.retain(|(file, _)| !of_tests(file));
    for (_, text) in &mut all {
        let end = text.find(TESTS).unwrap_or(text.len());
        text.truncate(end);
    }
    all
}

/// The modules in files of their own that `file` declares for the tests alone: the path of
/// each without `.rs`, below which its parts are.
fn test_only(file: &str, text: &str) -> Vec<String> {
    let dir = match file.rsplit_once('/').unwrap_or(("", file)) {
        ("", "main.rs") => String::new(),
        (dir, "mod.rs") => format!("{dir}/"),
        _ => format!("{}/", file.trim_end_matches(".rs")),
    };
    let lines: Vec<&str> = text.lines().collect();
    (lines.windows(2))
        .filter(|w| w[0] == "#[cfg(test)]")
        .filter_map(|w| w[1].strip_prefix("mod ")?.strip_suffix(';'))
        .map(|name| format!("{dir}{name}"))
        .collect()
}

/// <tyr-item id="bf6b5827-ec23-4ebd-8af5-a7c15788e822" type="unittest">
/// The tests that read all of the app's source take a call in a file for one of the app's, and
/// none in its tests, whether they stand at its end or in a file of their own, with its parts.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
/// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
/// </tyr-item>
#[test]
fn tests_in_their_own_file_are_left_out() {
    let call = "fn f() {\n    api::op(1);\n}\n";
    let inline = format!("{call}\n#[cfg(test)]\nmod tests {{\n    {call}}}\n");
    let apart = format!("{call}\n#[cfg(test)]\nmod tests;\n");
    let files = [
        ("main.rs", "mod a;\nmod b;\n\n#[cfg(test)]\nmod names;\n"),
        ("names.rs", call),
        ("a.rs", &inline),
        ("b.rs", &apart),
        ("b/tests.rs", &format!("mod part;\n{call}")),
        ("b/tests/part.rs", call),
        // Of the app, though their names say otherwise.
        ("b/names.rs", call),
        ("domain.rs", &apart),
        ("domain/tests.rs", call),
        ("b/tests_of.rs", call),
        ("c/tests.rs", call),
    ];
    let all = files.map(|(f, text)| (f.to_string(), text.to_string()));
    let found: Vec<(String, usize)> = (without_tests(all.to_vec()).into_iter())
        .map(|(f, code)| (f, code.matches("api::op(").count()))
        .collect();
    let found: Vec<(&str, usize)> = found.iter().map(|(f, n)| (&**f, *n)).collect();
    let app = [
        "a.rs",
        "b.rs",
        "b/names.rs",
        "domain.rs",
        "b/tests_of.rs",
        "c/tests.rs",
    ];
    let mut expected = vec![("main.rs", 0)];
    expected.extend(app.map(|f| (f, 1)));
    assert_eq!(found, expected);
}

/// <tyr-item id="1e7bd2e4-7509-4247-8c06-fe400d5f9910" type="unittest">
/// The tests that read all of the app's source miss none of it: of the files on disk only those
/// of tests are left out, and of a file only its tests, so that code after them is not lost.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
/// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
/// </tyr-item>
#[test]
fn only_tests_are_left_out() {
    let (all, app) = (files(), app());
    let kept: BTreeSet<&str> = app.iter().map(|(f, _)| &**f).collect();
    let out: Vec<&str> = (all.iter().map(|(f, _)| &**f))
        .filter(|f| !kept.contains(f) && !f.ends_with("/tests.rs") && !f.contains("/tests/"))
        .collect();
    let named = [
        "model/diagram/measure.rs",
        "names.rs",
        "sources.rs",
        "writes.rs",
    ];
    assert_eq!(out, named, "a file only the tests are built with");
    let of_tests = |f: &&&str| f.ends_with("/tests.rs") || f.contains("/tests/");
    let read: Vec<&&str> = kept.iter().filter(of_tests).collect();
    assert!(read.is_empty(), "tests read as the app's code: {read:?}");
    for (file, code) in &app {
        let (_, text) = all.iter().find(|(f, _)| f == file).unwrap();
        let rest: TokenStream = text[code.len()..].parse().unwrap();
        let mut rest = rest.into_iter().peekable();
        while rest.peek().is_some() {
            let mark: String = rest.by_ref().take(2).map(|t| t.to_string()).collect();
            let mark: String = mark.split_whitespace().collect();
            assert_eq!(
                mark, "#[cfg(test)]",
                "{file}: code after its tests is not read"
            );
            // The item, up to its body or `;`.
            rest.by_ref().find(|t| match t {
                TokenTree::Punct(p) => p.as_char() == ';',
                TokenTree::Group(g) => g.delimiter() == Delimiter::Brace,
                _ => false,
            });
        }
    }
}
