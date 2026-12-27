//! A form drawn again under the hands of who types in it: the keyboard and the caret stay
//! where they are, or what is typed next would go to another field, or run as shortcuts.

use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, HtmlTextAreaElement};

use super::{all, at, give, nowhere, page};
use crate::wysiwyg::{Content, content, put_back};

/// What takes the keyboard in a form.
const CONTROLS: &str = ":is(input, textarea, select, button, summary, [contenteditable=true])";
/// How often a control that is drawn again is looked for: at once, then with each frame.
const AT_ONCE: u32 = 4;
const TRIES: u32 = 20;

/// What tells a control from the others of its form, once drawn again too.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    tag: String,
    /// What it is for: its `data-*`, and which box it is of several to tick.
    data: Vec<(String, String)>,
    /// Its words: its `aria-label`, else its label's.
    label: Option<String>,
}

impl Mark {
    fn of(e: &Element) -> Mark {
        let names: Vec<String> = (e.get_attribute_names().iter())
            .filter_map(|n| n.as_string())
            .collect();
        let data = names.into_iter().filter(|n| n.starts_with("data-"));
        let mut data: Vec<(String, String)> = data
            .filter_map(|n| Some((n.clone(), e.get_attribute(&n)?)))
            .collect();
        if (e.dyn_ref::<HtmlInputElement>()).is_some_and(|i| i.type_() == "checkbox") {
            data.push(("value".into(), e.get_attribute("value").unwrap_or_default()));
        }
        // A tick box has its label's words only; a list's are its choices too.
        let words = || {
            let l = e.closest("label").ok().flatten()?;
            (l.query_selector(".label").ok().flatten().unwrap_or(l)).text_content()
        };
        Mark {
            tag: e.tag_name(),
            data,
            label: e.get_attribute("aria-label").or_else(words),
        }
    }

    fn is_button(&self) -> bool {
        matches!(self.tag.as_str(), "BUTTON" | "SUMMARY")
    }
}

/// Which of the controls drawn `now` is the one that was `had`, the `nth` before: the same
/// one, the nearest of equal ones; else the one with its words, or for the same thing, under
/// another name. `next`: where it is gone, the field that took its place, never a button.
fn which(had: &Mark, nth: usize, now: &[Mark], next: bool) -> Option<usize> {
    let like = |same: &dyn Fn(&Mark) -> bool| {
        let same = (now.iter().enumerate()).filter(|(_, m)| m.tag == had.tag && same(m));
        same.map(|(k, _)| k).min_by_key(|k| k.abs_diff(nth))
    };
    like(&|m| m == had)
        .or_else(|| like(&|m| m.label.is_some() && m.label == had.label))
        .or_else(|| like(&|m| !m.data.is_empty() && m.data == had.data))
        .or_else(|| {
            let fields = || (0..now.len()).filter(|k| !now[*k].is_button());
            let after = fields()
                .find(|k| *k >= nth)
                .or_else(|| fields().next_back());
            after.filter(|_| next)
        })
}

/// Where the caret is.
#[derive(Clone)]
enum Caret {
    /// In a box or an area: from, to.
    Text(u32, u32),
    /// In a rich text, with what it holds: read from the file again it would lack the space
    /// typed last.
    Rich(Content),
    None,
}

/// The control of a form that has, or had, the keyboard.
#[derive(Clone)]
pub struct Held {
    mark: Mark,
    nth: usize,
    caret: Caret,
}

fn controls(root: &str) -> Vec<HtmlElement> {
    all(None, &format!("{root} {CONTROLS}"))
}

/// The control `e` in what `root` finds, which has the keyboard or loses it.
pub fn held(root: &str, e: &Element) -> Option<Held> {
    let nth = (controls(root).iter()).position(|c| c.is_same_node(Some(e)))?;
    let range = |from: Option<u32>, to: Option<u32>| {
        from.map_or(Caret::None, |a| Caret::Text(a, to.unwrap_or(a)))
    };
    let caret = if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
        // A tick box has none.
        range(
            i.selection_start().ok().flatten(),
            i.selection_end().ok().flatten(),
        )
    } else if let Some(t) = e.dyn_ref::<HtmlTextAreaElement>() {
        range(
            t.selection_start().ok().flatten(),
            t.selection_end().ok().flatten(),
        )
    } else if e.get_attribute("contenteditable").as_deref() == Some("true") {
        Caret::Rich(content(e))
    } else {
        Caret::None
    };
    Some(Held {
        mark: Mark::of(e),
        nth,
        caret,
    })
}

impl Held {
    /// The keyboard to that control as it is drawn in `root` now, at the same letter;
    /// `false` while it is not there with its text yet.
    pub fn give(&self, root: &str, next: bool) -> bool {
        let now = controls(root);
        let marks: Vec<Mark> = now.iter().map(|e| Mark::of(e)).collect();
        let Some(k) = which(&self.mark, self.nth, &marks, next) else {
            return false;
        };
        let e = &now[k];
        let same = marks[k].tag == self.mark.tag && marks[k].data == self.mark.data;
        match &self.caret {
            Caret::Rich(c) if same => {
                if e.first_element_child().is_none() {
                    return false;
                }
                give(e);
                put_back(e, c);
            }
            Caret::Text(from, to) if same => {
                let long = |t: String| t.encode_utf16().count() as u32;
                if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
                    give(e);
                    let _ = i.set_selection_range(*from, *to);
                } else if let Some(t) = e.dyn_ref::<HtmlTextAreaElement>() {
                    if long(t.value()) < *to {
                        return false;
                    }
                    give(e);
                    let _ = t.set_selection_range(*from, *to);
                }
            }
            _ => give(e),
        }
        true
    }
}

/// Whether `root` is about to be drawn again, called before it is: a control in it that has
/// the keyboard has it again, at the same letter. Of a form whose questions may have changed
/// (`next`), one that is gone gives it to the field in its place.
pub fn keep(root: &'static str, next: bool) {
    if let Some(e) = at()
        && let Some(had) = held(root, &e)
    {
        again(root, next, had, e, 0);
    }
}

fn again(root: &'static str, next: bool, had: Held, was: Element, tries: u32) {
    let look = move || {
        // Not drawn again yet; or the user has gone on.
        let waits = at().is_some_and(|a| a.is_same_node(Some(&was)));
        if !waits && (!nowhere() || had.give(root, next)) || tries >= TRIES {
            return;
        }
        again(root, next, had, was, tries + 1);
    };
    if tries < AT_ONCE {
        leptos::prelude::queue_microtask(look);
    } else {
        leptos::prelude::request_animation_frame(look);
    }
}

/// Whether `root` is on the page.
pub fn there(root: &str) -> bool {
    page().is_some_and(|d| matches!(d.query_selector(root), Ok(Some(_))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(tag: &str, data: &[(&str, &str)], label: &str) -> Mark {
        let data = data.iter().map(|(a, b)| (a.to_string(), b.to_string()));
        Mark {
            tag: tag.into(),
            data: data.collect(),
            label: Some(label.to_string()).filter(|l| !l.is_empty()),
        }
    }

    /// <tyr-item id="b940d005-0892-4fb5-9335-61ec70ea0f50" type="unittest">
    /// In a form drawn again the keyboard goes to the same control, the nearest where
    /// several are equal: to it under another name too, by its label or by what it is for.
    /// Where the model no longer has it, to the field that took its place, else the last,
    /// never to a button; in a pane whose questions stay, to none.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_control_drawn_again_is_found() {
        let title = mark("INPUT", &[("data-title", "")], "Title");
        let text = mark("DIV", &[], "Text");
        let owner = mark("INPUT", &[("data-own", "owner")], "Owner");
        let part = mark("SELECT", &[("data-value", "part")], "Part");
        let make = mark("BUTTON", &[("data-act", "make")], "");
        let was = [title.clone(), text.clone(), owner.clone(), make.clone()];
        for (k, m) in was.iter().enumerate() {
            assert_eq!(which(m, k, &was, true), Some(k));
        }
        // One more above it.
        let now = [&title, &text, &part, &owner, &make].map(Clone::clone);
        assert_eq!(which(&owner, 2, &now, true), Some(3));
        // Called something else, or for another field of the same name.
        let alias = mark("INPUT", &[("data-own", "owner")], "Responsible");
        let renamed = mark("INPUT", &[("data-own", "who")], "Owner");
        for new in [alias, renamed] {
            let now = [title.clone(), new, part.clone(), make.clone()];
            assert_eq!(which(&owner, 2, &now, false), Some(1));
        }
        // Gone: the next field, not the button; the last where none follows.
        let now = [&title, &text, &part, &make].map(Clone::clone);
        assert_eq!(which(&owner, 2, &now, true), Some(2));
        assert_eq!(which(&owner, 2, &now, false), None);
        let now = [&title, &text, &make].map(Clone::clone);
        assert_eq!(which(&owner, 2, &now, true), Some(1));
        assert_eq!(which(&owner, 2, &[make], true), None);
        // Twice there.
        let now = [&owner, &title, &owner].map(Clone::clone);
        assert_eq!(which(&owner, 2, &now, true), Some(2));
        assert_eq!(which(&owner, 0, &now, true), Some(0));
    }
}
