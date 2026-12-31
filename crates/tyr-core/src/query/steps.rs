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

/// And of a value.
pub(super) const TOO_MANY_OF_A_VALUE: &str = "it takes too many steps";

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
        Error::new(
            ErrorKind::InvalidInput,
            format!("{TOO_MANY} {}", self.why()),
        )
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

/// Whether `e` refuses a value for its steps.
pub(crate) fn refused_value(e: &str) -> bool {
    e.starts_with(TOO_MANY_OF_A_VALUE)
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
    use crate::exceptions::excepted;
    use crate::graph::ItemRef;
    use crate::model::Exception;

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

    /// <tyr-item id="03170712-1a47-4a02-8ed9-bb4c90460cc8" type="unittest">
    /// A selection with a query refused for its steps is not known: `selected`, and a
    /// `!selected` that would match all, is refused with the reason, also where the type is
    /// computed, and an `out_of_scope` rule that asks it excuses nothing; `check` and `events`
    /// tell it at the query, once.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refused_selection_is_not_known() {
        let not = "!selected(\"scope\")";
        let scope = format!(
            "<tyr-item id=\"0000000a-0000-4000-8000-000000000000\" type=\"scope\">\nS\n<tyr-list>\n<tyr-query q=\"{LOOPS}\"/>\n</tyr-list>\n</tyr-item>"
        );
        let (d, _) = project(&scope, "false", "false", "1");
        let model = d.path().join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        let items = "items:\n  - {name: scope, selection: true}\n";
        let text = text.replacen("items:\n", items, 1);
        let text = text.replace("'false', reason: O.", &format!("'{not}', reason: O."));
        std::fs::write(&model, text).unwrap();
        let open = || Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let query = format!(
            "<tyr-query q='{LOOPS}'>: the query takes too many steps (over 100): lists inside lists multiply"
        );
        let why = format!("the selection is not known (type 'scope'): 0000000a: {query}");
        for q in ["selected(\"scope\")", not, "!selected(\"sc\" + \"ope\")"] {
            let args = ListArgs {
                query: Some(q.into()),
                types: vec!["req".into()],
                ..ListArgs::default()
            };
            let e = limited(100, || list(&open(), &args)).unwrap_err();
            assert_eq!(e.message, why, "{q}");
        }
        let m = format!(
            "{query}; what 0000000a selects is not known, so the rules that read it leave nothing out of this run"
        );
        assert_eq!(limited(100, || run(&open())), (0, vec![m.clone()]));
        assert_eq!(run(&open()).0, 3);
        let told = limited(100, || found(&mut open()));
        assert_eq!(told, [format!("invalid-query: {query}")]);
    }

    /// <tyr-item id="66738478-9316-4351-a8d9-d7cc0125cd40" type="unittest">
    /// An exception refused for its steps over one project's items excuses none of another
    /// project's either, for which it was answered, and the next exception still may.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_exception_refused_for_one_project_excuses_nothing() {
        let d = tempfile::tempdir().unwrap();
        let write = |dir: &str, rest: &str, items: usize| {
            let dir = d.path().join(dir);
            std::fs::create_dir(&dir).unwrap();
            let model = format!(
                "id: demo/{}\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n{rest}",
                dir.file_name().unwrap().display()
            );
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
            let doc: String = (1..=items)
                .map(|n| {
                    format!("<tyr-item id=\"{n:08x}-0000-4000-8000-{items:012x}\" type=\"req\">\nR\n</tyr-item>\n\n")
                })
                .collect();
            std::fs::write(dir.join("r.md"), doc).unwrap();
        };
        write("lib", "", 3);
        let more = concat!(
            "links:\n  - {name: uses, from: req, to: [req, \"demo/lib:req\"]}\n",
            "externals:\n  - {id: demo/lib, path: ../lib}\n",
        );
        write("main", more, 1);
        let ws = Workspace::open(&d.path().join("main"), Access::ReadOnly).unwrap();
        let rule = (0, &ws.project().model.links[0], true);
        let snap = ws.snapshot();
        let w = snap.world();
        let subjects: Vec<ItemRef> = (0..2)
            .flat_map(|project| {
                let n = w.member(project).unwrap().project.items.len();
                (0..n).map(move |item| ItemRef { project, item })
            })
            .collect();
        assert_eq!(subjects.len(), 4);
        let by = |items: &str| Exception {
            items: items.into(),
            reason: "R.".into(),
        };
        let except = [by(&format!("!{LOOPS}")), by("title == 'R'")];
        let count = |limit, except: &[Exception]| {
            let x = limited(limit, || excepted(&w, rule, except, &subjects));
            let of = |n| x.by.values().filter(|by| **by == n).count();
            (of(0), of(1), x.problems.len())
        };
        assert_eq!(count(330, &except), (4, 0, 0));
        assert_eq!(count(200, &except[..1]), (0, 0, 1));
        assert_eq!(count(200, &except), (0, 4, 1));
    }

    /// The requirements a run leaves out, and the messages of `events`.
    fn run(ws: &Workspace) -> (usize, Vec<String>) {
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

    /// <tyr-item id="e01a4721-54a4-4a16-afa0-5ad854a5f37d" type="unittest">
    /// An `out_of_scope` rule whose `items` or `sources` is refused for its steps is only the
    /// error it is: the results it would put out of scope of their run give no
    /// `event-out-of-scope`, and an outdated pass that it would excuse stays one.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refused_rule_says_nothing_of_a_result() {
        let none = format!("!{LOOPS}");
        let test = concat!(
            "<tyr-item id=\"00000008-0000-4000-8000-000000000000\" type=\"test\">\nT\n",
            "<tyr-link type=\"verifies\" target=\"00000001-0000-4000-8000-000000000000\" ",
            "reviewed=\"v2:sha256:0123456789abcdef\"/>\n</tyr-item>",
        );
        for (items, sources) in [("true", none.as_str()), (none.as_str(), "true")] {
            let out = format!("{items}', sources: '{sources}");
            let (d, _) = project(test, "false", &out, "1");
            let model = d.path().join("tyr-model.yaml");
            let text = std::fs::read_to_string(&model).unwrap();
            let text = text.replace("    to: req\n", "    to: req\n    review: true\n");
            std::fs::write(&model, text).unwrap();
            let log = concat!(
                "<tyr-event-source type=\"run\"/>\n",
                "<tyr-event target=\"00000008-0000-4000-8000-000000000000\" status=\"passed\"/>\n",
            );
            std::fs::write(d.path().join("run.log"), log).unwrap();
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let judged = || {
                let args = EventsArgs {
                    paths: vec!["run.log".into()],
                    strict: true,
                    ..Default::default()
                };
                let r = events(&ws, &args).unwrap();
                let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
                let status = (r.types[0].through[0].items.iter())
                    .find(|i| i.item.title == "R1")
                    .unwrap()
                    .status;
                (r.ok, codes.join(" "), status.word())
            };
            let refused = (false, "invalid-query".to_string(), "outdated pass");
            assert_eq!(limited(100, judged), refused, "{out}");
            let answered = (false, "event-out-of-scope".to_string(), "out of scope");
            assert_eq!(judged(), answered, "{out}");
        }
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

        let excused = |ws: &Workspace| {
            let c = coverage(ws, &CoverageArgs::default()).unwrap();
            (c.rules[0].total, c.rules[0].excepted())
        };
        let (_d, mut ws) = project("", &none, "false", "1");
        let told = limited(100, || found(&mut ws));
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("invalid-query: links 'verifies': require_incoming: except"));
        assert!(told[0].ends_with(why), "{told:?}");
        assert_eq!(limited(100, || excused(&ws)), (3, 0));
        assert_eq!(excused(&ws), (0, 3));
        let (_d, mut ws) = project("", "false", &none, "1");
        let m =
            format!("events 'result': out_of_scope (a): items: {why}; the rule excuses nothing");
        assert_eq!(
            limited(100, || found(&mut ws)),
            [format!("invalid-query: {m}")]
        );
        assert_eq!(limited(100, || run(&ws)), (0, vec![m]));
        assert_eq!(run(&ws), (3, vec![]));

        // Its `sources` too, which only a run asks.
        let (_d, ws) = project("", "false", &format!("true', sources: '{none}"), "1");
        let m = "events 'result': out_of_scope (a): sources: it takes too many steps (over 100): lists inside lists multiply; the rule excuses nothing";
        assert_eq!(limited(100, || run(&ws)), (0, vec![m.into()]));
        let (out, told) = run(&ws);
        assert_eq!((out, told.len()), (3, 1), "{told:?}");
        assert!(told[0].starts_with("this run has a result of 00000009, but rule (a)"));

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
