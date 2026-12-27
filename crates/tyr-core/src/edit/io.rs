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
#[derive(Default, Clone)]
struct Journal {
    /// The number of the first path kept: how many were dropped before it.
    first: u64,
    paths: std::collections::VecDeque<std::path::PathBuf>,
}

thread_local! {
    static JOURNAL: std::cell::RefCell<Journal> = std::cell::RefCell::new(Journal::default());
}

thread_local! {
    static STARTED: std::cell::Cell<Option<Mark>> = const { std::cell::Cell::new(None) };
}

/// While it lives, a write is under way on this thread: undoing it touches only the files it
/// wrote ([`ours`]). An operation's ([`offer`]), and within it that of a part that undoes its
/// own writes.
pub(super) struct Started(Option<Mark>);

/// A write starts here.
pub(super) fn start_write() -> Started {
    Started(STARTED.replace(Some(mark())))
}

impl Drop for Started {
    fn drop(&mut self) {
        STARTED.set(self.0);
    }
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

/// Run `f` with what it writes kept in memory ([`crate::store::in_memory`]): what it gave,
/// and the files to write with [`write_changes`]. They do not count as written on this
/// thread.
pub(crate) fn in_memory<T>(f: impl FnOnce() -> T) -> (T, Vec<crate::store::Change>) {
    let before = JOURNAL.with(|j| j.borrow().clone());
    let ((out, _), files) = crate::store::in_memory(|| recording_writes(f));
    drop_handed();
    JOURNAL.with(|j| *j.borrow_mut() = before);
    (out, files)
}

/// Write `files`, all or nothing: where one cannot be written, or was changed by another
/// program since it was read, those before it are put back.
pub(crate) fn write_changes(model: &Model, files: &[crate::store::Change]) -> Result<()> {
    let _started = start_write();
    let back = |n: usize, e| {
        let files: Vec<_> = files[..n].iter().map(|(p, was, _)| (p, was)).collect();
        put_back(&files, "", e)
    };
    for (n, (path, was, now)) in files.iter().enumerate() {
        // This one too: its write may have failed after it was made.
        write_atomic(model, path, Was::Text(was), now).map_err(|e| back(n + 1, e))?;
    }
    Ok(())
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
    let failed = write_back(files);
    let end = if failed.is_empty() { NOTHING } else { &failed };
    crate::Error::new(e.kind, format!("{what}{message}{end}"))
}

/// The error `e` of a part (`what`, prefixed when not empty) of an operation that wrote
/// nothing yet, or only in memory.
pub(crate) fn nothing_changed(what: &str, e: crate::Error) -> crate::Error {
    put_back::<PathBuf, Vec<u8>>(&[], what, e)
}

/// Write each of `files` back with its bytes, where this write changed it and it differs now:
/// for each that fails, why, to end an error with; empty when all are back.
pub(crate) fn write_back<P: AsRef<Path>, B: AsRef<[u8]>>(files: &[(P, B)]) -> String {
    let ours = ours();
    (files.iter())
        .filter_map(|(path, before)| {
            let (path, before) = (path.as_ref(), before.as_ref());
            if !ours(path) || crate::store::read(path).is_ok_and(|now| now == before) {
                return None;
            }
            record(path);
            let w = replace_atomic(path, before).err()?;
            Some(format!(
                "; {} could not be put back as it was: {}",
                path.display(),
                w.message
            ))
        })
        .collect()
}

/// What stood at a path when the writer read it.
#[derive(Debug, Clone, Copy)]
pub enum Was<'a> {
    /// Nothing: the file is new.
    Absent,
    Text(&'a [u8]),
}

impl Was<'_> {
    /// The text read, or `None` for a file that was not there.
    pub fn of(text: Option<&str>) -> Was<'_> {
        text.map_or(Was::Absent, |t| Was::Text(t.as_bytes()))
    }
}

/// Refuse to go on when `path`, named `shown`, no longer holds what the writer read, `was`:
/// another program saved it since. In an operation in memory it is compared with the text held
/// there; the disk is compared when its files are written ([`write_changes`]).
fn unchanged(shown: &str, path: &Path, was: Was) -> Result<()> {
    #[cfg(test)]
    crate::store::before_replace(path);
    let same = match was {
        Was::Absent => !crate::store::present(path),
        Was::Text(was) => match crate::store::read(path) {
            Ok(now) => now == was,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => bail!(Io, "cannot read {}: {e}", path.display()),
        },
    };
    if !same {
        bail!(Conflict, "{shown} changed meanwhile");
    }
    Ok(())
}

/// Write `now` to `path`, where `was` stood when it was read: the one way a project file is
/// written ([`remove_file`] removes one). Refused, and nothing written, when it is not
/// [`writable`] or something else stands there now. The folders of a new file are made; then a
/// temporary file in the same folder is renamed over the target, on Windows as well as on Unix.
/// Recorded for the read after the write ([`recording_writes`]).
pub fn write_atomic(model: &Model, path: &Path, was: Was, now: &[u8]) -> Result<()> {
    writable(model, path)?;
    unchanged(&model.rel_path(path), path, was)?;
    record(path);
    if let Was::Absent = was {
        crate::store::create_parent(path)?;
    }
    replace_atomic(path, now)
}

/// [`write_atomic`] for a file of the user's, outside every project: the list of where
/// projects are ([`crate::resolver::Registry`]). Where it is a link, the file it leads to is
/// written: people keep such files elsewhere, linked to where a program looks.
pub(crate) fn write_own(path: &Path, was: Was, now: &[u8]) -> Result<()> {
    let real = &crate::store::led_to(path);
    // What a link says is relative to its folder: name the file without the `..` on the way.
    let shown = match crate::store::canonical(real) {
        Ok(there) if real != path => crate::store::shown_dir(&there),
        _ => real.display().to_string(),
    };
    let path = real;
    if let Some(crate::store::Stands::File { read_only: true }) = crate::store::stands(path) {
        return Err(read_only(&shown));
    }
    unchanged(&shown, path, was)?;
    record(path);
    if let Was::Absent = was {
        crate::store::create_parent(path)?;
    }
    replace_atomic(path, now)
}

/// Remove a file of the project that held `was` when it was read, refused and recorded as
/// [`write_atomic`] does.
pub fn remove_file(model: &Model, path: &Path, was: &[u8]) -> Result<()> {
    writable(model, path)?;
    unchanged(&model.rel_path(path), path, Was::Text(was))?;
    record(path);
    crate::store::remove(path).with_context(|| format!("cannot remove {}", path.display()))
}

/// Whether the write under way on this thread wrote or removed a path, as far as is known:
/// undoing it leaves every other file alone, which another program may have saved.
fn ours() -> impl Fn(&Path) -> bool {
    let written = STARTED.get().and_then(written_since);
    move |path| (written.as_ref()).is_none_or(|w| w.iter().any(|p| p == path))
}

/// Take back a file just made, recorded as [`remove_file`] does, and the folders made for it,
/// from the innermost, while they are empty: a folder holds nothing the project reads.
pub(crate) fn take_back(file: &Path, folders: &[PathBuf]) {
    if ours()(file) {
        record(file);
        let _ = crate::store::remove(file);
    }
    for dir in folders {
        let _ = crate::store::remove_empty_dir(dir);
    }
}

pub(crate) use crate::store::replace_atomic;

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

/// Refuse to write or remove `path` where that would not change a file of the project: `path`
/// lies outside it, or it or a folder of its path below the root is a link, which the scan does
/// not follow (ADR 0038); a folder; or a file its permissions mark read-only. Where nothing
/// stands yet, a new file is welcome. The root itself may be reached through a link.
/// [`write_atomic`] and [`remove_file`] ask; an operation also asks before its first change, for
/// a refusal before any work.
pub fn writable(model: &Model, path: &Path) -> Result<()> {
    writable_in(&model.root, path)
}

/// [`writable`] for the project at `root`, whose model need not be read (`init`).
pub(crate) fn writable_in(root: &Path, path: &Path) -> Result<()> {
    use crate::store::Stands;
    let normal = normalize(path);
    let below = match normal.strip_prefix(normalize(root)) {
        Ok(p) if !p.as_os_str().is_empty() => p,
        _ => bail!(
            NotAllowed,
            "{} is outside the project root {}",
            path.display(),
            root.display()
        ),
    };
    let shown = crate::model::slashed(below);
    let mut at = root.to_path_buf();
    let mut parts = below.components();
    while let Some(part) = parts.next() {
        at.push(part);
        let rest = parts.as_path();
        match crate::store::stands(&at) {
            None => break,
            Some(Stands::Link) => return Err(behind_a_link(root, &at, &shown, rest)),
            Some(Stands::Folder) if rest.as_os_str().is_empty() => {
                bail!(InvalidInput, "'{shown}' is a folder, not a file")
            }
            Some(Stands::File { read_only: true }) => return Err(read_only(&format!("'{shown}'"))),
            Some(Stands::Folder | Stands::File { .. }) => {}
        }
    }
    Ok(())
}

/// Why the file `shown`, whose permissions let nobody write it, is not replaced: renaming a new
/// file over it asks only for the right to write its folder.
fn read_only(shown: &str) -> crate::Error {
    err!(
        NotAllowed,
        "{shown} is read-only (its file permissions); make it writable to change it"
    )
}

/// Why the file `shown` is not written: `link` below the project's `root` is a link, the file
/// itself, or (with the `rest` of the path below it) a folder of its path. Names the real file.
fn behind_a_link(root: &Path, link: &Path, shown: &str, rest: &Path) -> crate::Error {
    let real = |p: &Path| crate::store::canonical(p).ok();
    let itself = rest.as_os_str().is_empty();
    let named = crate::model::slashed(link.strip_prefix(root).unwrap_or(link));
    let Some(to) = real(link) else {
        return match itself {
            true => err!(NotAllowed, "'{shown}' is a link that leads nowhere"),
            false => err!(
                NotAllowed,
                "'{shown}' is in '{named}', a link that leads nowhere"
            ),
        };
    };
    if itself && crate::store::is_dir(&to) {
        return err!(InvalidInput, "'{shown}' is a link to a folder, not a file");
    }
    let inside = real(root).and_then(|r| to.strip_prefix(r).map(Path::to_path_buf).ok());
    let outside = crate::store::shown_dir(&to);
    match (inside, itself) {
        (Some(to), true) => err!(
            NotAllowed,
            "'{shown}' is a link to '{}': change that file instead",
            crate::model::slashed(&to)
        ),
        (Some(to), false) => err!(
            NotAllowed,
            "'{shown}' is in '{named}', a link to a folder of the project: name the file as '{}'",
            crate::model::slashed(&to.join(rest))
        ),
        (None, true) => err!(
            NotAllowed,
            "'{shown}' is a link to a file outside the project, {outside}: change that file instead"
        ),
        (None, false) => err!(
            NotAllowed,
            "'{shown}' is in '{named}', a link to {outside}, a folder outside the project: name a file in the project's own folders"
        ),
    }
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
        let model = d.path().join("tyr-model.yaml");
        std::fs::write(&model, "items:\n  - name: req\n").unwrap();
        let m = Model::load(&model).unwrap();
        let (a, b) = (d.path().join("a.md"), d.path().join("b.md"));
        let write = |p: &Path, was: Was, now: &str| write_atomic(&m, p, was, now.as_bytes());
        let before = mark();
        write(&a, Was::Absent, "A").unwrap();
        let between = mark();
        write(&b, Was::Absent, "B").unwrap();
        write(&a, Was::Text(b"A"), "AA").unwrap();
        remove_file(&m, &b, b"B").unwrap();
        // One that is refused is not written.
        assert_eq!(
            write(&b, Was::Text(b"B"), "BB").unwrap_err().kind,
            crate::ErrorKind::Conflict
        );
        assert_eq!(written_since(before), Some(vec![a.clone(), b.clone()]));
        assert_eq!(written_since(between), Some(vec![b.clone(), a.clone()]));
        assert_eq!(written_since(mark()), Some(vec![]));
        let other = std::thread::spawn(mark).join().unwrap();
        assert_eq!(written_since(other), None);
        for _ in 0..JOURNAL_LEN {
            write(&a, Was::Text(b"AA"), "AA").unwrap();
        }
        assert_eq!(written_since(before), None);
        assert_eq!(written_since(between), None);
    }
}
