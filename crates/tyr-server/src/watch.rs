//! Watching the projects' files (ADR 0030): `notify` on the directories the scan reads
//! (not recursively, so build output and `.git` use no watches), re-armed when files or
//! directories came or went; a look every 2 s at the model, the directories and the files
//! known to hold tags, which also catches what a watcher misses (network drives, WSL's
//! `/mnt/c`); and a walk through the whole tree every `walk_every` (15 s unless the user's
//! `watch.walk_every` says otherwise), which finds a file without tags that gained its
//! first one in place. A watcher's event looks at once at the files it names, so such a
//! file shows at once where the watcher works. Each event waits 150 ms for more.
//! `TYR_WATCH=poll` turns the watcher off.
//!
//! Only a change wakes the watch (`wakes`): on Linux the watcher also reports every file
//! and directory opened, and the rescan's own walk opens every watched directory, so waking
//! on those would rescan in a loop while nothing changes.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::event::{AccessKind, AccessMode, ModifyKind};
use notify::{EventKind, RecursiveMode, Watcher};
use tyr_core::api::wire::Source;

use crate::Hub;
use crate::hub::Scan;

/// How often the files known to hold tags are looked at.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(2);

pub fn start(hub: Arc<Hub>, walk_every: Duration) {
    let notify = !std::env::var("TYR_WATCH").is_ok_and(|v| v == "poll");
    start_polling_every(hub, LOOK_EVERY, walk_every, notify);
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
    /// or directories came or went. `dropped` are paths removed or renamed since: a watch
    /// on one went with it. A directory that cannot be watched is tried again on every
    /// call, until it can or is no longer wanted.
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

/// What the watcher's events said since the last rescan.
#[derive(Default)]
struct Woken {
    /// The paths they named.
    paths: BTreeSet<PathBuf>,
    /// Events were lost: only a walk finds what they said.
    lost: bool,
}

/// `start` with other periods, and with or without the watcher (a test lengthens them to
/// see the watcher alone, or shortens the walk's).
pub(crate) fn start_polling_every(hub: Arc<Hub>, look: Duration, walk: Duration, notify: bool) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let dropped: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let woken: Arc<Mutex<Woken>> = Default::default();
    let watcher = if notify {
        let (tx, dropped, woken) = (tx.clone(), dropped.clone(), woken.clone());
        let named = hub.clone();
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
                let mut w = woken.lock().unwrap_or_else(|e| e.into_inner());
                w.paths.extend(e.paths.iter().cloned());
                w.lost |= e.need_rescan();
                drop(w);
                let mut p = named.pending.lock().unwrap_or_else(|e| e.into_inner());
                p.extend(e.paths.iter().cloned());
                drop(p);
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
        let mut looks = tokio::time::interval(look);
        looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let start = tokio::time::Instant::now();
        let first = start
            .checked_add(walk)
            .unwrap_or(start + Duration::from_secs(86_400));
        let mut walks = tokio::time::interval_at(first, walk);
        walks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let scan = tokio::select! {
                Some(()) = rx.recv() => {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    while rx.try_recv().is_ok() {}
                    let w = std::mem::take(&mut *woken.lock().unwrap_or_else(|e| e.into_inner()));
                    if w.lost { Scan::Walk } else { Scan::Look(w.paths) }
                }
                _ = looks.tick() => Scan::Look(BTreeSet::new()),
                _ = walks.tick() => Scan::Walk,
            };
            // What the rescan looks at is no longer pending (a walk looks at everything).
            let looked: BTreeSet<PathBuf> = match &scan {
                Scan::Look(paths) => paths.clone(),
                Scan::Walk => (hub.pending.lock().unwrap_or_else(|e| e.into_inner())).clone(),
            };
            hub.rescan_by(Source::Disk, "", scan).await;
            let mut p = hub.pending.lock().unwrap_or_else(|e| e.into_inner());
            p.retain(|f| !looked.contains(f));
            drop(p);
            arm(&hub, &mut watcher);
        }
    });
}
