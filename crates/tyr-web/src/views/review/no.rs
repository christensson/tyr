//! The second answer to a review, no (`x`): a short menu of what to do now, in the core's
//! words, letters and order ([`ANSWERS`]). Nothing records the no itself.

use tyr_core::api::review::card::{ANSWERS, Answer, left};

use super::*;

/// The menu's place in the card, and what of it takes the keyboard.
const MENU: &str = ".no-menu";
const FIRST: &str = ".no-menu [role=menuitem]:not([aria-disabled=true])";
const BUTTON: &str = "#review-no";
const LIST: &str = "#review-list";

/// Said when an answer is asked for while one about the same link is being written.
pub const WRITING: &str = "The last answer is still being written.";

/// What the menu needs of the view: the link chosen, the one a write is on its way about,
/// and the way to the next one (whether there is one).
#[derive(Clone, Copy)]
pub(super) struct No {
    chosen: RwSignal<Option<Value>>,
    writing: RwSignal<Option<String>>,
    list: rows::List,
    /// The link it was asked of; open while that is the one chosen.
    asked: RwSignal<Option<String>>,
    /// What the answer still asks: that the link is to go, or where it is to lead.
    asks: RwSignal<Option<Answer>>,
    to: RwSignal<String>,
    said: RwSignal<String>,
}

/// `R-1 verifies → K-7`.
pub fn link_words(l: &Value) -> String {
    let ty = l["type"].as_str().unwrap_or("");
    format!("{} {ty} → {}", name_of(&l["item"]), name_of(&l["target"]))
}

/// Whether the answers `asked` of a link may still be given: it is the one shown (`now`), and
/// no other answer about it is being written (`writing`).
pub fn stands(asked: Option<&str>, now: Option<&str>, writing: Option<&str>) -> bool {
    asked.is_some() && asked == now && writing != now
}

/// Why an answer cannot be given: `here`, why this project is not written, and `there`, the
/// same of the target of another project.
pub fn blocked(a: Answer, here: Option<&str>, there: Option<Option<&str>>) -> Option<String> {
    match (a, there) {
        (Answer::Leave, _) => None,
        (Answer::Target, Some(there)) => there.map(str::to_string),
        _ => here.map(str::to_string),
    }
}

/// Why the target of `l`, one of another project, is not changed from here: `None` for one of
/// this project, `Some(None)` where it can be.
fn not_there(l: &Value) -> Option<Option<String>> {
    let p = l["target"]["project"].as_str()?;
    let served = store().hello.with_untracked(|h| {
        (h.as_ref()).and_then(|h| h.projects.iter().find(|s| s.id == p).cloned())
    });
    Some(match &served {
        Some(s) if !s.readonly && s.unavailable.is_none() => None,
        _ => {
            let project = served.as_ref().map_or(p, |s| s.name.as_str());
            // One that cannot be read is as one not served.
            let read_only = (served.as_ref())
                .filter(|s| s.unavailable.is_none())
                .map(|s| s.readonly);
            let (why, _) = crate::edit::elsewhere_words(&name_of(&l["target"]), project, read_only);
            Some(why.trim_end_matches([':', ' ']).to_string())
        }
    })
}

impl No {
    pub(super) fn new(
        chosen: RwSignal<Option<Value>>,
        writing: RwSignal<Option<String>>,
        list: rows::List,
    ) -> No {
        let no = No {
            chosen,
            writing,
            list,
            asked: RwSignal::new(None),
            asks: RwSignal::new(None),
            to: RwSignal::new(String::new()),
            said: RwSignal::new(String::new()),
        };
        // Another link is chosen, by whatever means, or this one is marked: closed.
        crate::effects::effect(move || {
            let gone = !no.stands();
            if untrack(|| no.open()) && gone {
                no.close(true);
            }
        });
        no
    }

    /// Whether the menu still asks of the link shown ([`stands`]).
    fn stands(self) -> bool {
        let now = self.chosen.with(|c| c.as_ref().map(link_id));
        (self.asked).with(|a| {
            self.writing
                .with(|w| stands(a.as_deref(), now.as_deref(), w.as_deref()))
        })
    }

    fn open(self) -> bool {
        self.asked.with(Option::is_some)
    }

    /// Closed; `to_list`: its button is another link's now, or gone.
    fn close(self, to_list: bool) {
        if crate::keyboard::is_in(MENU) {
            crate::keyboard::after(if to_list { &[LIST] } else { &[BUTTON, LIST] });
        }
        self.asks.set(None);
        self.asked.set(None);
    }

    /// Its button is pressed, or `x`: it opens, or closes.
    fn press(self) {
        if untrack(|| self.open()) {
            return self.close(false);
        }
        if self.list.another("x") {
            return;
        }
        // The next link is chosen once the write is answered: which one is meant?
        let now = untrack(|| self.chosen.with(|c| c.as_ref().map(link_id)));
        if untrack(|| {
            self.writing
                .with(|w| !stands(now.as_deref(), now.as_deref(), w.as_deref()))
        }) {
            return store().toast(WRITING, false);
        }
        self.asked.set(now);
        crate::keyboard::to(&[FIRST]);
        // In a narrow window the page scrolls: the whole menu, not its first answer alone.
        let see = || {
            let o = web_sys::ScrollIntoViewOptions::new();
            o.set_block(web_sys::ScrollLogicalPosition::Nearest);
            if let Some(m) = crate::keyboard::drawn_one(MENU) {
                m.scroll_into_view_with_scroll_into_view_options(&o);
            }
        };
        set_timeout(see, std::time::Duration::ZERO);
    }

    pub(super) fn button(self) -> AnyView {
        view! {
            <button class="sm" id="review-no" aria-haspopup="menu" aria-expanded=move || self.open().to_string()
                on:click=move |_| self.press() title="What to do when the link does not hold (x)">"No… (x)"</button>
        }
        .into_any()
    }

    /// The menu, while it is open: between the card's head and its body, never over them.
    pub(super) fn menu(self) -> AnyView {
        crate::effects::part(move || {
            let l = self.chosen.with_untracked(Clone::clone)?;
            self.open().then(|| match self.asks.get() {
                Some(Answer::Point) => self.point_view(l),
                Some(_) => self.remove_view(l),
                None => self.menu_view(l),
            })
        })
    }

    fn menu_view(self, l: Value) -> AnyView {
        let (item, to) = (name_of(&l["item"]), name_of(&l["target"]));
        let suspect = l["state"] == "suspect";
        let here = crate::edit::read_only_why(None)
            .or_else(|| (!crate::edit::writable()).then(|| "Read-only.".to_string()));
        let there = not_there(&l);
        let rows = (ANSWERS.iter())
            .map(|&a| {
                let why = blocked(a, here.as_deref(), there.as_ref().map(Option::as_deref));
                let off = why.is_some().then_some("true");
                view! {
                    <button type="button" role="menuitem" class="sm ghost" data-answer=a.key().to_string() aria-disabled=off
                        on:click=move |_| self.answer(a)>
                        <kbd>{a.key().to_string()}</kbd>
                        <span>{a.words(&item, &to, suspect)}{why.map(|w| view! { <span class="muted">" – "{w}</span> })}</span>
                    </button>
                }
            })
            .collect_view();
        view! {
            <div class="no-menu" role="menu" aria-label=format!("No: {}", link_words(&l)) on:keydown=move |ev| self.key(&ev)>{rows}</div>
        }
        .into_any()
    }

    fn remove_view(self, l: Value) -> AnyView {
        let ask = format!("Remove {}? This ends this trace.", link_words(&l));
        let label = ask.clone();
        view! {
            <div class="no-menu" role="group" aria-label=label on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" {
                ev.prevent_default();
                ev.stop_propagation();
                self.close(false);
            }>
                <p>{ask}</p>
                <button class="sm danger" on:click=move |_| self.remove(&l)>"Remove the link"</button>
                " "
                <button class="sm" data-keep on:click=move |_| self.close(false)>"Keep"</button>
            </div>
        }
        .into_any()
    }

    /// A key in the menu: its letters, and the ways through it.
    fn key(self, ev: &web_sys::KeyboardEvent) {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || ev.key() == "Tab" {
            return;
        }
        let k = ev.key();
        let here = crate::keyboard::at();
        let to = here.and_then(|e| match k.as_str() {
            "ArrowDown" | "j" => e
                .next_element_sibling()
                .or(e.parent_element()?.first_element_child()),
            "ArrowUp" | "k" => e
                .previous_element_sibling()
                .or(e.parent_element()?.last_element_child()),
            "Home" => e.parent_element()?.first_element_child(),
            "End" => e.parent_element()?.last_element_child(),
            _ => None,
        });
        use wasm_bindgen::JsCast;
        if let Some(e) = to.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            crate::keyboard::give(&e);
        } else if k == "Escape" {
            self.close(false);
        } else if let Some(a) = ANSWERS.into_iter().find(|a| k == a.key().to_string()) {
            self.answer(a);
        } else {
            return;
        }
        ev.prevent_default();
        ev.stop_propagation();
    }

    fn answer(self, a: Answer) {
        let s = store();
        let Some(l) = self.chosen.get_untracked() else {
            return;
        };
        if !untrack(|| self.stands()) {
            return;
        }
        let there = not_there(&l);
        let here = (!crate::edit::writable())
            .then(|| crate::edit::read_only_why(None).unwrap_or_else(|| "Read-only.".into()));
        if let Some(why) = blocked(a, here.as_deref(), there.as_ref().map(Option::as_deref)) {
            return s.toast_warn(why);
        }
        let id = |v: &Value| v["id"].as_str().unwrap_or("").to_string();
        let item = id(&l["item"]);
        if a == Answer::Unlink {
            self.asks.set(Some(a));
            return crate::keyboard::to(&["[data-keep]"]);
        }
        if a == Answer::Point {
            self.to.set(String::new());
            self.said.set(String::new());
            self.asks.set(Some(a));
            return crate::keyboard::to(&[".no-menu .choice-btn"]);
        }
        self.asked.set(None);
        match a {
            Answer::Title => {
                // Its form is in the item pane, which shows the item in focus.
                s.focus_row(&item);
                crate::panes::show_inspector();
                match crate::edit::form_open(&crate::drafts::Of::Fields(item.clone())) {
                    true => crate::edit::to_fields(),
                    false => crate::edit::go_on_fields(&item),
                }
            }
            Answer::Text => {
                s.focus_row(&item);
                if let Some(own) = crate::state::OwnId::of_item(&l["item"]) {
                    crate::edit::open_text_editor(&own);
                }
            }
            Answer::Target => {
                let here = s.project();
                let project = l["target"]["project"].as_str().unwrap_or(&here);
                s.go(crate::shell::other_route(project, &name_of(&l["target"])));
                crate::keyboard::after(&[]);
            }
            Answer::Leave => {
                let moved = self.list.step(true) == Some(true);
                let state = l["state"].as_str().unwrap_or("");
                s.toast(format!("{}.", left(&link_words(&l), state, !moved)), false);
                crate::keyboard::after(&[LIST]);
            }
            Answer::Point | Answer::Unlink => {}
        }
    }

    fn remove(self, l: &Value) {
        let args = json!({"from": l["item"]["id"], "to": target_of(l), "link_type": l["type"]});
        self.write(l, "unlink", args, "Removed the link");
    }

    /// Where the link is to lead. Not judged by that: it comes back, to be reviewed there.
    fn point_view(self, l: Value) -> AnyView {
        let form = crate::pointing::form(crate::pointing::Form {
            link: crate::pointing::Link::to_review(&l),
            to: self.to,
            busy: RwSignal::new(false),
            said: self.said,
            gone: Signal::stored(false),
            leave: Callback::new(move |()| self.close(false)),
            go: Callback::new(move |(look, _): (tyr_core::api::link::asking::Look, _)| {
                self.write(&l, crate::pointing::op(&look), look.args, "Pointed");
            }),
        });
        view! { <div class="no-menu">{form}</div> }.into_any()
    }

    /// Write what changes link `l`, which leaves the list with the answer.
    fn write(self, l: &Value, op: &'static str, args: Value, done: &'static str) {
        if !untrack(|| self.stands()) {
            return;
        }
        let id = link_id(l);
        self.writing.set(Some(id.clone()));
        self.list.wrote.set_value(Some(id.clone()));
        self.close(true);
        crate::edit::write(op, args, done, move |r| {
            written(self.writing, &id);
            match (r.is_ok(), op) {
                (true, "unlink") => taken_out(&[id]),
                (true, _) => {
                    leave_list(&[id]);
                }
                (false, _) => self.list.refused(&id),
            }
            crate::keyboard::after(&[LIST]);
        });
    }
}

/// The write about link `id` is answered; one about another link goes on.
pub(super) fn written(writing: RwSignal<Option<String>>, id: &str) {
    writing.try_update(|w| {
        if w.as_deref() == Some(id) {
            *w = None;
        }
    });
}

/// `x`: as the button of the link shown.
pub fn press_no() {
    if let Some(b) = crate::keyboard::drawn_one(BUTTON) {
        b.click();
    }
}
