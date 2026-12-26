//! Pinned items (ADR 0032): a short list of items and documents each user keeps per
//! project, in the order they chose, that every front end shows. It is the user's, not
//! the project's: a file in the user's state directory ([`crate::lock::state_dir`]), one
//! per project root and user, never in the project, never under its write lock.
//!
//! The file is JSON, versioned (`"version": 1`, or 2 when it holds another project's
//! document, [`version_for`]); it holds named lists, of which tyr uses
//! one, `pinned`, so that more can come without a migration. A file of a newer version is
//! read as far as this tyr understands it and never written; a file that cannot be read is
//! reported, and kept beside the new one as `….json.bad` when a write replaces it.
//!
//! A write reads, changes and writes the file under a lock file of its own in the runtime
//! directory (`pins-KEY.lock`, at most [`WAIT`]), and writes it atomically (a temporary
//! file renamed over it, retried briefly on Windows while another program holds it), so that two front ends pinning at once lose nothing and
//! a reader never sees half a file. Long-running front ends look at the file with
//! [`Watch`].

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::lock::root_key;
use crate::{Result, bail, err};

/// The newest version of the file this tyr reads and writes ([`version_for`]).
pub const VERSION: u64 = 2;
/// The list tyr shows: the pinned items.
pub const LIST: &str = "pinned";
/// More pins than this are allowed, with a message saying they are many.
pub const MANY: usize = 100;
/// How long a write waits for another one to the same file.
pub const WAIT: Duration = Duration::from_secs(2);

/// A pinned item or document as the file keeps it: what names it (the item's id and its
/// project's id, or the document's path and id), and the key and title it had when last
/// written, to name it once it is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The item's id; for a document, the id its `<tyr-doc>` gives, else its path.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The id of the external project the item or document belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// For a document: its path, project-relative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

impl Entry {
    /// Whether the two name the same item or document.
    pub fn same(&self, other: &Entry) -> bool {
        self.doc.is_some() == other.doc.is_some()
            && self.project == other.project
            && (self.id == other.id || (self.doc.is_some() && self.doc == other.doc))
    }
}

/// The file as written.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    tyr: String,
    version: u64,
    /// The project's root, for a person looking at the file.
    #[serde(default)]
    root: String,
    #[serde(default)]
    lists: Vec<List>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct List {
    name: String,
    #[serde(default)]
    items: Vec<Entry>,
}

impl Stored {
    fn new(root: &Path) -> Stored {
        Stored {
            tyr: "pins".into(),
            version: VERSION,
            root: root.display().to_string(),
            lists: Vec::new(),
        }
    }

    fn pinned(&self) -> Vec<Entry> {
        (self.lists.iter())
            .find(|l| l.name == LIST)
            .map(|l| l.items.clone())
            .unwrap_or_default()
    }

    fn set_pinned(&mut self, items: Vec<Entry>) {
        match self.lists.iter_mut().find(|l| l.name == LIST) {
            Some(l) => l.items = items,
            None => self.lists.push(List {
                name: LIST.into(),
                items,
            }),
        }
    }
}

/// What a file holds.
#[derive(Debug)]
enum Read {
    Missing,
    Ok(Stored),
    /// Written by a newer tyr: its version, and what this one understands of it.
    Newer(u64, Option<Stored>),
    /// Not a pins file this tyr can read: why.
    Bad(String),
}

fn parse(bytes: &[u8]) -> Read {
    let value: serde_json::Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(e) => return Read::Bad(e.to_string()),
    };
    if value.get("tyr").and_then(|t| t.as_str()) != Some("pins") {
        return Read::Bad("not a tyr pins file".into());
    }
    let Some(version) = value.get("version").and_then(|v| v.as_u64()) else {
        return Read::Bad("no version".into());
    };
    let stored = serde_json::from_value::<Stored>(value);
    match (version > VERSION, stored) {
        (true, s) => Read::Newer(version, s.ok()),
        (false, Ok(s)) => Read::Ok(s),
        (false, Err(e)) => Read::Bad(e.to_string()),
    }
}

/// Read the file at `path`; opened, read and closed at once, so that a writer on Windows
/// can replace it.
fn read_file(path: &Path) -> std::result::Result<Read, std::io::Error> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(parse(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Read::Missing),
        Err(e) => Err(e),
    }
}

/// The file of `who`'s pins in the project at `root`: `pins/KEY.json` in the state
/// directory, KEY naming the root as the write lock does ([`root_key`]); `who` is empty
/// for the local user, and a server serving several people would name each
/// (`pins/KEY-WHO.json`, WHO hashed).
pub fn file(root: &Path, who: &str) -> Result<PathBuf> {
    let dir = crate::lock::state_dir()?.join("pins");
    Ok(dir.join(file_name(root, who)))
}

fn file_name(root: &Path, who: &str) -> String {
    let key = root_key(root);
    match who {
        "" => format!("{key}.json"),
        w => {
            let h = Sha256::digest(w.as_bytes());
            let h: String = h.iter().take(6).map(|b| format!("{b:02x}")).collect();
            format!("{key}-{h}.json")
        }
    }
}

/// The pins of a project as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pins {
    pub entries: Vec<Entry>,
    /// The file, when there is a state directory.
    pub file: Option<PathBuf>,
    /// Why the pins may not be all there are: no state directory, a file that cannot be
    /// read or was written by a newer tyr.
    pub note: Option<String>,
}

/// The pins of the local user in the project at `root`. Never an error: without a state
/// directory or a file there are none, and a file that cannot be read gives none with a
/// note saying why.
pub fn read(root: &Path) -> Pins {
    let path = match file(root, "") {
        Ok(p) => p,
        Err(e) => {
            return Pins {
                note: Some(e.message),
                ..Pins::default()
            };
        }
    };
    let (entries, note) = match read_file(&path) {
        Ok(Read::Missing) => (Vec::new(), None),
        Ok(Read::Ok(s)) => (s.pinned(), None),
        Ok(Read::Newer(v, s)) => (
            s.map(|s| s.pinned()).unwrap_or_default(),
            Some(newer(&path, v)),
        ),
        Ok(Read::Bad(why)) => (Vec::new(), Some(bad(&path, &why))),
        Err(e) => (
            Vec::new(),
            Some(format!("cannot read {}: {e}", path.display())),
        ),
    };
    Pins {
        entries,
        file: Some(path),
        note,
    }
}

fn newer(path: &Path, version: u64) -> String {
    format!(
        "{} was written by a newer tyr (version {version}): this one shows it but does not change it",
        path.display()
    )
}

fn bad(path: &Path, why: &str) -> String {
    format!(
        "{} cannot be read ({why}): the next pin keeps it as {}",
        path.display(),
        bad_path(path).display()
    )
}

fn bad_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bad");
    path.with_file_name(name)
}

/// What a write did.
#[derive(Debug, Clone)]
pub struct Updated<T> {
    pub value: T,
    pub pins: Pins,
    /// Whether the file was written (not when nothing changed).
    pub written: bool,
}

/// Read the local user's pins of the project at `root`, let `change` change them, and
/// write them back when they changed, under the pins' lock: the state directory is created
/// when missing. A file of a newer version is refused; one that cannot be read is moved
/// aside to `….json.bad` before the new one is written, and the note says so.
pub fn update<T>(
    root: &Path,
    change: impl FnOnce(&mut Vec<Entry>) -> Result<T>,
) -> Result<Updated<T>> {
    update_in(&crate::lock::state_dir_created()?, root, change)
}

/// [`update`] with the state directory `state`.
fn update_in<T>(
    state: &Path,
    root: &Path,
    change: impl FnOnce(&mut Vec<Entry>) -> Result<T>,
) -> Result<Updated<T>> {
    let dir = state.join("pins");
    if !dir.is_dir() {
        std::fs::create_dir_all(&dir).map_err(|e| {
            err!(
                Io,
                "cannot create {}: {e}; set `TYR_STATE_DIR` to a directory you can write",
                dir.display()
            )
        })?;
    }
    let path = dir.join(file_name(root, ""));
    let key = root_key(root);
    let _lock = lock(&key)?;
    let (mut stored, mut note, aside) = match read_file(&path) {
        Ok(Read::Missing) => (Stored::new(root), None, false),
        Ok(Read::Ok(s)) => (s, None, false),
        Ok(Read::Newer(v, _)) => bail!(
            NotAllowed,
            "{}; update tyr to change your pinned items",
            newer(&path, v)
        ),
        Ok(Read::Bad(why)) => (
            Stored::new(root),
            Some(format!(
                "{} could not be read ({why}): kept as {}",
                path.display(),
                bad_path(&path).display()
            )),
            true,
        ),
        Err(e) => bail!(Io, "cannot read {}: {e}", path.display()),
    };
    let before = stored.pinned();
    let mut entries = before.clone();
    let value = change(&mut entries)?;
    let written = aside || entries != before;
    if written {
        if aside {
            std::fs::rename(&path, bad_path(&path)).map_err(|e| {
                err!(
                    Io,
                    "cannot keep {} as {}: {e}",
                    path.display(),
                    bad_path(&path).display()
                )
            })?;
        }
        stored.version = version_for(&entries);
        stored.root = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf())
            .display()
            .to_string();
        stored.set_pinned(entries.clone());
        let mut text = serde_json::to_string_pretty(&stored)
            .map_err(|e| err!(Internal, "cannot write the pins: {e}"))?;
        text.push('\n');
        // Not recorded as a project file's write: no rescan reads it.
        crate::edit::replace_atomic(&path, text.as_bytes()).map_err(|mut e| {
            if e.kind == crate::ErrorKind::Io {
                e.message
                    .push_str("; set `TYR_STATE_DIR` to a directory you can write");
            }
            e
        })?;
    }
    if entries.len() > MANY && note.is_none() {
        note = Some(format!(
            "{} pinned, more than {MANY}: unpin what you are done with (`tyr unpin ITEM`)",
            entries.len()
        ));
    }
    Ok(Updated {
        value,
        pins: Pins {
            entries,
            file: Some(path),
            note,
        },
        written,
    })
}

/// The version a list is written as: 2 when it holds a document of an external project,
/// which a tyr reading only version 1 would take for a document of the project opened;
/// else 1, which every tyr reads.
pub fn version_for(entries: &[Entry]) -> u64 {
    match entries
        .iter()
        .any(|e| e.doc.is_some() && e.project.is_some())
    {
        true => 2,
        false => 1,
    }
}

/// Take the lock of the pins of the project with key `key`, released when the file
/// returned is dropped: `pins-KEY.lock` in the runtime directory. At most [`WAIT`]; then [`ErrorKind::Busy`](crate::ErrorKind::Busy).
fn lock(key: &str) -> Result<std::fs::File> {
    // Where every tyr takes it, or not at all: a lock taken elsewhere would exclude no
    // other writer.
    let path = crate::lock::runtime_dir()?.join(format!("pins-{key}.lock"));
    let file = crate::lock::open_lock_file(&path)?;
    let start = Instant::now();
    let mut pause = Duration::from_millis(2);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {}
            // A file system without locks: the atomic write still keeps the file whole.
            Err(std::fs::TryLockError::Error(e)) if e.kind() == std::io::ErrorKind::Unsupported => {
                return Ok(file);
            }
            Err(std::fs::TryLockError::Error(e)) => {
                bail!(Io, "cannot lock {}: {e}", path.display())
            }
        }
        if start.elapsed() >= WAIT {
            bail!(
                Busy,
                "another tyr held your pinned items of this project for {} s: try again",
                WAIT.as_secs()
            );
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }
}

/// How recent a file's time must be, seen from when it was looked at, for its stamp to
/// be racy: a write within a file system's time granularity (2 s on FAT, coarser on
/// some network drives) may keep the time and the length.
const RACY: Duration = Duration::from_secs(3);

/// What a long-running front end knows of a pins file, to tell when another one changed
/// it: the file's time and length, and its contents' hash when the time was racy.
#[derive(Debug, Clone)]
pub struct Watch {
    path: Option<PathBuf>,
    seen: Seen,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Seen {
    stamp: Option<(Option<SystemTime>, u64)>,
    hash: Option<[u8; 32]>,
    at: Option<SystemTime>,
}

impl Seen {
    fn racy(&self) -> bool {
        match (self.stamp, self.at) {
            (Some((Some(t), _)), Some(at)) => t + RACY >= at,
            (Some((None, _)), _) => true,
            _ => false,
        }
    }
}

fn look(path: &Path, hash: bool) -> Seen {
    let at = Some(SystemTime::now());
    let Ok(meta) = std::fs::metadata(path) else {
        return Seen {
            at,
            ..Seen::default()
        };
    };
    let hash = hash
        .then(|| std::fs::read(path).ok())
        .flatten()
        .map(|b| Sha256::digest(&b).into());
    Seen {
        stamp: Some((meta.modified().ok(), meta.len())),
        hash,
        at,
    }
}

impl Watch {
    /// Start watching the local user's pins of the project at `root`, as they are now.
    pub fn new(root: &Path) -> Watch {
        let path = file(root, "").ok();
        let seen = path.as_deref().map(|p| look(p, true)).unwrap_or_default();
        Watch { path, seen }
    }

    /// Whether the file changed since the last look (or [`Watch::new`]): its time or
    /// length differ, or, when its time was racy, its contents. A stat per call, and a read
    /// of the file only while its time is recent.
    pub fn changed(&mut self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        let now = look(path, false);
        if now.stamp == self.seen.stamp && !self.seen.racy() {
            self.seen.at = now.at;
            return false;
        }
        let now = look(path, true);
        let changed = now.stamp.is_some() != self.seen.stamp.is_some()
            || (now.hash.is_some() && now.hash != self.seen.hash);
        self.seen = now;
        changed
    }

    /// Take the file as it is now as seen, after this front end wrote it.
    pub fn seen(&mut self) {
        if let Some(p) = &self.path {
            self.seen = look(p, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state directory and a project root of a test's own: `TYR_STATE_DIR` is set for
    /// every test (`.cargo/config.toml`), and each root names its own file.
    fn root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn entry(id: &str) -> Entry {
        Entry {
            id: id.into(),
            key: Some(id.to_uppercase()),
            title: format!("Title of {id}"),
            ..Entry::default()
        }
    }

    /// <tyr-item id="032a13b5-4a12-462e-947b-83722ff05589" type="unittest">
    /// Pins written are read back in their order; a change that changes nothing writes
    /// nothing; the file is versioned JSON in the state directory named by the root's key.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pins_round_trip_in_order() {
        let r = root();
        assert_eq!(read(r.path()).entries, []);
        let u = update(r.path(), |e| {
            e.extend([entry("b"), entry("a")]);
            Ok(())
        })
        .unwrap();
        assert!(u.written);
        let path = u.pins.file.clone().unwrap();
        assert!(path.ends_with(format!("pins/{}.json", root_key(r.path()))));
        assert!(path.starts_with(crate::lock::state_dir().unwrap()));
        let pins = read(r.path());
        assert_eq!(pins.entries, [entry("b"), entry("a")]);
        assert_eq!(pins.note, None);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 1"), "{text}");
        assert!(text.contains("\"name\": \"pinned\""), "{text}");
        let u = update(r.path(), |_| Ok(())).unwrap();
        assert!(!u.written);
    }

    /// <tyr-item id="fa58bf39-5821-4b68-b607-f69c61e53156" type="unittest">
    /// A list is written as version 1, which every tyr reads, unless it holds an external
    /// project's document, then as version 2, and as 1 again once that is unpinned.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn version_2_only_with_an_external_document() {
        let r = root();
        let doc = |project: Option<&str>| Entry {
            id: "a.md".into(),
            project: project.map(str::to_string),
            doc: Some("a.md".into()),
            ..Entry::default()
        };
        let mut item = entry("x");
        item.project = Some("ext".into());
        let version = |u: &Updated<()>| {
            let text = std::fs::read_to_string(u.pins.file.as_ref().unwrap()).unwrap();
            serde_json::from_str::<serde_json::Value>(&text).unwrap()["version"].clone()
        };
        let u = update(r.path(), |e| {
            e.extend([item.clone(), doc(None)]);
            Ok(())
        })
        .unwrap();
        assert_eq!(version(&u), 1);
        let u = update(r.path(), |e| {
            e.push(doc(Some("ext")));
            Ok(())
        })
        .unwrap();
        assert_eq!(version(&u), 2);
        assert_eq!(read(r.path()).entries.len(), 3);
        let u = update(r.path(), |e| {
            e.pop();
            Ok(())
        })
        .unwrap();
        assert_eq!(version(&u), 1);
    }

    /// <tyr-item id="7c68389e-6a36-447e-8ac4-701710f704e9" type="unittest">
    /// Eight threads pinning at once into one project's pins lose none of them.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn writers_at_once_lose_nothing() {
        let r = root();
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let root = r.path().to_path_buf();
                std::thread::spawn(move || {
                    for i in 0..5 {
                        update(&root, |e| {
                            e.push(entry(&format!("t{t}-{i}")));
                            Ok(())
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(read(r.path()).entries.len(), 40);
    }

    /// <tyr-item id="204b5927-3d4a-4287-8f77-84d5858afa82" type="unittest">
    /// A pins file of a newer version is shown as far as understood and never written; one
    /// that cannot be read gives no pins and a note, and the next write keeps it as
    /// `.bad`; more than 100 pins are allowed with a note.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn newer_and_unreadable_files() {
        let r = root();
        let path = file(r.path(), "").unwrap();
        crate::lock::state_dir_created().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let newer = r#"{"tyr": "pins", "version": 3, "lists": [{"name": "pinned", "items": [{"id": "x"}]}], "more": 1}"#;
        std::fs::write(&path, newer).unwrap();
        let pins = read(r.path());
        assert_eq!(pins.entries.len(), 1);
        assert!(pins.note.unwrap().contains("newer tyr (version 3)"));
        let e = update(r.path(), |e| {
            e.clear();
            Ok(())
        })
        .unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
        assert!(e.message.contains("update tyr"), "{}", e.message);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);

        std::fs::write(&path, "{not json").unwrap();
        let pins = read(r.path());
        assert_eq!(pins.entries, []);
        assert!(pins.note.unwrap().contains("cannot be read"));
        let u = update(r.path(), |e| {
            e.push(entry("a"));
            Ok(())
        })
        .unwrap();
        assert!(u.pins.note.unwrap().contains("kept as"));
        assert_eq!(
            std::fs::read_to_string(bad_path(&path)).unwrap(),
            "{not json"
        );
        assert_eq!(read(r.path()).entries, [entry("a")]);

        let u = update(r.path(), |e| {
            e.extend((0..MANY).map(|i| entry(&i.to_string())));
            Ok(())
        })
        .unwrap();
        assert!(u.pins.note.unwrap().contains("more than 100"));
    }

    /// <tyr-item id="bfc9ca28-b572-417a-a7f3-0c96855445b0" type="unittest">
    /// The state directory per platform: `TYR_STATE_DIR` first; `XDG_STATE_HOME`, else
    /// `~/.local/state`, on Linux, a relative or empty value ignored; `~/Library/Application
    /// Support` on macOS; `%LOCALAPPDATA%\tyr-state`, else under `%USERPROFILE%`, on
    /// Windows, apart from the runtime directory; none without the variables, saying to set
    /// `TYR_STATE_DIR`. Another user's pins are another file.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn state_dir_per_platform() {
        use crate::lock::{Platform, state_dir_of};
        use std::collections::HashMap;
        use std::ffi::OsString;
        fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
            let m: HashMap<String, OsString> = (pairs.iter())
                .map(|(k, v)| (k.to_string(), OsString::from(v)))
                .collect();
            move |k| m.get(k).cloned()
        }
        let at = |os, pairs: &[(&str, &str)]| state_dir_of(os, &env(pairs));
        let p = |s: &str| PathBuf::from(s);
        let (unix, mac, win) = (Platform::Unix, Platform::Mac, Platform::Windows);
        for os in [unix, mac, win] {
            let d = at(os, &[("TYR_STATE_DIR", "/s"), ("HOME", "/h")]).unwrap();
            assert_eq!(d, p("/s"));
        }
        assert_eq!(
            at(unix, &[("HOME", "/h")]).unwrap(),
            p("/h/.local/state/tyr")
        );
        let x = at(unix, &[("HOME", "/h"), ("XDG_STATE_HOME", "/x")]).unwrap();
        assert_eq!(x, p("/x/tyr"));
        for ignored in ["x/rel", ""] {
            let d = at(unix, &[("HOME", "/h"), ("XDG_STATE_HOME", ignored)]).unwrap();
            assert_eq!(d, p("/h/.local/state/tyr"), "{ignored}");
        }
        assert_eq!(
            at(mac, &[("HOME", "/Users/u"), ("XDG_STATE_HOME", "/x")]).unwrap(),
            p("/Users/u/Library/Application Support/tyr")
        );
        let local = r"C:\Users\u\AppData\Local";
        let w = at(win, &[("LOCALAPPDATA", local), ("HOME", "/h")]).unwrap();
        assert_eq!(w, Path::new(local).join("tyr-state"));
        assert_ne!(w, Path::new(local).join("tyr"), "the runtime directory");
        let w = at(win, &[("USERPROFILE", r"C:\Users\u")]).unwrap();
        assert_eq!(
            w,
            Path::new(r"C:\Users\u")
                .join("AppData")
                .join("Local")
                .join("tyr-state")
        );
        let w = at(win, &[("LOCALAPPDATA", "rel"), ("USERPROFILE", r"\\srv\u")]).unwrap();
        assert!(w.starts_with(r"\\srv\u"), "{}", w.display());
        for (os, pairs) in [
            (unix, &[("HOME", "rel")][..]),
            (mac, &[][..]),
            (win, &[("HOME", "/h")][..]),
        ] {
            let e = at(os, pairs).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Io);
            assert!(e.message.contains("set `TYR_STATE_DIR`"), "{}", e.message);
        }
        let r = root();
        assert_ne!(file_name(r.path(), ""), file_name(r.path(), "someone"));
        // Apart from the runtime directory on every platform, neither in the other, so
        // that clearing one never clears the other.
        let vars = [
            ("HOME", "/h"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
            ("LOCALAPPDATA", local),
        ];
        for os in [unix, mac, win] {
            let state = at(os, &vars).unwrap();
            let run = crate::lock::runtime_dir_of(os, &env(&vars))
                .unwrap()
                .unwrap();
            assert!(
                !state.starts_with(&run) && !run.starts_with(&state),
                "{os:?}: {} and {}",
                state.display(),
                run.display()
            );
        }
    }

    /// <tyr-item id="b690af8e-8394-4563-9bbd-5a2fec23ca5d" type="unittest">
    /// The tests' pins are kept under the build's target directory, never in the user's
    /// own state directory.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tests_never_use_the_users_state() {
        let tests = crate::lock::state_dir().unwrap();
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let target = target.canonicalize().unwrap_or(target);
        let tests_dir = tests.canonicalize().unwrap_or(tests.clone());
        assert!(
            tests_dir.starts_with(&target),
            "TYR_STATE_DIR is {}: set it under target/ (.cargo/config.toml)",
            tests.display()
        );
    }

    /// <tyr-item id="2a16d1dd-e2dd-4cc0-9f89-947138443a49" type="unittest">
    /// A project root names the same pins file however it is written: through a link, with
    /// `..`, with spaces and non-ASCII letters in its name, and in another case where the
    /// file system ignores case (macOS, Windows).
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_root_names_one_file_however_written() {
        let d = root();
        let real = d.path().join("Brake Ö proj");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        let name = file_name(&real, "");
        assert_eq!(file_name(&real.join("sub").join(".."), ""), name);
        let lower = d.path().join("brake ö proj");
        if lower.is_dir() {
            assert_eq!(file_name(&lower, ""), name, "another case");
        }
        #[cfg(unix)]
        {
            let link = d.path().join("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert_eq!(file_name(&link, ""), name, "a link");
        }
    }

    /// <tyr-item id="3a370051-807f-4e0f-8b93-b5eb19c3e2e1" type="unittest" runs_on="linux, macos">
    /// A pin into a state directory that cannot be written fails as an I/O error saying
    /// to set `TYR_STATE_DIR`, and keeps the file as it was.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn an_unwritable_state_dir_says_what_to_do() {
        use std::os::unix::fs::PermissionsExt;
        let r = root();
        let state = root();
        let pin = |id: &str| {
            update_in(state.path(), r.path(), |e| {
                e.push(entry(id));
                Ok(())
            })
        };
        pin("a").unwrap();
        // The pins directory read-only: the temporary file cannot be made.
        let dir = state.path().join("pins");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let probe = dir.join(".probe");
        let writable = std::fs::write(&probe, "").is_ok();
        let _ = std::fs::remove_file(&probe);
        let e = pin("b");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        if writable {
            return; // Run as root: permissions do not stop it.
        }
        let e = e.unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Io);
        assert!(e.message.contains("set `TYR_STATE_DIR`"), "{}", e.message);
        let kept = std::fs::read_to_string(dir.join(file_name(r.path(), ""))).unwrap();
        assert!(
            kept.contains("Title of a") && !kept.contains("Title of b"),
            "{kept}"
        );
    }

    /// <tyr-item id="bd53ca84-a8c3-4a33-a123-80967e2cbf71" type="unittest">
    /// A watch tells a change of the pins file written by another front end, a change that
    /// keeps the length and time included, and nothing when it did not change.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_watch_tells_changes() {
        let r = root();
        let mut w = Watch::new(r.path());
        assert!(!w.changed());
        update(r.path(), |e| {
            e.extend([entry("a"), entry("b")]);
            Ok(())
        })
        .unwrap();
        assert!(w.changed());
        assert!(!w.changed());
        // The same length, written within the same second.
        update(r.path(), |e| {
            e.reverse();
            Ok(())
        })
        .unwrap();
        assert!(w.changed());
        assert!(!w.changed());
        w.seen();
        assert!(!w.changed());
    }
}
