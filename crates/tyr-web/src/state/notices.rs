//! The notices at the top right: which show, in which order they give way, and for how long.
//! The oldest stands first and a new one below the others, so that none moves when one comes.

use tyr_core::api::wire::ServedProject;

/// How many show at once.
pub const SHOWN: usize = 3;
/// How often the time of those that show is counted (ms).
pub const TICK: i32 = 500;
/// The least time one still shows after the mouse or the keyboard left it (ms).
const LEFT: i32 = 2000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toast {
    pub n: u64,
    pub text: String,
    pub error: bool,
    /// Done, with something to look at (what the check now finds).
    pub warn: bool,
    /// A write waits for another writer: until it has been written or refused.
    pub waiting: bool,
    /// How long it still shows (ms).
    pub left: i32,
    /// Older than those that show, and not read yet: it shows again once they are gone.
    pub later: bool,
}

impl Toast {
    /// Nothing to look at: it may give way to a newer one.
    fn plain(&self) -> bool {
        !(self.error || self.warn || self.waiting)
    }

    /// Two that say the same are one.
    fn says_as(&self, o: &Toast) -> bool {
        (&self.text, self.error, self.warn, self.waiting) == (&o.text, o.error, o.warn, o.waiting)
    }
}

/// What a model just saved lets you edit, or no longer: the projects of `now` that could be
/// written otherwise as it was sent (`was`: an id, whether it was read-only).
pub fn access_told(was: &[(String, bool)], now: &[ServedProject]) -> String {
    let mut told = Vec::new();
    for p in now {
        if was.contains(&(p.id.clone(), !p.readonly)) {
            let what = match p.readonly {
                true => "is read-only here now",
                false => "can be edited here now",
            };
            told.push(format!("{} {what}", p.name));
        }
    }
    told.join(" · ")
}

/// The notice of a link marked reviewed: one after the other, each takes the last one's
/// place, but for one that says what the check now finds; so does that of a review taken back.
pub const MARKED: &str = "Marked reviewed";
const TAKEN_BACK: &str = "Took back ";

/// How long a message stays (ms): one that asks for a look longer; one that a write waits
/// until the write has given up at the latest, should nothing tell of its end.
pub(super) fn toast_time(look: bool, waiting: bool) -> i32 {
    match (waiting, look) {
        (true, _) => tyr_core::lock::WAIT.as_millis() as i32 + 5000,
        (_, true) => 9000,
        _ => 5000,
    }
}

/// How many stand still: the one the mouse or the keyboard is on (`held`) and those above it,
/// so that it stays where it is.
fn still(t: &[Toast], held: Option<u64>) -> usize {
    held.and_then(|n| t.iter().position(|x| x.n == n))
        .map_or(0, |at| at + 1)
}

/// `new` comes below the others, in the place of one that says the same.
pub(super) fn put(t: &mut Vec<Toast>, new: Toast, held: Option<u64>) {
    let starts = |x: &Toast| [MARKED, TAKEN_BACK].iter().any(|t| x.text.starts_with(t));
    let marked = |x: &Toast| starts(x) && x.plain();
    let still = still(t, held);
    let mut k = 0;
    t.retain(|x| {
        k += 1;
        k <= still || !(x.says_as(&new) || (marked(&new) && marked(x)))
    });
    t.push(new);
    room(t, held);
}

/// No more than [`SHOWN`] show: the oldest plain one goes, else the oldest waits until there is
/// room again. Never the newest, and none that stands [`still`].
pub(super) fn room(t: &mut Vec<Toast>, held: Option<u64>) {
    let still = still(t, held);
    if still == 0 {
        t.iter_mut().for_each(|x| x.later = false);
    }
    while t.iter().filter(|x| !x.later).count() > SHOWN.max(still + 1) {
        let older = still..t.len() - 1;
        if let Some(k) = older.clone().find(|k| t[*k].plain()) {
            t.remove(k);
        } else if let Some(k) = older.clone().find(|k| !t[*k].later) {
            t[k].later = true;
        } else {
            break;
        }
    }
}

/// `ms` have passed: those whose time is over go. Time stands while the mouse or the keyboard
/// is on one, for it and those above it, and for one that does not show. Whether what shows
/// changed.
pub(super) fn tick(t: &mut Vec<Toast>, ms: i32, held: Option<u64>) -> bool {
    let shows = |t: &[Toast]| -> Vec<(u64, bool)> { t.iter().map(|x| (x.n, x.later)).collect() };
    let was = shows(t);
    let still = still(t, held);
    for (k, x) in t.iter_mut().enumerate().filter(|(_, x)| !x.later) {
        match k < still {
            true => x.left = x.left.max(LEFT),
            false => x.left -= ms,
        }
    }
    t.retain(|x| x.left > 0);
    room(t, held);
    was != shows(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="fd784026-775c-4174-803d-00173996d83b" type="unittest">
    /// The notice of a saved model names each project that can be edited now, or no longer, and
    /// none whose access is as it was, that is new in the list or that went from it.
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_saved_model_says_what_can_be_edited() {
        let p = |id: &str, readonly: bool| ServedProject {
            id: id.into(),
            name: id.to_uppercase(),
            home: id == "home",
            readonly,
            maintained_in: None,
            revision: 1,
            vcs: false,
            review: false,
            events: false,
            unavailable: None,
            broken: None,
            kept: None,
        };
        let was = [("home", false), ("a", true), ("b", false), ("gone", true)];
        let was = was.map(|(id, ro)| (id.to_string(), ro));
        let told = |a, b| {
            access_told(
                &was,
                &[p("home", false), p("a", a), p("b", b), p("c", true)],
            )
        };
        assert_eq!(told(true, false), "");
        assert_eq!(told(false, false), "A can be edited here now");
        assert_eq!(
            told(false, true),
            "A can be edited here now · B is read-only here now"
        );
        // The save says it, or the list of projects that comes after its answer.
        let model = include_str!("../model.rs");
        let save = &model[model.find("s.model_sent();").unwrap()..];
        assert!(save[..save.find("st.model_changed()").unwrap()].contains("st.model_saved()"));
        let state = include_str!("../state.rs");
        let list = &state[state.find("Event::Projects { projects } =>").unwrap()..];
        assert!(list[..list.find("Event::Vcs").unwrap()].contains("self.access_told()"));
    }

    fn toast(n: u64, text: &str, kind: &str) -> Toast {
        let (error, warn) = (kind == "error", kind == "warn");
        Toast {
            n,
            text: text.into(),
            error,
            warn,
            left: toast_time(error || warn, false),
            ..Toast::default()
        }
    }

    /// The numbers of those that show, and of those that wait.
    fn seen(t: &[Toast]) -> (Vec<u64>, Vec<u64>) {
        let of = |later| t.iter().filter(|x| x.later == later).map(|x| x.n).collect();
        (of(false), of(true))
    }
    /// <tyr-item id="77ba0ba2-1b4e-47c8-9776-7d3243b7a318" type="unittest">
    /// The notice of a link marked reviewed takes the place of the last one's, so that going
    /// through a list piles up none, and so does that of one taken back; one that names a finding stays, as do other notices.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_notice_of_a_link_marked() {
        let mut t = Vec::new();
        for (n, text, kind) in [
            (1, "Marked reviewed: a verifies K-1", ""),
            (2, "Saved: K-1", ""),
            (3, "Marked reviewed: b verifies K-1 — check: broken", "warn"),
            (4, "Marked reviewed: c verifies K-1", ""),
            (
                5,
                "Took back c verifies → K-1: it waits again (suspect).",
                "",
            ),
        ] {
            put(&mut t, toast(n, text, kind), None);
        }
        assert_eq!(seen(&t).0, [2, 3, 5]);
    }

    /// <tyr-item id="84747002-7581-4e7e-a471-ec955bec2854" type="unittest">
    /// A notice that a write waits for another writer outlasts the longest wait for the lock; other
    /// messages go after a while: one that asks for a look after 9 s, any other after 5 s.
    /// <tyr-link type="verifies" target="feed83e4-197d-4f1a-affc-ab110a483501"></tyr-link>
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_wait_is_said_until_it_ends() {
        let limit = tyr_core::lock::WAIT.as_millis() as i32;
        assert!(toast_time(true, true) > limit);
        assert_eq!(
            (toast_time(true, false), toast_time(false, false)),
            (9000, 5000)
        );
    }

    /// <tyr-item id="55e14895-13de-41a4-afee-03636bad223f" type="unittest">
    /// Three notices show at most: the oldest plain one gives way, never the newest. An error
    /// or a warning never goes unread: with newer ones in its place it waits, its time not
    /// running, and shows again once there is room. One that says the same as another takes
    /// its place.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_warning_goes_unread() {
        let mut t = Vec::new();
        let of = [(1, "warn"), (2, ""), (3, "error"), (4, "")];
        for (n, kind) in of {
            put(&mut t, toast(n, &format!("text {n}"), kind), None);
        }
        assert_eq!(seen(&t), (vec![1, 3, 4], vec![]));
        put(&mut t, toast(5, "text 5", "warn"), None);
        assert_eq!(seen(&t), (vec![1, 3, 5], vec![]));
        // The newest shows, though it is the only plain one; the oldest waits.
        put(&mut t, toast(6, "text 6", ""), None);
        assert_eq!(seen(&t), (vec![3, 5, 6], vec![1]));
        assert!(!tick(&mut t, 4000, None));
        assert!(tick(&mut t, 1000, None));
        assert_eq!(seen(&t), (vec![1, 3, 5], vec![]));
        let left = |t: &[Toast]| t.iter().map(|x| x.left).collect::<Vec<_>>();
        assert_eq!(left(&t), [9000, 4000, 4000]);
        put(&mut t, toast(7, "text 3", "error"), None);
        assert_eq!(seen(&t).0, [1, 5, 7]);
        // The same words of another kind are another notice.
        put(&mut t, toast(8, "text 5", "error"), None);
        assert_eq!(seen(&t), (vec![5, 7, 8], vec![1]));
        assert!(tick(&mut t, 9000, None));
        assert_eq!(seen(&t), (vec![1], vec![]));
        assert!(tick(&mut t, 9000, None) && t.is_empty());
    }

    /// <tyr-item id="b9d4dd8d-412c-4738-9d78-25a137cdaf11" type="unittest">
    /// The notice the mouse or the keyboard is on, and those above it, stay and stand still
    /// however many come and go below them, and show a moment longer when it is left.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_notice_stays_while_one_is_on_it() {
        let mut t = Vec::new();
        for n in 1..=3 {
            put(&mut t, toast(n, &format!("text {n}"), ""), None);
        }
        let on = Some(2);
        assert!(tick(&mut t, 5000, on), "the one below it goes");
        assert_eq!(seen(&t).0, [1, 2]);
        assert!(!tick(&mut t, 5000, on));
        // The same words again do not move it.
        put(&mut t, toast(4, "text 1", ""), on);
        assert_eq!(seen(&t).0, [1, 2, 4]);
        // On the last of three, one more shows below it, and no more than that.
        for n in 5..=8 {
            put(&mut t, toast(n, &format!("text {n}"), "warn"), Some(4));
        }
        assert_eq!(seen(&t), (vec![1, 2, 4, 8], vec![5, 6, 7]));
        assert!(tick(&mut t, TICK, None));
        assert_eq!(seen(&t), (vec![6, 7, 8], vec![5]));
        let mut t = vec![toast(1, "text 1", "")];
        tick(&mut t, 4500, None);
        tick(&mut t, TICK, Some(1));
        assert!(!tick(&mut t, LEFT - TICK, None));
        assert!(tick(&mut t, TICK, None));
    }
}
