//! The projects that use this one, a row each, on its first page: asked for some at a time once
//! the page has its own numbers, which never wait for them.

use tyr_core::api::how_far::{Using, UsingRow, in_order};

use super::*;
use crate::latest::{Latest, Question};

/// How many rows are shown before the rest is asked for.
const FIRST: usize = 10;
/// How long after a change they are asked for again, in ms: a change of this project is one of
/// each that uses it, told one after another.
const REST: i32 = 500;

/// What is shown of the projects that use `project`.
#[derive(Clone, Default, PartialEq)]
struct Shown {
    project: String,
    total: usize,
    rows: Vec<UsingRow>,
    /// All were counted: from then on they stay as they are until all are counted again.
    whole: bool,
    /// Why they could not be asked for last.
    failed: Option<String>,
}

impl Shown {
    /// `got`, all the rows answered so far of `total`, `whole` when no more come.
    fn take(&mut self, project: &str, total: usize, got: &[UsingRow], whole: bool) {
        let new = self.project != project;
        if !whole && self.whole && !new {
            return;
        }
        let mut rows = got.to_vec();
        if whole {
            in_order(&mut rows);
        }
        *self = Shown {
            project: project.to_string(),
            total,
            rows,
            whole,
            failed: None,
        };
    }

    fn fail(&mut self, project: &str, why: String) {
        if self.project != project {
            *self = Shown::default();
            self.project = project.to_string();
        }
        self.failed = Some(why);
    }
}

/// Asks for the rows after `got`, then for those after them.
fn ask(asks: Latest, shown: RwSignal<Shown>, project: String, got: Vec<UsingRow>, wait: i32) {
    let (p, from) = (project.clone(), got.len());
    let question =
        Question::new(async move { api::read(&p, "users", json!({"from": from})).await });
    let more = asks.clone();
    asks.ask(wait, question, move |a| {
        let using = a.map_err(|e| e.message);
        let using = using.and_then(|v| Using::read(&v).ok_or_else(|| UNREADABLE.to_string()));
        let mut got = got;
        match using {
            Err(why) => shown.update(|s| s.fail(&project, why)),
            Ok(u) => {
                got.extend(u.rows);
                shown.update(|s| s.take(&project, u.total, &got, u.next.is_none()));
                if u.next.is_some() {
                    ask(more, shown, project, got, 0);
                }
            }
        }
    });
}

/// `ready`: the page has its own numbers.
pub(super) fn using(ready: Signal<bool>) -> AnyView {
    let s = store();
    let asks = Latest::of_view();
    let shown = RwSignal::new(Shown::default());
    let project = memo(move || s.route.with(|r| r.project.clone()));
    crate::effects::effect(move || {
        s.served_told.track();
        let p = project.get();
        if !ready.get() {
            return asks.forget();
        }
        let first = shown.with_untracked(|s| s.project != p);
        let wait = if first { 0 } else { REST };
        ask(asks.clone(), shown, p, Vec::new(), wait);
    });
    // The project whose rows are all shown.
    let all = RwSignal::new(None::<String>);
    part(move || {
        let s = shown.get();
        let p = project.get();
        if s.project != p || (s.total == 0 && s.failed.is_none()) {
            return None;
        }
        let n = s.rows.len();
        let open = all.get().as_deref() == Some(p.as_str());
        let drawn = if open { n } else { n.min(FIRST) };
        let rows = s.rows[..drawn].iter().map(row).collect_view();
        let counting = (!s.whole && s.total > 0).then(|| {
            view! { <p class="muted" role="status">{format!("Counted {n} of {}…", s.total)}</p> }
        });
        let more = (s.whole && drawn < n).then(|| {
            view! {
                <button class="sm" on:click=move |_| {
                    all.set(Some(project.get_untracked()));
                    // This button goes: the keyboard goes on in the rows.
                    crate::keyboard::after(&[".using a"]);
                }>{format!("Show all {n}")}</button>
            }
        });
        let failed =
            (s.failed).map(|e| view! { <p class="error-text">{crate::shell::said(&e)}</p> });
        Some(view! {
            <section class="using">
                <h3>"Projects that use this one"</h3>
                {failed}
                <ul>{rows}</ul>
                {counting}{more}
            </section>
        })
    })
}

/// A project's name, which leads to its own first page, and how far it is.
fn row(r: &UsingRow) -> AnyView {
    let to = Route {
        project: r.id.clone(),
        ..Route::default()
    };
    let said = match &r.said {
        Ok(row) => parts(row, &r.id, " ·"),
        Err(why) => vec![view! { <span class="warn">{why.clone()}</span> }.into_any()],
    };
    let id = (r.name != r.id).then(|| view! { <span class="muted mono">{r.id.clone()}</span> });
    view! { <li><div class="name">{link(r.name.clone(), "", to)}{id}</div><div>{said}</div></li> }
        .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::how_far::Row;

    /// <tyr-item id="5ab32b31-3a8c-49c1-aac7-84217c0dd4ab" type="unittest">
    /// The rows come as they are counted, in the order given; once all are there, those not
    /// known and with errors come first. Asked for again after a change, the older rows stay
    /// until all are counted anew, and another project's are never taken for this one's. What
    /// went wrong is said beside the rows there are.
    /// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_stay_until_all_are_counted_again() {
        let row = |id: &str, known: bool| UsingRow {
            id: id.into(),
            name: id.into(),
            said: known
                .then(|| Row { parts: Vec::new() })
                .ok_or_else(|| "gone".into()),
        };
        let ids = |s: &Shown| -> Vec<String> { s.rows.iter().map(|r| r.id.clone()).collect() };
        let (a, b, c) = (row("a", true), row("b", true), row("c", false));
        let mut s = Shown::default();
        s.take("p", 3, &[a.clone(), b.clone()], false);
        assert_eq!((ids(&s), s.whole), (vec!["a".into(), "b".into()], false));
        s.take("p", 3, &[a.clone(), b.clone(), c.clone()], true);
        assert_eq!(
            (ids(&s), s.whole),
            (vec!["c".into(), "a".into(), "b".into()], true)
        );
        let was = s.clone();
        s.take("p", 2, std::slice::from_ref(&a), false);
        assert!(s == was, "half of the new rows in place of all");
        s.fail("p", "no answer".into());
        assert_eq!((ids(&s).len(), s.failed.as_deref()), (3, Some("no answer")));
        s.take("p", 2, &[a.clone(), b.clone()], true);
        assert_eq!(
            (ids(&s), s.total, s.failed.clone()),
            (vec!["a".into(), "b".into()], 2, None)
        );
        s.fail("q", "no answer".into());
        assert!(s.rows.is_empty() && s.project == "q");
        s.take("p", 3, std::slice::from_ref(&c), false);
        assert_eq!((ids(&s), s.whole), (vec!["c".into()], false));
    }

    /// <tyr-item id="026408d6-f685-4f18-b52a-9573c59574fd" type="unittest">
    /// The projects are asked for only once the page has its own numbers, through `Latest`, so
    /// that leaving the page or a later change ends the question on its way.
    /// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_page_never_waits_for_them() {
        let code = include_str!("using.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let asks = code.find("ask(asks.clone(), shown").unwrap();
        assert!(code[..asks].contains("if !ready.get() {\n            return asks.forget();"));
        assert!(code.contains("let asks = Latest::of_view();"));
        assert_eq!(code.matches("api::read(").count(), 1);
        let page = include_str!("../overview.rs");
        let page = &page[page.find("let ready = memo").unwrap()..];
        assert!(page.starts_with("let ready = memo(move || answer.with("));
    }
}
