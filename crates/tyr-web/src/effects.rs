//! Effects and memos through one copy of Leptos's machinery each. `Effect::new` and
//! `Memo::new` copy their scheduling code into the wasm for every closure they are given
//! (about 1 KB each, over 60 effects and 80 memos); these take the closure behind a
//! reference, so that the copy is made once (for an effect) or once per value type (for
//! a memo); likewise a resource. They run as `Effect::new`, `Memo::new` and
//! `LocalResource::new` do.

use std::sync::Arc;

use leptos::prelude::*;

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
/// drawing (2.5 to 4 KB) for every such closure; here once for all. What `f` gives is an
/// `AnyView`, or an `Option` of one: another type is a copy of its own again.
pub fn part<V: IntoAny + 'static>(f: impl Fn() -> V + Send + 'static) -> AnyView {
    part_boxed(Box::new(move || f().into_any()))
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

/// `LocalResource::new(f)`: a copy of its machinery per value type, not per closure. One
/// read at a time: what is chosen meanwhile is read once this one is answered.
pub fn resource<T: 'static, Fut: std::future::Future<Output = T> + 'static>(
    f: impl Fn() -> Fut + 'static,
) -> LocalResource<T> {
    resource_rc(std::rc::Rc::new(move || Box::pin(f()) as Fetch<T>))
}

/// A fetch's future, behind a reference.
type Fetch<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T>>>;

fn resource_rc<T: 'static>(f: std::rc::Rc<dyn Fn() -> Fetch<T>>) -> LocalResource<T> {
    let read = LocalResource::new(move || f());
    // Leptos asks at once and starts a moment later. A memo that changed in between made it
    // send the old question and never the new one. Asked again before it starts, it drops
    // the first question unsent.
    read.refetch();
    read
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::task::{Context, Waker};

    use any_spawner::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};

    use super::*;

    thread_local! {
        /// The tasks of this test's thread, run by hand.
        static TASKS: RefCell<Vec<PinnedLocalFuture<()>>> = const { RefCell::new(Vec::new()) };
    }

    struct ByHand;

    impl CustomExecutor for ByHand {
        fn spawn(&self, f: PinnedFuture<()>) {
            self.spawn_local(f);
        }

        fn spawn_local(&self, f: PinnedLocalFuture<()>) {
            TASKS.with_borrow_mut(|t| t.push(f));
        }

        fn poll_local(&self) {
            // More rounds than any of these tasks needs.
            for _ in 0..20 {
                for mut f in TASKS.take() {
                    if (f.as_mut().poll(&mut Context::from_waker(Waker::noop()))).is_pending() {
                        TASKS.with_borrow_mut(|t| t.push(f));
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
}
