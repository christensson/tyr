//! Review's groups of links with the same small change (ADR 0057): looked for once the list is
//! shown, one card for a chosen group, and its two answers, with the core's words. A group is
//! marked by the id the core gave it, which the core compares again as it writes.

use tyr_core::api::review::card::{GROUP_ANSWERS, GroupAnswer};
use tyr_core::api::review::{self as core};

use std::collections::HashMap;

use tyr_core::api::review::undo::MadeHere;

use super::rows::{List, Rows, Small};
use super::*;
use crate::effects::{part, words};

/// What Review keeps of a project while another perspective is looked at.
#[derive(Clone, Copy)]
pub struct InReview {
    /// The groups whose links are shown, by their change: their ids change with each link
    /// marked.
    pub open: RwSignal<Vec<String>>,
    /// The group chosen: its change and its id.
    pub small: RwSignal<Option<(String, String)>>,
    pub only: RwSignal<Option<narrow::Only>>,
    /// How many links were marked since the page opened.
    pub marked: RwSignal<usize>,
    /// The marks made in this window that `U` takes back, by project.
    pub made: RwSignal<HashMap<String, MadeHere>>,
    /// How many answers are on their way that add to those or take from them.
    pub sent: StoredValue<usize>,
    /// The links whose review was taken back, to be chosen once the list has them, and the
    /// project's revision since which it does; no links while that is on its way. None once the
    /// user chose something else.
    pub back: RwSignal<Option<(Vec<String>, u64)>>,
    /// The item focused when the chosen row was settled last.
    pub focus: StoredValue<Option<Focus>>,
    /// The user narrowed the list, or widened it, and chose no row since.
    pub own: StoredValue<bool>,
    /// The groups are not read yet since the user narrowed the list or marked a link: the
    /// chosen one's id is another one once they are, which is no news.
    pub awaited: StoredValue<bool>,
    /// The narrowing last asked for, forgotten where all links are shown meanwhile.
    pub asks: StoredValue<crate::latest::Latest>,
}

impl InReview {
    pub fn new() -> InReview {
        InReview {
            open: RwSignal::new(Vec::new()),
            small: RwSignal::new(None),
            only: RwSignal::new(None),
            marked: RwSignal::new(0),
            made: RwSignal::new(HashMap::new()),
            sent: StoredValue::new(0),
            back: RwSignal::new(None),
            focus: StoredValue::new(None),
            own: StoredValue::new(false),
            awaited: StoredValue::new(false),
            asks: StoredValue::new(crate::latest::Latest::default()),
        }
    }

    /// What the list is narrowed to, as the user has it.
    pub fn narrow(self, only: Option<narrow::Only>) {
        self.asks.with_value(crate::latest::Latest::forget);
        if self.only.with_untracked(|o| *o != only) {
            self.own.set_value(true);
            self.back.set(None);
            self.awaited.set_value(true);
            self.only.set(only);
        }
    }

    /// Another project is shown. What was marked counts on: the page is the same.
    pub fn clear(self) {
        self.open.set(Vec::new());
        self.small.set(None);
        self.narrow(None);
        self.focus.set_value(None);
        self.back.set(None);
    }

    pub fn turn(self, words: &str, open: bool) {
        if self.open.with_untracked(|o| o.iter().any(|w| w == words)) != open {
            self.open.update(|o| match open {
                true => o.push(words.to_string()),
                false => o.retain(|w| w != words),
            });
        }
    }
}

/// The groups of the list, as the server last found them.
#[derive(Clone, Copy)]
pub(super) struct Found {
    pub groups: RwSignal<Option<Value>>,
    /// They are looked for again: what is shown of them answers nothing.
    pub looking: RwSignal<bool>,
    pub failed: RwSignal<Option<String>>,
}

impl Found {
    /// Looked for with every change of the project and when `again` moves, for the links
    /// that the list is narrowed to.
    pub fn new(again: RwSignal<u32>) -> Found {
        let s = store();
        let f = Found {
            groups: RwSignal::new(None),
            looking: RwSignal::new(false),
            failed: RwSignal::new(None),
        };
        // Only a suspect link whose target's history can be read is ever in a group.
        let any = crate::effects::memo(move || {
            s.review.with(|v| {
                let v = v.as_ref()?.as_ref().ok()?;
                let some = |l: &Value| l["state"] == "suspect" && l["history"] == true;
                Some(v["links"].as_array()?.iter().any(some))
            })
        });
        let project = crate::effects::memo(move || s.route.with(|r| r.project.clone()));
        let query = crate::effects::memo(narrow::query);
        let asks = crate::latest::Latest::of_view();
        crate::effects::effect(move || {
            let _ = (s.rev.get(), s.vcs_rev.get(), again.get(), project.get());
            let query = query.get();
            if any.get() != Some(true) {
                asks.forget();
                f.looking.set(false);
                f.failed.set(None);
                return f.groups.set(None);
            }
            f.looking.set(true);
            asks.read(0, "groups", Some(json!({"query": query})), move |r| {
                f.failed
                    .set(r.as_ref().err().map(|e| core::cannot_look(&e.message)));
                f.groups.set(r.ok());
                f.looking.set(false);
                // Once what is chosen followed them.
                let read = || store().in_review.awaited.set_value(false);
                set_timeout(read, std::time::Duration::ZERO);
            });
        });
        f
    }

    /// What the list says of them.
    pub fn said(self) -> AnyView {
        part(move || {
            if let Some(e) = self.failed.get() {
                return Some(
                    view! { <span class="error-text">{crate::shell::said(&e)}</span> }.into_any(),
                );
            }
            self.looking
                .get()
                .then(|| view! { <span role="status">{core::LOOKING}</span> }.into_any())
        })
    }
}

/// What is asked of the chosen group, by its id: the question before it is marked, or No….
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Mark(String),
    No(String),
}

impl Asked {
    fn of(&self) -> &str {
        match self {
            Asked::Mark(id) | Asked::No(id) => id,
        }
    }
}

const BOX: &str = "#review-group .no-menu";

/// The card of the chosen group and its answers.
#[derive(Clone, Copy)]
pub(super) struct Card {
    list: List,
    found: Found,
    writing: RwSignal<Option<String>>,
    again: RwSignal<u32>,
    asked: RwSignal<Option<Asked>>,
}

fn text(v: &Value, name: &str) -> String {
    v[name].as_str().unwrap_or("").to_string()
}

/// Whether a click is the first one: the second of a double click answers nothing.
pub fn single(clicks: i32) -> bool {
    clicks <= 1
}

/// Why group `g` answers nothing now: its links are not all shown, or a list was read whose
/// groups are not found yet.
pub fn waits(g: &Small, looking: bool) -> Option<&'static str> {
    (looking || !g.whole).then_some(core::STILL_LOOKING)
}

/// The write that marks the group `id` of the list narrowed by `query`.
pub fn to_mark_group(id: &str, query: Option<&str>) -> Value {
    let mut a = json!({"group": id});
    if let Some(q) = query {
        a["query"] = json!(q);
    }
    a
}

impl Card {
    pub fn new(
        list: List,
        found: Found,
        writing: RwSignal<Option<String>>,
        again: RwSignal<u32>,
    ) -> Card {
        let c = Card {
            list,
            found,
            writing,
            again,
            asked: RwSignal::new(None),
        };
        // The change of the group asked about.
        let words = StoredValue::new(None::<String>);
        // Asked of a group that is another one now, or of one not chosen any more: closed.
        crate::effects::effect(move || {
            let Some(asked) = c.asked.get() else { return };
            let small = store().in_review.small.get();
            if small.as_ref().is_some_and(|(_, id)| id == asked.of()) {
                return words.set_value(small.map(|(w, _)| w));
            }
            let still = (list.now()).is_some_and(|l| l.groups.iter().any(|g| g.id == asked.of()));
            c.close();
            // With the same change still chosen, `List::settle` says so.
            let said = small.is_some_and(|(w, _)| Some(w) == words.get_value());
            if !still && !said && matches!(asked, Asked::Mark(_)) {
                store().toast_warn(sentence(core::GROUP_REFUSED));
            }
        });
        c
    }

    /// The chosen group with its place.
    fn group(self) -> Option<(usize, Small)> {
        self.list.laid.with(|l| {
            let l = l.as_ref()?;
            let k = (store().in_review.small).with(|s| l.group_named(&s.as_ref()?.0))?;
            Some((k, l.groups[k].clone()))
        })
    }

    fn close(self) {
        if crate::keyboard::is_in(BOX) {
            crate::keyboard::after(&["#review-list"]);
        }
        self.asked.set(None);
    }

    /// A button of the card is pressed, or its key: it asks, unless something is asked already
    /// or nothing can be answered now.
    fn ask(self, key: &str) {
        let s = store();
        let Some((_, g)) = untrack(|| self.group()) else {
            return;
        };
        let asked = match key {
            "R" => Asked::Mark(g.id.clone()),
            _ => Asked::No(g.id.clone()),
        };
        if self.asked.with_untracked(|a| a.as_ref() == Some(&asked)) {
            // The question stands; the menu closes, as a link's does.
            return match asked {
                Asked::Mark(_) => {}
                Asked::No(_) => self.close(),
            };
        }
        if self.list.another(key) {
            return;
        }
        if self.writing.with_untracked(|w| w.as_ref() == Some(&g.id)) {
            return s.toast(no::WRITING, false);
        }
        if let Some(why) = waits(&g, self.found.looking.get_untracked()) {
            return s.toast(sentence(why), false);
        }
        self.asked.set(Some(asked));
        // The question itself, no button of it: Enter answers nothing yet.
        crate::keyboard::to(&[BOX]);
    }

    /// The links of the group `id` are marked, the one that was asked about.
    fn mark(self, id: &str) {
        let s = store();
        let (Some((_, g)), Some(l)) = (untrack(|| self.group()), self.list.now()) else {
            return;
        };
        if g.id != id {
            return;
        }
        if let Some(why) = waits(&g, self.found.looking.get_untracked()) {
            return s.toast(sentence(why), false);
        }
        let links: Vec<String> = (g.members.iter()).map(|&i| link_id(&l.links[i])).collect();
        let left = core::still_waiting(l.links.len() - links.len());
        let done = format!("{}; {left}", capital(&text(&g.shown, "reviewed")));
        let args = to_mark_group(id, narrow::query_now().as_deref());
        self.writing.set(Some(g.id.clone()));
        self.list.wrote.set_value(Some(g.id.clone()));
        self.list.moved.set_value(false);
        self.asked.set(None);
        crate::keyboard::after(&["#review-list"]);
        let made = undo::marking();
        let then = move |r: Result<Value, api::ApiError>| {
            made(r.as_ref().ok());
            no::written(self.writing, &g.id);
            match r {
                Ok(_) => {
                    s.in_review.marked.update(|n| *n += links.len());
                    taken_out(&links);
                }
                Err(e) => {
                    self.list.refused(&g.id);
                    let said = core::group_changed(e.kind.as_str(), &e.message);
                    s.toast(said.map_or(e.message, sentence), true);
                    // Another group now, or none: the list and its groups anew.
                    self.again.try_update(|n| *n += 1);
                    s.reload();
                }
            }
        };
        crate::edit::write_boxed("review", args, None, done, false, false, Box::new(then));
    }

    fn answer(self, a: GroupAnswer, id: &str) {
        let Some((k, g)) = untrack(|| self.group()).filter(|(_, g)| g.id == id) else {
            return;
        };
        self.asked.set(None);
        match a {
            GroupAnswer::OneByOne => self.list.one_by_one(k),
            GroupAnswer::Leave => {
                let mut said = text(&g.shown, "stays");
                match self.list.now().and_then(|l| l.after(k)) {
                    Some(next) => self.list.choose(&next),
                    None => said.push_str(core::NOTHING_AFTER),
                }
                store().toast(format!("{said}."), false);
            }
        }
        crate::keyboard::after(&["#review-list"]);
    }

    /// The card, while a group is chosen.
    pub fn view(self) -> AnyView {
        let group = crate::effects::memo(move || self.group().map(|(_, g)| g));
        // Drawn again for another group, not as another write marks a link beside it.
        let shown = crate::effects::memo(move || {
            group.with(|g| g.as_ref().map(|g| (g.id.clone(), g.shown.clone())))
        });
        let names = crate::effects::memo(move || {
            // The links as the list has them, with their keys and titles, by their target.
            self.list.laid.with(|l| {
                let (l, g) = (l.as_ref()?, group.get()?);
                Some((l.clone(), g.members))
            })
        });
        part(move || {
            let (id, g) = shown.get()?;
            let writable = crate::edit::writable();
            let busy = {
                let id = id.clone();
                crate::effects::memo(move || self.writing.with(|w| w.as_ref() == Some(&id)))
            };
            let mark = words(move || {
                let n = group.with(|g| g.as_ref().map_or(0, |g| g.members.len()));
                format!("Mark {n} reviewed (R)")
            });
            let body = part(move || names.get().map(|(l, members)| targets(&g, &l, &members)));
            let (change, counts, explained) = shown.with_untracked(|s| {
                let g = &s.as_ref().map_or(Value::Null, |s| s.1.clone());
                (text(g, "words"), text(g, "counts"), text(g, "explained"))
            });
            let label = change.clone();
            Some(view! {
                <section class="rcard changed-card" id="review-group" aria-label=label>
                    <div class="rcard-head">
                        <h3 class="rcard-what group-words">{change}</h3>
                        <span class="muted">{counts}</span>
                        <div class="answers">
                            {(!writable).then(crate::edit::read_only_badge)}
                            <button class="sm" id="review-no" aria-haspopup="menu" title="What to do when it does not hold for all (x)"
                                aria-expanded=move || self.asked.with(|a| matches!(a, Some(Asked::No(_)))).to_string()
                                on:click=move |_| self.ask("x")>"No… (x)"</button>
                            {writable.then(|| mark_button(id, busy, "Asks first: tyr review --group ID (R)", mark, Callback::new(move |()| self.ask("R"))))}
                        </div>
                    </div>
                    {(!writable).then(|| crate::edit::read_only_why(None).map(|why| crate::edit::read_only_note(why, "mark-reviewed-note")))}
                    {self.asks()}
                    <div class="rcard-body" tabindex="0">
                        <p>{explained}</p>
                        {body}
                    </div>
                </section>
            }.into_any())
        })
    }

    /// What is asked, between the head and the body.
    fn asks(self) -> AnyView {
        part(move || {
            let asked = self.asked.get()?;
            let (_, g) = untrack(|| self.group())?;
            let id = asked.of().to_string();
            let label = match asked {
                Asked::Mark(_) => text(&g.shown, "asks"),
                Asked::No(_) => format!("No: {}", g.words),
            };
            let inner = match asked {
                Asked::Mark(_) => self.question(&g, id.clone()),
                Asked::No(_) => (GROUP_ANSWERS.iter()).map(|&a| {
                    let id = id.clone();
                    view! {
                        <button type="button" class="sm ghost" role="menuitem" on:click=move |_| self.answer(a, &id)>
                            <kbd>{a.key().to_string()}</kbd><span>{a.words()}</span>
                        </button>
                    }
                }).collect_view().into_any(),
            };
            let menu = matches!(asked, Asked::No(_));
            Some(view! {
                <div class="no-menu" tabindex="-1" role=if menu { "menu" } else { "group" } aria-label=label
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
                            return;
                        }
                        let k = ev.key();
                        let a = GROUP_ANSWERS.into_iter().find(|a| menu && k == a.key().to_string());
                        match a {
                            Some(a) => self.answer(a, &id),
                            None if k == "Escape" => self.close(),
                            None => return,
                        }
                        ev.prevent_default();
                        ev.stop_propagation();
                    }>{inner}</div>
            }.into_any())
        })
    }

    fn question(self, g: &Small, id: String) -> AnyView {
        view! {
            <p><strong>{text(&g.shown, "asks")}</strong>" "{g.words.clone()}</p>
            <p class="muted">{text(&g.shown, "explained")}</p>
            <p>{core::all_hold(false)}</p>
            <button class="primary sm" id="mark-group" on:click=move |ev| {
                if single(ev.detail()) {
                    self.mark(&id);
                }
            }>{capital(&text(&g.shown, "marks"))}</button>
            " "
            <button class="sm" on:click=move |_| self.close()>"Cancel"</button>
        }
        .into_any()
    }
}

/// The items the change was made to, each with the key it had and the links to it.
fn targets(g: &Value, l: &Rows, members: &[usize]) -> AnyView {
    let to = |i: usize| {
        (
            &l.links[i]["target"]["project"],
            &l.links[i]["target"]["id"],
        )
    };
    let mut out = Vec::new();
    // By their ids: all links to one may have gone since the groups were read.
    let named: std::collections::HashMap<&str, &Value> =
        (g["targets"].as_array().into_iter().flatten())
            .filter_map(|t| Some((t["id"].as_str()?, t)))
            .collect();
    // They stand together, in the order of the group's targets.
    for these in members.chunk_by(|&a, &b| to(a) == to(b)) {
        let id = to(these[0]).1.as_str().unwrap_or("");
        let Some(t) = named.get(id) else { continue };
        let target = &l.links[these[0]]["target"];
        let was = t["was"].as_str().map(|w| format!("was {w}"));
        let links = (these.iter()).map(|&i| {
            let x = &l.links[i];
            let title = text(&x["item"], "title");
            let chip = item_chip(name_of(&x["item"]), title.clone());
            card::link_row(&text(x, "type"), chip, title, None)
        });
        out.push(view! {
            <section class="now of-group">
                <h4>{target_chip(target, text(t, "name"))}" "{text(target, "title")}" "<span class="muted">{was}</span></h4>
                <ul class="links">{links.collect::<Vec<_>>()}</ul>
            </section>
        }.into_any());
    }
    out.into_any()
}

/// The chip of the item a link points to, `name`: of another project it leads there, where
/// that is served.
pub fn target_chip(t: &Value, name: String) -> AnyView {
    card::chip_of(t["project"].as_str(), name, text(t, "title"), &name_of(t))
}

/// The button that marks what is chosen, called `marks`; `words` stand on it.
pub fn mark_button(
    marks: String,
    busy: Memo<bool>,
    title: &'static str,
    words: AnyView,
    press: Callback<()>,
) -> AnyView {
    let is = move || busy.get().to_string();
    view! {
        <button class="primary sm" id="mark-reviewed" data-marks=marks aria-disabled=is aria-busy=is title=title
            on:click=move |_| press.run(())>
            {part(move || busy.get().then(|| crate::icons::spinner().into_any()))}{words}</button>
    }
    .into_any()
}

/// `text` with its first letter in capitals.
fn capital(text: &str) -> String {
    let said = sentence(text);
    said.strip_suffix('.').map(str::to_string).unwrap_or(said)
}
