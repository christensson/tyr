//! Item tags in the files the scan walks but does not read (`tyr check --unscanned`,
//! ADR 0036): those whose extension no scanned file type has. Hidden and ignored paths are
//! never searched, as the scan never walks them.

use std::path::Path;
use std::sync::Mutex;

use super::{is_scanned, scanned_extensions, walker};
use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::model::Model;

/// How much of each file is searched.
const MAX: usize = 1 << 20;

/// One `unscanned-tag` error per file the scan skips that holds `<tyr-item` in its first
/// MiB, at the first one, in file order. Binary files (a NUL byte in the first 8 KiB) are
/// left out after reading only those.
pub(crate) fn unscanned_tags(model: &Model) -> Vec<Diagnostic> {
    let exts = scanned_extensions(model);
    let finder = memchr::memmem::Finder::new(b"<tyr-item");
    let found = Mutex::new(Vec::new());
    let (exts, finder, found_ref) = (&exts, &finder, &found);
    walker(model).build_parallel().run(|| {
        // One buffer per walk thread, reused for every file it reads.
        let mut buf = Vec::new();
        Box::new(move |entry| {
            let Ok(entry) = entry else {
                return ignore::WalkState::Continue;
            };
            let path = entry.path();
            // The model's own file is read as the model.
            if !entry.file_type().is_some_and(|t| t.is_file())
                || is_scanned(exts, path)
                || path == model.model_path
            {
                return ignore::WalkState::Continue;
            }
            let d = match crate::store::read_head(path, MAX, &mut buf) {
                Ok(true) => finder
                    .find(&buf)
                    .map(|at| diagnostic(model, path, &buf, at)),
                Ok(false) => None,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                // Not searched: said, so that a gate in CI does not pass for it.
                Err(e) => Some(Diagnostic {
                    file: model.rel_path(path),
                    line: 1,
                    col: 1,
                    severity: Severity::Error,
                    code: Code::Unreadable,
                    message: format!("cannot read file to search it for `<tyr-item`: {e}"),
                    item: None,
                }),
            };
            if let Some(d) = d {
                found_ref.lock().unwrap().push(d);
            }
            ignore::WalkState::Continue
        })
    });
    let mut found = found.into_inner().unwrap();
    sort_diagnostics(&mut found);
    found
}

/// The Markdown files the scan reads where an item may be (some item type allows their
/// file type and path), project-relative, in path order: with the documents, the files a
/// front end may open to make items of their text (ADR 0039). Walked on every call.
pub fn markdown_files(model: &Model) -> Vec<String> {
    let exts = scanned_extensions(model);
    let mut out = Vec::new();
    for entry in walker(model).build().flatten() {
        let path = entry.path();
        let file = entry.file_type().is_some_and(|t| t.is_file());
        if !file || !is_scanned(&exts, path) {
            continue;
        }
        let Some(ft) = model.file_type_for(path).filter(|ft| ft.is_markdown()) else {
            continue;
        };
        let rel = model.rel_path(path);
        if (model.items.iter()).any(|d| d.allows_file_type(&ft.name) && d.allows_path(&rel)) {
            out.push(rel);
        }
    }
    out.sort();
    out
}

/// The error for the tag at byte `at` of `text`, the head of `path`.
fn diagnostic(model: &Model, path: &Path, text: &[u8], at: usize) -> Diagnostic {
    let start = memchr::memrchr(b'\n', &text[..at]).map_or(0, |i| i + 1);
    let line = memchr::memchr_iter(b'\n', &text[..start]).count() + 1;
    let col = String::from_utf8_lossy(&text[start..at]).chars().count() + 1;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let message = match (model.file_type_for(path), ext) {
        (Some(ft), _) => format!(
            "holds `<tyr-item` but no item type lists file type '{}' in its files: add it to an item type's files in the model, or the file to .tyrignore",
            ft.name
        ),
        (None, Some(ext)) => format!(
            "holds `<tyr-item` but no file type reads .{ext} files: add .{ext} to a file type's extensions in the model, or the file to .tyrignore"
        ),
        (None, None) => "holds `<tyr-item` but no file type reads files without an extension: add the file to .tyrignore, or give it an extension a file type reads".to_string(),
    };
    Diagnostic {
        file: model.rel_path(path),
        line,
        col,
        severity: Severity::Error,
        code: Code::UnscannedTag,
        message,
        item: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model whose one item type lives in Markdown and Rust files.
    const MODEL: &str = "items:\n  - name: req\n    files: [markdown, rust]\n";

    const ITEM: &str =
        "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\">\nx\n</tyr-item>\n";

    fn write(root: &Path, rel: &str, text: &[u8]) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// <tyr-item id="28cca33d-74fe-4f74-b1d8-bcd04adb7c7a" type="unittest">
    /// `check --unscanned` finds a tag in a file of an extension no file type has and in one
    /// of a file type no item type lists, at its line and column, and leaves out scanned
    /// files, binary files, a tag past the first MiB, hidden, `.gitignore`d and
    /// `.tyrignore`d paths, a nested project and the model file.
    /// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
    /// </tyr-item>
    #[test]
    fn finds_tags_in_skipped_files_only() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(
            root,
            "tyr-model.yaml",
            format!("# <tyr-item\n{MODEL}").as_bytes(),
        );
        write(root, "a.md", ITEM.as_bytes());
        write(root, "src/lib.rs", format!("// {ITEM}").as_bytes());
        write(
            root,
            "tests/x.inc",
            format!("// one\n  // é {ITEM}").as_bytes(),
        );
        write(root, "tests/x.c", format!("/* {ITEM} */").as_bytes());
        write(root, "notes", ITEM.as_bytes());
        let mut binary = b"\x7fELF\0".to_vec();
        binary.extend_from_slice(ITEM.as_bytes());
        write(root, "bin/tool.o", &binary);
        let mut late = vec![b'x'; MAX];
        late.extend_from_slice(ITEM.as_bytes());
        write(root, "big.txt", &late);
        write(root, ".ci/hidden.txt", ITEM.as_bytes());
        write(root, ".gitignore", b"build/\n");
        write(root, "build/gen.txt", ITEM.as_bytes());
        write(root, ".tyrignore", b"*.html\n");
        write(root, "report.html", ITEM.as_bytes());
        write(root, "other/tyr-model.yaml", MODEL.as_bytes());
        write(root, "other/x.txt", ITEM.as_bytes());

        let model =
            Model::from_str(MODEL, root, &root.join("tyr-model.yaml")).expect("valid model");
        let found = unscanned_tags(&model);
        let got: Vec<(&str, usize, usize)> = (found.iter())
            .map(|d| (d.file.as_str(), d.line, d.col))
            .collect();
        assert_eq!(
            got,
            [("notes", 1, 1), ("tests/x.c", 1, 4), ("tests/x.inc", 2, 8)]
        );
        assert!(found.iter().all(|d| d.code == Code::UnscannedTag
            && d.severity == Severity::Error
            && d.item.is_none()));
        assert!(
            found[1].message.contains("file type 'c'"),
            "{}",
            found[1].message
        );
        assert!(
            found[2]
                .message
                .contains("add .inc to a file type's extensions"),
            "{}",
            found[2].message
        );
        assert!(
            found[0].message.contains("without an extension"),
            "{}",
            found[0].message
        );
    }
}
