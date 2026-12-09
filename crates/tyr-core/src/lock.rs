//! The write lock (ADR 0022): one writer at a time per project, in this process and
//! across processes, and the user's runtime directory where the lock files live.
//!
//! The lock is held for a whole write operation, from the refresh it starts with to the
//! last file it writes, so that key allocation, duplicate checks and multi-file rollbacks
//! see no other writer. It is advisory across processes: editors ignore it, so the
//! `expected` hashes and the atomic rename are what protect against them.
//!
//! A writer waits for the lock with a time limit ([`WriteLock::wait`]): the holder writes
//! down who it is (its pid and command line, [`Holder`]), a writer still waiting after
//! [`NOTICE`] is told who it waits for, and one past its limit fails with
//! [`ErrorKind::Busy`](crate::ErrorKind::Busy), naming the holder.

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::{Context, Result, err};

/// The directory for tyr's per-user runtime files (locks, the registrations of serving
/// UIs, tokens): `$XDG_RUNTIME_DIR/tyr` on Linux, `~/Library/Caches/tyr` on macOS,
/// `%LOCALAPPDATA%\tyr` on Windows, else `tyr-USER` in the temporary directory;
/// `$TYR_RUNTIME_DIR` overrides them. Created when missing, readable by its owner only
/// (on Unix).
pub fn runtime_dir() -> Result<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if let Some(d) = env("TYR_RUNTIME_DIR") {
        Some(d)
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("tyr"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|d| d.join("Library/Caches/tyr"))
    } else {
        env("XDG_RUNTIME_DIR").map(|d| d.join("tyr"))
    };
    let dir = dir.unwrap_or_else(|| {
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "user".into());
        std::env::temp_dir().join(format!("tyr-{user}"))
    });
    private_dir(&dir)?;
    Ok(dir)
}

/// Create `dir` for its owner only, and refuse one that is a link or open to others.
fn private_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if !dir.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let meta = std::fs::symlink_metadata(dir)
            .with_context(|| format!("cannot read {}", dir.display()))?;
        if !meta.is_dir() {
            return Err(err!(
                Io,
                "{} is not a private directory (a link, or not a directory); set `TYR_RUNTIME_DIR` to one",
                dir.display()
            ));
        }
        if meta.permissions().mode() & 0o022 != 0 {
            return Err(err!(
                Io,
                "{} is not a private directory (writable by others): `chmod 700 {}` makes it one",
                dir.display(),
                dir.display()
            ));
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    Ok(())
}

/// A short hash naming a project root in the runtime directory.
pub fn root_key(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

static HELD: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
static FREED: Condvar = Condvar::new();

/// How long a writer waits for the lock unless its front end says otherwise: an MCP call
/// and a write of the web UI's server.
pub const WAIT: Duration = Duration::from_secs(30);

/// How long a writer waits before it says whom it waits for.
pub const NOTICE: Duration = Duration::from_millis(1500);

/// Who holds a project's write lock, as the holder wrote it down when it took it: unknown
/// (empty) when it could not, or before it did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holder {
    pub pid: Option<u32>,
    /// Its command line, shortened: `tyr create --edit …`.
    pub command: String,
}

impl Holder {
    /// This process, as it writes itself down.
    fn this() -> Holder {
        Holder {
            pid: Some(std::process::id()),
            command: command_line(),
        }
    }

    fn read(path: &Path) -> Holder {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut lines = text.lines();
        let pid = lines.next().and_then(|l| l.trim().parse().ok());
        Holder {
            pid,
            command: pid
                .and(lines.next())
                .map(|l| l.trim().to_string())
                .unwrap_or_default(),
        }
    }

    /// ` (pid 4242: tyr create --edit …)`, or nothing when it is unknown.
    fn named(&self) -> String {
        match (self.pid, self.command.as_str()) {
            (None, _) => String::new(),
            (Some(pid), "") => format!(" (pid {pid})"),
            (Some(pid), c) => format!(" (pid {pid}: {c})"),
        }
    }

    /// Who it is in a message: another tyr, or another write of this one (a server
    /// running two writes).
    fn who(&self) -> &'static str {
        match self.pid == Some(std::process::id()) {
            true => "another write of this tyr",
            false => "another tyr",
        }
    }

    /// What a writer waiting for it says: `waiting for another tyr writing to this project
    /// (pid 4242: tyr create …)`.
    pub fn waiting(&self) -> String {
        let whom = match self.pid == Some(std::process::id()) {
            true => "another write of this tyr to this project",
            false => "another tyr writing to this project",
        };
        format!("waiting for {whom}{}", self.named())
    }

    /// The error of a writer that gave up after `waited`.
    fn busy(&self, waited: Duration) -> crate::Error {
        err!(
            Busy,
            "{} held this project's write lock for the {} s this write waited{}: wait for it to finish, or end it if it is stuck, then try again",
            self.who(),
            waited.as_secs_f32().round(),
            self.named()
        )
    }
}

/// This process's command line for [`Holder`]: the program's name and its arguments, on
/// one line, at most 100 characters.
fn command_line() -> String {
    let mut args = std::env::args_os();
    let program = args
        .next()
        .map(PathBuf::from)
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "tyr".into());
    let line = std::iter::once(program)
        .chain(args.map(|a| {
            let a = a.to_string_lossy().into_owned();
            match a.is_empty() || a.contains(char::is_whitespace) {
                true => format!("'{a}'"),
                false => a,
            }
        }))
        .collect::<Vec<_>>()
        .join(" ");
    let line: String = (line.chars())
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    match line.char_indices().nth(99) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// A front end's time limit `default`, or what `TYR_LOCK_WAIT` sets (seconds) when it is
/// a usable number.
pub fn limit(default: Duration) -> Duration {
    limit_of(std::env::var("TYR_LOCK_WAIT").ok().as_deref()).unwrap_or(default)
}

fn limit_of(value: Option<&str>) -> Option<Duration> {
    let seconds = value?.trim().parse::<f64>().ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// The write lock of one project, released when dropped.
pub struct WriteLock {
    root: PathBuf,
    /// The file where this holder wrote itself down, removed before the lock is released.
    holder: Option<PathBuf>,
    _file: Option<File>,
}

impl WriteLock {
    /// [`WriteLock::wait`] for at most [`WAIT`] (or `TYR_LOCK_WAIT`, [`limit`]), telling
    /// no one.
    pub fn acquire(root: &Path) -> Result<WriteLock> {
        WriteLock::wait(root, limit(WAIT), &|_| {})
    }

    /// Wait for the project's write lock: first in this process, then across processes.
    /// Without a usable runtime directory only the lock in this process is taken.
    ///
    /// A writer still waiting after [`NOTICE`] calls `waiting` once with the holder, and
    /// one still waiting after `limit` (the caller applies `TYR_LOCK_WAIT`, [`limit`]) fails with
    /// [`ErrorKind::Busy`](crate::ErrorKind::Busy). Once it holds the lock it writes
    /// itself down, so that the next writer can say whom it waits for.
    pub fn wait(root: &Path, limit: Duration, waiting: &dyn Fn(&Holder)) -> Result<WriteLock> {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let files = runtime_dir().ok().map(|dir| {
            let key = root_key(&root);
            (
                dir.join(format!("{key}.lock")),
                dir.join(format!("{key}.holder")),
            )
        });
        let start = Instant::now();
        let told = std::cell::Cell::new(false);
        // Called while the lock is not free: says whom it waits for once, gives up at the
        // limit. Returns how long to wait before looking again.
        let still = || -> Result<Duration> {
            let waited = start.elapsed();
            let holder = || match &files {
                Some((_, h)) => Holder::read(h),
                None => Holder::this(),
            };
            if waited >= limit {
                return Err(holder().busy(waited));
            }
            if waited >= NOTICE && !told.replace(true) {
                waiting(&holder());
            }
            let next = if told.get() { limit } else { NOTICE.min(limit) };
            let next = next.saturating_sub(waited);
            Ok(next.clamp(Duration::from_millis(1), Duration::from_millis(100)))
        };
        {
            let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
            while held.as_ref().is_some_and(|h| h.contains(&root)) {
                let pause = still()?;
                held = FREED
                    .wait_timeout(held, pause)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
            held.get_or_insert_with(HashSet::new).insert(root.clone());
        }
        // From here the lock in this process is ours; dropping `lock` releases it.
        let mut lock = WriteLock {
            root,
            holder: None,
            _file: None,
        };
        if let Some((path, holder)) = &files {
            let file = open_lock_file(path)?;
            let mut pause = Duration::from_millis(5);
            loop {
                match file.try_lock() {
                    Ok(()) => break,
                    Err(std::fs::TryLockError::WouldBlock) => {}
                    Err(std::fs::TryLockError::Error(e)) => {
                        return Err(err!(Io, "cannot lock {}: {e}", path.display()));
                    }
                }
                std::thread::sleep(pause.min(still()?));
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            lock._file = Some(file);
            // A file of its own: on Windows the locked file cannot be read by others.
            let this = Holder::this();
            let text = format!("{}\n{}\n", this.pid.unwrap_or_default(), this.command);
            if write_private(holder, &text).is_ok() {
                lock.holder = Some(holder.clone());
            }
        }
        Ok(lock)
    }
}

fn open_lock_file(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // The directory is private (`private_dir`), so no one else can put a link here; still,
    // never follow one.
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(err!(Io, "{} is a link; remove it", path.display()));
    }
    options
        .open(path)
        .with_context(|| format!("cannot open {}", path.display()))
}

/// Write `text` into the file at `path`, for its owner only.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other("a link"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        // Removed while the lock is held: the next holder writes its own.
        if let Some(h) = &self.holder {
            let _ = std::fs::remove_file(h);
        }
        // The file lock is released when the file closes, after this.
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = held.as_mut() {
            h.remove(&self.root);
        }
        FREED.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// <tyr-item id="ef0976c8-8d0e-4cc3-b24f-8e8fcf149acc" type="unittest">
    /// A runtime directory others can write is refused with the `chmod 700` command that
    /// makes it private; a private one is taken.
    /// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn open_runtime_directory_refused_with_the_fix() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("rt");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let e = private_dir(&dir).unwrap_err().to_string();
        assert!(e.contains(&format!("`chmod 700 {}`", dir.display())), "{e}");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        private_dir(&dir).unwrap();
    }

    /// <tyr-item id="7f0b4f1e-3c55-4d43-9a3b-2d4b8f6c1e01" type="unittest">
    /// Two threads that take the write lock of the same project never hold it at once.
    /// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_writer_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let inside = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (root, inside, most) = (dir.path().to_path_buf(), inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..5 {
                        let _l = WriteLock::acquire(&root).unwrap();
                        let n = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(n, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }

    /// <tyr-item id="6072aa1d-0765-4000-a390-2c026850f82b" type="unittest">
    /// The holder of the write lock writes down its pid and command line, and removes them
    /// when it releases the lock; a writer still waiting at its limit fails with the error
    /// kind `busy`, naming the holder, and one waiting past 1.5 s is told whom it waits
    /// for: another write of this tyr, as here. `TYR_LOCK_WAIT` sets the limit only to a
    /// usable number of seconds.
    /// <tyr-link type="verifies" target="feed83e4-197d-4f1a-affc-ab110a483501"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_writer_waits_with_a_limit_and_names_the_holder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let held = WriteLock::acquire(&root).unwrap();
        let file = held.holder.clone().unwrap();
        let pid = std::process::id();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(&format!("{pid}\n")), "{text}");
        let told = std::sync::Mutex::new(Vec::new());
        let tell = |h: &Holder| told.lock().unwrap().push(h.waiting());
        let e = WriteLock::wait(&root, Duration::from_millis(200), &tell)
            .err()
            .unwrap();
        assert_eq!(e.kind, crate::ErrorKind::Busy);
        assert!(
            e.message.starts_with(&format!(
                "another write of this tyr held this project's write lock for the 0 s this \
                 write waited (pid {pid}: "
            )),
            "{}",
            e.message
        );
        assert!(told.lock().unwrap().is_empty());
        // Released after 1.6 s: the writer is told once, then takes it.
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1600));
            drop(held);
        });
        let lock = WriteLock::wait(&root, Duration::from_secs(10), &tell).unwrap();
        release.join().unwrap();
        let told = told.into_inner().unwrap();
        assert_eq!(told.len(), 1, "{told:?}");
        let named = format!("waiting for another write of this tyr to this project (pid {pid}: ");
        assert!(told[0].starts_with(&named), "{told:?}");
        drop(lock);
        assert!(!file.exists());
        // `TYR_LOCK_WAIT`: seconds, a number a duration can hold, else the default.
        let s = Duration::from_secs;
        assert_eq!(limit_of(Some(" 2.5 ")), Some(Duration::from_millis(2500)));
        assert_eq!(limit_of(Some("0")), Some(s(0)));
        for no in [
            None,
            Some("x"),
            Some("-1"),
            Some("inf"),
            Some("1e400"),
            Some("NaN"),
        ] {
            assert_eq!(limit_of(no), None, "{no:?}");
        }
    }
}
