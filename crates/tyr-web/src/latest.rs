//! One question to the server at a time, for a place that asks again before it is answered
//! (a filter typed on, a form that follows the project): only the answer to the latest
//! question is handed over, and a request a later one replaces is ended, so that the server
//! stops working on it. What is read as a view is drawn goes through
//! [`crate::effects::resource`] instead, and the answer to a write is never dropped.

use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use serde_json::Value;

use crate::api::{self, ApiError};

type Fut<A> = Pin<Box<dyn Future<Output = A>>>;

/// What the server is asked, not sent yet: [`Latest::ask`] alone sends it.
pub struct Question<A>(Fut<A>);

impl<A> Question<A> {
    pub fn new(asked: impl Future<Output = A> + 'static) -> Question<A> {
        Question(Box::pin(asked))
    }
}

impl<A: 'static> Question<A> {
    /// What `next` makes of the answer.
    pub fn map<B>(self, next: impl FnOnce(A) -> B + 'static) -> Question<B> {
        Question::new(async move { next(self.0.await) })
    }

    /// The question `next` makes of the answer, asked right after: they are one question.
    pub fn then<B>(self, next: impl FnOnce(A) -> Question<B> + 'static) -> Question<B> {
        Question::new(async move { next(self.0.await).0.await })
    }

    /// Both at once, for a place that needs two answers: they are taken together.
    pub fn and<B: 'static>(self, other: Option<Question<B>>) -> Question<(A, Option<B>)> {
        Question::new(async move {
            match other {
                Some(other) => {
                    let (a, b) = api::join(self.0, other.0).await;
                    (a, Some(b))
                }
                None => (self.0.await, None),
            }
        })
    }
}

/// The questions of one place. The answer to one reaches it only while no later one was
/// asked, [`Latest::forget`] was not called and the project it was asked of is the one shown.
#[derive(Clone, Default)]
pub struct Latest(Arc<Turns>);

#[derive(Default)]
struct Turns {
    /// The number of the question asked last.
    now: AtomicU64,
    /// Wakes the one on its way, to end.
    waiting: Mutex<Option<Waker>>,
}

impl Latest {
    /// Of the view or effect being built: forgotten when that goes.
    pub fn of_view() -> Latest {
        let l = Latest::default();
        let gone = l.clone();
        crate::prelude::on_cleanup(move || gone.forget());
        l
    }

    /// What is on its way is no longer wanted: its request ends.
    pub fn forget(&self) {
        self.0.now.fetch_add(1, Relaxed);
        let waiting = self.0.waiting.lock().ok().and_then(|mut w| w.take());
        if let Some(w) = waiting {
            w.wake();
        }
    }

    /// Ask `question` once `wait` ms have passed without another; `then` gets its answer.
    pub fn ask<A: 'static>(
        &self,
        wait: i32,
        question: Question<A>,
        then: impl FnOnce(A) + 'static,
    ) {
        leptos::task::spawn_local(self.gate(shown, sleep(wait), question, Box::new(then)));
    }

    /// [`Latest::ask`] what operation `op` gives with `args`; without them nothing is asked,
    /// and what is on its way is forgotten.
    pub fn read(
        &self,
        wait: i32,
        op: &'static str,
        args: Option<Value>,
        then: impl FnOnce(Result<Value, ApiError>) + 'static,
    ) {
        let Some(args) = args else {
            return self.forget();
        };
        let project = shown();
        let question = Question::new(async move { api::read(&project, op, args).await });
        self.ask(wait, question, then);
    }

    /// Whether what is asked now is still waited for, for the tests of a place.
    #[cfg(test)]
    pub fn asked(&self) -> impl Fn() -> bool + use<> {
        self.forget();
        let (all, mine) = (self.0.clone(), self.0.now.load(Relaxed));
        move || all.now.load(Relaxed) == mine
    }

    /// The rule, apart from the browser: `shown` is the project shown.
    fn gate<A: 'static>(
        &self,
        shown: fn() -> String,
        wait: Fut<()>,
        question: Question<A>,
        then: Box<dyn FnOnce(A)>,
    ) -> Fut<()> {
        self.forget();
        let (all, mine, project) = (self.0.clone(), self.0.now.load(Relaxed), shown());
        Box::pin(async move {
            let latest = || all.now.load(Relaxed) == mine;
            wait.await;
            if !latest() || shown() != project {
                return;
            }
            let mut asked = question.0;
            // Dropped once it is not the latest, which ends its request.
            let answer = std::future::poll_fn(|cx| {
                if !latest() {
                    return Poll::Ready(None);
                }
                if let Ok(mut w) = all.waiting.lock() {
                    *w = Some(cx.waker().clone());
                }
                asked.as_mut().poll(cx).map(Some)
            })
            .await;
            drop(asked);
            if let Some(answer) = answer
                && latest()
                && shown() == project
            {
                then(answer);
            }
        })
    }
}

fn shown() -> String {
    crate::state::store().project()
}

/// `ms` milliseconds; none at once.
fn sleep(ms: i32) -> Fut<()> {
    if ms == 0 {
        return Box::pin(std::future::ready(()));
    }
    let rested = js_sys::Promise::new(&mut |ok, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&ok, ms);
        }
    });
    Box::pin(async move {
        let _ = wasm_bindgen_futures::JsFuture::from(rested).await;
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::task::Context;

    use super::*;

    thread_local! {
        static PROJECT: Cell<&'static str> = const { Cell::new("a") };
    }

    /// Ready when told.
    #[derive(Clone, Default)]
    struct Told(Rc<Cell<bool>>);

    impl Told {
        fn now() -> Told {
            Told(Rc::new(Cell::new(true)))
        }

        fn tell(&self) {
            self.0.set(true);
        }

        fn wait(&self) -> Fut<()> {
            let told = self.clone();
            Box::pin(std::future::poll_fn(move |_| match told.0.get() {
                true => Poll::Ready(()),
                false => Poll::Pending,
            }))
        }
    }

    /// What was sent to the server and what was handed over, by the question's name.
    #[derive(Clone, Default)]
    struct Seen(Rc<RefCell<(Vec<&'static str>, Vec<&'static str>)>>);

    impl Seen {
        /// Ask `name` of `l`, answered when `answer` is told, and go on as far as it can.
        fn ask(&self, l: &Latest, wait: &Told, answer: &Told, name: &'static str) -> Fut<()> {
            let (sent, got, answer) = (self.clone(), self.clone(), answer.clone());
            let question = Question::new(async move {
                sent.0.borrow_mut().0.push(name);
                answer.wait().await;
                name
            });
            let then = Box::new(move |a| got.0.borrow_mut().1.push(a));
            let mut f = l.gate(|| PROJECT.get().into(), wait.wait(), question, then);
            let _ = step(&mut f);
            f
        }

        fn sent(&self) -> Vec<&'static str> {
            self.0.borrow().0.clone()
        }

        fn got(&self) -> Vec<&'static str> {
            self.0.borrow().1.clone()
        }
    }

    fn step(f: &mut Fut<()>) -> bool {
        f.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    }

    /// <tyr-item id="c250331c-c93b-4405-a0f7-a813125d3c35" type="unittest">
    /// Of two questions only the answer to the second is handed over, whichever comes first.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_late_answer_never_replaces_a_newer_one() {
        let (l, seen) = (Latest::default(), Seen::default());
        let (first, second) = (Told::default(), Told::default());
        let mut a = seen.ask(&l, &Told::now(), &first, "first");
        let mut b = seen.ask(&l, &Told::now(), &second, "second");
        second.tell();
        assert!(step(&mut b));
        first.tell();
        assert!(step(&mut a));
        assert_eq!(seen.sent(), ["first", "second"]);
        assert_eq!(seen.got(), ["second"]);
        // In their order too, the first is outdated when it comes.
        let (first, second) = (Told::default(), Told::default());
        let mut a = seen.ask(&l, &Told::now(), &first, "third");
        let mut b = seen.ask(&l, &Told::now(), &second, "fourth");
        first.tell();
        assert!(step(&mut a));
        assert_eq!(seen.got(), ["second"]);
        second.tell();
        assert!(step(&mut b));
        assert_eq!(seen.got(), ["second", "fourth"]);
    }

    /// <tyr-item id="f45ecdc1-e743-47db-a8de-1f720e354043" type="unittest">
    /// An answer is dropped when it was forgotten, when nothing is asked any more, when another
    /// project is shown and when the view that asked is gone.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_answer_nobody_waits_for_is_dropped() {
        // Each way to stop waiting, while the answer is on its way.
        let forget: fn(&Latest) = |l| l.forget();
        let nothing: fn(&Latest) = |l| l.read(0, "list", None, |_| unreachable!());
        let elsewhere: fn(&Latest) = |_| PROJECT.set("b");
        for (how, stop) in [
            ("forgotten", forget),
            ("nothing to ask", nothing),
            ("another project", elsewhere),
        ] {
            PROJECT.set("a");
            let (l, seen, answer) = (Latest::default(), Seen::default(), Told::default());
            let mut f = seen.ask(&l, &Told::now(), &answer, "asked");
            stop(&l);
            answer.tell();
            assert!(step(&mut f), "{how}");
            assert_eq!(seen.sent(), ["asked"], "{how}");
            assert!(seen.got().is_empty(), "{how}");
        }
        // And with the view that asked.
        PROJECT.set("a");
        let owner = crate::prelude::Owner::new();
        let l = owner.with(Latest::of_view);
        let (seen, answer) = (Seen::default(), Told::default());
        let mut f = seen.ask(&l, &Told::now(), &answer, "asked");
        owner.cleanup();
        answer.tell();
        assert!(step(&mut f));
        assert!(seen.got().is_empty());
    }

    /// <tyr-item id="0048fb55-1ff7-4481-aef4-7a59b7d17d04" type="unittest">
    /// Of the questions asked while typing goes on, the server is sent the last one alone.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_question_is_sent_once_typing_rests() {
        let (l, seen, rest) = (Latest::default(), Seen::default(), Told::default());
        let mut typed: Vec<Fut<()>> = ["r", "ri", "ris", "risk"]
            .into_iter()
            .map(|t| seen.ask(&l, &rest, &Told::now(), t))
            .collect();
        assert!(seen.sent().is_empty());
        rest.tell();
        assert!(typed.iter_mut().all(step));
        assert_eq!(seen.sent(), ["risk"]);
        assert_eq!(seen.got(), ["risk"]);
    }

    /// <tyr-item id="7772b120-cc3b-45fc-9820-b5a264261fda" type="unittest">
    /// A request that a later question replaces, that is forgotten or whose view goes is dropped
    /// at once, before its answer, which ends it at the server; one that is waited for is not.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_request_nobody_waits_for_ends() {
        PROJECT.set("a");
        /// Wakes nothing, but counts.
        struct Woken(AtomicU64);
        impl std::task::Wake for Woken {
            fn wake(self: Arc<Self>) {
                self.0.fetch_add(1, Relaxed);
            }
        }
        struct Request(Rc<Cell<bool>>);
        impl Drop for Request {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        let owner = crate::prelude::Owner::new();
        let next: fn(&Latest) = |l| {
            drop(Seen::default().ask(l, &Told::default(), &Told::default(), "next"));
        };
        for stop in [Some(next), Some(Latest::forget as fn(&Latest)), None] {
            let l = owner.with(Latest::of_view);
            let (ended, woken) = (
                Rc::new(Cell::new(false)),
                Arc::new(Woken(AtomicU64::new(0))),
            );
            let request = Request(ended.clone());
            let question = Question::new(async move {
                let _request = request;
                std::future::pending::<()>().await
            });
            let then = Box::new(|()| unreachable!());
            let mut f = l.gate(|| PROJECT.get().into(), sleep(0), question, then);
            let waker = Waker::from(woken.clone());
            assert!(
                f.as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending()
            );
            assert!(!ended.get());
            match stop {
                Some(stop) => stop(&l),
                None => owner.cleanup(),
            }
            assert_eq!(woken.0.load(Relaxed), 1);
            assert!(step(&mut f) && ended.get());
        }
        // The request ends with the one who waits for it, in the one place that sends any.
        let code = include_str!("api.rs");
        let fetch = &code[code.find("async fn fetch(").unwrap()..];
        assert!(fetch.find("set_signal(").unwrap() < fetch.find("EndsWithIt(c)").unwrap());
        assert_eq!(code.matches("fetch_with_request(").count(), 1);
    }

    /// The calls whose answer is handed over whatever was asked since, by file: read in a
    /// resource, in a queue, compared by their caller, writes, or not yet moved to [`Latest`].
    const OTHER_CALLS: &str = "\
build.rs 1
change_key.rs 3
current.rs 3
edit.rs 4
finder.rs 1
model.rs 6
pictures.rs 1
pins.rs 1
search.rs 3
shell/inspector.rs 2
shell/palette.rs 1
shell/top_bar.rs 1
splitting.rs 2
state.rs 10
state/whose.rs 1
views/check.rs 1
views/diff.rs 1
views/document.rs 2
views/impact.rs 1
views/log.rs 3
views/overview.rs 1
views/results.rs 1";

    /// `code` without what is asked in a [`Question`].
    fn without_questions(code: &str) -> String {
        let mut parts = code.split("Question::new(");
        let mut out = parts.next().unwrap_or_default().to_string();
        for p in parts {
            let mut open = 1;
            let end = p.find(|c| {
                open += i32::from(c == '(') - i32::from(c == ')');
                open == 0
            });
            out.push_str(&p[end.unwrap_or(p.len())..]);
        }
        out
    }

    /// <tyr-item id="bc16e4d8-699b-4b4c-ba99-a1befc2e7a7a" type="unittest">
    /// The calls that hand over an answer whatever was asked since are counted by file: a new
    /// one asks through `Latest`, or is counted with a reason.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_questions_go_through_latest() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (mut left, mut found) = (vec![src.clone()], Vec::new());
        while let Some(dir) = left.pop() {
            for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    left.push(path);
                    continue;
                }
                let name = path.strip_prefix(&src).unwrap().to_string_lossy();
                let name = name.replace('\\', "/");
                if !name.ends_with(".rs") || ["api.rs", "latest.rs", "writes.rs"].contains(&&*name)
                {
                    continue;
                }
                let text = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("\r\n", "\n");
                let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
                let code = without_questions(code);
                let n: usize = ["api::read(", "api::op(", "api::op_as"]
                    .iter()
                    .map(|call| code.matches(call).count())
                    .sum();
                if n > 0 {
                    found.push(format!("{name} {n}"));
                }
            }
        }
        found.sort();
        let found = found.join("\n");
        assert_eq!(
            found, OTHER_CALLS,
            "a place that asks again before it is answered asks through `Latest`; a call \
             that needs no guard, or one fewer, is counted in OTHER_CALLS:\n{found}\n"
        );
    }
}
