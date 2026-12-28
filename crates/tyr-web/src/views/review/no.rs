//! The second answer to a review, no (`x`): a short menu of what to do now, in the core's
//! words, letters and order ([`ANSWERS`]). Nothing records the no itself.

use tyr_core::api::review::card::{ANSWERS, Answer, left};

use super::*;

/// The menu's place in the card, and what of it takes the keyboard.
const MENU: &str = ".no-menu";
const FIRST: &str = ".no-menu [role=menuitem]:not([aria-disabled=true])";
const BUTTON: &str = "#review-no";
const LIST: &str = "#review-list";

/// What the menu needs of the view: the link chosen, whether a write about it is on its way,
/// and the way to the next one (whether there is one).
#[derive(Clone, Copy)]
pub(super) struct No {
    chosen: RwSignal<Option<Value>>,
    busy: RwSignal<bool>,
    next: Callback<(), bool>,
    /// The link it was asked of; open while that is the one chosen.
    asked: RwSignal<Option<String>>,
    removing: RwSignal<bool>,
}

/// `R-1 verifies → K-7`.
pub fn link_words(l: &Value) -> String {
    let ty = l["type"].as_str().unwrap_or("");
    format!("{} {ty} → {}", name_of(&l["item"]), name_of(&l["target"]))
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
            let read_only = served.as_ref().map(|s| s.readonly);
            let (why, _) = crate::edit::elsewhere_words(&name_of(&l["target"]), project, read_only);
            Some(why.trim_end_matches([':', ' ']).to_string())
        }
    })
}

impl No {
    pub(super) fn new(
        chosen: RwSignal<Option<Value>>,
        busy: RwSignal<bool>,
        next: Callback<(), bool>,
    ) -> No {
        let no = No {
            chosen,
            busy,
            next,
            asked: RwSignal::new(None),
            removing: RwSignal::new(false),
        };
        // Another link is chosen, by whatever means: an answer is of the one asked.
        crate::effects::effect(move || {
            let now = chosen.with(|c| c.as_ref().map(link_id));
            if untrack(|| no.asked.with(|a| a.is_some() && *a != now)) {
                no.close(true);
            }
        });
        no
    }

    fn open(self) -> bool {
        self.asked.with(Option::is_some)
    }

    /// Closed; `to_list`: its button is another link's now, or gone.
    fn close(self, to_list: bool) {
        if crate::keyboard::is_in(MENU) {
            crate::keyboard::after(if to_list { &[LIST] } else { &[BUTTON, LIST] });
        }
        self.removing.set(false);
        self.asked.set(None);
    }

    /// Its button is pressed, or `x`: it opens, or closes.
    fn press(self) {
        if untrack(|| self.open()) {
            return self.close(false);
        }
        // The next link is chosen once the write is answered: which one is meant?
        if self.busy.get_untracked() {
            return store().toast(sentence(tyr_core::api::review::STILL_READING), false);
        }
        self.asked
            .set(self.chosen.with_untracked(|c| c.as_ref().map(link_id)));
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
        (move || {
            let l = self.chosen.with_untracked(Clone::clone)?;
            self.open().then(|| match self.removing.get() {
                true => self.remove_view(l),
                false => self.menu_view(l),
            })
        })
        .into_any()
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
        let there = not_there(&l);
        let here = (!crate::edit::writable())
            .then(|| crate::edit::read_only_why(None).unwrap_or_else(|| "Read-only.".into()));
        if let Some(why) = blocked(a, here.as_deref(), there.as_ref().map(Option::as_deref)) {
            return s.toast_warn(why);
        }
        let id = |v: &Value| v["id"].as_str().unwrap_or("").to_string();
        let item = id(&l["item"]);
        if a == Answer::Unlink {
            self.removing.set(true);
            return crate::keyboard::to(&["[data-keep]"]);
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
                crate::edit::open_text_editor(&item);
            }
            Answer::Target => {
                let here = s.project();
                let project = l["target"]["project"].as_str().unwrap_or(&here);
                s.go(crate::shell::other_route(project, &name_of(&l["target"])));
                crate::keyboard::after(&[]);
            }
            Answer::Leave => {
                let moved = self.next.run(());
                let state = l["state"].as_str().unwrap_or("");
                s.toast(format!("{}.", left(&link_words(&l), state, !moved)), false);
                crate::keyboard::after(&[LIST]);
            }
            Answer::Unlink => {}
        }
    }

    fn remove(self, l: &Value) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.close(true);
        let args = json!({"from": l["item"]["id"], "to": target_of(l), "link_type": l["type"]});
        let l = l.clone();
        crate::edit::write("unlink", args, "Removed the link", move |r| {
            self.busy.try_set(false);
            if r.is_ok() {
                taken_out(&l);
            }
            crate::keyboard::after(&[LIST]);
        });
    }
}

/// `x`: as the button of the link shown.
pub fn press_no() {
    if let Some(b) = crate::keyboard::drawn_one(BUTTON) {
        b.click();
    }
}
