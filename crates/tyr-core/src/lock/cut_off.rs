//! A write that was cut off: its process was killed, or the computer went off, between two of
//! the files it was changing (ADR 0022, "A write cut off").
//!
//! Before a write replaces its first file it notes, in one small file of the user's state
//! directory, which files it changes, and a hash of each as it was and as it is to be. The note
//! goes when the write ends, however it ends; one that is there while nobody holds the project's
//! lock is of a write that was cut off. What that left is judged by what the files hold now,
//! never by the note alone: a change that was undone or finished meanwhile is not told of, and a
//! file someone changed since is named as that. Nothing is repaired: the note does not hold the
//! texts, and an editor may have saved the file since.
//!
//! The state directory, not the runtime directory where the lock is, since Linux keeps that one
//! in memory. Where the note cannot be written, writes go on without it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The first line of a note: who writes.
#[derive(Serialize, Deserialize)]
struct Head {
    /// The version of the note's form. Another one is left alone.
    write: u32,
    pid: u32,
    /// What was asked for: `tyr move A-1 --to b.md`, or `set, by tyr webui`.
    what: String,
    /// The write of one file, which is whole however it is cut: only what is left beside the
    /// file is of interest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    alone: bool,
    /// The write failed, and these are its files as they are put back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    undo: bool,
}

const VERSION: u32 = 1;

/// A further line: a file that is about to change. The last line of a path counts for what it
/// is to be, the first for what it was.
#[derive(Serialize, Deserialize, Clone)]
struct Line {
    /// Relative to the project's root, with `/`.
    path: String,
    /// [`hash`] of what it held; `None` for a file that is new.
    was: Option<String>,
    /// Of what it is to hold; `None` for one that is removed.
    now: Option<String>,
    /// What it is to hold is not known yet: a later line says it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    later: bool,
    /// The change moves text from this file into the ones noted before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    source: bool,
}

/// Names what a file holds, or that it is not there.
fn hash(text: Option<&[u8]>) -> Option<String> {
    text.map(|t| {
        let digest = Sha256::digest(t);
        digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
    })
}

/// A lock this thread holds: the project's root, and where a note of its writes goes.
struct Held {
    ticket: u64,
    root: PathBuf,
    note: PathBuf,
}

/// The change under way on this thread.
#[derive(Default)]
struct Change {
    /// How many [`Scope`]s are open.
    depth: usize,
    /// The note, once a file is about to change.
    note: Option<Note>,
}

struct Note {
    path: PathBuf,
    file: File,
    /// The paths noted.
    paths: HashSet<String>,
    /// Those noted with all there is to say of their next write.
    planned: HashSet<String>,
    /// Whether it was flushed to the disk.
    synced: bool,
    /// Whether a file was changed.
    wrote: bool,
}

thread_local! {
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
    static CHANGE: RefCell<Change> = RefCell::new(Change::default());
    /// The operation this thread runs for a server ([`doing`]).
    static DOING: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Name the operation this thread runs for a front end whose command line does not say it (a
/// server), until the guard is dropped.
pub(crate) fn doing(operation: &'static str) -> Doing {
    Doing(DOING.replace(Some(operation)))
}

/// See [`doing`].
pub(crate) struct Doing(Option<&'static str>);

impl Drop for Doing {
    fn drop(&mut self) {
        DOING.set(self.0);
    }
}

/// Where the note of a write to the project at `root` is, whose lock file is `lock`: named by
/// the project, this computer and the lock, so that a home directory shared by several
/// computers, or a second runtime directory, never shows one tyr the note of another whose lock
/// it cannot see.
fn note_path(root: &Path, lock: &Path) -> Option<PathBuf> {
    // Of the container too, if tyr runs in one. Empty but on Linux: Windows' state directory is
    // of the one computer.
    let host = std::fs::read("/proc/sys/kernel/hostname").unwrap_or_default();
    let mut digest = Sha256::new();
    digest.update(host);
    digest.update(b"\0");
    digest.update(lock.to_string_lossy().as_bytes());
    let place: String = (digest.finalize().iter().take(4))
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = format!("write-{}-{place}", super::root_key(root));
    Some(super::state_dir().ok()?.join(name))
}

/// The file that notes a write to the project at `root` while it is under way.
pub fn note_of(root: &Path) -> Option<PathBuf> {
    let root = super::real_root(root);
    note_path(
        &root,
        &super::lock_file(&super::runtime_place().ok()?, &root),
    )
}

/// The lock of the project at `root` is held by this thread from here, by the write with
/// `ticket`: what the write before it left, when that was cut off. Its temporary files go; the
/// note stays until this write makes one of its own.
pub(super) fn held(root: &Path, lock: &Path, ticket: u64) -> Option<String> {
    let note = note_path(root, lock)?;
    let left = read(&note);
    HELD.with_borrow_mut(|h| {
        h.push(Held {
            ticket,
            root: root.to_path_buf(),
            note,
        })
    });
    let left = left?;
    left.remove_temporary(root);
    let told = left.told(root);
    if told.is_none() {
        // Undone or finished: of no more use.
        let _ = std::fs::remove_file(note_path(root, lock)?);
    }
    told
}

/// The lock with `ticket` is let go.
pub(super) fn released(ticket: u64) {
    // Not where the thread ends: its locals may be gone.
    let _ = HELD.try_with(|h| h.borrow_mut().retain(|h| h.ticket != ticket));
}

/// What the last write to the project at `root` left when it was cut off, in words, for a front
/// end that does not write itself; `None` when it ended, when what it left was undone or
/// finished since, and while a write is under way. Changes nothing.
pub fn left(root: &Path) -> Option<String> {
    look(root).ok().flatten()
}

/// A write is under way: what the one before it left cannot be told now.
#[derive(Debug)]
pub struct UnderWay;

/// [`left`], for a front end that looks again and again and shows what it found: it keeps that
/// while a write is under way.
pub fn look(root: &Path) -> Result<Option<String>, UnderWay> {
    let root = super::real_root(root);
    let Ok(place) = super::runtime_place() else {
        return Ok(None);
    };
    let lock = super::lock_file(&place, &root);
    let Some(note) = note_path(&root, &lock).filter(|n| n.exists()) else {
        return Ok(None);
    };
    let left = {
        // Held by nobody while the note is read, else it is of a write under way. No lock file:
        // nobody holds it (the runtime directory is new after a restart).
        let held = match File::open(&lock) {
            Ok(f) => {
                f.try_lock_shared().map_err(|_| UnderWay)?;
                Some(f)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Ok(None),
        };
        let left = read(&note);
        drop(held);
        left
    };
    Ok(left.and_then(|l| l.told(&root)))
}

/// A change of files, which may be cut off, from here until the last scope inside it is dropped.
/// Its note goes then, but for a panic after a file was changed, which leaves the change as a
/// kill does.
pub(crate) fn change() -> Scope {
    CHANGE.with_borrow_mut(|c| c.depth += 1);
    Scope(())
}

/// See [`change`].
pub(crate) struct Scope(());

impl Drop for Scope {
    fn drop(&mut self) {
        CHANGE.with_borrow_mut(|c| {
            c.depth -= 1;
            if c.depth > 0 {
                return;
            }
            if let Some(note) = c.note.take()
                && !(note.wrote && std::thread::panicking())
            {
                note.remove();
            }
        });
    }
}

/// Every file of the change is written; what follows only reads. Only the outermost scope knows
/// that: inside another one it says nothing.
pub(crate) fn written() {
    CHANGE.with_borrow_mut(|c| {
        if c.depth == 1
            && let Some(note) = c.note.take()
        {
            note.remove();
        }
    });
}

/// A file a change is about to write.
#[derive(Clone, Copy)]
pub(crate) struct Planned<'a> {
    pub path: &'a Path,
    /// What it holds; `None`: it is not there.
    pub was: Option<&'a [u8]>,
    /// What it is to hold, `None` when it is to be removed; no outer value while that is not
    /// known.
    pub now: Option<Option<&'a [u8]>>,
    /// The change moves text out of this file, written after the one the text goes to.
    pub source: bool,
}

/// Note the files the change under way writes next, before the first of them, so that a cut
/// between two names those left.
pub(crate) fn planned<'a>(root: &Path, files: impl IntoIterator<Item = Planned<'a>>) {
    note(root, files, true, false);
}

/// Note a file that the change under way puts back, holding `was`: all of them before the first.
/// Nothing where the change is noted still, which says the same.
pub(crate) fn undoing(root: &Path, files: &[Planned]) {
    if CHANGE.with_borrow(|c| c.note.is_none()) {
        note(root, files.iter().copied(), true, true);
    }
}

/// Note that a file is about to be replaced or removed: called by the one function that writes
/// a project file, inside a [`change`].
pub(crate) fn writing(root: &Path, path: &Path, was: Option<&[u8]>, now: Option<&[u8]>) {
    let file = Planned {
        path,
        was,
        now: Some(now),
        source: false,
    };
    note(root, [file], false, false);
    CHANGE.with_borrow_mut(|c| {
        if let Some(note) = &mut c.note {
            note.wrote = true;
        }
    });
}

fn note<'a>(root: &Path, files: impl IntoIterator<Item = Planned<'a>>, plan: bool, undo: bool) {
    // Nothing reaches the disk, and what would is written later.
    if crate::store::writes_in_memory() {
        return;
    }
    CHANGE.with_borrow_mut(|c| {
        let mut text = String::new();
        let mut paths = Vec::new();
        for f in files {
            let Ok(rel) = f.path.strip_prefix(root) else {
                continue;
            };
            let rel = crate::model::slashed(rel);
            if c.note.as_mut().is_some_and(|n| n.planned.remove(&rel)) && !plan {
                continue;
            }
            let line = Line {
                was: hash(f.was),
                now: f.now.and_then(hash),
                later: f.now.is_none(),
                source: f.source,
                path: rel,
            };
            text.push_str(&serde_json::to_string(&line).unwrap_or_default());
            text.push('\n');
            paths.push((line.path, !line.later));
        }
        if paths.is_empty() {
            return;
        }
        if c.note.is_none() {
            let place = HELD.with_borrow(|h| {
                // As a rule there is one, reached by the path the model has.
                let is = |h: &&Held| h.root == root;
                let real = || root.canonicalize().ok();
                (h.iter().find(is))
                    .or_else(|| {
                        let real = (!h.is_empty()).then(real)??;
                        h.iter().find(|h| h.root == real)
                    })
                    .map(|h| h.note.clone())
            });
            // Without the lock, or without the state directory: as before there were notes.
            let Some(place) = place else { return };
            let Some(new) = Note::start(place, c.depth == 1 && !plan, undo) else {
                return;
            };
            c.note = Some(new);
        }
        let Some(note) = &mut c.note else { return };
        if note.file.write_all(text.as_bytes()).is_err() {
            return;
        }
        for (path, known) in paths {
            if plan && known {
                note.planned.insert(path.clone());
            }
            note.paths.insert(path);
        }
        // On the disk before the second file changes, for a power cut: a change of one file is
        // whole anyway, and the lines after say only more of the same change.
        if !note.synced && note.paths.len() > 1 {
            note.synced = true;
            let _ = note.file.sync_data();
        }
    });
}

impl Note {
    /// A new note at `path`, in place of what is there; `alone`: of the write of one file;
    /// `undo`: of one that failed.
    fn start(path: PathBuf, alone: bool, undo: bool) -> Option<Note> {
        let head = Head {
            write: VERSION,
            pid: std::process::id(),
            what: what(),
            alone,
            undo,
        };
        let text = serde_json::to_string(&head).ok()? + "\n";
        let mut file = super::create_private(&path)
            .or_else(|_| {
                // The first of this user.
                super::state_dir_created().map_err(std::io::Error::other)?;
                super::create_private(&path)
            })
            .ok()?;
        file.write_all(text.as_bytes()).ok()?;
        Some(Note {
            path,
            file,
            paths: HashSet::new(),
            planned: HashSet::new(),
            synced: false,
            wrote: false,
        })
    }

    fn remove(self) {
        // Closed first: Windows keeps an open file's name.
        drop(self.file);
        let _ = std::fs::remove_file(self.path);
    }
}

/// What this process is doing, for [`Head::what`]: its command line. Of one that serves or
/// shows a project, the command alone and the operation it runs: its options say nothing of
/// the write, and may hold a token.
fn what() -> String {
    let serves = super::FRONT_END.get().is_some_and(|f| *f != "cli");
    let name = |a: &std::ffi::OsString| ["tui", "webui", "mcp"].into_iter().find(|n| *n == a);
    let command = (std::env::args_os().skip(1).find_map(|a| name(&a))).filter(|_| serves);
    match (command, DOING.get()) {
        (Some(c), Some(op)) => format!("{op}, by tyr {c}"),
        (Some(c), None) => format!("a change in tyr {c}"),
        (None, _) => super::command_line(),
    }
}

/// A note read back.
struct Left {
    head: Head,
    /// By path, in the order written.
    files: Vec<Noted>,
}

/// A file of a note.
struct Noted {
    path: String,
    /// What it was, before the first write of it.
    was: Option<String>,
    /// All it was to be, one write after the other.
    all: Vec<Option<String>>,
    /// Another write of it was to come.
    later: bool,
    source: bool,
}

/// What became of a file of a write cut off.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// As the write was to leave it.
    Written,
    /// As one of several writes of it left it, and another was to come.
    Part,
    /// As it was before the write.
    Not,
    /// Neither: changed since.
    Else,
}

/// The note at `path`, when it is a whole one. A last line cut off is left out.
fn read(path: &Path) -> Option<Left> {
    let text = std::fs::read_to_string(path).ok()?;
    let whole = &text[..=text.rfind('\n')?];
    let mut lines = whole.lines();
    let head: Head = serde_json::from_str(lines.next()?).ok()?;
    if head.write != VERSION {
        return None;
    }
    let mut files: Vec<Noted> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for l in lines {
        // After a power cut the end may be anything.
        let Ok(l) = serde_json::from_str::<Line>(l) else {
            break;
        };
        let n = *at.entry(l.path.clone()).or_insert_with(|| {
            files.push(Noted {
                path: l.path,
                was: l.was,
                all: Vec::new(),
                later: false,
                source: false,
            });
            files.len() - 1
        });
        let f = &mut files[n];
        (f.later, f.source) = (l.later, f.source || l.source);
        if !l.later {
            f.all.push(l.now);
        }
    }
    Some(Left { head, files })
}

/// The most files named by the names of what became of them.
const NAMED: usize = 5;

impl Left {
    /// Where the file at `path` of the note is; `None` for one outside the project.
    fn place(root: &Path, path: &str) -> Option<PathBuf> {
        let rel = Path::new(path);
        let inside = |c| matches!(c, std::path::Component::Normal(_));
        rel.components().all(inside).then(|| root.join(rel))
    }

    /// Remove the temporary files the process left beside the files it was writing. The lock is
    /// held here, so that no other write of this project is under way.
    fn remove_temporary(&self, root: &Path) {
        for f in &self.files {
            if let Some(tmp) = (Left::place(root, &f.path))
                .and_then(|p| crate::store::temporary(&p, self.head.pid).ok())
            {
                let _ = std::fs::remove_file(tmp);
            }
        }
    }

    /// What became of each file, by what it holds now.
    fn states(&self, root: &Path) -> Vec<(&str, State)> {
        let state = |f: &Noted| {
            let text = Left::place(root, &f.path).map(|p| crate::store::read(&p));
            let now = match text {
                Some(Ok(t)) => hash(Some(&t)),
                Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => None,
                _ => return State::Else,
            };
            match () {
                _ if !f.later && f.all.last() == Some(&now) => State::Written,
                _ if f.was == now => State::Not,
                _ if f.all.contains(&now) => State::Part,
                _ => State::Else,
            }
        };
        (self.files.iter())
            // Written as it was: no change.
            .filter(|f| f.later || f.all.last() != Some(&f.was))
            .map(|f| (f.path.as_str(), state(f)))
            .collect()
    }

    /// The words for it; `None` when nothing is left half: no file is as written, or all were
    /// written and there was no more to come.
    fn told(&self, root: &Path) -> Option<String> {
        if self.head.alone {
            return None;
        }
        let states = self.states(root);
        let of = |s: State| -> Vec<&str> {
            (states.iter().filter(|(_, x)| *x == s))
                .map(|(p, _)| *p)
                .collect()
        };
        let (written, not, other) = (of(State::Written), of(State::Not), of(State::Else));
        let part_of = of(State::Part);
        // Changed since is no word of tyr's change, unless another file is still as it was.
        let undo = self.head.undo;
        let whole = match undo {
            true => not.is_empty(),
            false => {
                written.is_empty() && part_of.is_empty() && (not.is_empty() || other.is_empty())
            }
        };
        if whole {
            return None;
        }
        let few = states.len() <= NAMED;
        let part = |files: &[&str], one: &str, many: &str| {
            let verb = if files.len() == 1 { one } else { many };
            match files {
                [] => None,
                _ if few => Some(format!("{} {verb}", list(files))),
                [first, ..] if files.len() == 1 => Some(format!("{first} {verb}")),
                [first, ..] => Some(format!("{} files {verb} ({first}, …)", files.len())),
            }
        };
        let parts: Vec<String> = [
            match undo {
                true => part(&written, "is put back", "are put back"),
                false => part(&written, "is written", "are written"),
            },
            part(&part_of, "is written in part", "are written in part"),
            match written.is_empty() {
                true if undo => part(&not, "is not put back", "are not put back"),
                true => part(&not, "is not written", "are not written"),
                false => part(&not, "is not", "are not"),
            },
            part(&other, "has changed since", "have changed since"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let more = match not.is_empty() && other.is_empty() && part_of.is_empty() {
            true => ", and it may have had more to write",
            false => "",
        };
        // `tyr check` may see nothing wrong in a chapter that is there twice, and the same move
        // again would make a third.
        let source = |p: &&str| self.files.iter().any(|f| f.source && f.path == **p);
        let twice = !written.is_empty() && not.iter().chain(&part_of).any(source);
        let advice = match twice {
            true => "what it moved is in both now: look at them, then remove it from one",
            false => "look at these files, then finish the change or undo it",
        };
        let cut = match undo {
            true => "failed, and putting its files back was cut off",
            false => "was cut off",
        };
        Some(format!(
            "warning: the last write ({}) {cut}: {}{more}; {advice}",
            self.head.what,
            parts.join(", ")
        ))
    }
}

/// `a`, `a and b`, `a, b and c`.
fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::WriteLock;

    /// A write of a.md, b.md and c.md, each from `old` to `new`, that ends as a kill ends it
    /// once the first `n` are written; `source`: b.md is what a move takes from. A temporary
    /// file of the next one stays.
    fn cut(root: &Path, n: usize, source: bool) {
        let root = root.to_path_buf();
        let gone = std::thread::spawn(move || {
            let _lock = WriteLock::acquire(&root).unwrap();
            let _change = change();
            let paths = ["a.md", "b.md", "c.md"].map(|f| root.join(f));
            planned(
                &root,
                paths.iter().map(|path| Planned {
                    path,
                    was: Some(b"old"),
                    now: Some(Some(b"new")),
                    source: source && path.ends_with("b.md"),
                }),
            );
            for p in &paths[..n] {
                writing(&root, p, Some(b"old"), Some(b"new"));
                std::fs::write(p, "new").unwrap();
            }
            if let Some(p) = paths.get(n) {
                let tmp = crate::store::temporary(p, std::process::id()).unwrap();
                std::fs::write(tmp, "ne").unwrap();
            }
            // Unwinds past the lock and the change without a word on standard error.
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(gone.join().is_err());
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        for f in ["a.md", "b.md", "c.md"] {
            std::fs::write(root.join(f), "old").unwrap();
        }
        (d, root)
    }

    /// What [`left`] says, once the lock is free: a program that another test starts holds this
    /// process's files, the lock's too, for the moment until it runs.
    fn found(root: &Path) -> String {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            match left(root) {
                Some(told) => return told,
                None if std::time::Instant::now() > until => panic!("nothing told"),
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
    }

    /// The part of the words after the command.
    fn after(told: &str) -> &str {
        assert!(told.starts_with("warning: the last write ("), "{told}");
        told.split_once(") was cut off: ").unwrap().1
    }

    /// <tyr-item id="8d242fe6-5895-4a8b-b16d-268c7938f0ee" type="unittest">
    /// A write of three files cut off after one or two is told of with the files written and
    /// not written, by reading and by the next writer, which removes that process's temporary
    /// file and no other's; it is told by what the files hold now: one changed since is named
    /// so and keeps its bytes, and a change undone, finished, or cut off before its first file
    /// is not told of. A move cut off says that what it moved is in both files.
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_cut_off_is_told_by_what_the_files_hold() {
        const DO: &str = "; look at these files, then finish the change or undo it";
        let (_d, root) = project();
        assert_eq!(left(&root), None);
        cut(&root, 1, false);
        let one = format!("a.md is written, b.md and c.md are not{DO}");
        assert_eq!(after(&found(&root)), one);
        // Another process's file, perhaps of a write to another project's link to this one.
        let other = crate::store::temporary(&root.join("b.md"), 1).unwrap();
        std::fs::write(&other, "").unwrap();
        let own = crate::store::temporary(&root.join("b.md"), std::process::id()).unwrap();
        assert!(own.exists());
        let lock = WriteLock::acquire(&root).unwrap();
        assert_eq!(after(lock.left().unwrap()), one);
        assert!(!own.exists() && other.exists());
        // Held: what is there may be of a write under way.
        assert_eq!(left(&root), None);
        drop(lock);
        // That writer wrote nothing: still so.
        assert_eq!(after(&found(&root)), one);

        std::fs::write(root.join("a.md"), "mine").unwrap();
        let changed = format!("b.md and c.md are not written, a.md has changed since{DO}");
        assert_eq!(after(&found(&root)), changed);
        drop(WriteLock::acquire(&root).unwrap());
        assert_eq!(std::fs::read(root.join("a.md")).unwrap(), b"mine");
        // Finished by hand, but for the file the user changed.
        std::fs::write(root.join("b.md"), "new").unwrap();
        let two = format!("b.md is written, c.md is not, a.md has changed since{DO}");
        assert_eq!(after(&found(&root)), two);

        for text in ["old", "new"] {
            let (_d, root) = project();
            cut(&root, 2, true);
            let told = found(&root);
            match text {
                "old" => assert!(after(&told).ends_with(DO), "{told}"),
                _ => assert!(
                    told.contains("a.md and b.md are written, c.md is not"),
                    "{told}"
                ),
            }
            for f in ["a.md", "b.md", "c.md"] {
                std::fs::write(root.join(f), text).unwrap();
            }
            // All as before, or all written: with more to come perhaps.
            match text {
                "old" => {
                    assert_eq!(left(&root), None);
                    assert_eq!(WriteLock::acquire(&root).unwrap().left(), None);
                    assert!(!note_of(&root).unwrap().exists());
                }
                _ => assert!(found(&root).contains("it may have had more to write")),
            }
        }
        let (_d, root) = project();
        cut(&root, 0, false);
        assert_eq!(left(&root), None);
        let (_d, root) = project();
        cut(&root, 1, true);
        let told = found(&root);
        assert!(
            told.ends_with("what it moved is in both now: look at them, then remove it from one")
        );
    }

    /// <tyr-item id="4ece6cbc-cbf7-4b17-952b-71c71ca71bf3" type="unittest">
    /// The record of a write is there while it is under way only: gone after a write that
    /// ends, by success or by an error, and after one of a single file; the next write
    /// replaces that of one cut off. The record of a copied project, one with another form or
    /// torn after its first line, and paths outside the project are left alone.
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_record_of_a_write_goes_with_it() {
        let (_d, root) = project();
        let note = note_of(&root).unwrap();
        let write = |f: &str| {
            let _lock = WriteLock::acquire(&root).unwrap();
            let _change = change();
            writing(&root, &root.join(f), Some(b"old"), Some(b"new"));
            assert!(note.exists());
        };
        write("a.md");
        assert!(!note.exists());
        // Without the lock nothing is noted.
        {
            let _change = change();
            writing(&root, &root.join("a.md"), Some(b"old"), Some(b"new"));
            assert!(!note.exists());
        }
        cut(&root, 1, false);
        assert!(note.exists());
        let (_e, copy) = project();
        std::fs::write(copy.join("a.md"), "new").unwrap();
        assert_eq!(left(&copy), None);
        let text = std::fs::read_to_string(&note).unwrap();
        assert!(!text.contains("old") && !text.contains("\"new\""), "{text}");
        for (bad, why) in [
            (
                text.replacen("\"write\":1", "\"write\":2", 1),
                "another form",
            ),
            (text.lines().next().unwrap().to_string(), "torn"),
            (
                text.replace("a.md", "../a.md").replace("b.md", "/b.md"),
                "outside",
            ),
        ] {
            std::fs::write(&note, bad).unwrap();
            let told = left(&root);
            assert!(told.is_none_or(|t| !t.contains("is written")), "{why}");
        }
        std::fs::write(&note, &text).unwrap();
        // A torn last line: what is before it counts.
        std::fs::write(&note, format!("{text}{{\"pa")).unwrap();
        found(&root);
        write("c.md");
        assert!(!note.exists());
        assert_eq!(left(&root), None);
    }

    /// What would be told of a kill just before each file is replaced or removed while the
    /// operation `name` runs with `args`, the words after "cut off: " up to the advice (and
    /// that of a move); with `fail`, the file of that number is saved by another first.
    fn cuts(root: &Path, name: &str, args: serde_json::Value, fail: Option<usize>) -> Vec<String> {
        cuts_of(root, fail, |ws| {
            (crate::api::ops::find(name).unwrap())
                .run(ws, args)
                .map(drop)
        })
    }

    /// [`cuts`] of the change that `run` makes.
    fn cuts_of(
        root: &Path,
        fail: Option<usize>,
        run: impl FnOnce(&mut crate::api::Workspace) -> crate::Result<()>,
    ) -> Vec<String> {
        use crate::api::{Access, Workspace};
        use crate::store::BEFORE_REPLACE;
        let mut ws = Workspace::open(root, Access::ReadWrite).unwrap();
        let root = root.canonicalize().unwrap();
        let note = note_of(&root).unwrap();
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let see = seen.clone();
        let mut at = 0;
        BEFORE_REPLACE.set(Some(Box::new(move |p| {
            // Tried in memory first: nothing reaches the disk.
            if crate::store::writes_in_memory() {
                return;
            }
            // No note yet: the one that is made next names this file, and none is written.
            let told = read(&note).and_then(|left| left.told(&root));
            let told = told.unwrap_or_default();
            let told = told.split_once("cut off: ").map_or("", |t| t.1);
            let told = told.replace(
                "; look at these files, then finish the change or undo it",
                "",
            );
            see.borrow_mut().push(told.replace("requirements/", ""));
            if fail == Some(at) {
                std::fs::write(p, "Saved meanwhile.\n").unwrap();
            }
            at += 1;
        })));
        let done = run(&mut ws);
        BEFORE_REPLACE.set(None);
        assert_eq!(done.is_err(), fail.is_some(), "{:?}", done.err());
        assert!(!note_of(&ws.project().model.root).unwrap().exists());
        seen.take()
    }

    /// <tyr-item id="6ad14cd0-2ea8-4e69-a4a4-c882c2c10886" type="unittest">
    /// Whatever file of a change a kill comes before, what is told names the change's files as
    /// they are: a new key, a field of several items, two items moved (also inside the second,
    /// when files are written in part), a chapter moved, `check --fix`, and a change that fails
    /// and is put back. After the change its record is gone.
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_kill_before_any_file_of_a_change_is_told_right() {
        use serde_json::json;
        let (_d, root) = crate::disk::tests::brake();
        let model = root.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, text.replace("\nvcs: git\n", "\n")).unwrap();
        let twice = "; what it moved is in both now: look at them, then remove it from one";
        let key = json!({"item": "SW-BRK-2", "fields": {"key": "SW-BRK-9"}});
        assert_eq!(
            cuts(&root, "set", key, None),
            [
                "",
                "overview.md is written, software/brake-sw.md and src/lib.rs are not",
                "overview.md and software/brake-sw.md are written, src/lib.rs is not"
            ]
        );
        let status = json!({"items": ["SW-BRK-1", "SYS-BRK-1"], "fields": {"status": "review"}});
        assert_eq!(
            cuts(&root, "set", status, None),
            [
                "",
                "software/brake-sw.md is written, system/brake.md is not"
            ]
        );
        let items = json!({"items": ["SW-BRK-1", "SW-BRK-9"], "to": "requirements/software/b.md"});
        assert_eq!(
            cuts(&root, "move", items, None),
            [
                "",
                &format!("software/b.md is written, software/brake-sw.md is not{twice}"),
                "software/b.md and software/brake-sw.md are written in part",
                &format!(
                    "software/b.md is written, software/brake-sw.md is written in part{twice}"
                ),
            ]
        );
        let add = json!({"file": "requirements/software/b.md", "add": "## Chapter\n\nText."});
        assert_eq!(cuts(&root, "edit_doc", add, None), [""]);
        let chapter = json!({"file": "requirements/software/b.md", "move": "Chapter",
            "to": "requirements/system/brake.md"});
        assert_eq!(
            cuts(&root, "edit_doc", chapter, None),
            [
                "",
                &format!("system/brake.md is written, software/b.md is not{twice}")
            ]
        );
        // One file after another, and what a later one needs is not known yet.
        assert_eq!(
            cuts(&root, "assign_ids", json!({}), None),
            [
                "",
                "overview.md is written, and it may have had more to write"
            ]
        );
        // The third file is saved by another program: the first two are put back.
        let key = json!({"item": "SW-BRK-9", "fields": {"key": "SW-BRK-7"}});
        assert_eq!(
            cuts(&root, "set", key, Some(2)),
            [
                "",
                "overview.md is written, software/b.md and src/lib.rs are not",
                "overview.md and software/b.md are written, src/lib.rs is not",
                "overview.md and software/b.md are written, src/lib.rs has changed since",
                "overview.md is written, software/b.md is not, src/lib.rs has changed since",
            ]
        );
    }

    /// <tyr-item id="a48bb392-775b-4471-9979-61331171c1b1" type="unittest">
    /// A split writes each file once, the new item's before the one the text leaves, and a kill
    /// before any of them is told with every file of it, written and not: of the split a form
    /// makes, with an item per piece and links that go, and of `create` with `like` and `prose`
    /// into a new file. Where another program saves a file meanwhile, that file stays as it was
    /// saved, every other one is as it was, and the new file is gone with its folder.
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_is_one_write() {
        use crate::api::split::{self, form, pieces::Answer};
        use split::tests::{TEXT, files, project};
        let done = |ws: &mut crate::api::Workspace, file: Option<&str>| {
            let _lock = WriteLock::acquire(&ws.project().model.root)?;
            let mut f = form::Form::new(form::shown(ws, "R-1")?);
            f.given = vec![Some(Answer::Stays), Some(Answer::New), Some(Answer::New)];
            f.set_each(true);
            for k in f.ones() {
                f.own.entry(k).or_default().title = format!("One {k}");
            }
            let ones = f.ones();
            for (n, k) in [(1, ones[0]), (2, ones[1])] {
                f.about(n, Some(k), true);
            }
            let mut args: split::SplitArgs = serde_json::from_value(f.args()).unwrap();
            if let Some(file) = file {
                (args.new.file, args.new.after) = (Some(file.into()), None);
            }
            split::run(ws, &args).map(drop)
        };
        let (d, _) = project(TEXT);
        assert_eq!(
            cuts_of(d.path(), None, |ws| done(ws, None)),
            [
                "",
                "reqs.md is written, t12.md and t13.md are not",
                "reqs.md and t12.md are written, t13.md is not",
            ]
        );
        let into = Some("new/later.md");
        let whole = [
            "",
            "new/later.md is written, reqs.md, t12.md and t13.md are not",
            "new/later.md and reqs.md are written, t12.md and t13.md are not",
            "new/later.md, reqs.md and t12.md are written, t13.md is not",
        ];
        let (d, _) = project(TEXT);
        assert_eq!(cuts_of(d.path(), None, |ws| done(ws, into)), whole);
        for (at, file) in [(1, "reqs.md"), (3, "t13.md")] {
            let (d, _) = project(TEXT);
            let mut was = files(d.path());
            let seen = cuts_of(d.path(), Some(at), |ws| done(ws, into));
            assert_eq!(seen[..=at], whole[..=at]);
            was.insert(file.into(), "Saved meanwhile.\n".into());
            assert_eq!(files(d.path()), was);
            assert!(!d.path().join("new").exists());
        }
        for file in [None, into] {
            let (d, _) = project(TEXT);
            let args = serde_json::json!({"like": "R-1", "prose": "It logs it.", "title": "Log it",
                "file": file});
            let due: &[&str] = match file {
                None => &[""],
                Some(_) => &["", "new/later.md is written, reqs.md is not"],
            };
            assert_eq!(cuts(d.path(), "create", args, None), due);
        }
    }

    /// <tyr-item id="654f464b-cd81-4a17-8d45-f16e635f4c03" type="unittest">
    /// A kill while the files of a change that failed are put back is told as that: which are
    /// put back and which are not; nothing once all are.
    /// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_kill_while_files_are_put_back_is_told_as_that() {
        let (_d, root) = project();
        let _lock = WriteLock::acquire(&root).unwrap();
        let _change = change();
        let paths = ["a.md", "b.md"].map(|f| root.join(f));
        let back = paths.each_ref().map(|path| Planned {
            path,
            was: Some(b"new"),
            now: Some(Some(b"old")),
            source: false,
        });
        for p in &paths {
            std::fs::write(p, "new").unwrap();
        }
        undoing(&root, &back);
        let told = || read(&note_of(&root).unwrap()).unwrap().told(&root);
        assert!(
            told()
                .unwrap()
                .contains(": a.md and b.md are not put back;")
        );
        std::fs::write(&paths[1], "old").unwrap();
        let half = told().unwrap();
        let says =
            ") failed, and putting its files back was cut off: b.md is put back, a.md is not;";
        assert!(half.contains(says), "{half}");
        std::fs::write(&paths[0], "old").unwrap();
        assert_eq!(told(), None);
    }
}
