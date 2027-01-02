//! Effects and memos through one copy of Leptos's machinery each. `Effect::new` and
//! `Memo::new` copy their scheduling code into the wasm for every closure they are given
//! (about 1 KB each, over 60 effects and 80 memos); these take the closure behind a
//! reference, so that the copy is made once (for an effect) or once per value type (for
//! a memo). They run as `Effect::new` and `Memo::new` do. A resource ([`resource`]) reads by
//! a loop of its own.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

#[cfg(test)]
use serde_json::Value;
use wasm_bindgen::JsCast;

use crate::icons::{Icon, icon};
use crate::prelude::*;

/// `Effect::new(move |_| f())`: runs `f` now and again when what it read changes.
pub fn effect(f: impl Fn() + 'static) {
    effect_boxed(Box::new(f));
}

fn effect_boxed(f: Box<dyn Fn()>) {
    Effect::new(move |_| f());
}

/// `Memo::new(move |_| f())`.
pub fn memo<T: PartialEq + Send + Sync + 'static>(
    f: impl Fn() -> T + Send + Sync + 'static,
) -> Memo<T> {
    memo_arc(Arc::new(f))
}

fn memo_arc<T: PartialEq + Send + Sync + 'static>(f: Arc<dyn Fn() -> T + Send + Sync>) -> Memo<T> {
    Memo::new(move |_| f())
}

/// `{move || f()}` in a view, drawn again when what it read changes. Leptos copies the
/// drawing (2.5 to 4 KB) for every such closure and for every type of what they give; here
/// once for all. What was drawn is changed in place, as Leptos does.
pub fn part<V: Drawn>(f: impl Fn() -> V + Send + 'static) -> AnyView {
    part_boxed(Box::new(move || f().drawn()))
}

/// Leptos's `collect_view`, each view of one type: a `Vec` of views of their own copies how
/// a list is drawn and changed.
pub trait CollectView {
    fn collect_view(self) -> Vec<AnyView>;
}

impl<I: IntoIterator<Item = V>, V: Drawn> CollectView for I {
    fn collect_view(self) -> Vec<AnyView> {
        self.into_iter().map(V::drawn).collect()
    }
}

/// What a [`part`] draws, as one of a few types: an `Option` or a `Vec` of views of their
/// own would copy how each is drawn, changed and taken away.
pub trait Drawn {
    fn drawn(self) -> AnyView;
}

impl Drawn for AnyView {
    fn drawn(self) -> AnyView {
        self
    }
}

impl<T: RenderHtml + Send + 'static> Drawn for View<T> {
    fn drawn(self) -> AnyView {
        self.into_any()
    }
}

impl Drawn for String {
    fn drawn(self) -> AnyView {
        self.into_any()
    }
}

/// The command of a form, which writes the same: where there is none, why.
pub fn of_form(command: &tyr_core::shell::Word) -> String {
    match command.text() {
        Some(text) => text.to_string(),
        None => format!(
            "{} This form writes it as it is.",
            tyr_core::shell::WHY_NO_COMMAND
        ),
    }
}

/// The box with the command of a form: whole, with **Copy** where there is one and `copies`.
/// Nothing where nothing is asked for yet. Drawn again in place, so that it stays scrolled.
pub fn command_view(command: Option<tyr_core::shell::Word>, copies: bool) -> AnyView {
    let hidden = command.is_none();
    let command = command.unwrap_or_default();
    let none = !copies || command.text().is_none();
    view! {
        <div class="command" hidden=hidden>
            <pre class="cmd">{of_form(&command)}</pre>
            <button type="button" class="sm" title="Copy the command" hidden=none
                on:click=move |ev| copy_command(&ev)>{icon(Icon::Copy)}"Copy"</button>
        </div>
    }
    .into_any()
}

/// Copies the command beside the button pressed.
pub fn copy_command(ev: &web_sys::MouseEvent) {
    let button = (ev.target()).and_then(|t| t.dyn_into::<web_sys::Element>().ok());
    let text = (button.and_then(|b| b.closest(".command").ok().flatten()))
        .and_then(|b| b.query_selector("pre").ok().flatten())
        .and_then(|p| p.text_content());
    if let Some(text) = text {
        crate::shell::copy(&text, "the command");
    }
}

/// Of the model that `shells.rs` runs them with, the fields of several lines; `status` is one
/// only for another type than that of the items.
#[cfg(test)]
pub fn form_model() -> Value {
    serde_json::json!({"items": [
        {"name": "req", "fields": [{"name": "why", "type": "markdown"}, {"name": "status", "type": "string"}]},
        {"name": "spec", "fields": [{"name": "status", "type": "text"}]},
    ]})
}

/// What the forms send (`args` of the operation `op`) beside the command they show for it, as
/// `crates/tyr/tests/cli/shells.rs` runs it, and how they name an item.
#[cfg(test)]
pub fn form_commands(op: &str) -> (Vec<(Value, String)>, impl Fn(&str) -> String) {
    let all = include_str!("../../tyr/tests/cli/form_commands.json");
    let mut all: Value = serde_json::from_str(all).unwrap();
    let names = all["names"].take();
    let forms: Vec<_> = (all["forms"].as_array().unwrap().iter())
        .filter(|f| f["op"] == op)
        .map(|f| (f["args"].clone(), f["command"].as_str().unwrap().into()))
        .collect();
    assert!(!forms.is_empty(), "{op}");
    (forms, move |id: &str| names[id].as_str().unwrap().into())
}

impl Drawn for &'static str {
    fn drawn(self) -> AnyView {
        self.into_any()
    }
}

impl Drawn for usize {
    fn drawn(self) -> AnyView {
        self.into_any()
    }
}

impl<V: Drawn> Drawn for Option<V> {
    fn drawn(self) -> AnyView {
        self.map(V::drawn).into_any()
    }
}

impl<V: Drawn> Drawn for Vec<V> {
    fn drawn(self) -> AnyView {
        self.into_iter()
            .map(V::drawn)
            .collect::<Vec<_>>()
            .into_any()
    }
}

fn part_boxed(f: Box<dyn Fn() -> AnyView + Send>) -> AnyView {
    (move || f()).into_any()
}

/// The same for words alone.
pub fn words(f: impl Fn() -> String + Send + 'static) -> AnyView {
    words_boxed(Box::new(f))
}

fn words_boxed(f: Box<dyn Fn() -> String + Send>) -> AnyView {
    (move || f()).into_any()
}

/// What a view read last: `None` until the first answer, kept until the next.
pub type Answer<T> = RwSignal<Option<T>, LocalStorage>;

/// Reads what `f` asks for, again when what it read changes. One read at a time: what is
/// chosen meanwhile is read once this one is answered.
pub fn resource<T: 'static, Fut: std::future::Future<Output = T> + 'static>(
    f: impl Fn() -> Fut + 'static,
) -> Answer<T> {
    resource_for(String::new, f)
}

/// [`resource`] of what `about` names (an item, a version): a read of something else that
/// is chosen meanwhile, or whose view goes, is dropped, so that its request ends and the
/// new one starts at once. One of the same thing, changed meanwhile, is answered first:
/// ending that too would leave a slow view without any answer while an agent writes.
pub fn resource_for<T: 'static, Fut: std::future::Future<Output = T> + 'static>(
    about: impl Fn() -> String + 'static,
    f: impl Fn() -> Fut + 'static,
) -> Answer<T> {
    let f = move || (about(), Box::pin(f()) as Fetch<T>);
    resource_boxed(Box::new(f))
}

/// A fetch's future, behind a reference.
type Fetch<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T>>>;

type Asks<T> = Box<dyn Fn() -> (String, Fetch<T>)>;

/// Not Leptos's resource: a view that reads one, woken by the same choice, asks it whether it
/// changed, which takes the mark that it is to read again. The choice was never read then.
fn resource_boxed<T: 'static>(f: Asks<T>) -> Answer<T> {
    let answer = RwSignal::new_local(None);
    let reads = Rc::new(Reads::<T>::default());
    let asks = Gone(reads.clone());
    effect(move || asks.0.ask(f()));
    leptos::task::spawn_local(async move {
        let mut on_its_way = None;
        while let Some(a) = std::future::poll_fn(|cx| reads.poll(&mut on_its_way, cx)).await {
            answer.try_set(Some(a));
        }
    });
    answer
}

/// The reads of one [`resource`].
struct Reads<T> {
    /// The question asked last, not sent yet, and what it is about.
    next: RefCell<Option<(String, Fetch<T>)>>,
    /// Wakes the loop that reads or waits for a question.
    waiting: RefCell<Option<Waker>>,
    gone: std::cell::Cell<bool>,
}

impl<T> Default for Reads<T> {
    fn default() -> Reads<T> {
        Reads {
            next: RefCell::default(),
            waiting: RefCell::default(),
            gone: Default::default(),
        }
    }
}

impl<T> Reads<T> {
    fn ask(&self, question: (String, Fetch<T>)) {
        *self.next.borrow_mut() = Some(question);
        self.wake();
    }

    fn wake(&self) {
        if let Some(w) = self.waiting.take() {
            w.wake();
        }
    }

    /// The next answer; `None` once the view is gone, which ends the read `on_its_way`.
    fn poll(
        &self,
        on_its_way: &mut Option<(String, Fetch<T>)>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<T>> {
        if self.gone.get() {
            *on_its_way = None;
            return Poll::Ready(None);
        }
        let now = on_its_way.as_ref().map(|(about, _)| about);
        let another = (self.next.borrow().as_ref()).is_some_and(|(about, _)| now != Some(about));
        if another {
            *on_its_way = self.next.take();
        }
        if let Some((_, read)) = on_its_way
            && let Poll::Ready(answer) = read.as_mut().poll(cx)
        {
            *on_its_way = None;
            return Poll::Ready(Some(answer));
        }
        *self.waiting.borrow_mut() = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Held by the effect that asks, which goes with its view: what is on its way ends.
struct Gone<T>(Rc<Reads<T>>);

impl<T> Drop for Gone<T> {
    fn drop(&mut self) {
        self.0.gone.set(true);
        self.0.next.take();
        self.0.wake();
    }
}

#[cfg(test)]
mod tests {
    use any_spawner::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};

    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::task::Wake;

    thread_local! {
        /// The tasks of this test's thread, run by hand.
        static TASKS: RefCell<Vec<(Arc<Woken>, PinnedLocalFuture<()>)>> =
            const { RefCell::new(Vec::new()) };
    }

    /// Whether a task is to be polled: as in the browser, only once it was woken.
    struct Woken(AtomicBool);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Relaxed);
        }
    }

    struct ByHand;

    impl CustomExecutor for ByHand {
        fn spawn(&self, f: PinnedFuture<()>) {
            self.spawn_local(f);
        }

        fn spawn_local(&self, f: PinnedLocalFuture<()>) {
            TASKS.with_borrow_mut(|t| t.push((Arc::new(Woken(true.into())), f)));
        }

        fn poll_local(&self) {
            // More rounds than any of these tasks needs.
            for _ in 0..20 {
                // As the browser's queue: what one task wakes comes after those woken already.
                let turn: Vec<_> = (TASKS.take().into_iter())
                    .map(|(woken, f)| (woken.0.swap(false, Relaxed), woken, f))
                    .collect();
                for (now, woken, mut f) in turn {
                    let waker = Waker::from(woken.clone());
                    if !now
                        || f.as_mut()
                            .poll(&mut Context::from_waker(&waker))
                            .is_pending()
                    {
                        TASKS.with_borrow_mut(|t| t.push((woken, f)));
                    }
                }
            }
        }
    }

    /// <tyr-item id="5de498ef-9f59-45b2-971d-e81e8603c087" type="unittest">
    /// A resource reads what is chosen when it starts, also when a memo it follows changed since
    /// it was made, and sends one question for it.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_resource_reads_the_choice_made_as_it_opens() {
        let _ = Executor::init_custom_executor(ByHand);
        Owner::new().with(|| {
            let chosen = RwSignal::new(None::<u32>);
            let read = memo(move || chosen.get());
            let sent = Rc::new(RefCell::new(Vec::new()));
            let log = sent.clone();
            let r = resource(move || {
                let (c, log) = (read.get(), log.clone());
                async move {
                    log.borrow_mut().push(c);
                    c
                }
            });
            chosen.set(Some(7));
            Executor::poll_local();
            assert_eq!(r.get_untracked(), Some(Some(7)));
            assert_eq!(*sent.borrow(), [Some(7)]);
            chosen.set(Some(8));
            Executor::poll_local();
            assert_eq!(r.get_untracked(), Some(Some(8)));
            assert_eq!(*sent.borrow(), [Some(7), Some(8)]);
        });
    }

    /// <tyr-item id="b1c4e8f2-6a0d-4d53-9e71-2f8c5a7d3b96" type="unittest">
    /// A view that follows the answer and, through a memo, the choice, as Document does, does not
    /// take the question away as it looks whether the answer changed: what is chosen is read.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_view_following_the_choice_too_is_answered() {
        let _ = Executor::init_custom_executor(ByHand);
        Owner::new().with(|| {
            let chosen = RwSignal::new(1);
            let read = move || {
                let c = chosen.get();
                async move { c }
            };
            let answers = [
                resource(read),
                resource_for(move || chosen.get().to_string(), read),
            ];
            // Woken by the choice through a memo, it looks whether the answer changed.
            let large = memo(move || chosen.get() > 100);
            effect(move || {
                let _ = (answers.map(|r| r.get()), large.get());
            });
            for c in 1..4 {
                chosen.set(c);
                Executor::poll_local();
                assert_eq!(answers.map(|r| r.get_untracked()), [Some(c), Some(c)]);
            }
        });
    }

    /// A read that is answered by hand, and says when it is sent and dropped.
    #[derive(Clone, Default)]
    struct Reading(
        Rc<RefCell<Vec<(&'static str, String)>>>,
        Rc<RefCell<String>>,
        Rc<RefCell<Vec<Waker>>>,
    );

    impl Reading {
        fn read(&self, what: String) -> impl Future<Output = String> + use<> {
            struct Dropped(Reading, String);
            impl Drop for Dropped {
                fn drop(&mut self) {
                    self.0.log("ended", &self.1);
                }
            }
            let me = self.clone();
            async move {
                me.log("sent", &what);
                let ends = Dropped(me.clone(), what);
                std::future::poll_fn(|cx| {
                    me.2.borrow_mut().push(cx.waker().clone());
                    match *me.1.borrow() == ends.1 {
                        true => Poll::Ready(()),
                        false => Poll::Pending,
                    }
                })
                .await;
                let answer = ends.1.clone();
                std::mem::forget(ends);
                answer
            }
        }

        fn log(&self, how: &'static str, what: &str) {
            self.0.borrow_mut().push((how, what.to_string()));
        }

        /// Answer `what`, and what went on since the last look.
        fn answer(&self, what: &str) -> Vec<String> {
            *self.1.borrow_mut() = what.to_string();
            if !what.is_empty() {
                self.2.take().into_iter().for_each(Waker::wake);
            }
            Executor::poll_local();
            let log = self.0.take();
            log.iter().map(|(how, w)| format!("{how} {w}")).collect()
        }
    }

    /// <tyr-item id="53909876-e067-4c2b-9378-a6606d671025" type="unittest">
    /// A view that reads another item ends the read of the one before and asks for the new one
    /// at once; the same item changed is read again after its answer, so that a slow view is
    /// answered while changes go on; a view closed ends its read. What the view shows stays
    /// until the answer.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_choice_ends_the_read_before() {
        let _ = Executor::init_custom_executor(ByHand);
        let reading = Reading::default();
        let owner = Owner::new();
        let (item, rev, r) = owner.with(|| {
            let (item, rev) = (RwSignal::new("A"), RwSignal::new(1));
            let log = reading.clone();
            let read = move || log.read(format!("{}{}", item.get(), rev.get()));
            (
                item,
                rev,
                resource_for(move || item.get().to_string(), read),
            )
        });
        assert_eq!(reading.answer(""), ["sent A1"]);
        assert_eq!(reading.answer("A1"), Vec::<String>::new());
        assert_eq!(r.get_untracked().as_deref(), Some("A1"));

        item.set("B");
        assert_eq!(reading.answer(""), ["sent B1"]);
        item.set("C");
        assert_eq!(reading.answer(""), ["ended B1", "sent C1"]);
        assert_eq!(r.get_untracked().as_deref(), Some("A1"));
        assert_eq!(reading.answer("C1"), Vec::<String>::new());
        assert_eq!(r.get_untracked().as_deref(), Some("C1"));

        rev.set(2);
        assert_eq!(reading.answer(""), ["sent C2"]);
        rev.set(3);
        rev.set(4);
        assert_eq!(reading.answer(""), Vec::<String>::new());
        assert_eq!(reading.answer("C2"), ["sent C4"]);
        assert_eq!(r.get_untracked().as_deref(), Some("C2"));
        assert_eq!(reading.answer("C4"), Vec::<String>::new());
        assert_eq!(r.get_untracked().as_deref(), Some("C4"));

        item.set("D");
        assert_eq!(reading.answer(""), ["sent D4"]);
        owner.cleanup();
        assert_eq!(reading.answer(""), ["ended D4"]);
    }

    /// <tyr-item id="54ea9417-bc53-4a41-87c4-f8cb6571da1e" type="unittest">
    /// The browser app stays small to send: no view draws a part that changes by a closure
    /// written in it (`{move || …}`), which Leptos copies its drawing for, but through `part`;
    /// and every file takes the app's prelude, whose lists are drawn by one copy. A closure
    /// with a name (`{title}`) is not seen here.
    /// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
    /// </tyr-item>
    #[test]
    fn parts_are_drawn_by_one_copy() {
        // In a view a closure stands alone between braces, after no `=` of an attribute and
        // no `|`, whose block gives a closure back.
        let own = |code: &str| {
            let starts = code.match_indices('{').filter(|(at, _)| {
                let inside = code[at + 1..].trim_start_matches([' ', '\n', '(']);
                let line = code[..*at].rsplit('\n').next().unwrap_or_default();
                (inside.starts_with("move ||") || inside.starts_with("||"))
                    && !code[..*at].trim_end().ends_with(['=', '|'])
                    && !line.trim_start().starts_with("//")
            });
            starts.count()
        };
        assert_eq!(own("<p class={move || a()}>{move || b()}</p>"), 1);
        assert_eq!(
            own("{ move || a()}{\n  (move || b())}{|| c()}{part(move || d())}"),
            3
        );

        let mut found = Vec::new();
        for (name, code) in crate::sources::app() {
            if !["effects.rs", "prelude.rs"].contains(&&*name)
                && (own(&code) > 0 || code.contains("leptos::prelude"))
            {
                found.push(name);
            }
        }
        assert!(
            found.is_empty(),
            "`{{part(move || …)}}` in place of `{{move || …}}`, and `use crate::prelude::*`: {found:?}"
        );
    }

    /// <tyr-item id="5c4e2827-2da5-4f63-ac46-86410a75ca3d" type="unittest">
    /// The browser app sorts through the one copy of the sort (`tyr_core::sort`): none of its
    /// code calls a slice's own, which the standard library copies for every type.
    /// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sorts_go_through_one_copy() {
        let own = |line: &&str| {
            let called = |rest: &str| {
                let name = rest.split(['(', ':']).next().unwrap_or_default();
                let kinds = ["", "_by", "_by_key", "_by_cached_key"];
                kinds.contains(&name.strip_prefix("_unstable").unwrap_or(name))
                    && rest.len() > name.len()
            };
            !line.trim_start().starts_with("//") && line.split(".sort").skip(1).any(called)
        };
        for line in [
            "v.sort();",
            "a.b.sort_by_key(|x| x.0);",
            "v.sort_unstable_by(f)",
        ] {
            assert!(own(&line), "{line}");
        }
        for line in [
            "// v.sort()",
            "sort::plain(&mut v)",
            "r.sort = x(1);",
            "v.sorted()",
        ] {
            assert!(!own(&line), "{line}");
        }
        let mut found = Vec::new();
        for (name, code) in crate::sources::app() {
            let lines = code.lines().filter(own);
            found.extend(lines.map(|l| format!("{name}: {}", l.trim())));
        }
        assert!(found.is_empty(), "`crate::sort` in place of: {found:#?}");
    }
}
