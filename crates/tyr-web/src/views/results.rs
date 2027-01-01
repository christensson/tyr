//! Results, the view of Check that shows a test run (ADR 0060): the lines and rows the core
//! makes of the files named, when the server started or in this tab (`files`), and what they say
//! of the item in the item pane (`item`). Nothing is judged here, and what is shown
//! says that it may be out of date from the moment something is known to have changed under it
//! until the server's next answer.

use std::sync::Arc;
use std::time::Duration;

use tyr_core::api::events::OpenRow;
use tyr_core::api::events::results::{
    LOOKING, PROJECT_CHANGED, PROJECT_UNREAD, Part, Results, Shown, Tone,
};
use tyr_core::api::how_far::Counted;

pub mod files;
pub mod item;

use super::review::rows::{ROW_H, in_sight, scrolled};
use super::*;
use crate::effects::{memo, part};
use crate::state::Store;

/// The list, a scrolling part of its own.
const LIST: &str = "#results-list";

/// The button for the selected row's place.
const COPIES: &str = ".results-foot button";

/// The place of what the windows were told of the result files, in [`asked_now`].
const TOLD: usize = 3;
/// The place of whether the project on disk can't be read.
const UNREAD: usize = 4;

/// What a question is about: the project, the files of this window, and the item, if only one is
/// asked about. An answer about anything else is not shown.
pub(super) fn about(asked: &Value) -> [&Value; 3] {
    [&asked[0], &asked[5], &asked[6]]
}

/// All that an answer depends on, as this window knows it: an answer to another question than
/// this one is out of date. A change of the project counts from when the server tells of it,
/// before its items are read.
pub(super) fn asked_now(item: Option<&Item>) -> Value {
    let s = store();
    let project = s.route.with(|r| r.project.clone());
    let (changes, unread) = (s.changes_told.get(), s.broken().is_some());
    let told = s.results_told.with(|t| t.0);
    let files = s.run_files.line.get();
    json!([project, changes, s.vcs_rev.get(), told, unread, files, item])
}

/// Why the answer to the question `asked` may be out of date `now`, and whether another one is
/// on its way. `told`: what the server said of the files last; `stale`: what it said with the
/// answer; `live`: it can tell this window of changes.
pub fn doubt(
    asked: &Value,
    now: &Value,
    told: Option<&str>,
    stale: Option<&str>,
    live: bool,
) -> (Option<String>, bool) {
    if !live {
        let why = "the server does not answer, so no change is seen";
        return (Some(why.to_string()), false);
    }
    if asked == now {
        return (stale.map(str::to_string), false);
    }
    let unread = now[UNREAD] == true;
    let why = match asked[TOLD] == now[TOLD] {
        _ if unread => PROJECT_UNREAD,
        true => PROJECT_CHANGED,
        false => told.unwrap_or(LOOKING),
    };
    (Some(why.to_string()), !unread)
}

/// The row to select in `r`, and whether its item takes the focus: `k`, the one selected, until
/// another item is focused (`moved`) that has a row; without one, the first.
pub fn settle(r: &Results, k: Option<usize>, focus: &Focus, moved: bool) -> Option<(usize, bool)> {
    let about = |k: usize| r.item_row(k).is_some_and(|i| is_on(focus, i));
    let first = || (0..r.rows.len()).find(|&n| r.rows[n].level > 0 && about(n));
    let k = k.filter(|&k| k < r.rows.len());
    match (focus, k) {
        (Focus::Id(_), Some(k)) if moved && !about(k) => Some((first().unwrap_or(k), false)),
        (_, Some(k)) => Some((k, false)),
        (Focus::Id(_), None) if first().is_some() => Some((first()?, false)),
        // Its item is not known yet.
        (Focus::Pending(_), None) => None,
        (_, None) => Some((r.nearest(0, true)?, true)),
    }
}

/// What names the item of a row in an address and to the server: its id, `PROJECT:ID` for one
/// of another project, since two projects may hold an item of one id.
fn named(i: &OpenRow) -> String {
    match &i.project {
        Some(p) => format!("{p}:{}", i.id),
        None => i.id.clone(),
    }
}

/// [`named`], this project's item as people read it, once `index` has it.
fn in_address(i: &OpenRow, index: &Index) -> String {
    let own = index.find(&i.id).filter(|_| i.project.is_none());
    own.map_or_else(|| named(i), Row::name)
}

/// Whether the focus is on the item of the row `i`: this project's by its id, another's as
/// [`named`] or by its key, `PROJECT:KEY`, as its row says it.
fn is_on(focus: &Focus, i: &OpenRow) -> bool {
    let (Focus::Id(f) | Focus::Pending(f)) = focus else {
        return false;
    };
    named(i) == *f || (i.project.is_some() && i.name == *f)
}

/// Whether the user focused another item than `ours`, the one that the results were opened on or
/// whose row was selected last: a row that is selected by itself leaves it focused.
fn chosen_since(ours: &Focus, now: &Focus) -> bool {
    *now != Focus::None && now != ours
}

/// Focuses the item of row `k`, if it is about one: with `focus`, by the name it has in the
/// address.
fn focus_item(r: &Results, k: usize, focus: fn(&Store, &str)) {
    if let Some(i) = r.item_row(k) {
        let s = store();
        focus(&s, &(s.index).with_untracked(|x| in_address(i, x)));
    }
}

/// The rows the address says a number counts, which it says once.
fn counted() -> Option<Counted> {
    let s = store();
    let mut r = s.route.get_untracked();
    let c = r.q.take()?;
    s.go_replace(r);
    Counted::read(&c)
}

/// Where the keyboard is when new results come.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyboard {
    /// Wherever: the user opens the view.
    Opens,
    /// In the view, or on nothing.
    Here,
    Elsewhere,
}

/// Whether a row that is selected by itself may focus its item, which closes the form open on the
/// item before (`writes`).
fn may_focus(keyboard: Keyboard, writes: bool) -> bool {
    !writes && keyboard != Keyboard::Elsewhere
}

/// The class of a tone, whose colours the style sheet has.
pub(super) fn class_of(t: Tone) -> &'static str {
    match t {
        Tone::Plain => "",
        Tone::Muted => "muted",
        Tone::Warn => "warn",
        Tone::Strong => "strong",
        Tone::Failed => "failed",
    }
}

/// What is shown, and which row of it is selected.
#[derive(Clone, Copy)]
struct List {
    shown: Memo<Option<Arc<Shown>>>,
    sel: RwSignal<Option<usize>>,
    /// The rows drawn.
    seen: RwSignal<(usize, usize)>,
}

impl List {
    fn count(self) -> usize {
        (self.shown)
            .try_with_untracked(|s| s.as_ref().map_or(0, |s| s.results.rows.len()))
            .unwrap_or(0)
    }

    /// The user selects row `k`: its item is focused, of whichever project. One that can't be
    /// shown is focused too: the item pane says why, and offers nothing of the item before.
    fn choose(self, k: usize) {
        let Some(shown) = self.shown.get_untracked() else {
            return;
        };
        self.sel.set(Some(k));
        focus_item(&shown.results, k, Store::focus_row);
    }

    fn step(self, down: bool) -> bool {
        let Some(shown) = self.shown.get_untracked() else {
            return false;
        };
        let k = self.sel.get_untracked().map_or(0, |k| match down {
            true => k + 1,
            false => k.saturating_sub(1),
        });
        let to = shown.results.nearest(k, down);
        to.into_iter().for_each(|k| self.choose(k));
        to.is_some()
    }

    fn look(self) {
        let n = self.count();
        let now = crate::keyboard::drawn_one(LIST).map_or((0, 0), |l| {
            in_sight(f64::from(l.scroll_top()), f64::from(l.client_height()), n)
        });
        if self.seen.try_get_untracked().is_some_and(|s| s != now) {
            self.seen.set(now);
        }
    }

    /// The selected row follows the answers and the focused item, and stays in sight.
    fn follow(self) {
        let last = StoredValue::new(None::<(Arc<Shown>, Option<Focus>)>);
        // What the address named as the view opened, then what it named as the selected row was
        // the focused item's: any other item is one that the user chose elsewhere.
        let ours = StoredValue::new(store().route.with_untracked(|r| r.item.clone()));
        // The heading to stand first in the list, once.
        let above = StoredValue::new(None::<usize>);
        crate::effects::effect(move || {
            let Some(shown) = self.shown.get() else {
                return;
            };
            let (r, focus) = (&shown.results, focus());
            let (was, focused) = last.get_value().unzip();
            let k = self.sel.get_untracked();
            // The same row in a new answer, else what stands in its place.
            let again = match (&was, k) {
                (Some(w), Some(k)) if !Arc::ptr_eq(w, &shown) => {
                    r.row_again(&w.results.rows, k).ok_or(k)
                }
                _ => k.ok_or(0),
            };
            let moved = focused.flatten().is_none_or(|f| f != focus);
            if let (Some(w), Some(k)) = (&was, k)
                && w.results.item_row(k).is_some_and(|i| is_on(&focus, i))
            {
                ours.set_value(store().route.with_untracked(|r| r.item.clone()));
            }
            let chosen = chosen_since(&focus_on(ours.get_value().as_deref()), &focus);
            last.set_value(Some((shown.clone(), Some(focus.clone()))));
            let to = match (again, was.is_some() && k.is_some()) {
                (Err(k), true) => r.nearest(k, true).map(|k| (k, true)),
                (again, _) => settle(r, again.ok(), &focus, moved),
            };
            // A number of the first page was opened: at the rows it counts, once they are there.
            let to = match (shown.none.is_some() || shown.at > 0)
                .then(counted)
                .flatten()
            {
                Some(c) => {
                    let (k, said) = r.counted(&c);
                    said.into_iter().for_each(|m| store().toast_warn(m));
                    above.set_value(k.map(|k| k.saturating_sub(1)));
                    k.map(|k| (k, true)).or(to)
                }
                None => to,
            };
            // Beside an item the user chose meanwhile no row is marked as if it were shown.
            let to = to.filter(|(_, first)| !(*first && chosen && k.is_none()));
            self.sel.set(to.map(|(k, _)| k));
            // As in the terminal UI: no form is closed and no keyboard moved from elsewhere.
            let keyboard = match was.is_none() {
                true => Keyboard::Opens,
                false if crate::keyboard::is_in(".run-results") => Keyboard::Here,
                false if crate::keyboard::nowhere() => Keyboard::Here,
                false => Keyboard::Elsewhere,
            };
            let writes = crate::keyboard::drawn_one(".edit-form").is_some();
            if let Some((k, true)) = to
                && !chosen
                && may_focus(keyboard, writes)
            {
                focus_item(r, k, Store::follow_row);
            }
        });
        // Scrolled to when another row is selected, not when the user scrolled away from it.
        let at = StoredValue::new(None::<usize>);
        crate::effects::effect(move || {
            let (k, _) = (self.sel.get(), store().panes.win.get());
            self.shown.track();
            let see = move || {
                if at.try_get_value().is_some_and(|was| was != k) {
                    at.set_value(k);
                    if let (Some(k), Some(l)) = (k, crate::keyboard::drawn_one(LIST)) {
                        let (top, high) = (l.scroll_top(), l.client_height());
                        let row = k as f64 * ROW_H;
                        let to = match above.try_update_value(Option::take).flatten() {
                            Some(head) => head as f64 * ROW_H,
                            None => scrolled(f64::from(top), f64::from(high), 0.0, row),
                        };
                        if to as i32 != top {
                            l.set_scroll_top(to as i32);
                        }
                    }
                }
                self.look();
            };
            set_timeout(see, Duration::ZERO);
        });
    }

    /// The rows in sight, at their place in a list as high as all of them.
    fn view(self) -> AnyView {
        part(move || {
            let shown = self.shown.get()?;
            let r = &shown.results;
            let n = r.rows.len();
            let to = self.seen.get().1.min(n);
            let from = self.seen.get().0.min(to);
            let rows = (from..to).map(|k| self.row(r, k)).collect_view();
            let (high, above) = (n as f64 * ROW_H, from as f64 * ROW_H);
            let place = format!("height: {high}px; padding-top: {above}px");
            Some(view! { <ul style=place>{rows}</ul> })
        })
    }

    fn row(self, r: &Results, k: usize) -> AnyView {
        let row = &r.rows[k];
        let tone = class_of(r.tone(k));
        let said = (row.line().into_iter())
            .map(|(p, t)| {
                let class = match p {
                    Part::Name => "name",
                    Part::Word => tone,
                    Part::Text => "text",
                    Part::Title => "title",
                };
                view! { <span class=class>{t.to_string()}</span> }
            })
            .collect_view();
        if row.level == 0 {
            let n = row.text.clone();
            return view! { <li class="r0"><h3>{said}</h3><span class="count">{n}</span></li> }
                .into_any();
        }
        let place =
            (row.place()).map(|p| view! { <span class="where"><bdi>{p}</bdi></span> }.into_any());
        view! {
            <li class=format!("r{}", row.level) class:active=move || self.sel.get() == Some(k)
                on:click=move |_| if selecting() { self.choose(k) }>{said}{place}</li>
        }
        .into_any()
    }

    /// The selected row, whole, with what can be done with it.
    fn foot(self) -> AnyView {
        // Not drawn again as the same is judged again: its buttons keep the keyboard.
        let row = memo(move || {
            let shown = self.shown.get()?;
            let k = self.sel.get()?;
            let r = &shown.results;
            let row = r.rows.get(k)?;
            Some((
                row.clone(),
                r.path_of(row),
                r.item_row(k).cloned().unwrap_or_default(),
            ))
        });
        part(move || {
            let (row, path, item) = row.get()?;
            if crate::keyboard::is_in(".results-foot") {
                crate::keyboard::after(&[COPIES, LIST]);
            }
            Some(foot_view(&row, path, &item))
        })
    }
}

fn foot_view(row: &OpenRow, path: Option<String>, item: &OpenRow) -> AnyView {
    let s = store();
    let (id, local) = (item.id.clone(), item.project.is_none());
    let gone = move || {
        let gone =
            local && !id.is_empty() && s.index.with(|i| i.find(&id).is_none()) && s.index_here();
        match gone {
            true => "not in the project now: ",
            false => "",
        }
    };
    let copies = path.map(|p| {
        let title = format!("Copy {p}");
        view! {
            <button class="sm" title=title on:click=move |_| crate::shell::copy(&p, "the place")>
                {icon(Icon::Copy)}"Copy the place"</button>
        }
        .into_any()
    });
    let there = (item.project.as_ref())
        .filter(|p| s.served_ids().contains(p))
        .map(|p| {
            let to = crate::shell::other_route(p, &item.id);
            crate::shell::route_chip(item.name.clone(), item.title.clone(), to)
        });
    view! {
        <div class="results-foot">
            <p>{part(gone)}{row.whole()}</p>
            {there}{copies}
        </div>
    }
    .into_any()
}

/// The files of this window in a question, with their version, and which window it is.
pub(super) fn files_asked() -> Value {
    let s = store();
    let window = s
        .hello
        .with_untracked(|h| h.as_ref().map_or(0, |h| h.window));
    let (turn, named) = s.run_files.line.get_untracked();
    let (files, head) = named.unzip();
    json!({"window": window, "turn": turn, "files": files, "head": head})
}

/// What the server says of the files shown, of the whole run or of one item.
#[derive(Clone, Copy)]
struct Answers {
    answer: Memo<Option<Answer>>,
    shown: Memo<Option<Arc<Shown>>>,
    /// Why it may be out of date, and whether another answer is on its way.
    doubts: Memo<(Option<String>, bool)>,
    /// Now and then, for how long ago it was judged.
    tick: RwSignal<u32>,
}

/// The question asked with what was answered, or why nothing was.
type Answer = Result<(Value, Arc<Shown>), String>;

pub(super) const UNREADABLE: &str = "The server's answer cannot be read: load the page again";

/// An item's id, and its project when that is another one than the project shown.
pub(super) type Item = (String, Option<String>);

/// Asks for the results of the files shown, of the item `item` alone if one is given, and again
/// with each change that may make them others.
fn answers(item: Option<Item>) -> Answers {
    let s = store();
    let of = item.clone();
    let now = memo(move || asked_now(item.as_ref()));
    // Asked once the server tells this window of changes: one made before would go unseen.
    let ready = memo(move || s.results_told.with(|t| t.0 > 0));
    let read = crate::effects::resource_for(
        move || now.with(|n| json!(about(n)).to_string()),
        move || {
            let (asked, ready, item) = (now.get(), ready.get(), of.clone());
            let p = asked[0].as_str().unwrap_or_default().to_string();
            async move {
                if !ready || p.is_empty() {
                    return None;
                }
                let mut ask = files_asked();
                if let (Some(o), Some((id, of))) = (ask.as_object_mut(), item) {
                    o.insert("item".into(), id.into());
                    o.insert("of".into(), of.into());
                }
                let r = api::read(&p, "results", ask).await;
                // With the question: what is shown while another one is asked is of this one.
                Some(r.map(|shown| json!([asked, shown])))
            }
        },
    );
    // The answer for the project, files and item shown, with its question.
    let answer = memo(move || {
        let a = read.get()??;
        let a = a.map_err(|e| e.message).and_then(|v| {
            let shown = Shown::read(&v[1]).ok_or_else(|| UNREADABLE.to_string())?;
            Ok((v[0].clone(), Arc::new(shown)))
        });
        match &a {
            Ok((asked, _)) if now.with(|n| about(n) != about(asked)) => None,
            _ => Some(a),
        }
    });
    let shown = memo(move || answer.get()?.ok().map(|(_, shown)| shown));
    let doubts = memo(move || {
        let told = s.results_told.with(|t| t.1.clone());
        answer.with(|a| match a {
            Some(Ok((asked, shown))) => now.with(|n| {
                let stale = shown.stale.as_deref();
                doubt(asked, n, told.as_deref(), stale, s.live.get())
            }),
            _ => (None, true),
        })
    });
    let tick = RwSignal::new(0u32);
    let aged = move || {
        tick.try_update(|t| *t = t.wrapping_add(1));
    };
    if let Ok(h) = set_interval_with_handle(aged, Duration::from_secs(30)) {
        on_cleanup(move || h.clear());
    }
    Answers {
        answer,
        shown,
        doubts,
        tick,
    }
}

type Lines = Vec<(Tone, String)>;

impl Answers {
    /// The lines `of` makes of the results, when they were judged, now, why they may be out of
    /// date, and whether they are judged again.
    fn lines(self, of: fn(&Results, u64, u64, Option<&str>, bool) -> Lines) -> Memo<Option<Lines>> {
        memo(move || {
            self.tick.track();
            let (why, again) = self.doubts.get();
            self.shown.with(|v| {
                let v = v.as_ref().filter(|v| v.none.is_none())?;
                let secs = (js_sys::Date::now() / 1000.0) as u64;
                Some(of(&v.results, v.at, secs, why.as_deref(), again))
            })
        })
    }

    /// What stands where there are no results: why, or that they are waited for.
    fn instead(self) -> AnyView {
        let instead = memo(move || match self.answer.get()? {
            Err(e) => Some(Err(e)),
            Ok((_, v)) => v.none.clone().map(Ok),
        });
        let said = part(move || {
            instead.get().map(|why| match why {
                Err(e) => view! { <p class="error-text">{crate::shell::said(&e)}</p> }.into_any(),
                Ok(why) => {
                    view! { <p class="muted">{crate::shell::said(&sentence(&why))}</p> }.into_any()
                }
            })
        });
        let waits = part(move || {
            let waits = self.answer.with(Option::is_none);
            waits.then(|| crate::shell::loading_block("Judging the run…"))
        });
        vec![said, waits].into_any()
    }
}

fn said_lines(lines: Lines) -> Vec<AnyView> {
    let line = |(t, l): (Tone, String)| view! { <p class=class_of(t)>{crate::shell::said(&l)}</p> };
    lines.into_iter().map(line).collect_view()
}

pub(super) fn results() -> AnyView {
    let a = answers(None);
    let shown = a.shown;
    let list = List {
        shown,
        sel: RwSignal::new(None),
        seen: RwSignal::new((0, 0)),
    };
    list.follow();
    steps_list(Persp::Check, move |down| list.step(down));
    let head = a.lines(|r, at, now, why, again| r.head(at, now, why, again, false));
    let command = memo(move || {
        shown.with(|v| {
            let r = &v.as_ref().filter(|v| v.at > 0)?.results;
            // None for the button to copy: the line beside it says why.
            r.command
                .text()
                .filter(|_| r.refused.is_none())
                .map(str::to_string)
        })
    });
    // Offered by the answer shown alone: another version is judged by its own.
    let made_on = memo(move || shown.with(|v| v.as_ref()?.results.made_on.clone()));
    view! {
        <div class="run-results" class:stale=move || a.doubts.with(|d| d.0.is_some())>
            {files::form()}
            {a.instead()}
            <div class="results-head">
                {part(move || head.get().map(said_lines))}
                {part(move || command.get().map(|c| view! {
                    <button class="sm" title="Copy the command whose output is the evidence" on:click=move |_| crate::shell::copy(&c, "the command")>
                        {icon(Icon::Copy)}"Copy the command"</button>
                }))}
                {part(move || made_on.get().map(|c| {
                    let to = c.clone();
                    view! {
                        <button class="sm" title="The run was made on this commit: judge it by the requirements, tests and model of then"
                            on:click=move |_| files::judge_at(to.clone())>{format!("Judge at {c}")}</button>
                    }
                }))}
            </div>
            // Not drawn again with the answers: the keyboard in it stays, and where it is scrolled.
            <div id="results-list" tabindex="0" role="region" aria-label="Results" on:scroll=move |_| list.look()
                on:keydown=move |e| if e.key() == "Enter" { list.sel.get_untracked().into_iter().for_each(|k| list.choose(k)) }>{list.view()}</div>
            {list.foot()}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::events::results::FILES_CHANGED;

    fn question(project: &str, changes: u64, history: u64, told: u64, unread: bool) -> Value {
        json!([project, changes, history, told, unread, [0, null], null])
    }

    /// <tyr-item id="64896ff2-4b81-46d4-a776-8c543d39bdd7" type="unittest">
    /// An answer to an earlier question than the one that stands now is out of date, whatever
    /// changed: the files, the project, its history, or that it can't be read. So is every
    /// answer while the server is not heard, and one the server gives as out of date. Only the
    /// answer to the present question is shown without a doubt.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_older_answer_is_never_current() {
        let now = question("p", 5, 2, 3, false);
        assert_eq!(doubt(&now, &now, None, None, true), (None, false));
        // What the server said of the files before this answer says nothing of it.
        assert_eq!(
            doubt(&now, &now, Some(FILES_CHANGED), None, true),
            (None, false)
        );
        let stale = doubt(&now, &now, None, Some(FILES_CHANGED), true);
        assert_eq!(stale, (Some(FILES_CHANGED.into()), false));
        let files = question("p", 5, 2, 2, false);
        let said = doubt(&files, &now, Some(FILES_CHANGED), None, true);
        assert_eq!(said, (Some(FILES_CHANGED.into()), true));
        assert_eq!(
            doubt(&files, &now, None, None, true),
            (Some(LOOKING.into()), true)
        );
        for older in [question("p", 4, 2, 3, false), question("p", 5, 1, 3, false)] {
            let said = doubt(&older, &now, None, None, true);
            assert_eq!(said, (Some(PROJECT_CHANGED.into()), true));
        }
        let unread = question("p", 5, 2, 3, true);
        let said = doubt(&now, &unread, None, None, true);
        assert_eq!(said, (Some(PROJECT_UNREAD.into()), false));
        assert!(
            doubt(&now, &now, None, None, false).0.is_some(),
            "not heard"
        );
    }

    /// <tyr-item id="a0f0cada-7eb3-4bd5-aab3-918242bba616" type="unittest">
    /// Results judged again while the user writes in a form, or has the keyboard in another pane,
    /// focus no other item, which would close the form; with the keyboard in the results they do.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_results_close_no_form() {
        for at in [Keyboard::Opens, Keyboard::Here, Keyboard::Elsewhere] {
            assert!(!may_focus(at, true), "a form is closed");
        }
        assert!(may_focus(Keyboard::Opens, false) && may_focus(Keyboard::Here, false));
        assert!(!may_focus(Keyboard::Elsewhere, false));
        // Every row selected by itself asks.
        let code = include_str!("results.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        assert_eq!(code.matches("follow_row").count(), 1);
        assert!(code.contains("&& !chosen\n"));
        // Enter focuses the selected row's item, which it then has not.
        assert!(code.contains("if e.key() == \"Enter\" { list.sel"));
        assert!(code.contains("&& may_focus(keyboard, writes)"));
        // An answer from before the server was silent is asked for again as it is heard.
        let main = include_str!("../main.rs");
        let again = main.find("s.results_may_differ(None)").unwrap();
        assert!(again < main.find("s.live.set(up)").unwrap());
    }

    fn rows() -> Results {
        let row = |level, id: &str, project: Option<&str>| OpenRow {
            level,
            id: id.into(),
            project: project.map(str::to_string),
            ..OpenRow::default()
        };
        let mut r = Results::default();
        r.rows = vec![
            row(0, "", None),
            row(1, "req-1", None),
            row(2, "test-1", None),
            row(3, "", None),
            row(1, "req-1", Some("other")),
            row(1, "", None),
            row(1, "req-2", None),
        ];
        r.rows[4].name = "other:REQ-1".into();
        r
    }

    /// <tyr-item id="7a9731a8-4983-4cf1-8ae6-3ea42c4bd5ac" type="unittest">
    /// The results open on the row of the focused item, or on the first row, whose item then
    /// takes the focus, also before the items are read; a heading is never selected. A row of
    /// another project is selected and stays so by its project and id, or its key, and of two
    /// items of one id in two projects neither is taken for the other. The selected row stays
    /// while no other item is focused, and where the item focused has no row. An item that the
    /// user focused before the results came, or while a row was selected, keeps the focus.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_selected_row_follows_the_focused_item() {
        let r = rows();
        let id = |s: &str| Focus::Id(s.into());
        assert_eq!(settle(&r, None, &id("test-1"), true), Some((2, false)));
        assert_eq!(settle(&r, None, &id("none"), true), Some((1, true)));
        assert_eq!(settle(&r, None, &Focus::Pending("x".into()), true), None);
        // On a result of the test: the focus is the test's.
        assert_eq!(settle(&r, Some(3), &id("test-1"), true), Some((3, false)));
        assert_eq!(settle(&r, Some(3), &id("req-2"), true), Some((6, false)));
        assert_eq!(settle(&r, Some(3), &id("req-2"), false), Some((3, false)));
        assert_eq!(settle(&r, Some(3), &id("none"), true), Some((3, false)));
        assert_eq!(settle(&r, Some(4), &id("req-1"), true), Some((1, false)));
        // The same id in the other project.
        for other in ["other:req-1", "other:REQ-1"] {
            assert_eq!(settle(&r, None, &id(other), true), Some((4, false)));
            assert_eq!(settle(&r, Some(1), &id(other), true), Some((4, false)));
            assert_eq!(settle(&r, Some(4), &id(other), true), Some((4, false)));
        }
        assert_eq!(settle(&r, None, &id("third:req-1"), true), Some((1, true)));
        // What the address then names, which selects the same row again.
        let mut row = Row::test("req-1", "OWN-1", "a.md", 1, &[]);
        let index = Index::new(vec![row.clone()], Default::default(), 1);
        assert_eq!(in_address(&r.rows[1], &index), "OWN-1");
        assert_eq!(in_address(&r.rows[4], &index), "other:req-1");
        assert_eq!(in_address(&r.rows[1], &Index::default()), "req-1");
        // A key that is the other item's id names it neither.
        row.key = Some("other:req-1".into());
        row.id = "x".into();
        let index = Index::new(vec![row], Default::default(), 1);
        assert_eq!(in_address(&r.rows[4], &index), "other:req-1");
        // The user's own choice, and none.
        assert!(chosen_since(&Focus::None, &id("req-2")));
        assert!(chosen_since(&id("req-1"), &id("other:req-1")));
        assert!(!chosen_since(&id("req-1"), &id("req-1")));
        assert!(!chosen_since(&id("req-1"), &Focus::None));
        assert_eq!(settle(&r, None, &Focus::None, true), Some((1, true)));
        assert_eq!(
            settle(&Results::default(), Some(2), &id("req-1"), true),
            None
        );
    }

    /// <tyr-item id="8d47c3c0-4725-479a-98b0-5c26a977e477" type="unittest">
    /// The results view judges nothing: it takes the answer through the core's reader, names no
    /// field of it, and has no word of an outcome of its own. It draws an answer for the project
    /// it was asked for only, and never one for other files or another item.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_view_only_draws_what_the_core_said() {
        let all = include_str!("results.rs");
        let code = &all[..all.find("#[cfg(test)]").unwrap()];
        let pane = include_str!("results/item.rs");
        for word in ["[\"", "\"pass\"", "\"fail\"", "\"none\"", "outdated"] {
            assert!(!pane.contains(word), "{word}");
        }
        assert!(code.contains("Shown::read(&v[1])"));
        assert!(!code.contains("[\""), "a field read by name");
        for word in ["\"pass\"", "\"fail\"", "\"none\"", "outdated"] {
            assert!(!code.contains(word), "{word}");
        }
        assert!(code.contains("if now.with(|n| about(n) != about(asked)) => None"));
        // A change counts as soon as it is told, not once its items are read.
        let events = include_str!("../state.rs");
        let told = events.find("Event::Changed {").unwrap();
        let first = &events[told..][..events[told..].find("self.waited()").unwrap()];
        assert!(first.contains("self.changes_told.update"));
        // Nothing read as Check is made draws it all again, and the results with it.
        let check = include_str!("check.rs");
        assert_eq!(check.matches("writable").count(), 1);
        assert!(check.contains("memo(crate::edit::writable)"));
    }

    /// <tyr-item id="605fbbcc-2303-400d-85b9-8cf6c78d6256" type="unittest">
    /// An answer is about one project, one list of files at one version and one item, or the whole
    /// run: another line or version named, also the same one again, and another item are other questions, while a change
    /// of the files or the project makes the answer old, not another's.
    /// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_answer_is_about_its_files_and_item() {
        let q = |p: &str, told: u64, files: Value, item: Value| {
            json!([p, 1, 2, told, false, files, item])
        };
        let this = q("p", 1, json!([1, ["a.log", "v1"]]), json!("x"));
        for other in [
            q("o", 1, json!([1, ["a.log", "v1"]]), json!("x")),
            q("p", 1, json!([2, ["a.log", "v1"]]), json!("x")),
            q("p", 1, json!([1, ["b.log", "v1"]]), json!("x")),
            q("p", 1, json!([1, ["a.log", "v2"]]), json!("x")),
            q("p", 1, json!([1, ["a.log", ""]]), json!("x")),
            q("p", 1, json!([0, null]), json!("x")),
            q("p", 1, json!([1, ["a.log", "v1"]]), json!("y")),
            q("p", 1, json!([1, ["a.log", "v1"]]), json!(null)),
        ] {
            assert_ne!(about(&this), about(&other), "{other}");
        }
        assert_eq!(
            about(&this),
            about(&q("p", 2, json!([1, ["a.log", "v1"]]), json!("x")))
        );
    }

    /// <tyr-item id="54e9fabb-0bf7-4f31-bd13-c6d29943cd61" type="unittest">
    /// Folded, Results says the item's own outcome, the worst where event types give several, not
    /// one of its tests' nor a heading's; at which version, where it is not of now, and that the
    /// item read otherwise there; that it may be out of date, a failure staying one; and nothing of an item the run says nothing of.
    /// <tyr-link type="verifies" target="ca6c8fd3-2164-4dfd-8c69-266f73219473"></tyr-link>
    /// <tyr-link type="verifies" target="fe7b85cf-854c-403f-8fa7-11850be7b5eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_folded_heading_says_the_outcome() {
        let row = |level: u8, name: &str, word: &str| OpenRow {
            level,
            name: name.into(),
            word: word.into(),
            ..OpenRow::default()
        };
        let said = |rows: &[OpenRow], doubt: bool| {
            let mut shown = Shown {
                at: 1,
                ..Shown::default()
            };
            shown.results.rows = rows.to_vec();
            item::outcome(&shown, doubt)
        };
        let of = |t: Tone, w: &str| Some((t, w.to_string()));
        let rows = [
            row(2, "", "pass"),
            row(3, "", "fail"),
            row(0, "", "counts for"),
            row(1, "SW-1", "fail"),
        ];
        assert_eq!(said(&rows, false), of(Tone::Plain, "pass"));
        assert_eq!(
            said(&rows, true),
            of(Tone::Warn, "pass, may be out of date")
        );
        let two = [row(1, "", "fail"), row(1, "", "pass")];
        assert_eq!(said(&two, false), of(Tone::Failed, "fail"));
        assert_eq!(
            said(&two, true),
            of(Tone::Failed, "fail, may be out of date")
        );
        assert_eq!(said(&[row(1, "", "")], false), None);
        let mut then = Shown {
            at: 1,
            ..Shown::default()
        };
        then.results.rows = rows.to_vec();
        for (version, at) in [("v0.9", "v0.9"), (&"0a".repeat(20), "0a0a0a0a0a0a")] {
            then.results.version = Some(version.into());
            let now = item::outcome(&then, false);
            assert_eq!(now, of(Tone::Plain, &format!("pass at {at}")));
            let old = item::outcome(&then, true);
            let want = format!("pass at {at}, may be out of date");
            assert_eq!(old, of(Tone::Warn, &want));
        }
        // For another text than the one the pane shows: no pass of that, and the way to it.
        assert_eq!(item::other_version(&then.results), None);
        then.results.version = Some("v0.9".into());
        then.results.other_text = Some("another".into());
        assert_eq!(item::other_version(&then.results).as_deref(), Some("v0.9"));
        let now = item::outcome(&then, false);
        assert_eq!(now, of(Tone::Warn, "pass at v0.9, another text"));
        let old = item::outcome(&then, true);
        let want = "pass at v0.9, another text, may be out of date";
        assert_eq!(old, of(Tone::Warn, want));
        then.results.rows = vec![row(1, "", "fail")];
        let now = item::outcome(&then, false);
        assert_eq!(now, of(Tone::Failed, "fail at v0.9, another text"));
        assert_eq!(item::outcome(&Shown::default(), true), None);
        let mut refused = Shown {
            at: 1,
            ..Shown::default()
        };
        refused.results.refused = Some("no event types".into());
        assert_eq!(item::outcome(&refused, false), of(Tone::Warn, "not judged"));
    }
}
