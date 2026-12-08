//! The write lock (ADR 0022): one writer at a time per project, in this process and
//! across processes, and the user's runtime directory where the lock files live.
//!
//! The lock is held for a whole write operation, from the refresh it starts with to the
//! last file it writes, so that key allocation, duplicate checks and multi-file rollbacks
//! see no other writer. It is advisory across processes: editors ignore it, so the
//! `expected` hashes and the atomic rename are what protect against them.

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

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

/// The write lock of one project, released when dropped.
pub struct WriteLock {
    root: PathBuf,
    _file: Option<File>,
}

impl WriteLock {
    /// Wait for the project's write lock: first in this process, then across processes.
    /// Without a usable runtime directory only the lock in this process is taken.
    pub fn acquire(root: &Path) -> Result<WriteLock> {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        {
            let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
            while held.as_ref().is_some_and(|h| h.contains(&root)) {
                held = FREED.wait(held).unwrap_or_else(|e| e.into_inner());
            }
            held.get_or_insert_with(HashSet::new).insert(root.clone());
        }
        // From here the lock in this process is ours; dropping `lock` releases it.
        let mut lock = WriteLock { root, _file: None };
        if let Ok(dir) = runtime_dir() {
            let path = dir.join(format!("{}.lock", root_key(&lock.root)));
            let file = open_lock_file(&path)?;
            file.lock()
                .map_err(|e| err!(Io, "cannot lock {}: {e}", path.display()))?;
            lock._file = Some(file);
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

impl Drop for WriteLock {
    fn drop(&mut self) {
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
}
