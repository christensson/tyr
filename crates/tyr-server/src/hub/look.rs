//! A look at the files of every project served, which lets the writes that wait go first (ADR
//! 0056).

use std::sync::Arc;
use std::sync::atomic::Ordering;

use tyr_core::api::shared::Round;
use tyr_core::api::wire::Source;

use super::{Hub, Scan, moment};

impl Hub {
    /// Walk the files of every project: rescan and publish those whose files changed, and
    /// send `vcs` for those whose version control state changed. `source` says where the
    /// change is thought to come from; no one is named as having made it.
    pub async fn rescan(self: &Arc<Self>, source: Source) {
        self.rescan_by(source, "", Scan::Walk).await
    }

    /// [`Hub::rescan`] after a write the hub could not run itself, published as made by
    /// `actor` (a principal's name: the agent's, for a write through MCP).
    pub async fn rescan_as(self: &Arc<Self>, source: Source, actor: &str) {
        self.rescan_by(source, actor, Scan::Walk).await
    }

    /// [`Hub::rescan_as`], finding what changed as `scan` says. It takes turns with the writes:
    /// while one waits it lets the gate go between two projects, and goes on behind it. A
    /// project it had looked at by then sees that write on the next look, as with any write.
    pub(crate) async fn rescan_by(self: &Arc<Self>, source: Source, actor: &str, scan: Scan) {
        #[cfg(test)]
        self.rescans.fetch_add(1, Ordering::SeqCst);
        let (actor, scan) = (Arc::<str>::from(actor), Arc::new(scan));
        let mut next = Some(0);
        while let Some(n) = next {
            // In the order they came: behind every write that waits by now.
            let gate = self.enter().await;
            let (hub, actor, scan) = (self.clone(), actor.clone(), scan.clone());
            let turn = tokio::task::spawn_blocking(move || {
                let _gate = gate;
                hub.look_from(n, source, &actor, &scan)
            });
            next = turn.await.ok().flatten();
        }
    }

    /// One turn of a look: the projects from the `n`th on, at least one, until a write waits;
    /// then the one to go on with. Called with the gate held.
    fn look_from(&self, mut n: usize, source: Source, actor: &str, scan: &Scan) -> Option<usize> {
        // Never the round of the turn before: what it read may be older than a write since.
        let round = Round::new(&self.shared);
        // Each as it is served when its turn comes: the opened project's model may have put
        // another in its place. None leaves the list or gets another number.
        while let Some(p) = self.projects().get(n) {
            self.rescan_one_by(p, source, actor, scan, &round, &|| {});
            #[cfg(test)]
            if let Some(hook) = &*self.looked.lock().unwrap() {
                hook(n);
            }
            n += 1;
            if self.queued.load(Ordering::SeqCst) > 0 && n < self.projects().len() {
                #[cfg(test)]
                self.rounds.lock().unwrap().push(round.counts());
                return Some(n);
            }
        }
        #[cfg(test)]
        self.rounds.lock().unwrap().push(round.counts());
        drop(round);
        self.look_at_pins();
        self.look_at_cut_offs();
        self.look_at_kept(moment().0);
        None
    }
}
