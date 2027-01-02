//! Item tags in the files the scan walks but does not read (`tyr check --unscanned`,
//! ADR 0036): those whose extension no scanned file type has. Hidden and ignored paths are
//! never searched, as the scan never walks them.

use std::path::Path;
use std::sync::Mutex;

use super::{is_scanned, scanned_extensions};
use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::model::Model;

/// How much of each file is searched.
const MAX: usize = 1 << 20;

/// The first opening tag of an item in `text`, in capitals too: once its file is read, that is
/// an error.
fn first_item(text: &[u8]) -> Option<usize> {
    memchr::memchr_iter(b'<', text).find(|at| {
        let rest = &text[at + 1..];
        rest.starts_with(ITEM)
            || (rest.get(..ITEM.len())).is_some_and(|name| name.eq_ignore_ascii_case(ITEM))
                && matches!(
                    rest.get(ITEM.len()),
                    None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>')
                )
    })
}

const ITEM: &[u8] = b"tyr-item";

/// Why a file the scan does not read was searched: its type, a symbolic link on the way
/// to it (the link's path), or a nested project whose model does not load (its directory
/// and why).
enum Skipped {
    Type,
    Link(std::path::PathBuf),
    Nested(std::path::PathBuf, String),
}

/// One `unscanned-tag` error per file the scan skips that holds `<tyr-item` in its first
/// MiB, at the first one, in file order: a file whose extension no scanned file type has,
/// one behind a symbolic link to a target outside the root (a file, or a directory walked
/// as the scan walks), and one in a directory skipped as a nested project whose model does
/// not load. Binary files (a NUL byte in the first 8 KiB) are left out after reading only
/// those.
pub(crate) fn unscanned_tags(model: &Model) -> Vec<Diagnostic> {
    let exts = scanned_extensions(model);
    let found = Mutex::new(Vec::new());
    // The nested projects entered, with why their model does not load.
    let broken: std::sync::Arc<Mutex<Vec<(std::path::PathBuf, String)>>> = Default::default();
    let noted = broken.clone();
    let walk = crate::store::walker_entering(model, move |dir| match nested_model_error(dir) {
        Some(why) => {
            noted.lock().unwrap().push((dir.to_path_buf(), why));
            true
        }
        None => false,
    });
    let root = crate::store::canonical(&model.root).unwrap_or_else(|_| model.root.clone());
    let (exts, found_ref, broken, root) = (&exts, &found, &broken, &root);
    walk.build_parallel().run(|| {
        // One buffer per walk thread, reused for every file it reads.
        let mut buf = Vec::new();
        Box::new(move |entry| {
            let Ok(entry) = entry else {
                // The scan reports what the walk cannot read (one diagnostic per cause).
                return ignore::WalkState::Continue;
            };
            let path = entry.path();
            let Some(kind) = entry.file_type() else {
                return ignore::WalkState::Continue;
            };
            let within = |p: &Path| {
                (broken.lock().unwrap().iter())
                    .find(|(d, _)| p.starts_with(d))
                    .map(|(d, why)| Skipped::Nested(d.clone(), why.clone()))
            };
            let mut found = Vec::new();
            if kind.is_symlink() {
                // A target inside the root is read at its own path; one holding the root
                // (a link to a parent) would search the project again and all around it.
                let outside = crate::store::canonical(path)
                    .is_ok_and(|t| !t.starts_with(root) && !root.starts_with(&t));
                if outside && crate::store::is_file(path) {
                    search(
                        model,
                        path,
                        path,
                        Skipped::Link(path.to_path_buf()),
                        &mut buf,
                        &mut found,
                    );
                } else if outside && crate::store::is_dir(path) {
                    behind_link(model, path, &mut buf, &mut found);
                }
            } else if kind.is_file() && path != model.model_path {
                match within(path) {
                    // A nested project's own model is read as a model.
                    Some(_)
                        if crate::model::MODEL_NAMES
                            .iter()
                            .any(|n| path.file_name() == Some(n.as_ref())) => {}
                    Some(why) => search(model, path, path, why, &mut buf, &mut found),
                    None if !is_scanned(exts, path) => {
                        search(model, path, path, Skipped::Type, &mut buf, &mut found)
                    }
                    None => {}
                }
            }
            if !found.is_empty() {
                found_ref.lock().unwrap().extend(found);
            }
            ignore::WalkState::Continue
        })
    });
    let mut found = found.into_inner().unwrap();
    sort_diagnostics(&mut found);
    found
}

/// Every Markdown file the walk finds (hidden and ignored paths left out, as the scan
/// leaves them out), project-relative, in path order, each with the item types that may be
/// in it ([`item_types_for`]): with the documents, the files a front end lists to read or
/// to make items of their text (ADR 0039). Walked on every call, by the extensions of the
/// model's Markdown file types, whether an item type reads Markdown or not.
pub fn markdown_files(model: &Model) -> Vec<(String, Vec<String>)> {
    files_of(model, |ft| ft.is_markdown())
}

/// Every file the walk finds that some item type may be in, Markdown or source, as
/// [`markdown_files`] gives them: walked on every call, none read.
pub fn files_for_items(model: &Model) -> Vec<(String, Vec<String>)> {
    let mut out = files_of(model, |_| true);
    out.retain(|(_, types)| !types.is_empty());
    out
}

fn files_of(
    model: &Model,
    of: impl Fn(&crate::model::FileType) -> bool,
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for entry in crate::store::walker(model).build().flatten() {
        let path = entry.path();
        let file = entry.file_type().is_some_and(|t| t.is_file());
        if file && path != model.model_path && model.file_type_for(path).is_some_and(&of) {
            let rel = model.rel_path(path);
            let types = item_types_for(model, &rel);
            out.push((rel, types));
        }
    }
    out.sort();
    out
}

/// Why the model of the nested project at `dir` does not load; `None` when it loads.
fn nested_model_error(dir: &Path) -> Option<String> {
    let file = (crate::model::MODEL_NAMES.iter())
        .map(|n| dir.join(n))
        .find(|f| crate::store::is_file(f))?;
    // Its first line: what follows is the place in the file, drawn.
    let why = Model::load(&file).err()?.to_string();
    Some(why.lines().next().unwrap_or_default().to_string())
}

/// Search the files below the directory `link` points to (outside the root), walked as
/// the scan walks, named by their path through the link.
fn behind_link(model: &Model, link: &Path, buf: &mut Vec<u8>, found: &mut Vec<Diagnostic>) {
    let Ok(target) = crate::store::canonical(link) else {
        return;
    };
    for e in crate::store::walk_down(&target, usize::MAX)
        .build()
        .flatten()
    {
        if e.file_type().is_some_and(|t| t.is_file()) {
            let Ok(rest) = e.path().strip_prefix(&target) else {
                continue;
            };
            let shown = link.join(rest);
            search(
                model,
                e.path(),
                &shown,
                Skipped::Link(link.to_path_buf()),
                buf,
                found,
            );
        }
    }
}

/// Search the head of `path` (named `shown` in the project) for `<tyr-item`, and add the
/// error for a hit; an unreadable file is an error too, so that a gate does not pass for it.
fn search(
    model: &Model,
    path: &Path,
    shown: &Path,
    why: Skipped,
    buf: &mut Vec<u8>,
    found: &mut Vec<Diagnostic>,
) {
    let d = match crate::store::read_head(path, MAX, buf) {
        Ok(true) => first_item(buf).map(|at| diagnostic(model, shown, buf, at, &why)),
        Ok(false) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // Not searched: said, so that a gate in CI does not pass for it.
        Err(e) => Some(Diagnostic {
            file: model.rel_path(shown),
            line: 1,
            col: 1,
            severity: Severity::Error,
            code: Code::Unreadable,
            message: format!("cannot read file to search it for `<tyr-item`: {e}"),
            item: None,
        }),
    };
    found.extend(d);
}

/// The item types that may be in the file `rel` (project-relative): those that allow its
/// file type and path, in the model's order.
pub fn item_types_for(model: &Model, rel: &str) -> Vec<String> {
    let Some(ft) = model.file_type_for(&model.root.join(rel)) else {
        return Vec::new();
    };
    (model.items.iter())
        .filter(|d| d.allows_file_type(&ft.name) && d.allows_path(rel))
        .map(|d| d.name.clone())
        .collect()
}

/// The error for the tag at byte `at` of `text`, the head of `path`.
fn diagnostic(model: &Model, path: &Path, text: &[u8], at: usize, why: &Skipped) -> Diagnostic {
    let start = memchr::memrchr(b'\n', &text[..at]).map_or(0, |i| i + 1);
    let line = memchr::memchr_iter(b'\n', &text[..start]).count() + 1;
    let col = String::from_utf8_lossy(&text[start..at]).chars().count() + 1;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let tag = String::from_utf8_lossy(&text[at..at + 1 + ITEM.len()]);
    let message = match (why, model.file_type_for(path), ext) {
        (Skipped::Link(link), _, _) => format!(
            "holds `{tag}` behind the symbolic link {}, which the scan does not follow: put the file itself in the project, or add the link to .tyrignore",
            model.rel_path(link)
        ),
        (Skipped::Nested(dir, err), _, _) => format!(
            "holds `{tag}` in {}, skipped as a nested project, but its model does not load ({err}): fix that model, or remove it to make the directory part of this project",
            model.rel_path(dir)
        ),
        (Skipped::Type, ft, ext) => match (ft, ext) {
            (Some(ft), _) => format!(
                "holds `{tag}` but no item type lists file type '{}' in its files: add it to an item type's files in the model, or the file to .tyrignore",
                ft.name
            ),
            (None, Some(ext)) => format!(
                "holds `{tag}` but no file type reads .{ext} files: add .{ext} to a file type's extensions in the model, or the file to .tyrignore"
            ),
            (None, None) => format!(
                "holds `{tag}` but no file type reads files without an extension: add the file to .tyrignore, or give it an extension a file type reads"
            ),
        },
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
    /// of a file type no item type lists, at its line and column, in capitals too, and leaves out scanned
    /// files, binary files, a tag past the first MiB, hidden, `.gitignore`d and
    /// `.tyrignore`d paths, a nested project and the model file. The scan reads the files of the
    /// file types an item type lists, and of each file type where one lists none.
    /// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
    /// <tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"></tyr-link>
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
        let capitals = "a <TYR-ITEMS> <TYR-ITEM.h> b\n<Tyr-Item type=\"req\">\n";
        write(root, "z.txt", capitals.as_bytes());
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
            [
                ("notes", 1, 1),
                ("tests/x.c", 1, 4),
                ("tests/x.inc", 2, 8),
                ("z.txt", 2, 1)
            ]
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
        let read = |model: &str| {
            write(root, "tyr-model.yaml", model.as_bytes());
            let p = crate::scan::Project::load(root).unwrap();
            p.items.iter().map(|i| i.file.clone()).collect::<Vec<_>>()
        };
        assert_eq!(read(MODEL), ["a.md", "src/lib.rs"]);
        let any = read(&format!("{MODEL}  - name: note\n"));
        assert_eq!(any, ["a.md", "src/lib.rs", "tests/x.c"]);
    }

    /// <tyr-item id="d814b168-aa0f-4979-a22e-04103f1be960" type="unittest" runs_on="linux, macos">
    /// `check --unscanned` also searches behind symbolic links, which the scan does not
    /// follow: a link to a file of any type outside the root, and the files of a directory
    /// outside the root it links to (not a target inside, read at its own path); and the files of a directory
    /// skipped as a nested project whose model does not load, but not of a valid nested
    /// project, each named with why it was skipped; a link to a directory holding the
    /// project is not followed.
    /// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn searches_behind_links_and_broken_nested_models() {
        let d = tempfile::tempdir().unwrap();
        let (root, outside) = (d.path().join("p"), d.path().join("outside"));
        write(&root, "tyr-model.yaml", MODEL.as_bytes());
        write(&root, "a.md", ITEM.as_bytes());
        write(&outside, "o.md", ITEM.as_bytes());
        write(&outside, "deep/o.txt", format!("x\n{ITEM}").as_bytes());
        write(&outside, "plain.md", b"# No tag\n");
        let link = |to: &Path, at: &str| std::os::unix::fs::symlink(to, root.join(at)).unwrap();
        link(&outside.join("o.md"), "file-link.md");
        link(&outside, "dir-link");
        link(&root.join("a.md"), "inside-link.md");
        link(&root.join("sub"), "inside-dir");
        // A link to a parent: searching it would search the project again.
        link(d.path(), "up");
        write(&root, "sub/b.md", ITEM.as_bytes());
        write(&root, "broken/tyr-model.yaml", b"items: [");
        write(&root, "broken/c.md", ITEM.as_bytes());
        write(&root, "valid/tyr-model.yaml", MODEL.as_bytes());
        write(&root, "valid/d.md", ITEM.as_bytes());
        let model = Model::load(&root.join("tyr-model.yaml")).unwrap();
        let found = unscanned_tags(&model);
        let got: Vec<(&str, usize)> = (found.iter()).map(|d| (d.file.as_str(), d.line)).collect();
        assert_eq!(
            got,
            [
                ("broken/c.md", 1),
                ("dir-link/deep/o.txt", 2),
                ("dir-link/o.md", 1),
                ("file-link.md", 1),
            ]
        );
        // One line, whatever the parser said of the model.
        assert!(found.iter().all(|d| !d.message.contains('\n')));
        assert!(
            found[0]
                .message
                .contains("in broken, skipped as a nested project, but its model does not load"),
            "{}",
            found[0].message
        );
        assert!(
            found[1]
                .message
                .contains("behind the symbolic link dir-link, which the scan does not follow"),
            "{}",
            found[1].message
        );
        assert!(
            found[3]
                .message
                .contains("behind the symbolic link file-link.md"),
            "{}",
            found[3].message
        );
    }

    /// <tyr-item id="5c1e7a90-3d2b-4f68-8a47-9b0e6d1f2c38" type="unittest">
    /// Every Markdown file the walk finds is listed with the item types that may be in it,
    /// none for a file outside every type's paths, even when no item type reads Markdown;
    /// hidden and ignored files are left out, and other extensions.
    /// <tyr-link type="verifies" target="77f1ed84-59fe-4617-95ba-c5dcceadd85c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn all_lists_every_markdown_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let model = "items:\n  - name: req\n    files: [markdown]\n    paths: [specs/**]\n  - name: note\n    files: [markdown]\n    paths: [specs/notes/**]\n";
        write(root, "tyr-model.yaml", model.as_bytes());
        write(root, "README.md", b"# Read me\n");
        write(root, "specs/a.md", b"# A\n");
        write(root, "specs/notes/b.md", b"# B\n");
        write(root, "notes.txt", b"text\n");
        write(root, "page.markdown", b"# Not ours\n");
        write(root, ".github/README.md", b"# Hidden\n");
        write(root, ".gitignore", b"build/\n");
        write(root, "build/out.md", b"# Built\n");
        let m = Model::from_str(model, root, &root.join("tyr-model.yaml")).expect("valid model");
        let s = |v: &[&str]| v.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(
            markdown_files(&m),
            [
                ("README.md".to_string(), s(&[])),
                ("specs/a.md".to_string(), s(&["req"])),
                ("specs/notes/b.md".to_string(), s(&["req", "note"])),
            ]
        );
        // No item type reads Markdown: the files are still listed, with no type.
        let rust = "items:\n  - name: req\n    files: [rust]\n";
        let m = Model::from_str(rust, root, &root.join("tyr-model.yaml")).expect("valid model");
        assert_eq!(markdown_files(&m).len(), 3);
        assert!(markdown_files(&m).iter().all(|(_, t)| t.is_empty()));
    }
}
