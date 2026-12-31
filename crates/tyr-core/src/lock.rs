//! The write lock (ADR 0022): one writer at a time per project, in this process and
//! across processes, and the user's runtime directory where the lock files live.
//!
//! The lock is held for a whole write operation, from the refresh it starts with to the
//! last file it writes, so that key allocation, duplicate checks and multi-file rollbacks
//! see no other writer. It is advisory across processes: editors ignore it, so the
//! `expected` hashes and the atomic rename are what protect against them.
//!
//! Writers get the lock in the order they came: a queue in the process, the system's
//! queue of a blocking file lock across processes ([`WriteLock::wait`]).
//!
//! A writer waits for the lock with a time limit ([`WriteLock::wait`]): the holder writes
//! down who it is (its pid and command line, [`Holder`]), a writer still waiting after
//! [`NOTICE`] is told who it waits for, and one past its limit fails with
//! [`ErrorKind::Busy`](crate::ErrorKind::Busy), naming the holder.
//!
//! `TYR_LOCK_TRACE=FILE` makes every process append to `FILE` a line per lock requested,
//! acquired and released, and per phase of a write ([`span`]): where writers wait and
//! what they hold the lock for ([`trace`]).

pub mod cut_off;

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::{Context, Result, err};

/// The directory for tyr's per-user runtime files (locks, the registrations of serving
/// UIs, tokens): `$XDG_RUNTIME_DIR/tyr` on Linux, `~/Library/Caches/tyr` on macOS,
/// `%LOCALAPPDATA%\tyr` on Windows, else one of the account in the temporary directory
/// ([`shared_name`]); `$TYR_RUNTIME_DIR` overrides them. Created when missing, readable by
/// its owner only (on Unix).
///
/// A relative path is refused: it would name another directory, and so another lock, in
/// each directory tyr starts in.
pub fn runtime_dir() -> Result<PathBuf> {
    let dir = runtime_place()?;
    private_dir(&dir)?;
    Ok(dir)
}

/// Where [`runtime_dir`] is, whether or not it is there.
fn runtime_place() -> Result<PathBuf> {
    let env = |k: &str| std::env::var_os(k);
    let dir = runtime_dir_of(Platform::this(), &env)?
        .unwrap_or_else(|| std::env::temp_dir().join(shared_name(&env, account())));
    // The temporary directory's own variable may name a relative one too.
    absolute_runtime(Platform::this(), &dir)?;
    Ok(dir)
}

/// The lock file of the project at `root` (its real path) in the runtime directory `dir`.
fn lock_file(dir: &Path, root: &Path) -> PathBuf {
    dir.join(format!("{}.lock", root_key(root)))
}

/// [`runtime_dir`] for the platform `os`, with the environment variables `env` gives;
/// `None` for the one in the temporary directory. A relative `TYR_RUNTIME_DIR` is an
/// error; a relative path in a variable of the platform is ignored, as the XDG base
/// directory specification says.
pub(crate) fn runtime_dir_of(
    os: Platform,
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<Option<PathBuf>> {
    let get = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = get("TYR_RUNTIME_DIR") {
        absolute_runtime(os, &d)?;
        return Ok(Some(d));
    }
    let abs = |k: &str| get(k).filter(|p| os.absolute(p));
    Ok(match os {
        Platform::Windows => abs("LOCALAPPDATA").map(|d| d.join("tyr")),
        Platform::Mac => abs("HOME").map(|d| d.join("Library").join("Caches").join("tyr")),
        Platform::Unix => abs("XDG_RUNTIME_DIR").map(|d| d.join("tyr")),
    })
}

/// Refuse the runtime directory `dir` when it is a relative path.
fn absolute_runtime(os: Platform, dir: &Path) -> Result<()> {
    if os.absolute(dir) {
        return Ok(());
    }
    Err(err!(
        Io,
        "the runtime directory '{}' is a relative path, another directory wherever tyr starts; \
         set `TYR_RUNTIME_DIR` to the absolute path of a private directory, the same for every tyr",
        dir.display()
    ))
}

/// The name of the runtime directory in the temporary one, which every account of the
/// computer may share: `tyr-USER`; without `USER` and `USERNAME`, `tyr-uid-N` with the
/// account's number `uid`, or `tyr-user` on a system without one.
fn shared_name(env: &dyn Fn(&str) -> Option<std::ffi::OsString>, uid: Option<u32>) -> String {
    let named = |k: &str| {
        env(k)
            .and_then(|v| v.into_string().ok())
            .filter(|v| !v.is_empty())
    };
    match (named("USER").or_else(|| named("USERNAME")), uid) {
        (Some(user), _) => format!("tyr-{user}"),
        (None, Some(uid)) => format!("tyr-uid-{uid}"),
        (None, None) => "tyr-user".into(),
    }
}

/// The number of the account this process runs as; `None` on Windows, which has none.
fn account() -> Option<u32> {
    #[cfg(unix)]
    {
        // Of the C library the standard library links already; it cannot fail.
        unsafe extern "C" {
            safe fn geteuid() -> u32;
        }
        Some(geteuid())
    }
    #[cfg(not(unix))]
    None
}

/// The operating systems whose conventions place tyr's directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Linux and the other Unix systems: the XDG base directories.
    Unix,
    Mac,
    Windows,
}

impl Platform {
    /// The platform tyr was built for.
    pub fn this() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Unix
        }
    }

    /// Whether `path` is absolute on this platform (`/…`; on Windows `C:\…`, `C:/…` or
    /// `\\server\…`, also with `/`), judged by its text so that a test can ask about
    /// another platform.
    fn absolute(self, path: &Path) -> bool {
        let s = path.to_string_lossy();
        match self {
            Platform::Windows => {
                let b = s.as_bytes();
                (b.len() >= 2 && b[..2].iter().all(|c| matches!(c, b'\\' | b'/')))
                    || (b.len() >= 3
                        && b[0].is_ascii_alphabetic()
                        && b[1] == b':'
                        && matches!(b[2], b'\\' | b'/'))
            }
            _ => s.starts_with('/'),
        }
    }
}

/// The directory for tyr's per-user state, kept across logins and restarts: the pinned
/// items (ADR 0032). `$TYR_STATE_DIR` when set; else on Linux and other Unix systems
/// `$XDG_STATE_HOME/tyr`, or `~/.local/state/tyr`; on macOS `~/Library/Application
/// Support/tyr`; on Windows `%LOCALAPPDATA%\tyr-state` (beside the runtime directory
/// `%LOCALAPPDATA%\tyr`, not in it), or the same under `%USERPROFILE%\AppData\Local`.
/// A variable that is empty or names a relative path is ignored, as the XDG base
/// directory specification says. Not created here ([`state_dir_created`]): a read of a
/// state file that is not there finds nothing.
pub fn state_dir() -> Result<PathBuf> {
    let dir = state_dir_of(Platform::this(), &|k| std::env::var_os(k))?;
    // A relative `TYR_STATE_DIR` is taken from the directory tyr started in.
    Ok(std::path::absolute(&dir).unwrap_or(dir))
}

/// [`state_dir`] for the platform `os`, with the environment variables `env` gives.
pub(crate) fn state_dir_of(
    os: Platform,
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<PathBuf> {
    let get = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = get("TYR_STATE_DIR") {
        return Ok(d);
    }
    let abs = |k: &str| get(k).filter(|p| os.absolute(p));
    let (dir, vars) = match os {
        Platform::Unix => (
            abs("XDG_STATE_HOME")
                .map(|d| d.join("tyr"))
                .or_else(|| abs("HOME").map(|h| h.join(".local").join("state").join("tyr"))),
            "`XDG_STATE_HOME` nor `HOME`",
        ),
        Platform::Mac => (
            abs("HOME").map(|h| h.join("Library").join("Application Support").join("tyr")),
            "`HOME`",
        ),
        Platform::Windows => (
            abs("LOCALAPPDATA")
                .map(|d| d.join("tyr-state"))
                .or_else(|| {
                    abs("USERPROFILE").map(|h| h.join("AppData").join("Local").join("tyr-state"))
                }),
            "`LOCALAPPDATA` nor `USERPROFILE`",
        ),
    };
    dir.ok_or_else(|| {
        err!(
            Io,
            "no directory for tyr's state (your pinned items): neither {vars} names an absolute directory; set `TYR_STATE_DIR` to one"
        )
    })
}

/// [`state_dir`], created when missing and readable by its owner only (on Unix), for a
/// write. A directory that cannot be created (a read-only home) is an error that says to
/// set `TYR_STATE_DIR`.
pub fn state_dir_created() -> Result<PathBuf> {
    let dir = state_dir()?;
    // Kept in the user's home, never in a directory others share: a link there is the
    // user's own choice, and so is a directory their group may write (umask 002).
    private_dir_for(&dir, "TYR_STATE_DIR", true)?;
    Ok(dir)
}

/// Create `dir` for its owner only, and refuse one that is a link or open to others.
fn private_dir(dir: &Path) -> Result<()> {
    private_dir_for(dir, "TYR_RUNTIME_DIR", false)
}

/// What to do about a runtime directory that cannot be used, where nothing better helps:
/// one that only some of the tyrs use would give them a lock of their own.
const OTHER_DIR: &str = "set `TYR_RUNTIME_DIR` to a private directory, the same for every tyr";

/// `path` as one word for a shell: as it is, or in single quotes.
#[cfg(unix)]
fn shell_word(path: &Path) -> String {
    let p = path.display().to_string();
    let plain = |c: char| c.is_alphanumeric() || "/._-+:@%,".contains(c);
    match p.chars().all(plain) {
        true => p,
        false => format!("'{}'", p.replace('\'', "'\\''")),
    }
}

/// [`private_dir`], whose errors name `var` as the setting that chooses another one.
/// Directories above it are created as usual; only `dir` is made private. With
/// `home` (the state directory), `dir` may be a link, and only a directory everyone may
/// write is refused.
fn private_dir_for(dir: &Path, var: &str, home: bool) -> Result<()> {
    let other = match home {
        true => format!("set `{var}` to a directory you can write"),
        false => OTHER_DIR.to_string(),
    };
    let cannot = |e: std::io::Error| err!(Io, "cannot create {}: {e}; {other}", dir.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if !dir.exists() {
            if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
                // Private too, as the XDG base directory specification asks.
                (std::fs::DirBuilder::new().recursive(true).mode(0o700))
                    .create(parent)
                    .map_err(cannot)?;
            }
            match std::fs::DirBuilder::new().mode(0o700).create(dir) {
                Ok(()) => {}
                // Made meanwhile by another tyr.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(cannot(e)),
            }
        }
        let meta = match home {
            true => std::fs::metadata(dir),
            false => std::fs::symlink_metadata(dir),
        }
        .map_err(|e| err!(Io, "cannot read {}: {e}; {other}", dir.display()))?;
        if !meta.is_dir() {
            return Err(err!(
                Io,
                "{} is not a private directory (a link, or not a directory); {other}",
                dir.display()
            ));
        }
        let others = if home { 0o002 } else { 0o022 };
        if meta.permissions().mode() & others != 0 {
            // Never for a directory meant for everyone (the sticky bit, as on `/tmp`): made
            // private, it would lock the others out.
            let chmod = match meta.permissions().mode() & 0o1000 != 0 {
                true => String::new(),
                false => format!("`chmod 700 {}` makes it one, or ", shell_word(dir)),
            };
            return Err(err!(
                Io,
                "{} is not a private directory (writable by others): {chmod}{other}",
                dir.display()
            ));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = home;
        std::fs::create_dir_all(dir).map_err(cannot)?;
    }
    Ok(())
}

/// A short hash naming a project root in the runtime directory and the state directory:
/// the first 8 bytes of the SHA-256 of its canonical path (`canonicalize`: `realpath` on
/// Unix, the final path of an open handle on Windows, in `\\?\` form). So every way of
/// writing the same directory names it the same: `..`, a link to it or above it, a
/// relative path; on Windows another case, a `\\?\` prefix, a short (8.3) name, a
/// `subst` drive and a mapped network drive (which become `\\?\UNC\server\share`); on
/// macOS another case and Unicode form, as `realpath` gives the names the file system
/// keeps. Not folded: case on Linux's case-insensitive directories (ext4 `casefold`), and
/// one share reached under two server names. Spaces and non-ASCII names are hashed as
/// they are. A root that cannot be made canonical (it is gone) is hashed as written.
pub fn root_key(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The real path of a project root that a write may be about to make (`tyr init` in a
/// directory that is not there yet): that of the nearest directory that is, with the rest
/// as written, so that its lock is the one a writer finds once the directory is made.
fn real_root(root: &Path) -> PathBuf {
    let path = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    (path.ancestors())
        .find_map(|there| {
            let rest = path.strip_prefix(there).ok()?;
            let real = there.canonicalize().ok()?;
            // Joined with nothing, a path would get a separator at its end.
            Some(match rest.as_os_str().is_empty() {
                true => real,
                false => crate::edit::normalize(&real.join(rest)),
            })
        })
        .unwrap_or(path)
}

/// The writes of this process waiting for each project's lock or holding it, by ticket in
/// the order they came: the first holds the lock, or takes it across processes.
static QUEUES: Mutex<Option<HashMap<PathBuf, VecDeque<u64>>>> = Mutex::new(None);
/// Signalled when a write leaves a queue: the next one may be first now.
static TURN: Condvar = Condvar::new();
/// The next ticket.
static TICKETS: AtomicU64 = AtomicU64::new(1);

/// A write's place in the queue of its process until it holds the lock: left when dropped.
struct Place<'a> {
    root: &'a Path,
    ticket: u64,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
        leave(&mut queues, self.root, self.ticket);
    }
}

/// Take `ticket` out of the queue of `root` (holding it or waiting), and wake the others.
fn leave(queues: &mut Option<HashMap<PathBuf, VecDeque<u64>>>, root: &Path, ticket: u64) {
    if let Some(map) = queues.as_mut()
        && let Some(q) = map.get_mut(root)
    {
        q.retain(|t| *t != ticket);
        if q.is_empty() {
            map.remove(root);
        }
    }
    TURN.notify_all();
}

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

/// The trace file `TYR_LOCK_TRACE` names, opened once to append; `None` when unset or
/// when it cannot be opened.
static TRACE: OnceLock<Option<Arc<Mutex<File>>>> = OnceLock::new();

/// The front end a process's writes come from unless a thread says otherwise ([`trace_as`]).
static FRONT_END: OnceLock<&'static str> = OnceLock::new();

thread_local! {
    /// The front end whose work this thread runs now ([`trace_as`]).
    static TAG: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// A small number for this thread, so that a trace tells apart the writes a server
    /// runs at once.
    static THREAD: u64 = {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    };
}

fn trace_file() -> Option<Arc<Mutex<File>>> {
    #[cfg(test)]
    if let Some(f) = tests::SINK.with(|s| s.borrow().clone()) {
        return Some(f);
    }
    TRACE
        .get_or_init(|| {
            let path = std::env::var_os("TYR_LOCK_TRACE").filter(|p| !p.is_empty())?;
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()?;
            Some(Arc::new(Mutex::new(file)))
        })
        .clone()
}

/// Whether `TYR_LOCK_TRACE` is on in this process.
pub fn tracing() -> bool {
    trace_file().is_some()
}

/// Name the front end of this process in the trace (`cli`, `stdio`, `tui`, `server`);
/// the first call wins.
pub fn front_end(tag: &'static str) {
    let _ = FRONT_END.set(tag);
}

/// Name the front end whose work this thread runs (`web`, `http`) until the guard is
/// dropped; the trace's lines name it instead of the process's ([`front_end`]).
pub fn trace_as(tag: &'static str) -> TraceAs {
    TraceAs(TAG.with(|t| t.replace(Some(tag))))
}

/// Gives the thread its former front end back when dropped ([`trace_as`]).
pub struct TraceAs(Option<&'static str>);

impl Drop for TraceAs {
    fn drop(&mut self) {
        TAG.with(|t| t.set(self.0));
    }
}

/// Append a line to the trace when `TYR_LOCK_TRACE` is on: `TIME PID THREAD FRONT-END
/// EVENT VALUE…`, the time in microseconds since the Unix epoch. A lock's events are
/// `requested KEY`, `acquired MS KEY` (the wait), `released MS KEY` (the hold) and
/// `busy MS KEY` (gave up), KEY naming the project as the lock file does ([`root_key`]);
/// a phase's is its name and milliseconds ([`span`]); `queue N` counts the writes a
/// server has waiting for its gate. One write call per line, appended, so that the
/// processes writing one file do not mix their lines.
pub fn trace(event: &str, value: &str) {
    use std::io::Write;
    let Some(file) = trace_file() else { return };
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros());
    let tag = TAG
        .with(Cell::get)
        .or_else(|| FRONT_END.get().copied())
        .unwrap_or("tyr");
    let line = format!(
        "{time} {} {} {tag} {event} {value}\n",
        std::process::id(),
        THREAD.with(|t| *t)
    );
    let mut f = file.lock().unwrap_or_else(|e| e.into_inner());
    let _ = f.write_all(line.as_bytes());
}

/// Milliseconds, as the trace writes them.
fn ms(d: Duration) -> String {
    format!("{:.3}", d.as_secs_f64() * 1000.0)
}

/// A phase of a write, traced with its duration when dropped (`walk`, `open`, `op`,
/// `refresh_written`, `findings`, `publish`; `look`, a server's read waiting for its gate
/// to read a change first); costs nothing when the trace is off.
pub fn span(name: &'static str) -> Span {
    Span {
        name,
        start: tracing().then(Instant::now),
    }
}

/// See [`span`].
pub struct Span {
    name: &'static str,
    start: Option<Instant>,
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            trace(self.name, &ms(start.elapsed()));
        }
    }
}

/// The write lock of one project, released when dropped.
pub struct WriteLock {
    root: PathBuf,
    /// Its place in the queue of this process ([`QUEUES`]).
    ticket: u64,
    /// The file where this holder wrote itself down, removed before the lock is released.
    holder: Option<PathBuf>,
    file: Option<File>,
    /// When it was acquired, and the project's key, while the trace is on.
    traced: Option<(Instant, String)>,
    /// What the write before this one left, when it was cut off ([`cut_off`]).
    left: Option<String>,
}

impl WriteLock {
    /// [`WriteLock::wait`] for at most [`WAIT`] (or `TYR_LOCK_WAIT`, [`limit`]), telling
    /// no one.
    pub fn acquire(root: &Path) -> Result<WriteLock> {
        WriteLock::wait(root, limit(WAIT), &|_| {})
    }

    /// Wait for the project's write lock: first in this process, then across processes.
    /// Where the lock file cannot be used (no usable runtime directory, a file system
    /// without locks) it fails with [`ErrorKind::Io`](crate::ErrorKind::Io), saying what is
    /// wrong and what to do: a write never goes on without the lock (ADR 0022).
    ///
    /// Writers get it in the order they came (ADR 0022): in this process each waits for
    /// its turn in a queue; across processes it waits in the system's queue of the lock
    /// file (`flock`, `LockFileEx`), on a thread of its own so that it can give up,
    /// never trying again and again, which would let a newcomer in first.
    ///
    /// A writer still waiting after [`NOTICE`] calls `waiting` once with the holder, and
    /// one still waiting after `limit` (the caller applies `TYR_LOCK_WAIT`, [`limit`]) fails with
    /// [`ErrorKind::Busy`](crate::ErrorKind::Busy). Once it holds the lock it writes
    /// itself down, so that the next writer can say whom it waits for.
    pub fn wait(root: &Path, limit: Duration, waiting: &dyn Fn(&Holder)) -> Result<WriteLock> {
        debug_assert!(!crate::stop::may_stop(), "a write in a read that may stop");
        let root = real_root(root);
        let key = tracing().then(|| root_key(&root));
        if let Some(k) = &key {
            trace("requested", k);
        }
        let (path, holder_file) = {
            let lock = lock_file(&runtime_dir().map_err(no_lock)?, &root);
            let holder = lock.with_extension("holder");
            (lock, holder)
        };
        let start = Instant::now();
        let told = std::cell::Cell::new(false);
        // Called while the lock is not free: says whom it waits for once, gives up at the
        // limit. Returns how long to wait before calling it again.
        let still = || -> Result<Duration> {
            let waited = start.elapsed();
            let holder = || Holder::read(&holder_file);
            if waited >= limit {
                if let Some(k) = &key {
                    trace("busy", &format!("{} {k}", ms(waited)));
                }
                return Err(holder().busy(waited));
            }
            if waited >= NOTICE && !told.replace(true) {
                waiting(&holder());
            }
            let next = if told.get() { limit } else { NOTICE.min(limit) };
            Ok(next.saturating_sub(waited).max(Duration::from_millis(1)))
        };
        let ticket = TICKETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let first = |q: &Option<HashMap<PathBuf, VecDeque<u64>>>| {
            q.as_ref().and_then(|m| m.get(&root)?.front().copied()) == Some(ticket)
        };
        // Leaves the queue however this returns before the lock is built, a panic of
        // `waiting` too.
        let place = Place {
            root: &root,
            ticket,
        };
        {
            let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
            (queues.get_or_insert_with(HashMap::new))
                .entry(root.clone())
                .or_default()
                .push_back(ticket);
        }
        loop {
            // Not under the queues' lock: `still` reads the holder's file and calls
            // `waiting`.
            if first(&QUEUES.lock().unwrap_or_else(|e| e.into_inner())) {
                break;
            }
            let pause = still()?;
            let queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
            if !first(&queues) {
                drop(TURN.wait_timeout(queues, pause));
            }
        }
        std::mem::forget(place);
        // From here the lock in this process is ours; dropping `lock` releases it.
        let mut lock = WriteLock {
            root,
            ticket,
            holder: None,
            file: None,
            traced: None,
            left: None,
        };
        let file = open_lock_file(&path).map_err(no_lock)?;
        let file = match file.try_lock() {
            Ok(()) => file,
            Err(std::fs::TryLockError::WouldBlock) => {
                wait_for_file(file, &path, &still).map_err(no_lock)?
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(no_lock(cannot_lock(&path, &e))),
        };
        lock.file = Some(file);
        // A file of its own: on Windows the locked file cannot be read by others. Only
        // information for those who wait: the lock is held without it too.
        let this = Holder::this();
        let text = format!("{}\n{}\n", this.pid.unwrap_or_default(), this.command);
        if write_private(&holder_file, &text).is_ok() {
            lock.holder = Some(holder_file);
        }
        if let Some(k) = key {
            trace("acquired", &format!("{} {k}", ms(start.elapsed())));
            lock.traced = Some((Instant::now(), k));
        }
        lock.left = cut_off::held(&lock.root, &path, lock.ticket);
        // What git said before is of before another writer let the lock go.
        crate::vcs::forget();
        Ok(lock)
    }

    /// What the write before this one left when it was cut off, in words: every front end that
    /// writes says it ([`cut_off`]).
    pub fn left(&self) -> Option<&str> {
        self.left.as_deref()
    }
}

/// The error of a write that `e` keeps from taking the lock; a writer that gave up
/// waiting (`busy`) says so itself.
fn no_lock(e: crate::Error) -> crate::Error {
    match e.kind {
        crate::ErrorKind::Busy => e,
        _ => e.context("nothing written, no write lock"),
    }
}

/// The lock file at `path` cannot be locked: a file system without locks, mostly.
fn cannot_lock(path: &Path, e: &std::io::Error) -> crate::Error {
    err!(
        Io,
        "cannot lock {}: {e}; {OTHER_DIR}, on a disk of this computer",
        path.display()
    )
}

/// Wait for the lock of `file` (at `path`), held by another process, in the system's
/// queue: a blocking lock on a thread of its own, while this one asks `still` whether to
/// go on waiting. A writer that gives up leaves the thread behind; when it gets the lock
/// it finds no one to hand it to, and lets it go at once.
fn wait_for_file(file: File, path: &Path, still: &dyn Fn() -> Result<Duration>) -> Result<File> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    // Left behind with its request pending: on NFS see ADR 0022, "Known limitation".
    std::thread::Builder::new()
        .name("tyr-lock".into())
        .spawn(move || {
            let got = loop {
                match file.lock() {
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    got => break got,
                }
            };
            // Dropped, and so unlocked, when the writer gave up meanwhile.
            let _ = tx.send(got.map(|()| file));
        })
        .with_context(|| format!("cannot wait for {}", path.display()))?;
    loop {
        match rx.recv_timeout(still()?) {
            Ok(Ok(file)) => return Ok(file),
            Ok(Err(e)) => return Err(cannot_lock(path, &e)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(err!(
                    Io,
                    "cannot lock {}: its waiting thread ended",
                    path.display()
                ));
            }
        }
    }
}

pub(crate) fn open_lock_file(path: &Path) -> Result<File> {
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
    options.open(path).map_err(|e| {
        let (open, own) = match path.exists() {
            true => ("open", "make it writable for you, or "),
            false => ("create", ""),
        };
        err!(
            Io,
            "cannot {open} {}: {e}; {own}{OTHER_DIR}",
            path.display()
        )
    })
}

/// Write `text` into the file at `path`, for its owner only.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    std::io::Write::write_all(&mut create_private(path)?, text.as_bytes())
}

/// The file at `path`, new or emptied, for its owner only.
fn create_private(path: &Path) -> std::io::Result<File> {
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
    options.open(path)
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        if let Some((since, k)) = &self.traced {
            trace("released", &format!("{} {k}", ms(since.elapsed())));
        }
        cut_off::released(self.ticket);
        // Removed while the lock is held: the next holder writes its own.
        if let Some(h) = &self.holder {
            let _ = std::fs::remove_file(h);
        }
        // Released across processes first (the file closes), then in this one: a writer of
        // another process already waiting for the file gets it before the next one here.
        drop(self.file.take());
        let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
        leave(&mut queues, &self.root, self.ticket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// The trace file of a test, on its thread only.
        pub(super) static SINK: std::cell::RefCell<Option<Arc<Mutex<File>>>> =
            const { std::cell::RefCell::new(None) };
    }

    /// <tyr-item id="31a03cb4-3ade-4b22-b777-6259d794fd20" type="unittest">
    /// With a trace file, a write lock is traced as requested, acquired (the wait) and
    /// released (the hold), a writer that gives up as busy, and a phase with its
    /// milliseconds, each line with the time, pid, thread, front end and the project's key;
    /// without one, nothing is traced.
    /// <tyr-link type="verifies" target="8c8ae6c4-58e9-4fa5-b3af-eda3d4fb0d9e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn locks_and_phases_are_traced_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        if std::env::var_os("TYR_LOCK_TRACE").is_none() {
            assert!(span("op").start.is_none(), "traced without a file");
        }
        let path = dir.path().join("trace");
        let file = File::create(&path).unwrap();
        SINK.with(|s| *s.borrow_mut() = Some(Arc::new(Mutex::new(file))));
        front_end("cli");
        let web = trace_as("web");
        let lock = WriteLock::acquire(&root).unwrap();
        drop(span("walk"));
        let busy = WriteLock::wait(&root, Duration::from_millis(20), &|_| {});
        assert!(busy.is_err());
        drop(lock);
        drop(web);
        SINK.with(|s| *s.borrow_mut() = None);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(' ').collect()).collect();
        let events: Vec<&str> = lines.iter().map(|l| l[4]).collect();
        assert_eq!(
            events,
            [
                "requested",
                "acquired",
                "walk",
                "requested",
                "busy",
                "released"
            ],
            "{text}"
        );
        let (pid, key) = (std::process::id().to_string(), root_key(&root));
        for l in &lines {
            assert!(l[0].parse::<u128>().is_ok(), "{text}");
            assert_eq!((l[1], l[3]), (pid.as_str(), "web"), "{text}");
            assert_eq!(l[2], lines[0][2], "one thread: {text}");
        }
        assert_eq!(lines[0][5], key, "{text}");
        for at in [1, 4, 5] {
            assert!(l_ms(lines[at][5]) >= 0.0, "{text}");
            assert_eq!(lines[at][6], key, "{text}");
        }
        assert!(l_ms(lines[4][5]) >= 20.0, "{text}");
        assert!(l_ms(lines[2][5]) >= 0.0 && lines[2].len() == 6, "{text}");
        // The guard gave the thread its front end back: the process's.
        assert_eq!(TAG.with(Cell::get), None);
    }

    fn l_ms(v: &str) -> f64 {
        v.parse().unwrap()
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// <tyr-item id="ef0976c8-8d0e-4cc3-b24f-8e8fcf149acc" type="unittest" runs_on="linux, macos">
    /// A runtime directory others can write is refused with the `chmod 700` command that
    /// makes it private, its path quoted for a shell where it needs it; one meant for
    /// everyone (with the sticky bit, as `/tmp`) without that command. A private one is
    /// taken.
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
        let word = shell_word(&dir);
        assert!(e.contains(&format!("`chmod 700 {word}`")), "{e}");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o1777)).unwrap();
        let e = private_dir(&dir).unwrap_err().to_string();
        assert!(!e.contains("chmod") && e.contains(OTHER_DIR), "{e}");
        assert_eq!(shell_word(Path::new("/a b/it's")), "'/a b/it'\\''s'");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        private_dir(&dir).unwrap();
    }

    /// <tyr-item id="92f53d5a-ec89-40e1-8185-009615df4d53" type="unittest" runs_on="linux, macos">
    /// The state directory may be a link and writable by the user's group (umask 002),
    /// which the runtime directory may not; one everyone may write is refused for both.
    /// <tyr-link type="verifies" target="dd32091d-e870-4753-9c53-bc6d466b5eaa"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_state_directory_may_be_a_link_or_shared_with_the_group() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("state");
        std::fs::create_dir(&dir).unwrap();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o775);
        private_dir_for(&dir, "TYR_STATE_DIR", true).unwrap();
        assert!(private_dir(&dir).is_err());
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        private_dir_for(&link, "TYR_STATE_DIR", true).unwrap();
        assert!(private_dir(&link).is_err());
        mode(0o777);
        let e = private_dir_for(&dir, "TYR_STATE_DIR", true).unwrap_err();
        assert!(e.message.contains("chmod 700"), "{}", e.message);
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

    /// How many writes of this process wait for the lock of `root` or hold it.
    fn queued(root: &Path) -> usize {
        let root = root.canonicalize().unwrap();
        let q = QUEUES.lock().unwrap();
        q.as_ref()
            .and_then(|m| m.get(&root))
            .map_or(0, VecDeque::len)
    }

    /// Wait until `n` writes of this process wait for the lock of `root` or hold it.
    fn until_queued(root: &Path, n: usize) {
        let start = Instant::now();
        while queued(root) != n {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{} queued",
                queued(root)
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// <tyr-item id="110d0947-4eb6-4c8d-8971-0a1696fed8f5" type="unittest">
    /// Writers of one process waiting for the write lock get it in the order they came,
    /// and one that gives up at its limit leaves its place to the next.
    /// <tyr-link type="verifies" target="32b94227-8b94-41a6-8f5a-dc5e9229ee51"></tyr-link>
    /// </tyr-item>
    #[test]
    fn writers_get_the_lock_in_the_order_they_came() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let held = WriteLock::acquire(&root).unwrap();
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut waiters = Vec::new();
        for n in 0..6 {
            let (r, order) = (root.clone(), order.clone());
            // The fourth gives up while the first still holds it.
            let limit = match n {
                3 => Duration::from_secs(1),
                _ => Duration::from_secs(30),
            };
            waiters.push(std::thread::spawn(move || {
                match WriteLock::wait(&r, limit, &|_| {}) {
                    Ok(_lock) => {
                        order.lock().unwrap().push(n);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => {
                        assert_eq!(e.kind, crate::ErrorKind::Busy);
                        order.lock().unwrap().push(100 + n);
                    }
                }
            }));
            until_queued(&root, n + 2);
        }
        // The fourth gave up while the lock was held.
        let start = Instant::now();
        while !order.lock().unwrap().contains(&103) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "it did not give up"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(held);
        for w in waiters {
            w.join().unwrap();
        }
        assert_eq!(*order.lock().unwrap(), [103, 0, 1, 2, 4, 5]);
        assert_eq!(queued(&root), 0);
    }

    /// <tyr-item id="dde0ffd6-5ffe-4dc7-8d8c-e4e41ed4ddc2" type="unittest">
    /// A writer waiting for a write lock held by another process gets it as soon as the
    /// other lets it go, before a writer that comes after: it waits in the system's queue
    /// of the lock file, not looking again now and then.
    /// <tyr-link type="verifies" target="32b94227-8b94-41a6-8f5a-dc5e9229ee51"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_waiting_writer_is_not_overtaken_by_a_later_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        // Another process's hold: the lock file locked through a handle of its own.
        let path = runtime_dir()
            .unwrap()
            .join(format!("{}.lock", root_key(&root)));
        let other = || {
            let f = open_lock_file(&path).unwrap();
            f.lock().unwrap();
            f
        };
        let held = other();
        let order = Arc::new(Mutex::new(Vec::new()));
        let waiter = {
            let (root, order) = (root.clone(), order.clone());
            std::thread::spawn(move || {
                let _lock = WriteLock::wait(&root, Duration::from_secs(30), &|_| {}).unwrap();
                order.lock().unwrap().push("first");
                std::thread::sleep(Duration::from_millis(50));
            })
        };
        // Long enough for a writer looking again and again to look only every 100 ms.
        until_queued(&root, 1);
        std::thread::sleep(Duration::from_millis(500));
        drop(held);
        std::thread::sleep(Duration::from_millis(70));
        let again = other();
        order.lock().unwrap().push("later");
        drop(again);
        waiter.join().unwrap();
        assert_eq!(*order.lock().unwrap(), ["first", "later"]);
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
        // Released a little after the writer was told, however slow the machine: it is told
        // once, not before its 1.5 s, then takes the lock.
        let (heard, hears) = std::sync::mpsc::channel();
        let release = std::thread::spawn(move || {
            let _ = hears.recv_timeout(Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        let start = std::time::Instant::now();
        let lock = WriteLock::wait(&root, Duration::from_secs(60), &|h| {
            tell(h);
            assert!(start.elapsed() >= NOTICE);
            let _ = heard.send(());
        })
        .unwrap();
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

    /// <tyr-item id="f25f3f52-85b6-437a-9115-bc4923b4040b" type="unittest">
    /// A write lock whose lock file cannot be opened is refused with the error kind `io`,
    /// naming the file and `TYR_RUNTIME_DIR`, and leaves the queue to the next writer; one
    /// whose holder cannot write itself down is held all the same.
    /// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_lock_without_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let at = |ext| {
            runtime_dir()
                .unwrap()
                .join(format!("{}.{ext}", root_key(&root)))
        };
        // A directory in its place: no one can open it to write, root neither.
        std::fs::create_dir(at("lock")).unwrap();
        let e = WriteLock::acquire(&root).err().unwrap();
        std::fs::remove_dir(at("lock")).unwrap();
        assert_eq!(e.kind, crate::ErrorKind::Io);
        let start = format!(
            "nothing written, no write lock: cannot open {}: ",
            at("lock").display()
        );
        assert!(
            e.message.starts_with(&start) && e.message.contains("set `TYR_RUNTIME_DIR`"),
            "{}",
            e.message
        );
        assert_eq!(queued(&root), 0);

        std::fs::create_dir(at("holder")).unwrap();
        let lock = WriteLock::acquire(&root).unwrap();
        assert!(lock.holder.is_none());
        let other = open_lock_file(&at("lock")).unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(lock);
        std::fs::remove_dir(at("holder")).unwrap();
    }

    /// <tyr-item id="5ec29ede-c3af-41e5-9894-2e4878567b25" type="unittest">
    /// A relative `TYR_RUNTIME_DIR` is refused on every platform, naming it and what to set;
    /// a relative path in the platform's own variable is ignored. In the temporary directory the
    /// runtime directory is `tyr-USER`, and without a user's name one with the account's number, so
    /// that two accounts never share it.
    /// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_runtime_directory_is_absolute_and_of_one_account() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |k: &str| (pairs.iter().find(|p| p.0 == k)).map(|p| p.1.into())
        };
        let (unix, mac, win) = (Platform::Unix, Platform::Mac, Platform::Windows);
        for (os, rel) in [
            (unix, "rt"),
            (unix, "./rt"),
            (unix, r"C:\rt"),
            (mac, "~/rt"),
            (win, r"\rt"),
            (win, "C:rt"),
        ] {
            let vars = |k: &str| (k == "TYR_RUNTIME_DIR").then(|| rel.into());
            let e = runtime_dir_of(os, &vars).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::Io);
            assert!(
                e.message.contains(&format!("'{rel}' is a relative path"))
                    && e.message
                        .contains("set `TYR_RUNTIME_DIR` to the absolute path"),
                "{}",
                e.message
            );
        }
        for (os, abs) in [
            (unix, "/rt"),
            (win, r"C:\rt"),
            (win, "c:/rt"),
            (win, r"\\srv\rt"),
            (win, "//srv/rt"),
        ] {
            let vars = |k: &str| (k == "TYR_RUNTIME_DIR").then(|| abs.into());
            assert_eq!(runtime_dir_of(os, &vars).unwrap(), Some(abs.into()));
        }
        let rel = env(&[
            ("XDG_RUNTIME_DIR", "rel"),
            ("HOME", "rel"),
            ("LOCALAPPDATA", "rel"),
        ]);
        for os in [unix, mac, win] {
            assert_eq!(runtime_dir_of(os, &rel).unwrap(), None);
        }

        let name = |pairs, uid| shared_name(&env(pairs), uid);
        assert_eq!(name(&[("USER", "ana")], Some(7)), "tyr-ana");
        assert_eq!(name(&[("USERNAME", "ana")], None), "tyr-ana");
        assert_eq!(name(&[], Some(7)), "tyr-uid-7");
        assert_eq!(name(&[("USER", "")], Some(8)), "tyr-uid-8");
        assert_eq!(name(&[], None), "tyr-user");
        assert_eq!(account().is_some(), cfg!(unix));
    }

    /// <tyr-item id="f8b99947-f9a3-496e-aed4-16d0561741f1" type="unittest">
    /// A project's directory that is not there yet has the lock it has once it is made, also when
    /// it is named through `..`.
    /// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_root_to_be_made_has_its_lock_already() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        let new = real.join("a").join("b");
        let odd = dir.path().join("a").join("x").join("..").join("b");
        assert_eq!(real_root(&new), new);
        assert_eq!(real_root(&odd), new);
        let before = root_key(&real_root(&new));
        std::fs::create_dir_all(&new).unwrap();
        assert_eq!(real_root(&dir.path().join("a").join("b")), new);
        assert_eq!(root_key(&new), before);
    }
}
