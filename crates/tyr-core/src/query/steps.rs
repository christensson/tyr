//! The limit on what a query may take (SW-LIST-2): lists inside lists multiply, so that a
//! short query can keep a processor busy for minutes. What is counted is each element that
//! `exists`, `all`, `filter` or `map` looks at, over all the items of one query: the same
//! number, and so the same verdict of `check`, on every machine. Never a time.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use crate::{Error, ErrorKind};

/// The steps a query may take whatever it is asked over: some seconds.
const A_QUERY: u64 = 10_000_000;
/// And for each item asked.
const AN_ITEM: u64 = 1_000;
/// The steps of one hole of a derived field, for one item. Not counted over the items: they
/// are shared out over threads, and what is derived never depends on another item.
const A_VALUE: u64 = 100_000;

/// After how many steps an evaluation looks whether its read is to stop.
const LOOK_EVERY: u64 = 1_000;

/// How the refusal starts, by which [`refused`] knows it.
const TOO_MANY: &str = "the query takes too many steps";

/// The steps left to one query or value, given to each evaluation of it.
pub(super) struct Steps {
    limit: u64,
    // One thread evaluates: a load and a store, as cheap as a plain number.
    left: AtomicU64,
    tripped: AtomicBool,
}

impl Steps {
    /// For a query over `items` items or documents.
    pub(super) fn of_query(items: usize) -> Steps {
        Steps::new(A_QUERY + AN_ITEM * items as u64)
    }

    /// For one value.
    pub(super) fn of_value() -> Steps {
        Steps::new(A_VALUE)
    }

    fn new(limit: u64) -> Steps {
        #[cfg(test)]
        let limit = tests::LIMIT.with(std::cell::Cell::get).unwrap_or(limit);
        Steps {
            limit,
            left: AtomicU64::new(limit),
            tripped: AtomicBool::new(false),
        }
    }

    /// Why the query is refused.
    pub(super) fn refusal(&self) -> Error {
        Error {
            kind: ErrorKind::InvalidInput,
            message: format!("{TOO_MANY} {}", self.why()),
        }
    }

    /// The limit, and what goes past it. A read that is to stop ends here instead, after cel
    /// returned.
    pub(super) fn why(&self) -> String {
        if !self.tripped.load(Relaxed) {
            crate::stop::here();
        }
        debug_assert!(self.tripped.load(Relaxed));
        format!("(over {}): lists inside lists multiply", words(self.limit))
    }
}

impl cel::Interrupt for Steps {
    fn is_interrupted(&self) -> bool {
        match self.left.load(Relaxed) {
            0 => {
                self.tripped.store(true, Relaxed);
                true
            }
            // A look at every step would cost more than the step.
            n if n.is_multiple_of(LOOK_EVERY) && crate::stop::asked() => true,
            n => {
                self.left.store(n - 1, Relaxed);
                false
            }
        }
    }
}

/// Whether `e` refuses a query for its steps.
pub(crate) fn refused(e: &Error) -> bool {
    e.message.starts_with(TOO_MANY)
}

/// `n` as people read it: `10.1 million`, `100,000`.
fn words(n: u64) -> String {
    match n {
        1_000_000.. => format!("{}.{} million", n / 1_000_000, n % 1_000_000 / 100_000),
        1_000.. => format!("{},{:03}", n / 1_000, n % 1_000),
        _ => n.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;

    use super::words;
    use crate::api::coverage::{CoverageArgs, run as coverage};
    use crate::api::events::{EventsArgs, run as events};
    use crate::api::list::{ListArgs, list};
    use crate::api::{Access, Workspace};

    thread_local! {
        /// The limit in place of the real ones on this thread, small enough for a test.
        pub(super) static LIMIT: Cell<Option<u64>> = const { Cell::new(None) };
    }

    /// What `f` gives with a limit of `n` steps for each query and value.
    pub(crate) fn limited<T>(n: u64, f: impl FnOnce() -> T) -> T {
        struct Back(Option<u64>);
        impl Drop for Back {
            fn drop(&mut self) {
                LIMIT.set(self.0);
            }
        }
        let _back = Back(LIMIT.replace(Some(n)));
        f()
    }

    /// Asks 110 steps of an item, and is true of none.
    const LOOPS: &str =
        "[1,2,3,4,5,6,7,8,9,10].exists(a, [1,2,3,4,5,6,7,8,9,10].exists(b, a * b == 0))";

    /// Three requirements, none tested, in `r.md` with `text` before them; the model asks
    /// for a test except of what `except` matches, runs leave out what `out` matches, and a
    /// field `n` is derived by `hole`.
    fn project(text: &str, except: &str, out: &str, hole: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = format!(
            concat!(
                "files:\n  - {{name: markdown, tags: hidden}}\n",
                "items:\n  - name: req\n    fields: [{{name: n, derive: '{{{hole}}}'}}]\n",
                "  - name: test\n",
                "links:\n  - name: verifies\n    from: test\n    to: req\n",
                "    require_incoming: {{severity: warn, except: [{{items: '{except}', reason: R.}}]}}\n",
                "event_sources:\n  - {{name: run, default_event: result}}\n",
                "events:\n  - name: result\n    targets: test\n",
                "    fields: [{{name: status, type: {{type: enum, values: [passed, failed]}}}}]\n",
                "    outcome: {{field: status, pass: [passed], fail: [failed], through: verifies}}\n",
                "    out_of_scope:\n      - {{items: '{out}', reason: O.}}\n",
            ),
            hole = hole,
            except = except,
            out = out,
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let mut doc = format!("# R\n\n{text}\n\n");
        for n in 1..=3 {
            doc += &format!(
                "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\nR{n}\n</tyr-item>\n\n"
            );
        }
        // A test that ran and is linked to none of them.
        let test = "00000009-0000-4000-8000-000000000000";
        doc += &format!("<tyr-item id=\"{test}\" type=\"test\">\nT\n</tyr-item>\n");
        std::fs::write(d.path().join("r.md"), doc).unwrap();
        let log = format!(
            "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{test}\" status=\"passed\"/>\n"
        );
        std::fs::write(d.path().join("run.log"), log).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        (d, ws)
    }

    /// The findings of `check` as `CODE: MESSAGE`, but for the links and items missing.
    fn found(ws: &mut Workspace) -> Vec<String> {
        let r = crate::api::check::run(ws, &Default::default()).unwrap();
        (r.diagnostics.iter().flatten())
            .filter(|d| !d.code.as_str().starts_with("missing-"))
            .map(|d| format!("{}: {}", d.code.as_str(), d.message))
            .collect()
    }

    /// <tyr-item id="bf09abeb-d4da-44d4-8191-5f0dab4d7a3d" type="unittest">
    /// A query is answered with exactly the steps it takes and refused as invalid input
    /// with one less, saying how many it may take and what takes them; the steps count over
    /// all the items asked, and over all the documents; the limit grows with them. An `||`
    /// beside the loop doesn't turn the refusal into an answer.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_query_is_refused_past_its_steps() {
        let ask = |n: u64, q: &str, ty: &str| {
            let (_d, ws) = project("", "false", "false", "1");
            let args = ListArgs {
                query: Some(q.into()),
                types: vec![ty.into()],
                ..ListArgs::default()
            };
            limited(n, || list(&ws, &args)).map(|r| r.items.len())
        };
        assert_eq!(ask(330, LOOPS, "req").unwrap(), 0);
        let e = ask(329, LOOPS, "req").unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput);
        assert_eq!(
            e.message,
            "the query takes too many steps (over 329): lists inside lists multiply"
        );
        assert!(ask(329, &format!("{LOOPS} || true"), "req").is_err());
        assert_eq!(ask(110, LOOPS, "tyr-doc").unwrap(), 0);
        let e = ask(109, LOOPS, "tyr-doc").unwrap_err();
        assert!(e.message.contains("(over 109)"), "{}", e.message);

        let limit = |items| words(super::Steps::of_query(items).limit);
        assert_eq!(limit(100), "10.1 million");
        assert_eq!(limit(100_000), "110.0 million");
        assert_eq!(words(super::Steps::of_value().limit), "100,000");
    }

    /// <tyr-item id="b6ccf372-a0a8-435e-93ab-f607921443e7" type="unittest">
    /// Where a query is not typed by the one who reads the answer, one refused for its steps
    /// is told by `check`, and is no answer about any item: a `<tyr-query>` of a document,
    /// the `except` of a link rule, which then excuses nothing (`coverage` counts every
    /// item), an `out_of_scope` rule, also by `events`, which then leaves nothing out, and
    /// a derived field, which has no value. With the steps they take, each is answered.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refused_query_is_told_and_decides_nothing() {
        let why = "the query takes too many steps (over 100): lists inside lists multiply";
        let none = format!("!{LOOPS}");
        let list = format!("<tyr-list>\n<tyr-query q=\"{LOOPS}\"/>\n</tyr-list>");
        let (_d, mut ws) = project(&list, "false", "false", "1");
        assert_eq!(
            limited(100, || found(&mut ws)),
            [format!("invalid-query: <tyr-query q='{LOOPS}'>: {why}")]
        );

        let excepted = |ws: &Workspace| {
            let c = coverage(ws, &CoverageArgs::default()).unwrap();
            (c.rules[0].total, c.rules[0].excepted())
        };
        let (_d, mut ws) = project("", &none, "false", "1");
        let told = limited(100, || found(&mut ws));
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("invalid-query: links 'verifies': require_incoming: except"));
        assert!(told[0].ends_with(why), "{told:?}");
        assert_eq!(limited(100, || excepted(&ws)), (3, 0));
        assert_eq!(excepted(&ws), (0, 3));

        let run = |ws: &Workspace| {
            let args = EventsArgs {
                paths: vec!["run.log".into()],
                ..Default::default()
            };
            let r = events(ws, &args).unwrap();
            let out = (r.types[0].through[0].items.iter())
                .filter(|i| i.out_of_scope.is_some())
                .count();
            let told: Vec<String> = r.diagnostics.iter().map(|d| d.message.clone()).collect();
            (out, told)
        };
        let (_d, mut ws) = project("", "false", &none, "1");
        let m =
            format!("events 'result': out_of_scope (a): items: {why}; the rule excuses nothing");
        assert_eq!(
            limited(100, || found(&mut ws)),
            [format!("invalid-query: {m}")]
        );
        assert_eq!(limited(100, || run(&ws)), (0, vec![m]));
        assert_eq!(run(&ws), (3, vec![]));

        let (_d, mut ws) = limited(100, || project("", "false", "false", LOOPS));
        assert!(ws.project().items[0].fields.is_empty());
        let told = found(&mut ws);
        assert_eq!(told.len(), 3, "{told:?}");
        assert!(told[0].starts_with("derive-failed: "), "{told:?}");
        assert!(
            told[0].contains("it takes too many steps (over 100): lists inside lists multiply"),
            "{told:?}"
        );
        let (_d, ws) = project("", "false", "false", LOOPS);
        assert_eq!(ws.project().items[0].fields["n"], serde_json::json!(false));
    }
}
