//! Watching the projects' files: `notify` on the directories the scan reads (not
//! recursively, so build output and `.git` use no watches), re-armed when files or
//! directories came or went, and a poll every 2 s as the TUI does, which also catches what a watcher misses
//! (network drives, WSL's `/mnt/c`). Each trigger waits 150 ms for more, then the hub
//! compares the files' times and rescans only when they changed. `TYR_WATCH=poll` turns the
//! watcher off.
//!
//! Only a change wakes the watch (`wakes`): on Linux the watcher also reports every file
//! and directory opened, and the rescan's own walk opens every watched directory, so waking
//! on those would rescan in a loop while nothing changes.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify::event::{AccessKind, AccessMode};
use notify::{EventKind, RecursiveMode, Watcher};
use tyr_core::api::wire::Source;

use crate::Hub;

pub fn start(hub: Arc<Hub>) {
    start_polling_every(hub, Duration::from_secs(2));
}

/// Whether a watcher's event may mean a change: not a file or directory opened, read or
/// closed after reading. A file closed after writing does, and so does an event saying
/// that events were lost.
pub(crate) fn wakes(e: &notify::Event) -> bool {
    e.need_rescan()
        || !matches!(e.kind, EventKind::Access(_))
        || e.kind == EventKind::Access(AccessKind::Close(AccessMode::Write))
}

/// `start` with another poll period (a test lengthens it to see the watcher alone).
pub(crate) fn start_polling_every(hub: Arc<Hub>, every: Duration) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let watcher = if std::env::var("TYR_WATCH").is_ok_and(|v| v == "poll") {
        None
    } else {
        let tx = tx.clone();
        notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if res.is_ok_and(|e| wakes(&e)) {
                let _ = tx.send(());
            }
        })
        .ok()
    };
    tokio::spawn(async move {
        let mut watcher = watcher;
        let mut watched: HashSet<PathBuf> = HashSet::new();
        let mut armed = None;
        let mut arm = |hub: &Hub, watcher: &mut Option<notify::RecommendedWatcher>| {
            let Some(w) = watcher.as_mut() else { return };
            // Only when files or directories came or went: `watched` looks at every path.
            let listed = hub.listed();
            if armed == Some(listed) {
                return;
            }
            armed = Some(listed);
            let now: HashSet<PathBuf> = hub.watched().into_iter().collect();
            for gone in watched.difference(&now) {
                let _ = w.unwatch(gone);
            }
            for new in now.difference(&watched) {
                let _ = w.watch(new, RecursiveMode::NonRecursive);
            }
            watched = now;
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
