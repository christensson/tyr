use super::*;

pub fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

thread_local! {
    static WRITTEN: std::cell::RefCell<Option<Vec<std::path::PathBuf>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `f`, and give the files it wrote with [`write_atomic`] or removed with
/// [`remove_file`] on this thread: a server tells its own writes from another program's by
/// them. Only this thread's: an operation writes on the thread it runs on.
pub fn recording_writes<T>(f: impl FnOnce() -> T) -> (T, Vec<std::path::PathBuf>) {
    let outer = WRITTEN.with(|w| w.borrow_mut().replace(Vec::new()));
    let out = f();
    let written = WRITTEN.with(|w| std::mem::replace(&mut *w.borrow_mut(), outer));
    (out, written.unwrap_or_default())
}

/// Note that tyr wrote or removed `path` (see [`recording_writes`] and [`written_since`]).
fn record(path: &Path) {
    WRITTEN.with(|w| {
        if let Some(w) = w.borrow_mut().as_mut() {
            w.push(path.to_path_buf());
        }
    });
    JOURNAL.with(|j| {
        let mut j = j.borrow_mut();
        j.paths.push_back(path.to_path_buf());
        if j.paths.len() > JOURNAL_LEN {
            j.paths.pop_front();
            j.first += 1;
        }
    });
}

/// How many of the last files written on a thread [`written_since`] can give.
const JOURNAL_LEN: usize = 4096;

/// The files tyr wrote or removed on a thread, the newest last: the `JOURNAL_LEN` last.
#[derive(Default)]
struct Journal {
    /// The number of the first path kept: how many were dropped before it.
    first: u64,
    paths: std::collections::VecDeque<std::path::PathBuf>,
}

thread_local! {
    static JOURNAL: std::cell::RefCell<Journal> = std::cell::RefCell::new(Journal::default());
}

/// A point in the files tyr wrote or removed on a thread ([`written_since`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub(super) thread: std::thread::ThreadId,
    pub(super) at: u64,
}

/// The point after the last file written or removed on this thread so far.
pub fn mark() -> Mark {
    JOURNAL.with(|j| {
        let j = j.borrow();
        Mark {
            thread: std::thread::current().id(),
            at: j.first + j.paths.len() as u64,
        }
    })
}

/// The files written or removed on this thread after `mark` ([`write_atomic`],
/// [`remove_file`]), each once, in the order first written; `None` when `mark` is another
/// thread's, or so old that some of them are no longer kept. What a workspace reads again
/// after a write ([`crate::api::Workspace::refresh_written`]); an operation writes on the
/// thread it runs on.
pub fn written_since(mark: Mark) -> Option<Vec<std::path::PathBuf>> {
    if mark.thread != std::thread::current().id() {
        return None;
    }
    JOURNAL.with(|j| {
        let j = j.borrow();
        let skip = usize::try_from(mark.at.checked_sub(j.first)?).ok()?;
        let mut seen = std::collections::HashSet::new();
        Some(
            (j.paths.iter().skip(skip))
                .filter(|p| seen.insert(*p))
                .cloned()
                .collect(),
        )
    })
}

/// The end of the error of an operation of several writes that put its files back.
const NOTHING: &str = "; nothing was changed";

/// The error `e` of a part (`what`, prefixed when not empty) of an operation of several
/// writes that could not be written: every file it wrote put back as it was before its
/// first write (`files`: each path with its bytes then), atomically and only where it
/// differs, so that nothing was changed, or, for each file even that fails for, why. The
/// error keeps `e`'s kind.
pub(crate) fn put_back<P: AsRef<Path>, B: AsRef<[u8]>>(
    files: &[(P, B)],
    what: &str,
    e: crate::Error,
) -> crate::Error {
    let what = if what.is_empty() {
        String::new()
    } else {
        format!("{what}: ")
    };
    // Said once: an inner part may have put the files back already.
    let message = e.message.strip_suffix(NOTHING).unwrap_or(&e.message);
    let failed: String = (files.iter())
        .filter_map(|(path, before)| {
            let (path, before) = (path.as_ref(), before.as_ref());
            if std::fs::read(path).is_ok_and(|now| now == before) {
                return None;
            }
            let w = write_atomic(path, before).err()?;
            Some(format!(
                "; {} could not be put back as it was: {}",
                path.display(),
                w.message
            ))
        })
        .collect();
    let end = if failed.is_empty() { NOTHING } else { &failed };
    crate::Error::new(e.kind, format!("{what}{message}{end}"))
}

/// Remove a file of the project, recorded as [`write_atomic`] records what it writes:
/// every write of a project file goes through one of the two.
pub fn remove_file(path: &Path) -> std::io::Result<()> {
    record(path);
    std::fs::remove_file(path)
}

/// Write via a temporary file in the same directory and a rename, which replaces the target
/// on Windows as well as on Unix. Every write of a project file goes through here or
/// [`remove_file`], which record it ([`recording_writes`]).
pub fn write_atomic(path: &Path, text: impl AsRef<[u8]>) -> Result<()> {
    record(path);
    replace_atomic(path, text.as_ref())
}

/// [`write_atomic`] without recording: for a file outside every project (the user's
/// pinned items), which a rescan must not read.
pub(crate) fn replace_atomic(path: &Path, text: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| err!(InvalidInput, "{} is not a file path", path.display()))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.tyr-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).with_context(|| format!("cannot write {}", tmp.display()))?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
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

/// Resolve a user-given path (relative to `cwd`) and require it to lie inside the project.
pub fn project_path(model: &Model, cwd: &Path, file: &Path) -> Result<PathBuf> {
    let joined = if file.is_absolute() {
        file.to_path_buf()
    } else {
        cwd.join(file)
    };
    let p = normalize(&joined);
    let root = normalize(&model.root);
    if !p.starts_with(&root) || p == root {
        bail!(
            NotAllowed,
            "{} is outside the project root {}",
            file.display(),
            model.root.display()
        );
    }
    Ok(p)
}

/// Lexical normalisation: remove `.` and resolve `..` without touching the file system.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="bc9cc924-5037-4ad5-a2f8-8d8a4e2ed829" type="unittest">
    /// The files written on a thread since a mark are given each once, in order; a mark
    /// of another thread, or one older than the files kept, gives none, so that the
    /// workspace reads everything instead.
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// </tyr-item>
    #[test]
    fn files_written_since_a_mark() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.md"), d.path().join("b.md"));
        let before = mark();
        write_atomic(&a, "A").unwrap();
        let between = mark();
        write_atomic(&b, "B").unwrap();
        write_atomic(&a, "AA").unwrap();
        remove_file(&b).unwrap();
        assert_eq!(written_since(before), Some(vec![a.clone(), b.clone()]));
        assert_eq!(written_since(between), Some(vec![b.clone(), a.clone()]));
        assert_eq!(written_since(mark()), Some(vec![]));
        let other = std::thread::spawn(mark).join().unwrap();
        assert_eq!(written_since(other), None);
        for _ in 0..JOURNAL_LEN {
            write_atomic(&a, "A").unwrap();
        }
        assert_eq!(written_since(before), None);
        assert_eq!(written_since(between), None);
    }
}
