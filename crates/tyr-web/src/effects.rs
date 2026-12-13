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

/// `LocalResource::new(f)`: a copy of its machinery per value type, not per closure.
pub fn resource<T: 'static, Fut: std::future::Future<Output = T> + 'static>(
    f: impl Fn() -> Fut + 'static,
) -> LocalResource<T> {
    resource_rc(std::rc::Rc::new(move || Box::pin(f()) as Fetch<T>))
}

/// A fetch's future, behind a reference.
type Fetch<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T>>>;

fn resource_rc<T: 'static>(f: std::rc::Rc<dyn Fn() -> Fetch<T>>) -> LocalResource<T> {
    LocalResource::new(move || f())
}
