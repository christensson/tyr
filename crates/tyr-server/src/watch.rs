//! Watching the projects' files: `notify` on the directories the scan reads (not
//! recursively, so build output and `.git` use no watches), re-armed as directories come
//! and go, and a poll every 2 s as the TUI does, which also catches what a watcher misses
//! (network drives, WSL's `/mnt/c`). Each trigger waits 150 ms for more, then the hub
//! compares the files' times and rescans only when they changed. `TYR_WATCH=poll` turns the
//! watcher off.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use tyr_core::api::wire::Source;

use crate::Hub;

pub fn start(hub: Arc<Hub>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let watcher = if std::env::var("TYR_WATCH").is_ok_and(|v| v == "poll") {
        None
    } else {
        let tx = tx.clone();
        notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if res.is_ok() {
                let _ = tx.send(());
            }
        })
        .ok()
    };
    tokio::spawn(async move {
        let mut watcher = watcher;
        let mut watched: HashSet<PathBuf> = HashSet::new();
        let mut arm = |hub: &Hub, watcher: &mut Option<notify::RecommendedWatcher>| {
            let Some(w) = watcher.as_mut() else { return };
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
        let mut poll = tokio::time::interval(Duration::from_secs(2));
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
