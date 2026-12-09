//! Watching the projects' files: `notify` on the directories the scan reads (not
//! recursively, so build output and `.git` use no watches), re-armed when files or
//! directories came or went, and a poll every 2 s as the TUI does, which also catches what
//! a watcher misses (network drives, WSL's `/mnt/c`). Each trigger waits 150 ms for more,
//! then the hub compares the files' times and rescans only when they changed.
//! `TYR_WATCH=poll` turns the watcher off.
//!
//! Only a change wakes the watch (`wakes`): on Linux the watcher also reports every file
//! and directory opened, and the rescan's own walk opens every watched directory, so waking
//! on those would rescan in a loop while nothing changes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::event::{AccessKind, AccessMode, ModifyKind};
use notify::{EventKind, RecursiveMode, Watcher};
use tyr_core::api::wire::Source;

use crate::Hub;

pub fn start(hub: Arc<Hub>) {
    let notify = !std::env::var("TYR_WATCH").is_ok_and(|v| v == "poll");
    start_polling_every(hub, Duration::from_secs(2), notify);
}

/// Whether a watcher's event may mean a change: not a file or directory opened, read or
/// closed after reading. A file closed after writing does, and so does an event saying
/// that events were lost.
pub(crate) fn wakes(e: &notify::Event) -> bool {
    e.need_rescan()
        || !matches!(e.kind, EventKind::Access(_))
        || e.kind == EventKind::Access(AccessKind::Close(AccessMode::Write))
}

/// The directories watched, and those that could not be (gone, or not yet there).
#[derive(Default)]
pub(crate) struct Watches {
    /// `Hub::listed` when the directories to watch were last asked for.
    listed: Option<u64>,
    watched: HashSet<PathBuf>,
    missing: HashSet<PathBuf>,
}

impl Watches {
    /// Bring the watches in line with the hub's directories, asked for only when its files
    /// or directories came or went (`Hub::watched` looks at every path). `dropped` are paths
    /// removed or renamed since: a watch on one went with it. A directory that cannot be
    /// watched is tried again on every call, until it can or is no longer wanted.
    pub(crate) fn arm(
        &mut self,
        hub: &Hub,
        dropped: impl IntoIterator<Item = PathBuf>,
        watch: &mut dyn FnMut(&Path) -> bool,
        unwatch: &mut dyn FnMut(&Path),
    ) {
        let listed = hub.listed();
        if self.listed != Some(listed) {
            self.listed = Some(listed);
            let want: HashSet<PathBuf> = hub.watched().into_iter().collect();
            for gone in self.watched.difference(&want) {
                unwatch(gone);
            }
            self.watched.retain(|d| want.contains(d));
            self.missing = want.difference(&self.watched).cloned().collect();
        }
        for d in dropped {
            if self.watched.remove(&d) {
                self.missing.insert(d);
            }
        }
        let watched = &mut self.watched;
        self.missing.retain(|d| {
            let ok = watch(d);
            if ok {
                watched.insert(d.clone());
            }
            !ok
        });
    }
}

/// `start` with another poll period, and with or without the watcher (a test lengthens the
/// period to see the watcher alone).
pub(crate) fn start_polling_every(hub: Arc<Hub>, every: Duration, notify: bool) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let dropped: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let watcher = if notify {
        let (tx, dropped) = (tx.clone(), dropped.clone());
        notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(e) = res else { return };
            if matches!(
                e.kind,
                EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
            ) {
                let mut d = dropped.lock().unwrap_or_else(|e| e.into_inner());
                d.extend(e.paths.iter().cloned());
            }
            if wakes(&e) {
                let _ = tx.send(());
            }
        })
        .ok()
    } else {
        None
    };
    tokio::spawn(async move {
        let mut watcher = watcher;
        let mut watches = Watches::default();
        let mut arm = |hub: &Hub, watcher: &mut Option<notify::RecommendedWatcher>| {
            let Some(w) = watcher.as_mut() else { return };
            let gone = std::mem::take(&mut *dropped.lock().unwrap_or_else(|e| e.into_inner()));
            let w = std::cell::RefCell::new(w);
            watches.arm(
                hub,
                gone,
                &mut |d| w.borrow_mut().watch(d, RecursiveMode::NonRecursive).is_ok(),
                &mut |d| {
                    let _ = w.borrow_mut().unwatch(d);
                },
            );
        };
        arm(&hub, &mut watcher);
        let mut poll = tokio::time::interval(every);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                Some(()) = rx.recv() => {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    while rx.try_recv().is_ok() {}
                }
                _ = poll.tick() => {}
            }
            hub.rescan(Source::Disk).await;
            arm(&hub, &mut watcher);
        }
    });
}
