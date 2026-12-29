//! The top bar gives way as the window narrows, by measuring what it needs instead of at
//! fixed widths: first go the words beside the check's counts (what only the strict check
//! finds), then the search and the chips lose their labels, then the tabs show only their
//! icons, and when that is not enough the bar wraps onto further lines. Nothing is cut: a
//! label goes before it would be clipped, and comes back once it fits again with a margin,
//! so that it does not flicker at the edge. Under 760 px the bar always wraps (`tyr.css`),
//! so that nothing reaches past the window's edge.

use std::cell::Cell;

use crate::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// The classes of each step, from the full bar to the most compact.
const STEPS: [&str; 4] = [
    "compact-notes",
    "compact-chips",
    "compact-tabs",
    "compact-wraps",
];

/// The room a label needs beyond its width to come back.
const MARGIN: i32 = 24;

/// The step after `level` (0: full; 1: without the words beside the check's counts; 2: chips
/// without labels too; 3: tabs too; 4: on further lines), given the width the bar needs at `level`, what it needed one step fuller when last seen there,
/// and the width it has; `None` keeps `level`.
pub fn next_level(level: usize, need: i32, fuller: Option<i32>, avail: i32) -> Option<usize> {
    if need > avail && level < STEPS.len() {
        Some(level + 1)
    } else if level > 0 && fuller.is_some_and(|n| n + MARGIN <= avail) {
        Some(level - 1)
    } else {
        None
    }
}

/// What the bar needs at each step, once it needed `n` at `level`. On further lines each item
/// is as wide as on one, so that `n` is what one line needs too: when a request is answered or
/// a count gets shorter, the bar goes back to one line without the window being widened.
fn noted(mut needs: Needs, level: usize, n: i32) -> Needs {
    needs[level] = Some(n);
    if level == STEPS.len() {
        needs[level - 1] = Some(n);
    }
    needs
}

type Needs = [Option<i32>; STEPS.len() + 1];

thread_local! {
    static LEVEL: Cell<usize> = const { Cell::new(0) };
    /// What the bar needed at each step when it was last laid out so.
    static NEEDS: Cell<Needs> = const { Cell::new([None; STEPS.len() + 1]) };
}

/// What an item needs that is `width` wide now and may shrink to `least` (0: it may not): a
/// name that is cut to fit fills the bar to a fraction of a pixel at every width, so that its
/// width of the moment says nothing of whether the bar is too narrow.
fn needed(width: f64, least: f64) -> f64 {
    if least > 0.0 { least.min(width) } else { width }
}

/// The width the bar's contents need: each item as wide as it wants (the tabs all of
/// theirs, though they may scroll; the project's name, where it may be cut, the least it is
/// cut to) with its margin, the end group's margin nothing, with the gaps and the padding.
/// Under 760 px the tabs wrap instead; there it is on further lines at every step.
fn need(top: &web_sys::HtmlElement) -> i32 {
    let Some(w) = web_sys::window() else {
        return 0;
    };
    let px = |e: &web_sys::Element, p: &str| -> f64 {
        w.get_computed_style(e)
            .ok()
            .flatten()
            .and_then(|s| s.get_property_value(p).ok())
            .and_then(|v| v.trim_end_matches("px").parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let kids = top.children();
    let mut sum = px(top, "padding-left") + px(top, "padding-right");
    let mut shown = 0;
    for i in 0..kids.length() {
        let Some(k) = kids
            .item(i)
            .and_then(|k| k.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            continue;
        };
        if k.offset_width() == 0 && k.offset_height() == 0 {
            continue;
        }
        shown += 1;
        let cl = k.class_list();
        // The end group's margin is the free space itself (`auto`): it needs nothing.
        if !cl.contains("top-end") {
            sum += px(&k, "margin-left");
        }
        // In fractions: whole pixels, each rounded, can add up to less than what they take.
        let width = k.get_bounding_client_rect().width();
        sum += if cl.contains("tabs") {
            width.max(k.scroll_width().into())
        } else if cl.contains("select-wrap") {
            needed(width, px(&k, "min-width"))
        } else {
            width
        };
    }
    let gaps = f64::from((shown - 1).max(0)) * px(top, "column-gap");
    (sum + gaps).ceil() as i32
}

/// Lay the bar out at the step that fits it.
fn fit(top: &web_sys::HtmlElement) {
    let avail = top.client_width();
    if avail == 0 {
        return;
    }
    let cl = top.class_list();
    let mut level = LEVEL.with(Cell::get);
    // Each move measures the bar anew; a few at most settle it.
    for _ in 0..STEPS.len() + 2 {
        for (k, c) in STEPS.iter().enumerate() {
            let _ = if k < level {
                cl.add_1(c)
            } else {
                cl.remove_1(c)
            };
        }
        let n = need(top);
        let needs = noted(NEEDS.with(Cell::get), level, n);
        NEEDS.with(|c| c.set(needs));
        let fuller = level.checked_sub(1).and_then(|l| needs[l]);
        match next_level(level, n, fuller, avail) {
            Some(l) => level = l,
            None => break,
        }
    }
    for (k, c) in STEPS.iter().enumerate() {
        let _ = if k < level {
            cl.add_1(c)
        } else {
            cl.remove_1(c)
        };
    }
    LEVEL.with(|c| c.set(level));
}

/// Keep the bar fitted as the window is resized and its contents change (counts, the
/// project's name, buttons that come and go).
pub fn watch(top: web_sys::HtmlElement) {
    let t = top.clone();
    let cb = Closure::<dyn Fn()>::new(move || fit(&t));
    let f: &js_sys::Function = cb.as_ref().unchecked_ref();
    if let Ok(o) = web_sys::ResizeObserver::new(f) {
        o.observe(&top);
        std::mem::forget(o);
    }
    if let Ok(o) = web_sys::MutationObserver::new(f) {
        let init = web_sys::MutationObserverInit::new();
        init.set_child_list(true);
        init.set_subtree(true);
        init.set_character_data(true);
        let _ = o.observe_with_options(&top, &init);
        std::mem::forget(o);
    }
    cb.forget();
    fit(&top);
}

/// Watch the bar once it is in the page.
pub fn watched(node: NodeRef<leptos::html::Header>) {
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        match node.get() {
            Some(h) => {
                watch(h);
                true
            }
            None => false,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="64b6f403-e4f5-4553-9430-597f3e00826c" type="unittest">
    /// The top bar gives way a step at a time when what it needs exceeds its width (the words
    /// on what only the strict check finds, the chips' labels, the tabs', then it wraps onto
    /// further lines, the frame's row and the outline making room), and takes a step back only when the fuller bar fits
    /// with a margin, so that it does not flicker at the edge.
    /// <tyr-link type="verifies" target="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn top_bar_gives_way_by_measure() {
        // Fits: stays full.
        assert_eq!(next_level(0, 1000, None, 1200), None);
        // Short: the strict check's words go, the chips' labels, the tabs', then it wraps; no
        // further.
        assert_eq!(next_level(0, 1300, None, 1200), Some(1));
        assert_eq!(next_level(1, 1250, Some(1300), 1200), Some(2));
        assert_eq!(next_level(2, 1250, Some(1250), 1200), Some(3));
        assert_eq!(next_level(3, 1250, Some(1250), 1200), Some(4));
        assert_eq!(next_level(4, 1250, Some(1250), 1200), None);
        let css = include_str!("../static/tyr.css");
        for rule in [
            ".top.compact-notes .chip-note",
            ".top.compact-chips .chip-label",
            ".top.compact-tabs .tab-label",
            // The frame's first row grows with the bar, so that it covers nothing.
            "  .app:has(> .top.compact-wraps) { grid-template-rows: auto auto 1fr; }",
            "  .app:has(> .top.compact-wraps) .outline { max-height: calc(100vh - 133px); }",
            "  .top.compact-wraps { flex-wrap: wrap;",
            "  .top.compact-wraps .top-end { flex-wrap: wrap; justify-content: flex-end; max-width: 100%; }",
        ] {
            assert!(css.contains(rule), "{rule}");
        }
        assert!(include_str!("shell/top_bar.rs").contains("class=\"muted chip-note\""));
        // Wider again: back only with the margin.
        assert_eq!(next_level(1, 1100, Some(1300), 1310), None);
        assert_eq!(next_level(1, 1100, Some(1300), 1324), Some(0));
        assert_eq!(next_level(2, 900, Some(1100), 1124), Some(1));
        // On one line again likewise: at no width between does it go to and fro.
        assert_eq!(next_level(3, 926, Some(1100), 925), Some(4));
        for avail in 925..950 {
            assert_eq!(next_level(4, 960, Some(926), avail), None, "{avail}");
        }
        assert_eq!(next_level(4, 960, Some(926), 950), Some(3));
        assert_eq!(next_level(3, 926, Some(1100), 950), None);
        // A request answered: what one line needs now is known from the lines it stands on.
        let needs = noted(
            [None, Some(1400), Some(1200), Some(1040), Some(1040)],
            4,
            970,
        );
        assert_eq!(next_level(4, 970, needs[3], 1000), Some(3));
        assert_eq!(needs[..3], [None, Some(1400), Some(1200)]);
        // The project's name is cut before the bar wraps: it counts with its least width.
        assert_eq!(needed(131.4, 96.0), 96.0);
        assert_eq!(needed(131.4, 0.0), 131.4);
        assert!(
            css.contains(".top.compact-tabs .select-wrap { flex: 0 1 auto; min-width: 96px; }")
        );
        // Not known how much the fuller bar needs: stay.
        assert_eq!(next_level(1, 900, None, 2000), None);
        // A fuller need measured in a narrower bar steps back once, and the new measure
        // steps forward again: one `fit` settles it before anything is drawn.
        assert_eq!(next_level(2, 600, Some(640), 700), Some(1));
        assert_eq!(next_level(1, 900, Some(600), 700), Some(2));
        assert_eq!(next_level(2, 600, Some(900), 700), None);
    }

    /// <tyr-item id="c0322152-619e-40c8-bed4-f797e1d5cb40" type="unittest">
    /// Under 760 px the frame's column is no wider than the window and the top bar wraps
    /// onto further lines, its tabs among themselves, so that every control stays in view.
    /// <tyr-link type="verifies" target="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe"></tyr-link>
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn top_bar_wraps_inside_the_window() {
        let css = include_str!("../static/tyr.css");
        let app = css
            .lines()
            .find(|l| l.starts_with(".app {"))
            .expect("the frame's rule");
        assert!(
            app.contains("grid-template-columns: minmax(0, 1fr)"),
            "{app}"
        );
        let narrow: String = css
            .split("@media (max-width: 759.98px) {")
            .skip(1)
            .map(|b| b.split("\n}").next().unwrap_or(""))
            .collect();
        assert!(narrow.contains(".top { flex-wrap: wrap;"), "{narrow}");
        let tabs = narrow
            .lines()
            .find(|l| {
                l.trim_start()
                    .starts_with(".top .tabs, .top.compact-tabs .tabs {")
            })
            .expect("the tabs' rule under 760 px");
        assert!(tabs.contains("flex-wrap: wrap"), "{tabs}");
        assert!(tabs.contains("max-width: 100%"), "{tabs}");
    }

    /// <tyr-item id="3c95bc8f-8322-422a-8f74-a4b62acf8597" type="unittest">
    /// The top bar holds the navigation at its left, Go to apart from the tabs, and the
    /// status and settings together at its right end (wrapping among themselves under
    /// 760 px), in the order of the page, so that a status that changes never moves Go to
    /// or the tabs.
    /// <tyr-link type="verifies" target="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn top_bar_groups_navigation_and_status() {
        let bar = include_str!("shell/top_bar.rs");
        let at = |s: &str| bar.find(s).unwrap_or_else(|| panic!("{s} in the top bar"));
        let order = [
            "<nav class=\"tabs\"",
            "class=\"search\"",
            "class=\"top-end\"",
            "check-chip",
            "req-btn",
            "feed-btn",
            "Keys and help",
        ];
        for w in order.windows(2) {
            assert!(at(w[0]) < at(w[1]), "{} before {}", w[0], w[1]);
        }
        assert!(!bar.contains("class=\"spacer\""));
        // The status and settings are inside the end group, which closes just before the
        // bar does.
        let end = &bar[at("class=\"top-end\"")..at("</header>")];
        let group = end
            .trim_end()
            .strip_suffix("</div>")
            .expect("the group ends the bar");
        assert!(!group.contains("</div>"), "{group}");
        for b in ["check-chip", "req-btn", "feed-btn", "Keys and help"] {
            assert!(group.contains(b), "{b} in the end group");
        }
        let css = include_str!("../static/tyr.css");
        // The wide rules, not their copies in a media query (indented).
        let rule = |sel: &str| -> &str {
            css.lines()
                .find(|l| l.starts_with(sel))
                .unwrap_or_else(|| panic!("{sel} in tyr.css"))
        };
        assert!(rule(".top-end {").contains("margin-left: auto"));
        assert!(rule(".top > .search {").contains("margin-left: var(--s4)"));
        let narrow: String = css
            .split("@media (max-width: 759.98px) {")
            .skip(1)
            .map(|b| b.split("\n}").next().unwrap_or(""))
            .collect();
        assert!(
            narrow.contains(".top > .search { margin-left: 0"),
            "{narrow}"
        );
        // On a phone the group wraps among itself rather than reach past the edge.
        let end = narrow
            .lines()
            .find(|l| l.trim_start().starts_with(".top-end {"))
            .expect("the end group's rule under 760 px");
        assert!(
            end.contains("flex-wrap: wrap") && end.contains("max-width: 100%"),
            "{end}"
        );
        // What is seen is in the page's order, and so is Tab's.
        for l in css.lines() {
            let Some((sel, body)) = l.split_once('{') else {
                continue;
            };
            if sel.contains(".top ") || sel.contains(".top.") || sel.contains(".top-end") {
                let reorders = body
                    .split(';')
                    .any(|d| d.trim().starts_with("order:") || d.contains("row-reverse"));
                assert!(!reorders, "{l}");
            }
        }
    }
}
