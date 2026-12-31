//! Writes that wait while the server looks at its projects go in between two of them.

use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::task::JoinHandle;

/// A write to queue once the look came to a project of this number: where, and its arguments.
pub(super) type Queue = (usize, String, Value);

/// The revision a write was published as, or why it was refused.
type Answer = Result<u64, String>;

/// The writes queued while a look runs, in the order they were.
#[derive(Clone, Default)]
pub(super) struct Writes(Arc<Mutex<Vec<JoinHandle<Answer>>>>);

impl Writes {
    /// Queue `set` with `args` in `project`, and wait until it waits for its turn; for the
    /// thread that holds the gate. Gives the revision it was published as.
    fn queue(&self, hub: &Arc<Hub>, on: &tokio::runtime::Handle, project: &str, args: Value) {
        let waiting = hub.queued.load(Ordering::SeqCst);
        let (h, project) = (hub.clone(), project.to_string());
        let write = on.spawn(async move {
            let who = Principal::local();
            let (out, rev) = h.run(&project, "set", args, Source::Web, &who).await;
            out.map(|_| rev).map_err(|e| e.message)
        });
        self.0.lock().unwrap().push(write);
        while hub.queued.load(Ordering::SeqCst) == waiting {
            std::thread::yield_now();
        }
    }

    /// Once the look is over: what each write answered. Fails when the look did.
    pub(super) async fn done(self, hub: &Hub) -> Vec<Answer> {
        *hub.looked.lock().expect("the look failed, see above") = None;
        let all = std::mem::take(&mut *self.0.lock().unwrap());
        let mut out = Vec::new();
        for w in all {
            out.push(w.await.unwrap());
        }
        out
    }
}

/// Queue each of `queue` when the next look has come to its project. Each project looked at after
/// the first of them is compared with a fresh load right then, before any other write.
pub(super) fn queue_while_looked_at(hub: &Arc<Hub>, queue: Vec<Queue>, when: &str) -> Writes {
    let writes = Writes::default();
    let (h, w, on) = (
        hub.clone(),
        writes.clone(),
        tokio::runtime::Handle::current(),
    );
    let when = when.to_string();
    let looked = move |n: usize| {
        if queue.iter().any(|(at, ..)| *at < n) {
            let p = h.projects()[n].clone();
            same_as_fresh(&h, &[p], &format!("{when}, number {n} after a pause"));
        }
        for (_, project, args) in queue.iter().filter(|(at, ..)| *at == n) {
            w.queue(&h, &on, project, args.clone());
        }
    };
    *hub.looked.lock().unwrap() = Some(Box::new(looked));
    writes
}

/// The `changed` events since the last call: the project of each and where it came from.
fn changed(rx: &mut tokio::sync::broadcast::Receiver<Event>) -> Vec<(String, Source)> {
    let mut out = Vec::new();
    while let Ok(e) = rx.try_recv() {
        if let Event::Changed {
            project, source, ..
        } = e
        {
            out.push((project, source));
        }
    }
    out
}

/// <tyr-item id="8a49b854-c0c1-4865-8dda-6056938562a7" type="unittest">
/// A write that comes while the first of twenty projects is looked at is made before the
/// third, and the look then comes to each of the others, once. Every project that uses the
/// written one is told of it once: one looked at later with that look, one looked at before with
/// the next, which tells nobody else; and the look after that tells nobody.
/// <tyr-link type="verifies" target="7ab11d94-0f46-49e8-91d8-bd699dd3a42d"></tyr-link>
/// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_write_goes_before_the_rest_of_a_look() {
    for target in ["x/product", "x/v20"] {
        let f = Family::new(20);
        let hub = f.serve().await;
        let mut rx = hub.subscribe(&Principal::local());
        // Something for every project to publish.
        f.edit("product/reqs/a.md", "shall start", "shall now start");
        let writes = Writes::default();
        let (h, w, on) = (
            hub.clone(),
            writes.clone(),
            tokio::runtime::Handle::current(),
        );
        let was = hub.project(target).unwrap().revision();
        // The number of each project looked at, with whether the write was published by then.
        let log: Arc<Mutex<Vec<(usize, bool)>>> = Default::default();
        let l = log.clone();
        *hub.looked.lock().unwrap() = Some(Box::new(move |n| {
            let (ws, rev) = h.project(target).unwrap().workspace().unwrap();
            let made = ws.project().items.iter().any(|i| i.data.contains("Late."));
            assert!(!made || rev > was);
            l.lock().unwrap().push((n, made));
            if n == 0 {
                let p = if target == "x/product" { 0 } else { 20 };
                let args = json!({"items": [id(p, 1)], "text": "Late."});
                w.queue(&h, &on, target, args);
            }
        }));
        let rounds = hub.rounds.lock().unwrap().len();
        look(&hub).await;
        let written = writes.done(&hub).await;
        assert!(written[0].is_ok(), "{written:?}");
        let log = log.lock().unwrap().clone();
        let numbers: Vec<usize> = log.iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, (0..hub.projects().len()).collect::<Vec<_>>());
        assert!(
            !log[0].1 && log[2..].iter().all(|(_, made)| *made),
            "{log:?}"
        );
        // Two turns; a third when the write had not reached the gate itself yet.
        let turns = hub.rounds.lock().unwrap().len() - rounds;
        assert!((2..=3).contains(&turns), "{turns}");

        // `x/v2` has an older product, which lists nobody.
        let ids: Vec<String> = hub.projects().iter().map(|p| p.id.clone()).collect();
        let told = changed(&mut rx);
        for id in &ids {
            let of: Vec<Source> = (told.iter().filter(|(p, _)| p == id).map(|(_, s)| *s)).collect();
            let expected = match id.as_str() {
                "x/v2" => vec![],
                "x/product" if target == "x/product" => vec![Source::Disk, Source::Web],
                // Its write read the change of the product too.
                p if p == target => vec![Source::Web],
                _ => vec![Source::Disk],
            };
            assert_eq!(of, expected, "{target}: {id}");
        }
        look(&hub).await;
        let early: Vec<(String, Source)> = (log.iter().filter(|(_, made)| !made))
            .map(|(n, _)| (ids[*n].clone(), Source::Disk))
            .filter(|(id, _)| id != target && id != "x/v2")
            .collect();
        assert_eq!(changed(&mut rx), early, "{target}: the next look");
        look(&hub).await;
        assert_eq!(changed(&mut rx), [], "{target}: an echo");
        let of = hub.projects();
        blocking(move || same_as_fresh(&hub, &of, target)).await;
    }
}

/// <tyr-item id="8e4e9b97-bce1-4c4e-a239-360517d93448" type="unittest">
/// A look ends though writes wait at each of its turns, two at a time, in the product and in a
/// project that uses it: it comes to every project once. Each write is made, in the order they
/// came, and each project answers as its files do in the end.
/// <tyr-link type="verifies" target="7ab11d94-0f46-49e8-91d8-bd699dd3a42d"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_look_ends_however_many_writes_come() {
    let f = Family::new(6);
    let hub = f.serve().await;
    let count = hub.projects().len();
    let writes = Writes::default();
    let (h, w, on) = (
        hub.clone(),
        writes.clone(),
        tokio::runtime::Handle::current(),
    );
    let looked = Arc::new(AtomicUsize::new(0));
    let l = looked.clone();
    *hub.looked.lock().unwrap() = Some(Box::new(move |n| {
        assert_eq!(l.fetch_add(1, Ordering::SeqCst), n);
        let v = 1 + n % 6;
        let set = |p| json!({"items": [id(p, 1)], "text": format!("Written at {n}.")});
        w.queue(&h, &on, "x/product", set(0));
        w.queue(&h, &on, &format!("x/v{v}"), set(v));
    }));
    let rounds = hub.rounds.lock().unwrap().len();
    look(&hub).await;
    let written = writes.done(&hub).await;
    assert_eq!(looked.load(Ordering::SeqCst), count);
    let turns = hub.rounds.lock().unwrap().len() - rounds;
    assert!(
        (2..=count).contains(&turns),
        "{turns} turns for {count} projects"
    );
    let revisions: Vec<u64> = (written.into_iter().step_by(2))
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(revisions.len(), count);
    assert!(revisions.is_sorted_by(|a, b| a < b), "{revisions:?}");
    assert!(
        f.read("product/reqs/a.md")
            .contains(&format!("Written at {}.", count - 1))
    );
    look(&hub).await;
    let of = hub.projects();
    blocking(move || same_as_fresh(&hub, &of, "at the end")).await;
}
