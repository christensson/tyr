//! The project's files: every read, write, look and walk the core makes in a project, and
//! in its model, index, templates and projects file, goes through here (ADR 0035). Each
//! function is the one `std` or `ignore` call it wraps, so that another storage can later be
//! added in one place. Nothing here records a write: a project file is written with
//! [`crate::edit::write_atomic`] or removed with [`crate::edit::remove_file`], which record
//! it for the read after the write (`Workspace::refresh_after_write`). [`crate::lock`] and
//! [`crate::pins`] keep their own files, which are the user's, not the project's.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::disk::Stamp;
use crate::err;
use crate::error::{Context, Result};
use crate::model::{MODEL_NAMES, Model};

// Content

/// The bytes of `path`, as they are.
#[inline]
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    held(path, || std::fs::read(path))
}

/// The text of `path`; fails with `InvalidData` when it is not UTF-8.
#[inline]
pub fn read_string(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path)
}

/// The text of `path`; `Ok(None)` when it is not UTF-8.
pub fn read_utf8(path: &Path) -> io::Result<Option<String>> {
    Ok(String::from_utf8(read(path)?).ok())
}

/// A file an operation in memory read or wrote ([`in_memory`]).
struct Held {
    /// As it is on disk.
    was: Vec<u8>,
    /// As written in memory.
    now: Option<Vec<u8>>,
}

thread_local! {
    static HELD: std::cell::RefCell<Option<std::collections::BTreeMap<PathBuf, Held>>> =
        const { std::cell::RefCell::new(None) };
}

/// The bytes of `path` as an operation in memory on this thread has them, `disk` read once.
fn held(path: &Path, disk: impl FnOnce() -> io::Result<Vec<u8>>) -> io::Result<Vec<u8>> {
    let has = |h: &Held| h.now.as_ref().unwrap_or(&h.was).clone();
    let (on, there) = HELD.with(|h| {
        let h = h.borrow();
        (h.is_some(), h.as_ref().and_then(|h| h.get(path)).map(has))
    });
    if let Some(bytes) = there {
        return Ok(bytes);
    }
    let was = disk()?;
    if on {
        let (path, was) = (path.to_path_buf(), was.clone());
        HELD.with(|h| {
            h.borrow_mut()
                .as_mut()
                .map(|h| h.insert(path, Held { was, now: None }))
        });
    }
    Ok(was)
}

/// A file that changes: its path, its bytes on disk and those to write.
pub(crate) type Change = (PathBuf, Vec<u8>, Vec<u8>);

/// Run `f` with what it writes on this thread kept in memory, where its own reads, and the
/// scans it starts, find it: nothing on disk changes. Returns what it gave and the files
/// that differ from the disk. Not for an operation that removes files.
pub(crate) fn in_memory<T>(f: impl FnOnce() -> T) -> (T, Vec<Change>) {
    /// Also where `f` panics: a server's thread goes on.
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            HELD.with(|h| h.borrow_mut().take());
        }
    }
    let end = End;
    HELD.with(|h| {
        let outer = h.borrow_mut().replace(Default::default());
        assert!(outer.is_none(), "an operation in memory inside another");
    });
    let out = f();
    let files = HELD.with(|h| h.borrow_mut().take()).unwrap_or_default();
    drop(end);
    let changed = (files.into_iter())
        .filter_map(|(path, h)| Some((path, h.was, h.now?)))
        .filter(|(_, was, now)| was != now)
        .collect();
    (out, changed)
}

/// Whether an operation on this thread writes in memory ([`in_memory`]).
pub(crate) fn writes_in_memory() -> bool {
    HELD.with(|h| h.borrow().is_some())
}

/// The files written by the operation in memory on this thread, for a scan to read on
/// others.
pub(crate) fn written_in_memory() -> std::collections::HashMap<PathBuf, Vec<u8>> {
    HELD.with(|h| {
        (h.borrow().iter().flatten())
            .filter_map(|(p, h)| Some((p.clone(), h.now.clone()?)))
            .collect()
    })
}

/// Keep `text` for `path` when an operation in memory writes it; whether one does.
fn keep(path: &Path, text: &[u8]) -> Result<bool> {
    if HELD.with(|h| h.borrow().is_none()) {
        return Ok(false);
    }
    read(path).with_context(|| format!("cannot read {}", path.display()))?;
    HELD.with(|h| {
        if let Some(h) = h.borrow_mut().as_mut().and_then(|h| h.get_mut(path)) {
            h.now = Some(text.to_vec());
        }
    });
    Ok(true)
}

/// Read a file as UTF-8 (its bytes, when it is not), with its time and length taken from
/// the open file before reading: a rewrite during the read leaves a later time on disk.
pub(crate) fn read_stamped(path: &Path) -> io::Result<(Result<String, Vec<u8>>, Stamp)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let m = f.metadata()?;
    let stamp = m.modified().ok().map(|t| (t, m.len()));
    let mut bytes = Vec::with_capacity(m.len() as usize);
    f.read_to_end(&mut bytes)?;
    Ok((String::from_utf8(bytes).map_err(|e| e.into_bytes()), stamp))
}

/// The first `max` bytes of `path` into `buf` (cleared first), for a search of a file the
/// scan does not read; `Ok(false)` when the file looks binary, a NUL byte in its first
/// 8 KiB, after reading only those.
pub(crate) fn read_head(path: &Path, max: usize, buf: &mut Vec<u8>) -> io::Result<bool> {
    use std::io::Read;
    let sniff = max.min(8 << 10);
    buf.clear();
    let mut f = std::fs::File::open(path)?;
    (&mut f).take(sniff as u64).read_to_end(buf)?;
    if memchr::memchr(0, buf).is_some() {
        return Ok(false);
    }
    if buf.len() == sniff {
        f.take((max - sniff) as u64).read_to_end(buf)?;
    }
    Ok(true)
}

/// The text of `path`, `Ok(None)` when there is no such file; fails with `InvalidData`
/// when it is not UTF-8.
pub fn read_if_present(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Writes and directories

/// Create the directory `path` lies in, and those above it, unless they are there.
pub fn create_parent(path: &Path) -> Result<()> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => create_dir(dir),
        _ => Ok(()),
    }
}

/// Create the directory `dir`, and those above it, unless they are there.
pub fn create_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))
}

/// A directory of its own under the system's temporary directory, removed with what it
/// holds when dropped: for a version of a project written out to be scanned there
/// (`tyr report`, ADR 0041). No project file is in it.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Result<Scratch> {
        let nanos =
            (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| crate::err!(Io, "cannot create {}: {e}", dir.display()))?;
        Ok(Scratch(dir))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// Make the directory `dir`, one in a scratch directory.
    pub(crate) fn dir(dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Write via a temporary file in the same directory and a rename, which replaces the target
/// on Windows as well as on Unix, without recording the write: for a file outside every
/// project (the user's pinned items), which a rescan must not read, and for `init`, after
/// which the project is read whole. A write that fails leaves no temporary file, and the file as
/// it was. A project file is written with
/// [`crate::edit::write_atomic`], which records it.
pub(crate) fn replace_atomic(path: &Path, text: &[u8]) -> Result<()> {
    replace_atomic_as(path, text, None)
}

/// [`replace_atomic`], the file getting the permissions `mode`; without, those of the file it
/// replaces.
pub(crate) fn replace_atomic_as(path: &Path, text: &[u8], mode: Option<Mode>) -> Result<()> {
    debug_assert!(!crate::stop::may_stop(), "a write in a read that may stop");
    if keep(path, text)? {
        return Ok(());
    }
    let tmp = temporary(path, std::process::id())?;
    if let Err(e) = std::fs::write(&tmp, text) {
        // The disk is full, say: what was written of it goes again.
        let _ = std::fs::remove_file(&tmp);
        return Err(err!(Io, "cannot write {}: {e}", path.display()));
    }
    if let Some(mode) = mode.or_else(|| permissions(path)) {
        let _ = std::fs::set_permissions(&tmp, mode);
    }
    let mut tries = 0;
    loop {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            // On Windows another program (an editor, a virus scanner) may hold the file for a
            // moment: try again briefly, then report a conflict rather than an I/O failure.
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {
                tries += 1;
                if tries > 20 {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(err!(
                        Conflict,
                        "cannot replace {}: another program holds it ({e})",
                        path.display()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(err!(Io, "cannot replace {}: {e}", path.display()));
            }
        }
    }
}

/// The temporary file the process `pid` writes before it replaces `path` ([`replace_atomic`]).
pub(crate) fn temporary(path: &Path, pid: u32) -> Result<PathBuf> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| err!(InvalidInput, "{} is not a file path", path.display()))?
        .to_string_lossy();
    Ok(dir.join(format!(".{name}.tyr-{pid}.tmp")))
}

/// Remove the file `path`, without recording it ([`crate::edit::remove_file`] records it).
#[inline]
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    debug_assert!(!crate::stop::may_stop(), "a write in a read that may stop");
    std::fs::remove_file(path)
}

/// Remove an empty directory; one that holds anything stays.
pub(crate) fn remove_empty_dir(dir: &Path) -> io::Result<()> {
    std::fs::remove_dir(dir)
}

// Looks

/// Whether `path` is there, links followed.
#[inline]
pub fn exists(path: &Path) -> bool {
    path.exists()
}

/// Whether `path` is a file, links followed.
#[inline]
pub fn is_file(path: &Path) -> bool {
    path.is_file()
}

/// Whether `path` is a directory, links followed.
#[inline]
pub fn is_dir(path: &Path) -> bool {
    path.is_dir()
}

/// The real path of `path`: absolute, links followed.
#[inline]
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
}

/// A file's permissions.
pub(crate) type Mode = std::fs::Permissions;

/// The permissions of the file `path`; `None` when they cannot be read.
pub(crate) fn permissions(path: &Path) -> Option<Mode> {
    Some(std::fs::metadata(path).ok()?.permissions())
}

/// Whether `path` is there, not following a link: a link that leads nowhere is.
#[inline]
pub fn present(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// What stands at a path, links not followed.
pub(crate) enum Stands {
    /// A symbolic link, wherever it leads; on Windows a junction too, which `std` counts as one.
    Link,
    Folder,
    /// `read_only`: no write permission for anybody on Unix, the read-only attribute on Windows.
    File {
        read_only: bool,
    },
}

/// What stands at `path` itself; `None` when nothing does, or it cannot be looked at.
pub(crate) fn stands(path: &Path) -> Option<Stands> {
    let meta = path.symlink_metadata().ok()?;
    let kind = meta.file_type();
    Some(match (kind.is_symlink(), kind.is_dir()) {
        (true, _) => Stands::Link,
        (_, true) => Stands::Folder,
        _ => Stands::File {
            read_only: meta.permissions().readonly(),
        },
    })
}

/// The path `path` leads to when it is a link, or a link to one, also where nothing is yet.
pub(crate) fn led_to(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    // As many as Linux follows: links in a ring lead nowhere.
    for _ in 0..40 {
        let Ok(to) = std::fs::read_link(&at) else {
            break;
        };
        at = at.parent().unwrap_or(Path::new("")).join(to);
    }
    at
}

/// `dir` as a person types it: a verbatim Windows path (`\\?\C:\…`, as `canonicalize`
/// gives) without `\\?\` when the rest is a drive path Windows reads the same way (shorter
/// than 260 characters, no `/`, no name it would change: `.`, `..`, one ending in a dot or
/// a space, or a device such as `NUL`); any other path as it is. On text only, so that it
/// works the same on every platform.
pub(crate) fn shown_dir(dir: &Path) -> String {
    let d = dir.display().to_string();
    let Some(rest) = d.strip_prefix(r"\\?\") else {
        return d;
    };
    let device = |name: &str| {
        let stem = name.split('.').next().unwrap_or(name).trim_end();
        let stem = stem.to_ascii_uppercase();
        ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit())
    };
    let b = rest.as_bytes();
    let plain = b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1..3] == *b":\\"
        && rest.len() < 260
        && !rest.contains('/')
        && (rest.len() == 3
            || (rest[3..].split('\\')).all(|name| {
                !(name.is_empty()
                    || name == "."
                    || name == ".."
                    || name.ends_with(['.', ' '])
                    || device(name))
            }));
    match plain {
        true => rest.to_string(),
        false => d,
    }
}

/// When `path` last changed, links followed; `None` when it cannot be looked at.
#[inline]
pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The stamp of `path` now, not following a link (as the walk does not).
pub fn stamp(path: &Path) -> Stamp {
    let m = std::fs::symlink_metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The stamp of what `path` leads to, links followed; `None` when it cannot be looked at.
pub(crate) fn stamp_followed(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The stamp of an entry of a walk: from the entry's own metadata, which on Unix costs no
/// further look; on Windows the path's ([`stamp`]), as a look takes it, since a directory
/// listing's times can lag the file's.
pub(crate) fn entry_stamp(e: &ignore::DirEntry) -> Stamp {
    if cfg!(windows) {
        stamp(e.path())
    } else {
        (e.metadata().ok()).and_then(|m| Some((m.modified().ok()?, m.len())))
    }
}

/// The entries of the directory `dir`.
#[inline]
pub(crate) fn list_dir(dir: &Path) -> io::Result<std::fs::ReadDir> {
    std::fs::read_dir(dir)
}

// Walks

#[cfg(test)]
thread_local! {
    /// The threads of the walks this thread starts (0: as many as the system has), so
    /// that a test can compare walks on one thread and on several.
    pub(crate) static WALK_THREADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };

    /// What to do just before a file is compared and replaced or removed on this thread: a
    /// test saves the file then, as another program would.
    pub(crate) static BEFORE_REPLACE: std::cell::RefCell<Option<BeforeReplace>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) type BeforeReplace = Box<dyn FnMut(&Path)>;

/// Run the test's [`BEFORE_REPLACE`] for `path`.
#[cfg(test)]
pub(crate) fn before_replace(path: &Path) {
    // Taken out meanwhile: what it does may write itself.
    if let Some(mut f) = BEFORE_REPLACE.take() {
        f(path);
        BEFORE_REPLACE.set(Some(f));
    }
}

/// The walk of the project's tree that the scan reads: hidden files, `.gitignore`d and
/// `.tyrignore`d paths and nested projects (a directory with its own model) left out.
pub(crate) fn walker(model: &Model) -> ignore::WalkBuilder {
    walker_entering(model, |_| false)
}

/// [`walker`], entering the nested projects `enter` says yes to (`--unscanned` searches
/// those whose model does not load: ADR 0038).
pub(crate) fn walker_entering(
    model: &Model,
    enter: impl Fn(&Path) -> bool + Send + Sync + 'static,
) -> ignore::WalkBuilder {
    let root = model.root.clone();
    let mut builder = ignore::WalkBuilder::new(&root);
    builder
        .hidden(true)
        .follow_links(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .ignore(false)
        .parents(false)
        .add_custom_ignore_filename(".tyrignore");
    #[cfg(test)]
    builder.threads(WALK_THREADS.get());
    builder.filter_entry(move |e| {
        // Do not descend into a nested project with its own model.
        if e.file_type().is_some_and(|t| t.is_dir()) && e.path() != root {
            return !MODEL_NAMES.iter().any(|n| e.path().join(n).is_file()) || enter(e.path());
        }
        true
    });
    builder
}

/// One problem a walk met: the path it is about (a directory it could not list, an ignore
/// file it could not apply), the line of an ignore file, whether it is an I/O error, and
/// why.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WalkProblem {
    pub path: Option<PathBuf>,
    pub line: Option<u64>,
    pub io: bool,
    pub why: String,
}

/// The problems of a walk error, one per cause.
pub(crate) fn walk_problems(e: &ignore::Error) -> Vec<WalkProblem> {
    let mut out = Vec::new();
    fn go(e: &ignore::Error, path: Option<&Path>, line: Option<u64>, out: &mut Vec<WalkProblem>) {
        match e {
            ignore::Error::Partial(errs) => errs.iter().for_each(|e| go(e, path, line, out)),
            ignore::Error::WithDepth { err, .. } => go(err, path, line, out),
            ignore::Error::WithLineNumber { line, err } => go(err, path, Some(*line), out),
            ignore::Error::WithPath { path, err } => go(err, Some(path), line, out),
            ignore::Error::Io(io) => out.push(WalkProblem {
                path: path.map(Path::to_path_buf),
                line,
                io: true,
                why: io.to_string(),
            }),
            other => out.push(WalkProblem {
                path: path.map(Path::to_path_buf),
                line,
                io: false,
                why: other.to_string(),
            }),
        }
    }
    go(e, None, None, &mut out);
    out
}

/// A walk down from `start`, at most `depth` deep, in name order: hidden and `.gitignore`d
/// paths (with or without git) left out. The caller adds its own filter.
pub(crate) fn walk_down(start: &Path, depth: usize) -> ignore::WalkBuilder {
    let mut walk = ignore::WalkBuilder::new(start);
    walk.hidden(true)
        .follow_links(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .ignore(false)
        .parents(false)
        .max_depth(Some(depth))
        .sort_by_file_name(|a, b| a.cmp(b));
    walk
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tyr-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// <tyr-item id="d7f6c7ec-2fa8-4918-af77-605335fe7225" type="unittest">
    /// The store reads and writes a file's bytes as they are (CRLF, a BOM, a lone CR,
    /// invalid UTF-8), keeps its permissions, makes parent directories, and looks at a
    /// symbolic link itself where a stamp is taken.
    /// <tyr-link type="verifies" target="8677eac1-4314-4316-895c-c8c420021862"></tyr-link>
    /// </tyr-item>
    #[test]
    fn store_reads_and_writes_bytes_as_they_are() {
        let dir = scratch("bytes");
        let f = dir.join("a.md");
        let texts: [&[u8]; 4] = [
            b"one\r\ntwo\r\n",
            b"\xEF\xBB\xBFbom\n",
            b"lone\rcr\n",
            b"bad \xFF utf-8\n",
        ];
        for bytes in texts {
            replace_atomic(&f, bytes).unwrap();
            assert_eq!(read(&f).unwrap(), bytes);
        }
        assert_eq!(read_utf8(&f).unwrap(), None);
        let e = read_string(&f).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        replace_atomic(&f, b"one\r\ntwo").unwrap();
        assert_eq!(read_utf8(&f).unwrap().as_deref(), Some("one\r\ntwo"));
        assert_eq!(read_string(&f).unwrap(), "one\r\ntwo");
        assert_eq!(read_if_present(&f).unwrap().as_deref(), Some("one\r\ntwo"));
        assert_eq!(read_if_present(&dir.join("none")).unwrap(), None);
        let (text, s) = read_stamped(&f).unwrap();
        assert_eq!(text.as_deref(), Ok("one\r\ntwo"));
        assert_eq!(s, stamp(&f));
        // No temporary file is left beside it.
        let names: Vec<_> = list_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.md"]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o640)).unwrap();
            replace_atomic(&f, b"x").unwrap();
            let mode = std::fs::metadata(&f).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }

        let deep = dir.join("x/y/z.md");
        create_parent(&deep).unwrap();
        assert!(is_dir(&dir.join("x/y")));
        create_parent(&deep).unwrap();
        create_parent(Path::new("z.md")).unwrap();
        assert!(!exists(&deep) && !is_file(&deep));
        remove(&f).unwrap();
        assert!(!present(&f) && modified(&f).is_none() && stamp(&f).is_none());

        #[cfg(unix)]
        {
            let target = dir.join("target.md");
            replace_atomic(&target, b"a longer text than the link").unwrap();
            let link = dir.join("link.md");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            let (_, len) = stamp(&link).unwrap();
            assert_ne!(len, 27, "the link's own length, not the target's");
            assert_eq!(canonical(&link).unwrap(), canonical(&target).unwrap());
            remove(&target).unwrap();
            assert!(present(&link) && !exists(&link));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// <tyr-item id="b8971ce1-cef6-440b-94fb-1098f52eb003" type="unittest">
    /// A write that fails leaves the file as it was and no temporary file beside it, and its
    /// error names the file that was to be written: where the target is a folder, and on Linux
    /// where the disk is full.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_failed_write_leaves_no_temporary_file() {
        let dir = scratch("failed");
        let names = || -> Vec<_> {
            let mut all: Vec<_> = (list_dir(&dir).unwrap())
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            all.sort();
            all
        };
        std::fs::create_dir_all(dir.join("folder.md/in")).unwrap();
        let e = replace_atomic(&dir.join("folder.md"), b"text").unwrap_err();
        assert!(e.message.contains("folder.md"), "{e}");
        assert_eq!(names(), ["folder.md"]);
        #[cfg(target_os = "linux")]
        {
            // Nothing can be written to this device: the disk is full.
            let tmp = format!(".a.md.tyr-{}.tmp", std::process::id());
            std::os::unix::fs::symlink("/dev/full", dir.join(tmp)).unwrap();
            std::fs::write(dir.join("a.md"), "was").unwrap();
            let e = replace_atomic(&dir.join("a.md"), b"now").unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Io, "{e}");
            assert!(
                e.message.starts_with("cannot write ") && !e.message.contains(".tmp"),
                "{e}"
            );
            assert_eq!(names(), ["a.md", "folder.md"]);
            assert_eq!(read(&dir.join("a.md")).unwrap(), b"was");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
