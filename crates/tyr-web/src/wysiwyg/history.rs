//! The rich editor's own undo and redo (ADR 0021): the browser's knows only the browser's
//! edits, not the blocks the editor makes, moves and joins itself, and brings back text
//! into blocks that are gone. A step is the editor's content after a change, with the
//! caret; a block's source is a text area, whose undo stays the browser's.

use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlTextAreaElement, Node};

/// How many steps are kept.
const STEPS: usize = 100;
/// Typing goes on in one step while a key follows the last within this (ms).
const PAUSE: f64 = 1000.0;

/// Where a caret or a selection stands: the child at each level down from the editor, and
/// the offset there, for both its ends.
type Place = [(Vec<u32>, u32); 2];

/// The editor's content at one time.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Step {
    pub html: String,
    /// What precedes the text's first block and follows its last.
    pub ends: (String, String),
    pub at: Option<Place>,
}

/// What changed the content, for joining typing: `Some` for typed or deleted characters,
/// the kind of edit and the block it was in.
pub(super) type Typing = Option<(String, Vec<u32>)>;

#[derive(Debug, Default)]
pub(super) struct History {
    steps: Vec<Step>,
    /// The step shown.
    now: usize,
    /// The typing the last step holds and when it was last typed in.
    open: Option<((String, Vec<u32>), f64)>,
}

impl History {
    /// Start over from `step`: the text came from elsewhere.
    pub fn start(&mut self, step: Step) {
        *self = History {
            steps: vec![step],
            ..History::default()
        };
    }

    /// The caret as it is before a change, which undoing the change brings back.
    pub fn stand(&mut self, at: Option<Place>) {
        if let Some(s) = self.steps.get_mut(self.now)
            && at.is_some()
        {
            s.at = at;
        }
    }

    /// The content after a change at `ms`; one that left it as it was is none.
    pub fn record(&mut self, step: Step, typing: Typing, ms: f64) {
        if self
            .steps
            .get(self.now)
            .is_some_and(|s| s.html == step.html)
        {
            return;
        }
        self.steps.truncate(self.now + 1);
        let goes_on = matches!((&self.open, &typing), (Some((o, at)), Some(t))
            if o == t && ms - at < PAUSE);
        if goes_on && self.now > 0 {
            self.steps[self.now] = step;
        } else {
            self.steps.push(step);
            if self.steps.len() > STEPS {
                self.steps.remove(0);
            }
            self.now = self.steps.len() - 1;
        }
        self.open = typing.map(|t| (t, ms));
    }

    /// The step before the one shown (`back`), or the one after it.
    pub fn go(&mut self, back: bool) -> Option<Step> {
        self.open = None;
        let to = if back {
            self.now.checked_sub(1)?
        } else {
            self.now + 1
        };
        let step = self.steps.get(to)?.clone();
        self.now = to;
        Some(step)
    }

    /// The step shown as the page writes it: read back, it is no change.
    pub fn settle(&mut self, html: String) {
        if let Some(s) = self.steps.get_mut(self.now) {
            s.html = html;
        }
    }
}

/// The content of the editor `root` now.
pub(super) fn step(root: &Element, ends: (String, String)) -> Step {
    // A text area's text is no part of its HTML until it is put there.
    if let Ok(l) = root.query_selector_all("textarea") {
        for t in (0..l.length()).filter_map(|k| l.get(k)?.dyn_into::<HtmlTextAreaElement>().ok()) {
            t.set_text_content(Some(&t.value()));
        }
    }
    Step {
        html: root.inner_html(),
        ends,
        at: place(root),
    }
}

/// Where the caret is in `root`; `None` in a block's source.
pub(super) fn place(root: &Element) -> Option<Place> {
    // Texts beside each other are one once written as HTML and read again.
    root.normalize();
    let sel = web_sys::window()?.get_selection().ok()??;
    let path = |n: Option<Node>| {
        let mut n = n?;
        let mut path = Vec::new();
        while !n.is_same_node(Some(root)) {
            if n.dyn_ref::<Element>().is_some_and(super::is_atom) {
                return None;
            }
            let mut k = 0;
            let mut p = n.previous_sibling();
            while let Some(x) = p {
                k += 1;
                p = x.previous_sibling();
            }
            path.push(k);
            n = n.parent_node()?;
        }
        path.reverse();
        Some(path)
    };
    Some([
        (path(sel.anchor_node())?, sel.anchor_offset()),
        (path(sel.focus_node())?, sel.focus_offset()),
    ])
}

/// Show `step` in `root`, the caret where it was; where that is not known (it was in a
/// block's source), at the end of the first line that changed. Never at the text's start,
/// where typing would go into the title.
pub(super) fn show(root: &Element, step: &Step) {
    let blocks = |root: &Element| -> Vec<Element> {
        let kids = root.children();
        (0..kids.length()).filter_map(|k| kids.item(k)).collect()
    };
    let was: Vec<String> = blocks(root).iter().map(Element::outer_html).collect();
    root.set_inner_html(&step.html);
    let node = |(path, offset): &(Vec<u32>, u32)| {
        let mut n: Node = root.clone().into();
        for k in path {
            n = n.child_nodes().get(*k)?;
        }
        let long = match n.node_type() {
            Node::TEXT_NODE => n
                .text_content()
                .map_or(0, |t| t.encode_utf16().count() as u32),
            _ => n.child_nodes().length(),
        };
        (*offset <= long).then_some((n, *offset))
    };
    let ends = (step.at.as_ref()).and_then(|[a, b]| Some((node(a)?, node(b)?)));
    let ends = ends.or_else(|| {
        let now = blocks(root);
        let same = |k: usize, e: &Element| was.get(k).is_some_and(|w| *w == e.outer_html());
        let first = (now.iter().enumerate()).position(|(k, e)| !same(k, e));
        let first = first.unwrap_or(now.len());
        let line = |e: &&Element| !super::is_atom(e);
        let e = (now.iter().skip(first).find(line)).or(now.iter().rev().find(line))?;
        let end = (Node::from(e.clone()), e.child_nodes().length());
        Some((end.clone(), end))
    });
    let sel = web_sys::window().and_then(|w| w.get_selection().ok().flatten());
    if let (Some(sel), Some(((x, a), (y, b)))) = (sel, ends) {
        let _ = sel.set_base_and_extent(&x, a, &y, b);
        // In view, where the text is longer than the editor.
        if let Some(e) = x
            .dyn_ref::<Element>()
            .cloned()
            .or_else(|| x.parent_element())
            && !e.is_same_node(Some(root))
        {
            let opts = web_sys::ScrollIntoViewOptions::new();
            opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
            e.scroll_into_view_with_scroll_into_view_options(&opts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(html: &str) -> Step {
        Step {
            html: html.into(),
            ..Step::default()
        }
    }

    /// <tyr-item id="b98a2a44-5b3b-4b24-83e4-cd0760678134" type="unittest">
    /// The editor's undo takes back a pause's typing in one block at once, and each other
    /// change by itself; a change that left the content as it was is no step; redo brings
    /// them back until something new is written; 100 steps are kept, and a text that came
    /// from elsewhere starts anew. A step taken back puts the caret where it was before
    /// the change.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn steps_join_typing_and_are_bounded() {
        let typed = |block: u32| Some(("insertText".to_string(), vec![block]));
        let html = |s: Option<Step>| s.map(|s| s.html);
        let mut h = History::default();
        h.start(step(""));
        let caret = Some([(vec![0], 3), (vec![0], 3)]);
        h.stand(caret.clone());
        h.record(step("a"), typed(0), 0.0);
        h.record(step("ab"), typed(0), 900.0);
        h.record(step("ab"), typed(0), 950.0);
        h.record(step("abc"), typed(0), 1800.0);
        // After a pause, in another block, of another kind: a step each.
        h.record(step("abc d"), typed(0), 2900.0);
        h.record(step("abc d|e"), typed(1), 3000.0);
        h.record(step("<b>"), None, 3100.0);
        h.record(step("<b>f"), typed(1), 3200.0);
        for want in ["<b>", "abc d|e", "abc d", "abc"] {
            assert_eq!(html(h.go(true)).as_deref(), Some(want));
        }
        let first = h.go(true).unwrap();
        assert_eq!((first.html.as_str(), first.at), ("", caret));
        assert_eq!(h.go(true), None);
        assert_eq!(html(h.go(false)).as_deref(), Some("abc"));
        // Typed after taking back: what was taken back is gone, and a step of its own.
        h.record(step("abc!"), typed(0), 3300.0);
        assert_eq!(h.go(false), None);
        assert_eq!(html(h.go(true)).as_deref(), Some("abc"));
        for k in 0..250 {
            h.record(step(&k.to_string()), None, 0.0);
        }
        assert_eq!(
            (0..).take_while(|_| h.go(true).is_some()).count(),
            STEPS - 1
        );
        h.start(step("theirs"));
        assert_eq!((h.go(true), h.go(false)), (None, None));
    }
}
