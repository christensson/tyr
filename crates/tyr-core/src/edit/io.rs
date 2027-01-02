//! How files are written: whole and atomically, several as one change that is taken back when
//! it fails, and the journal of the files tyr wrote, by which a front end knows its own.

use super::*;
use crate::lock::cut_off::{self, Planned};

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
    crate::vcs::forget_work_tree();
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
    // Nor are they undone on the disk ([`together`]).
    let notes = NOTES.with(|n| n.borrow_mut().take());
    let ((out, _), files) = crate::store::in_memory(|| recording_writes(f));
    drop_handed();
    JOURNAL.with(|j| *j.borrow_mut() = before);
    NOTES.with(|n| *n.borrow_mut() = notes);
    (out, files)
}

/// Write `files`, all or nothing ([`together`]).
pub(crate) fn write_changes(model: &Model, files: &[crate::store::Change]) -> Result<()> {
    together(|| {
        cut_off::planned(
            &model.root,
            (files.iter()).map(|(path, was, now)| Planned {
                path,
                was: was.as_deref(),
                now: Some(Some(now)),
                source: false,
            }),
        );
        (files.iter())
            .try_for_each(|(path, was, now)| {
                let was = was.as_deref().map_or(Was::Absent, Was::Text);
                write_atomic(model, path, was, now)
            })
            .map_err(|e| nothing_changed("", e))
    })
}

/// What a change of several writes ([`together`]) did to one file.
struct Note {
    path: PathBuf,
    /// The project's root.
    root: PathBuf,
    /// As messages name it.
    shown: String,
    /// What to put back: the bytes at the first write, or, where another program saved the file
    /// between two writes, those it saved. `None` for a file that was not there.
    before: Option<Vec<u8>>,
    /// What tyr left there last, `None` when it removed the file; no outer value while no write
    /// of it was made.
    left: Option<Option<Vec<u8>>>,
    /// Whether another program saved the file between two of the writes.
    theirs: bool,
    /// The permissions of the file, where tyr removed it.
    mode: Option<crate::store::Mode>,
    /// The folders made for it, from the innermost.
    folders: Vec<PathBuf>,
}

thread_local! {
    /// The files changed so far by the [`together`] under way on this thread.
    static NOTES: std::cell::RefCell<Option<Vec<Note>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f`, whose writes ([`write_atomic`], [`remove_file`]) are one change: when it fails, every
/// file they changed is put back as it was, with its permissions, a file they made goes again,
/// with the folders made for it, and the error says so. A file that another program changed
/// meanwhile keeps what that program wrote, and the error names it. Inside another `together`
/// nothing is undone here but there: an error of `f` must reach it. Only the writes of this
/// thread, on which an operation runs. The caller reads the files again
/// ([`crate::api::Workspace::together`]).
pub(crate) fn together<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    together_back(f).map(|(done, _)| done)
}

/// [`together`], with what takes the change back; none where another program saved one of the
/// files between two of the writes, or inside another change, of which it is a part only, or in
/// memory ([`in_memory`]).
pub(crate) fn together_back<T>(f: impl FnOnce() -> Result<T>) -> Result<(T, Option<Back>)> {
    /// Also where `f` panics: a server's thread goes on.
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            NOTES.with(|n| n.borrow_mut().take());
        }
    }
    // In memory there is nothing to put back: all of it is dropped where it fails.
    if NOTES.with(|n| n.borrow().is_some()) || crate::store::writes_in_memory() {
        return f().map(|done| (done, None));
    }
    NOTES.with(|n| *n.borrow_mut() = Some(Vec::new()));
    let _change = cut_off::change();
    let end = End;
    let done = f();
    let notes = NOTES.with(|n| n.borrow_mut().take()).unwrap_or_default();
    drop(end);
    match done {
        Ok(done) => Ok((done, Back::of(notes))),
        Err(e) => Err(undo(notes, e)),
    }
}

/// What takes a change of several writes back: each file as it stood before, and as tyr left it.
pub(crate) struct Back {
    files: Vec<BackFile>,
}

struct BackFile {
    path: PathBuf,
    shown: String,
    before: Option<Vec<u8>>,
    left: Option<Vec<u8>>,
    /// The folders made for it, from the innermost.
    folders: Vec<PathBuf>,
}

impl BackFile {
    /// Whether the file is as tyr left it.
    fn stands(&self) -> bool {
        use crate::store::Stands;
        match crate::store::stands(&self.path) {
            None => self.left.is_none(),
            Some(Stands::File { .. }) => {
                crate::store::read(&self.path).is_ok_and(|now| Some(&now) == self.left.as_ref())
            }
            Some(Stands::Link | Stands::Folder) => false,
        }
    }
}

impl Back {
    fn of(notes: Vec<Note>) -> Option<Back> {
        // One that is removed would come back with other permissions.
        if notes.iter().any(|n| n.theirs || n.mode.is_some()) {
            return None;
        }
        let files = notes.into_iter().filter_map(|n| {
            Some(BackFile {
                left: n.left?,
                path: n.path,
                shown: n.shown,
                before: n.before,
                folders: n.folders,
            })
        });
        Some(Back {
            files: files.collect(),
        })
    }

    /// The first file that is not as tyr left it, as messages name it.
    pub fn changed(&self) -> Option<&str> {
        let other = self.files.iter().find(|f| !f.stands());
        other.map(|f| f.shown.as_str())
    }

    /// Whether the file at `path` is one of them.
    pub fn has(&self, path: &Path) -> bool {
        self.files.iter().any(|f| f.path == path)
    }

    /// Write every file as it stood before, all or nothing ([`together`]): each is refused where
    /// it is not as tyr left it.
    pub fn write(&self, model: &Model) -> Result<()> {
        together(|| {
            let planned = self.files.iter().map(|f| Planned {
                path: &f.path,
                was: f.left.as_deref(),
                now: Some(f.before.as_deref()),
                source: false,
            });
            cut_off::planned(&model.root, planned);
            for f in &self.files {
                match (&f.before, &f.left) {
                    (Some(before), left) => {
                        let was = left.as_deref().map_or(Was::Absent, Was::Text);
                        write_atomic(model, &f.path, was, before)
                    }
                    (None, Some(left)) => remove_file(model, &f.path, left),
                    (None, None) => Ok(()),
                }
                .map_err(|e| nothing_changed("", e))?;
            }
            for dir in self.files.iter().flat_map(|f| &f.folders) {
                // One that holds something stays: it is another program's then.
                let _ = crate::store::remove_empty_dir(dir);
            }
            Ok(())
        })
    }
}

/// Note for [`together`] that `path`, where `was` stands, is about to be written, or removed.
fn note(model: &Model, path: &Path, was: Was, removed: bool) {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        let Some(notes) = n.as_mut() else {
            return;
        };
        let was = was.bytes();
        let at = notes
            .iter()
            .position(|n| n.path == path)
            .unwrap_or_else(|| {
                notes.push(Note {
                    path: path.to_path_buf(),
                    root: model.root.clone(),
                    shown: model.rel_path(path),
                    before: was.map(<[u8]>::to_vec),
                    left: None,
                    theirs: false,
                    mode: None,
                    folders: Vec::new(),
                });
                notes.len() - 1
            });
        let note = &mut notes[at];
        if (note.left.as_ref()).is_some_and(|left| left.as_deref() != was) {
            // Saved by another program since tyr wrote it: that is what an undo gives back.
            (note.before, note.theirs, note.mode) = (was.map(<[u8]>::to_vec), true, None);
        }
        if was.is_none() {
            let new = (path.ancestors().skip(1))
                .take_while(|d| !d.as_os_str().is_empty() && !crate::store::exists(d));
            note.folders.extend(new.map(Path::to_path_buf));
        }
        if removed && note.mode.is_none() {
            note.mode = crate::store::permissions(path);
        }
    });
}

/// Note for [`together`] what tyr left at `path`: `None` when it removed the file.
fn note_left(path: &Path, now: Option<&[u8]>) {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        if let Some(note) = (n.iter_mut().flatten()).find(|n| n.path == path) {
            note.left = Some(now.map(<[u8]>::to_vec));
        }
    });
}

/// The error `e` of a change of several writes, once its files are as they were ([`together`]).
fn undo(notes: Vec<Note>, e: crate::Error) -> crate::Error {
    let said = e.message.strip_suffix(NOTHING);
    if notes.is_empty() {
        return e;
    }
    // Cut off here, some are put back and some are not.
    let back: Vec<Planned> = (notes.iter())
        .filter_map(|n| {
            Some(Planned {
                path: &n.path,
                was: n.left.as_ref()?.as_deref(),
                now: Some(n.before.as_deref()),
                source: false,
            })
        })
        .collect();
    cut_off::undoing(&notes[0].root, &back);
    let message = said.unwrap_or(&e.message);
    let not_back: Vec<String> = notes.iter().rev().filter_map(Note::undo).collect();
    let end = match not_back.is_empty() {
        true => NOTHING.to_string(),
        false => format!("{}; every other file is as it was", not_back.concat()),
    };
    crate::Error::new(e.kind, format!("{message}{end}"))
}

impl Note {
    /// Put the file back; what to end the error with where it is not as it was.
    fn undo(&self) -> Option<String> {
        use crate::store::Stands;
        #[cfg(test)]
        crate::store::before_replace(&self.path);
        // Read again also where it is left: what the workspace read may be what tyr wrote.
        record(&self.path);
        let changed = || {
            let why = "was changed meanwhile and is left as it is now";
            Some(format!("; {} {why}", self.shown))
        };
        let failed = |why: String| {
            let why = format!("could not be put back as it was: {why}");
            Some(format!("; {} {why}", self.shown))
        };
        let now = match crate::store::stands(&self.path) {
            None => None,
            Some(Stands::File { .. }) => match crate::store::read(&self.path) {
                Ok(now) => Some(now),
                Err(e) => return failed(e.to_string()),
            },
            Some(Stands::Link | Stands::Folder) => return changed(),
        };
        if now != self.before {
            if self.left.as_ref() != Some(&now) {
                return changed();
            }
            let done = match &self.before {
                Some(text) => crate::store::create_parent(&self.path)
                    .and_then(|()| replace_atomic_as(&self.path, text, self.mode.clone())),
                None => crate::store::remove(&self.path).map_err(crate::Error::from),
            };
            if let Err(e) = done {
                return failed(e.message);
            }
        }
        for dir in &self.folders {
            // One that holds something stays: it is another program's then.
            let _ = crate::store::remove_empty_dir(dir);
        }
        self.theirs.then(changed).flatten()
    }
}

/// The end of the error of an operation of several writes that changed nothing.
const NOTHING: &str = "; nothing was changed";

/// The error `e` of a part (`what`, prefixed when not empty) of an operation that changes all it
/// is asked or nothing: one that wrote nothing yet, or one in [`together`], which corrects the
/// end where a file is not as it was.
pub(crate) fn nothing_changed(what: &str, e: crate::Error) -> crate::Error {
    let what = if what.is_empty() {
        String::new()
    } else {
        format!("{what}: ")
    };
    // Said once: an inner part may have said it already.
    let message = e.message.strip_suffix(NOTHING).unwrap_or(&e.message);
    crate::Error::new(e.kind, format!("{what}{message}{NOTHING}"))
}

/// What stood at a path when the writer read it.
#[derive(Debug, Clone, Copy)]
pub enum Was<'a> {
    /// Nothing: the file is new.
    Absent,
    Text(&'a [u8]),
}

impl<'a> Was<'a> {
    /// The bytes read, or `None` for a file that was not there.
    pub fn bytes(self) -> Option<&'a [u8]> {
        match self {
            Was::Absent => None,
            Was::Text(t) => Some(t),
        }
    }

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
/// Recorded for the read after the write ([`recording_writes`]). The list of known gaps is
/// refused: only [`write_known_gaps`] writes it.
pub fn write_atomic(model: &Model, path: &Path, was: Was, now: &[u8]) -> Result<()> {
    not_the_known_gaps(model, path)?;
    write_any(model, path, was, now)
}

/// [`write_atomic`] for the list of known gaps, which a person's `tyr known-gaps --add` adds to
/// and `tyr check --fix` takes closed gaps out of. No other write reaches it, so that none,
/// an assistant's among them, accepts a gap (ADR 0065).
pub(crate) fn write_known_gaps(model: &Model, was: Was, now: &[u8]) -> Result<()> {
    write_any(model, &crate::known_gaps::path(model), was, now)
}

/// Refuse the list of known gaps, by its name in any case: some systems tell none apart.
fn not_the_known_gaps(model: &Model, path: &Path) -> Result<()> {
    let path = normalize(path);
    let name = path.file_name().unwrap_or_default();
    if name.eq_ignore_ascii_case(crate::known_gaps::FILE)
        && path.parent() == Some(&normalize(&model.root))
    {
        bail!(
            NotAllowed,
            "{} is the list of known gaps, which holds no items or text: `tyr known-gaps --add` \
             adds to it",
            crate::known_gaps::FILE
        );
    }
    Ok(())
}

fn write_any(model: &Model, path: &Path, was: Was, now: &[u8]) -> Result<()> {
    writable(model, path)?;
    unchanged(&model.rel_path(path), path, was)?;
    record(path);
    note(model, path, was, false);
    let _change = cut_off::change();
    cut_off::writing(&model.root, path, was.bytes(), Some(now));
    if let Was::Absent = was {
        crate::store::create_parent(path)?;
    }
    replace_atomic(path, now)?;
    note_left(path, Some(now));
    Ok(())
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
    not_the_known_gaps(model, path)?;
    writable(model, path)?;
    unchanged(&model.rel_path(path), path, Was::Text(was))?;
    record(path);
    note(model, path, Was::Text(was), true);
    let _change = cut_off::change();
    cut_off::writing(&model.root, path, Some(was), None);
    crate::store::remove(path).with_context(|| format!("cannot remove {}", path.display()))?;
    note_left(path, None);
    Ok(())
}

pub(crate) use crate::store::replace_atomic;
use crate::store::replace_atomic_as;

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
    /// workspace reads everything instead. A write over another text than the one read is refused,
    /// also over one as long, and is none of them.
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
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
        // As long as what was read, but not the same: another program's.
        let other = write(&a, Was::Text(b"AB"), "CC").unwrap_err();
        assert_eq!(other.kind, crate::ErrorKind::Conflict);
        assert_eq!(std::fs::read(&a).unwrap(), b"AA");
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
    /// <tyr-item id="7f9abafb-e6a6-43d8-8d71-41ebb6ede7ca" type="unittest">
    /// A change of several writes that fails gives back a file it changed or removed, takes away
    /// one it made with the folders made for it, and says that nothing was changed. A file saved,
    /// deleted or made by another program meanwhile, also between two writes of it, keeps what
    /// that program wrote, and the error names it and says that every other file is as it was.
    /// Inside another such change nothing is undone before the outer one ends.
    /// <tyr-link type="verifies" target="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_failed_change_undoes_only_its_own_writes() {
        let d = tempfile::tempdir().unwrap();
        let at = |f: &str| d.path().join(f);
        std::fs::write(at("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let m = Model::load(&at("tyr-model.yaml")).unwrap();
        let write = |f: &str, was: Was, now: &str| write_atomic(&m, &at(f), was, now.as_bytes());
        let read = |f: &str| std::fs::read_to_string(at(f)).ok();
        let failing = |f: &dyn Fn()| {
            for file in ["a.md", "b.md", "c.md"] {
                std::fs::write(at(file), "was").unwrap();
            }
            let e = together(|| -> Result<()> {
                write("a.md", Was::Text(b"was"), "now")?;
                remove_file(&m, &at("b.md"), b"was")?;
                write("new/deep/n.md", Was::Absent, "now")?;
                write("new/m.md", Was::Absent, "now")?;
                f();
                bail!(NotFound, "no")
            });
            e.unwrap_err().message
        };
        let as_they_were = || {
            assert_eq!(read("a.md").as_deref(), Some("was"));
            assert_eq!(read("b.md").as_deref(), Some("was"));
            assert!(!at("new").exists());
        };
        assert_eq!(failing(&|| ()), "no; nothing was changed");
        as_they_were();

        // Changed again by tyr, and removed and made again.
        let e = failing(&|| {
            write("a.md", Was::Text(b"now"), "again").unwrap();
            write("b.md", Was::Absent, "again").unwrap();
            remove_file(&m, &at("new/m.md"), b"now").unwrap();
        });
        assert_eq!(e, "no; nothing was changed");
        as_they_were();

        let left = |f: &str| format!("; {f} was changed meanwhile and is left as it is now");
        let rest = "; every other file is as it was";
        // Another program: saved one, made one that is gone, and saved a new one.
        let e = failing(&|| {
            for f in ["a.md", "b.md", "new/deep/n.md"] {
                std::fs::write(at(f), "saved").unwrap();
            }
        });
        let names = ["new/deep/n.md", "b.md", "a.md"].map(left).concat();
        assert_eq!(e, format!("no{names}{rest}"));
        for f in ["a.md", "b.md", "new/deep/n.md"] {
            assert_eq!(read(f).as_deref(), Some("saved"));
        }
        assert!(!at("new/m.md").exists());
        std::fs::remove_dir_all(at("new")).unwrap();

        // Saved between two writes of tyr: given back as it was saved. Deleted: stays so.
        let e = failing(&|| {
            std::fs::write(at("a.md"), "saved").unwrap();
            write("a.md", Was::Text(b"saved"), "again").unwrap();
            write("c.md", Was::Text(b"was"), "now").unwrap();
            std::fs::remove_file(at("c.md")).unwrap();
        });
        assert_eq!(e, format!("no{}{}{rest}", left("c.md"), left("a.md")));
        assert_eq!(read("a.md").as_deref(), Some("saved"));
        assert_eq!((read("b.md").as_deref(), read("c.md")), (Some("was"), None));
        assert!(!at("new").exists());

        // One change within another: undone where the outer one ends.
        let e = failing(&|| {
            let inner = together(|| {
                write("c.md", Was::Text(b"was"), "now")?;
                Err::<(), _>(nothing_changed("part", err!(NotFound, "inner")))
            });
            assert_eq!(
                inner.unwrap_err().message,
                "part: inner; nothing was changed"
            );
            assert_eq!(read("c.md").as_deref(), Some("now"));
        });
        assert_eq!(e, "no; nothing was changed");
        assert_eq!(read("c.md").as_deref(), Some("was"));
    }

    /// <tyr-item id="839c890d-66c4-4668-bb64-e443094ffdc1" type="unittest" runs_on="linux, macos">
    /// A file that a failed change had removed gets its permissions back too, and a link that
    /// another program put in the place of a file stays.
    /// <tyr-link type="verifies" target="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_failed_change_gives_back_permissions_and_keeps_links() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let at = |f: &str| d.path().join(f);
        std::fs::write(at("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let m = Model::load(&at("tyr-model.yaml")).unwrap();
        let mode = |f: &str| at(f).metadata().unwrap().permissions().mode() & 0o777;
        for f in ["a.md", "b.md", "c.md"] {
            std::fs::write(at(f), "was").unwrap();
            std::fs::set_permissions(at(f), PermissionsExt::from_mode(0o600)).unwrap();
        }
        let e = together(|| -> Result<()> {
            remove_file(&m, &at("a.md"), b"was")?;
            remove_file(&m, &at("b.md"), b"was")?;
            write_atomic(&m, &at("b.md"), Was::Absent, b"again")?;
            write_atomic(&m, &at("c.md"), Was::Text(b"was"), b"now")?;
            std::fs::rename(at("c.md"), at("real.md")).unwrap();
            std::os::unix::fs::symlink("real.md", at("c.md")).unwrap();
            bail!(NotFound, "no")
        });
        let why = "no; c.md was changed meanwhile and is left as it is now; every other file is \
                   as it was";
        assert_eq!(e.unwrap_err().message, why);
        for f in ["a.md", "b.md"] {
            assert_eq!(std::fs::read_to_string(at(f)).unwrap(), "was");
            assert_eq!(mode(f), 0o600);
        }
        assert!(at("c.md").is_symlink());
        assert_eq!(std::fs::read_to_string(at("real.md")).unwrap(), "now");
    }
}
