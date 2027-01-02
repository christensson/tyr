//! tyr-core: the library behind tyr (Type Your Requirements).
//!
//! Requirements live as `<tyr-item>` nodes in Markdown and source files; a `tyr-model.yaml`
//! at the project root says which item types, fields and links are allowed. This crate
//! reads, checks, queries and edits them. It has no user interface: the `tyr` binary (CLI,
//! TUI, MCP server) and any other frontend build on [`api`]. See
//! `docs/architecture.md`.

#[cfg(test)]
mod alloc_count;

// In the browser: the same interface, matches and messages over one small engine.
#[cfg(target_arch = "wasm32")]
extern crate tyr_regex as regex;

pub mod api;
pub mod autolink;
pub mod check;
pub mod decided;
pub mod derive;
pub mod diagnostic;
pub mod diff;
pub mod disk;
pub mod display;
pub mod edit;
pub mod error;
pub mod events;
pub mod exceptions;
pub mod formats;
pub mod fuzzy;
pub mod graph;
#[cfg(test)]
mod growth;
pub mod known_gaps;
pub mod linktext;
pub mod lock;
pub mod markdown;
pub mod model;
pub mod not_read;
pub mod parse;
pub mod pins;
pub mod query;
pub mod query_builder;
pub mod refs;
pub mod resolver;
pub mod review;
pub mod scan;
pub mod shell;
pub mod sort;
pub mod stop;
pub mod store;
pub mod template;
pub mod users;
pub mod vcs;
pub mod written;

pub use error::{Context, Error, ErrorKind, Gone, Result};

#[cfg(test)]
pub(crate) mod tests {
    /// <tyr-item id="ab2d58bf-2014-45c5-be75-c3a0eb08469b" type="unittest">
    /// The core library depends on no command-line, terminal, MCP or async-runtime crate.
    /// <tyr-link type="verifies" target="31769c08-a089-4af4-a364-45b8131b458c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_frontend_dependencies() {
        let toml = include_str!("../Cargo.toml");
        let deps = toml
            .split("\n[")
            .find(|s| s.starts_with("dependencies]"))
            .expect("a [dependencies] table");
        let names: Vec<&str> = deps
            .lines()
            .skip(1)
            .filter_map(|l| l.split(['=', '.']).next())
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.starts_with('#'))
            .collect();
        assert!(names.contains(&"serde"), "{names:?}");
        for banned in [
            "clap",
            "clap_complete",
            "ratatui",
            "crossterm",
            "rmcp",
            "tokio",
            "anstream",
            "anyhow",
        ] {
            assert!(!names.contains(&banned), "tyr-core depends on {banned}");
        }
    }

    /// The text of `src` with comments and string and character literals blanked out,
    /// line breaks kept, so that a line number of the result is the source's.
    fn code_only(src: &str) -> String {
        let b = src.as_bytes();
        let mut out = String::with_capacity(src.len());
        let blank = |out: &mut String, s: &[u8]| {
            out.extend(s.iter().map(|c| if *c == b'\n' { '\n' } else { ' ' }));
        };
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\'' && char_literal(&src[i..]).is_none() {
                // A lifetime or label.
                out.push('\'');
                i += 1;
                continue;
            }
            let rest = &b[i..];
            let end = if rest.starts_with(b"//") {
                rest.iter().position(|c| *c == b'\n').unwrap_or(rest.len())
            } else if rest.starts_with(b"/*") {
                (rest.windows(2).position(|w| w == b"*/")).map_or(rest.len(), |p| p + 2)
            } else if rest[0] == b'"' || raw_string(rest) {
                // A string, raw (`r"…"`, `r#"…"#`) or with escapes.
                let hashes = rest.iter().skip(1).take_while(|c| **c == b'#').count();
                if rest[0] == b'r' {
                    let close: Vec<u8> = std::iter::once(b'"')
                        .chain(std::iter::repeat_n(b'#', hashes))
                        .collect();
                    let open = 2 + hashes;
                    (rest[open..].windows(close.len()).position(|w| w == close))
                        .map_or(rest.len(), |p| open + p + close.len())
                } else {
                    let mut j = 1;
                    while j < rest.len() && rest[j] != b'"' {
                        j += if rest[j] == b'\\' { 2 } else { 1 };
                    }
                    (j + 1).min(rest.len())
                }
            } else if let Some(n) = char_literal(&src[i..]) {
                n
            } else {
                // Up to the next character a literal or comment may start with, whole.
                let n = rest[1..]
                    .iter()
                    .position(|c| matches!(c, b'/' | b'"' | b'\'' | b'r'))
                    .map_or(rest.len(), |p| p + 1);
                // An identifier ending in `r` (`for`, `iter`) is no raw string.
                let n = if rest[0].is_ascii_alphanumeric() || rest[0] == b'_' {
                    rest.iter()
                        .position(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
                        .unwrap_or(rest.len())
                        .max(1)
                } else {
                    n
                };
                out.push_str(std::str::from_utf8(&rest[..n]).unwrap_or_default());
                i += n;
                continue;
            };
            blank(&mut out, &rest[..end]);
            i += end;
        }
        out
    }

    /// Whether `s` starts with a raw string (`r"…"`, `r#"…"#`), not a raw identifier
    /// (`r#type`).
    fn raw_string(s: &[u8]) -> bool {
        s.first() == Some(&b'r') && s[1..].iter().find(|c| **c != b'#') == Some(&b'"')
    }

    /// Whether `pattern` occurs in `line` not as the end of a longer name (`fs::` in
    /// `refs::`).
    fn names(line: &str, pattern: &str) -> bool {
        let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        line.match_indices(pattern)
            .any(|(i, _)| !ident(pattern.as_bytes()[0]) || i == 0 || !ident(line.as_bytes()[i - 1]))
    }

    /// The length of the character literal `s` starts with (`'x'`, `'…'`, `'\''`), if it
    /// starts with one rather than a lifetime.
    fn char_literal(s: &str) -> Option<usize> {
        if !s.starts_with('\'') {
            return None;
        }
        let mut c = s.char_indices().skip(1);
        let (_, first) = c.next()?;
        if first == '\\' {
            let (_, _) = c.next()?;
            return c.find(|(_, c)| *c == '\'').map(|(i, _)| i + 1);
        }
        s[1 + first.len_utf8()..]
            .starts_with('\'')
            .then(|| 2 + first.len_utf8())
    }

    /// The core's source files outside the test-only modules, each up to its last
    /// `#[cfg(test)]` line, as (path below `src` with `/`, text).
    pub(crate) fn core_sources() -> Vec<(String, String)> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let rel = p
                        .strip_prefix(&src)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    files.push((rel, std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        // Modules declared under `#[cfg(test)]`: `x.rs` or `x/mod.rs` beside the
        // declaring file (`lib.rs`, `mod.rs`) or in its directory (`y.rs` → `y/`).
        let mut test_only = Vec::new();
        for (rel, text) in &files {
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            for w in lines.windows(2) {
                let Some(name) = (w[0] == "#[cfg(test)]")
                    .then(|| {
                        let form = ["mod ", "pub mod ", "pub(crate) mod "];
                        form.iter().find_map(|f| w[1].strip_prefix(f))
                    })
                    .flatten()
                    .and_then(|n| n.strip_suffix(';'))
                else {
                    continue;
                };
                let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
                let base = match file {
                    "lib.rs" | "mod.rs" => dir.to_string(),
                    f => format!("{dir}/{}", f.trim_end_matches(".rs")),
                };
                let base = base.trim_start_matches('/');
                let base = if base.is_empty() {
                    String::new()
                } else {
                    format!("{base}/")
                };
                test_only.push(format!("{base}{name}.rs"));
                test_only.push(format!("{base}{name}/mod.rs"));
            }
        }
        assert!(
            test_only.iter().any(|f| f == "formats/conformance.rs"),
            "{test_only:?}"
        );
        assert!(
            test_only.iter().any(|f| f == "alloc_count.rs"),
            "{test_only:?}"
        );
        files.retain(|(rel, _)| !test_only.contains(rel));
        for (_, text) in &mut files {
            let lines: Vec<&str> = text.lines().collect();
            if let Some(last) = lines.iter().rposition(|l| l.trim() == "#[cfg(test)]") {
                *text = lines[..last].join("\n");
            }
        }
        files.sort();
        files
    }

    /// Lines that call `is_file`/`is_dir` on something that is not a path, each with why;
    /// an entry no line matches any more fails, so that the list stays current.
    const NOT_PATHS: &[(&str, &str, &str)] = &[
        (
            "api/events.rs",
            "Ok(t) if t.is_dir() => walk(&p, out),",
            "a walk entry's file type",
        ),
        (
            "scan/unscanned.rs",
            "} else if kind.is_file() && path != model.model_path {",
            "a walk entry's file type",
        ),
        (
            "scan/unscanned.rs",
            "if e.file_type().is_some_and(|t| t.is_file()) {",
            "a walk entry's file type",
        ),
        (
            "scan/unscanned.rs",
            "let file = entry.file_type().is_some_and(|t| t.is_file());",
            "a walk entry's file type",
        ),
        (
            "api/version.rs",
            ".filter(|e| e.file_type().is_some_and(|t| t.is_file()))",
            "a walk entry's file type",
        ),
        (
            "api/mod.rs",
            "for e in now.entries().iter().filter(|e| e.is_file()) {",
            "a disk::Entry's kind",
        ),
        (
            "api/mod.rs",
            ".filter(|e| e.is_file() && joined.contains(&e.member))",
            "a disk::Entry's kind",
        ),
        (
            "api/shared.rs",
            "kind: match e.is_file() && other {",
            "a disk::Entry's kind",
        ),
        (
            "disk.rs",
            "Some(t) if t.is_dir() => {",
            "a walk entry's file type",
        ),
        (
            "disk.rs",
            "Some(t) if t.is_file() && is_scanned(exts, path) => {",
            "a walk entry's file type",
        ),
        (
            "disk.rs",
            "let kind = a.is_file() != b.is_file();",
            "a disk::Entry's kind",
        ),
        (
            "disk.rs",
            "let walked = kind.is_some_and(|t| t.is_dir())",
            "a directory entry's file type",
        ),
        (
            "disk.rs",
            "|| kind.is_some_and(|t| t.is_file()) && is_scanned(&exts, &path);",
            "a directory entry's file type",
        ),
        (
            "disk.rs",
            "for e in self.entries.iter_mut().filter(|e| e.is_file()) {",
            "a disk::Entry's kind",
        ),
        (
            "disk.rs",
            "if e.member == member && e.is_file() && p.model.rel_path(&e.path) == rel {",
            "a disk::Entry's kind",
        ),
        (
            "model/index.rs",
            "if !e.file_type().is_some_and(|t| t.is_dir()) {",
            "a walk entry's file type",
        ),
        (
            "scan.rs",
            "if entry.file_type().is_some_and(|t| t.is_file()) && is_scanned(&exts, entry.path())",
            "a walk entry's file type",
        ),
    ];

    /// <tyr-item id="d16444a8-62a6-4d18-b152-c1944b133499" type="unittest">
    /// The core reads, writes, looks at and walks files only in its store module, apart
    /// from the write lock's and the pins' own files, and writes a file unrecorded only
    /// where it means to.
    /// <tyr-link type="verifies" target="8677eac1-4314-4316-895c-c8c420021862"></tyr-link>
    /// </tyr-item>
    #[test]
    fn project_files_only_through_the_store() {
        const ACCESS: &[&str] = &[
            "fs::",
            "File::open",
            "OpenOptions",
            "read_dir(",
            ".metadata(",
            "symlink_metadata(",
            "canonicalize",
            ".exists()",
            ".try_exists(",
            ".is_file()",
            ".is_dir()",
            "Path::exists",
            "Path::is_file",
            "Path::is_dir",
            "WalkBuilder",
            "walkdir",
        ];
        const OWN_FILES: &[&str] = &["store.rs", "lock.rs", "lock/cut_off.rs", "pins.rs"];
        // The stripper keeps code after a raw identifier, a lifetime and quote characters.
        let tricky = "let r#type = '\\''; f::<'a>(r#\"x\"#, b\"y\", '\"'); p.is_dir() // q";
        assert_eq!(
            code_only(tricky),
            "let r#type =     ; f::<'a>(      , b   ,    ); p.is_dir()     "
        );
        const UNRECORDED: &[&str] = &["replace_atomic", "store::remove"];
        const UNRECORDED_IN: &[&str] = &["store.rs", "edit/io.rs", "pins.rs", "api/init.rs"];
        let mut found = Vec::new();
        let mut used = vec![false; NOT_PATHS.len()];
        for (rel, text) in core_sources() {
            let code = code_only(&text);
            for (n, (line, src)) in code.lines().zip(text.lines()).enumerate() {
                let mut bad: Vec<&str> = Vec::new();
                if !OWN_FILES.contains(&rel.as_str()) {
                    bad.extend(ACCESS.iter().filter(|a| names(line, a)));
                    // `use std::{fs, …}`, then `fs::read(…)`.
                    if line.contains("std::{") && names(line, "fs") {
                        bad.push("std::{fs}");
                    }
                }
                if !UNRECORDED_IN.contains(&rel.as_str()) {
                    bad.extend(UNRECORDED.iter().filter(|a| names(line, a)));
                    if line.contains("store::{") && names(line, "remove") {
                        bad.push("store::{remove}");
                    }
                }
                if bad.is_empty() {
                    continue;
                }
                let exempt = NOT_PATHS
                    .iter()
                    .position(|(f, l, _)| *f == rel && *l == src.trim());
                match exempt {
                    Some(i) if bad.iter().all(|b| matches!(*b, ".is_file()" | ".is_dir()")) => {
                        used[i] = true
                    }
                    _ => found.push(format!(
                        "{rel}:{}: {}: {}",
                        n + 1,
                        bad.join(", "),
                        src.trim()
                    )),
                }
            }
        }
        let stale: Vec<_> = (NOT_PATHS.iter().zip(&used))
            .filter(|(_, u)| !**u)
            .map(|((f, l, _), _)| format!("{f}: {l}"))
            .collect();
        assert!(
            found.is_empty() && stale.is_empty(),
            "file access outside crate::store (ADR 0035), or a call the store may not \
             make unrecorded:\n{}\nNOT_PATHS entries no line matches:\n{}",
            found.join("\n"),
            stale.join("\n")
        );
    }

    /// <tyr-item id="7aea7b66-bd93-489d-8147-fe6f2b4796e8" type="unittest">
    /// The core reaches version control only in its module `vcs`: no other file of it runs a
    /// program, names the type of the git backend or reads what git prints.
    /// <tyr-link type="verifies" target="b4120430-c8e9-4653-b507-1af81f6a7b01"></tyr-link>
    /// </tyr-item>
    #[test]
    fn version_control_only_through_its_trait() {
        let of_git = [
            "Command",
            "command_outside_repository",
            "Git",
            "parse_diff",
            "parse_raw_log",
        ];
        let (mut found, mut own) = (Vec::new(), 0);
        for (rel, text) in core_sources() {
            let code = code_only(&text);
            for (n, line) in code.lines().enumerate() {
                // The model's `vcs: git`, which names no backend.
                let line = line.replace("VcsKind::Git", "");
                let mut words = line.split(|c: char| !c.is_alphanumeric() && c != '_');
                if !words.any(|w| of_git.contains(&w)) {
                    continue;
                }
                match rel.starts_with("vcs/") {
                    true => own += 1,
                    false => found.push(format!("{rel}:{}: {}", n + 1, line.trim())),
                }
            }
        }
        assert!(own > 0);
        assert!(
            found.is_empty(),
            "outside of crate::vcs (ADR 0007): {found:#?}"
        );
    }
}
