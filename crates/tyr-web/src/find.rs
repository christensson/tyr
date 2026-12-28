//! Find in what the view shows (Ctrl+F in Browse and Document): every match of a text in
//! the rendered text of the item page or the document, marked with the CSS Custom
//! Highlight API, so that no element of the view is changed. What the view hides (prose
//! with "Items only") is not rendered, and is not searched.

use std::cell::RefCell;

use crate::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

use crate::icons::{Icon, icon};
use crate::state::{Persp, store};

/// The find bar's state.
#[derive(Clone, Copy)]
pub struct FindState {
    pub open: RwSignal<bool>,
    pub query: RwSignal<String>,
    /// How many matches, and which is the current one (from 0).
    pub count: RwSignal<usize>,
    pub current: RwSignal<usize>,
}

impl FindState {
    pub fn new() -> FindState {
        FindState {
            open: RwSignal::new(false),
            query: RwSignal::new(String::new()),
            count: RwSignal::new(0),
            current: RwSignal::new(0),
        }
    }
}

/// A character as compared: case left out.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Where a match starts or ends: a run of text, and a UTF-16 offset in it (as a DOM
/// `Range` counts).
pub type At = (usize, u32);

/// The matches of `query` in `runs` (text nodes in order, each with the block it is in):
/// a match may span runs of one block, never two blocks. Case is ignored.
pub fn matches(runs: &[(usize, String)], query: &str) -> Vec<(At, At)> {
    let q: Vec<char> = query.chars().map(fold).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k < runs.len() {
        let block = runs[k].0;
        // The block's characters: folded, with where each starts and ends.
        let mut chars: Vec<(char, At, At)> = Vec::new();
        while k < runs.len() && runs[k].0 == block {
            let mut off = 0u32;
            for c in runs[k].1.chars() {
                let n = c.len_utf16() as u32;
                chars.push((fold(c), (k, off), (k, off + n)));
                off += n;
            }
            k += 1;
        }
        let mut i = 0;
        while i + q.len() <= chars.len() {
            if chars[i..i + q.len()]
                .iter()
                .map(|c| c.0)
                .eq(q.iter().copied())
            {
                out.push((chars[i].1, chars[i + q.len() - 1].2));
                i += q.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

thread_local! {
    /// The ranges of the matches now marked, in order.
    static RANGES: RefCell<Vec<web_sys::Range>> = const { RefCell::new(Vec::new()) };
    static OBSERVER: RefCell<Option<web_sys::MutationObserver>> = const { RefCell::new(None) };
    /// Where the keyboard was when the bar opened.
    static WAS: RefCell<Option<crate::keyboard::Was>> = const { RefCell::new(None) };
}

/// Find works in these perspectives, on what their view shows.
pub fn available(p: Persp) -> bool {
    matches!(p, Persp::Browse | Persp::Document)
}

/// The element whose text is searched: the item page, or the document.
fn container() -> Option<web_sys::Element> {
    let d = web_sys::window()?.document()?;
    d.query_selector("#main .item-page, #main .doc")
        .ok()
        .flatten()
}

/// Whether `el` is drawn: `checkVisibility()` where the browser has it.
fn visible(el: &web_sys::Element) -> bool {
    let f = js_sys::Reflect::get(el, &"checkVisibility".into()).ok();
    match f.and_then(|f| f.dyn_into::<js_sys::Function>().ok()) {
        Some(f) => f.call0(el).map(|v| v.is_truthy()).unwrap_or(true),
        None => true,
    }
}

/// The text runs of `root` that are shown, each with its block (the nearest paragraph,
/// heading, list item, cell or block element), controls and the find bar left out.
fn runs(root: &web_sys::Element) -> (Vec<web_sys::Node>, Vec<(usize, String)>) {
    let mut nodes = Vec::new();
    let mut runs = Vec::new();
    let Some(d) = web_sys::window().and_then(|w| w.document()) else {
        return (nodes, runs);
    };
    // NodeFilter.SHOW_TEXT
    let Ok(walker) = d.create_tree_walker_with_what_to_show(root, 4) else {
        return (nodes, runs);
    };
    let mut blocks: Vec<web_sys::Element> = Vec::new();
    while let Ok(Some(n)) = walker.next_node() {
        let Some(el) = n.parent_element() else {
            continue;
        };
        let text = n.text_content().unwrap_or_default();
        if text.trim().is_empty()
            || el
                .closest("button, svg, select, input, textarea, .doc-bar, .no-find")
                .ok()
                .flatten()
                .is_some()
            || !visible(&el)
        {
            continue;
        }
        let block = el
            .closest("p, li, h1, h2, h3, h4, h5, h6, td, th, pre, blockquote, dt, dd, div")
            .ok()
            .flatten()
            .unwrap_or_else(|| root.clone());
        let id = match blocks.iter().position(|b| b == &block) {
            Some(i) => i,
            None => {
                blocks.push(block);
                blocks.len() - 1
            }
        };
        nodes.push(n);
        runs.push((id, text));
    }
    (nodes, runs)
}

/// `CSS.highlights`, where the browser has it.
fn registry() -> Option<JsValue> {
    let css = js_sys::Reflect::get(&js_sys::global(), &"CSS".into()).ok()?;
    let h = js_sys::Reflect::get(&css, &"highlights".into()).ok()?;
    (!h.is_undefined()).then_some(h)
}

fn call(on: &JsValue, method: &str, args: &[JsValue]) {
    if let Ok(f) = js_sys::Reflect::get(on, &method.into())
        && let Ok(f) = f.dyn_into::<js_sys::Function>()
    {
        let _ = f.apply(on, &args.iter().cloned().collect::<js_sys::Array>());
    }
}

/// Mark `ranges` as the highlight `name` (none: remove it).
fn highlight(name: &str, ranges: &[web_sys::Range]) {
    let Some(reg) = registry() else {
        return;
    };
    if ranges.is_empty() {
        call(&reg, "delete", &[name.into()]);
        return;
    }
    let Ok(ctor) = js_sys::Reflect::get(&js_sys::global(), &"Highlight".into()) else {
        return;
    };
    let Ok(ctor) = ctor.dyn_into::<js_sys::Function>() else {
        return;
    };
    let args: js_sys::Array = ranges.iter().map(JsValue::from).collect();
    if let Ok(h) = js_sys::Reflect::construct(&ctor, &args) {
        call(&reg, "set", &[name.into(), h]);
    }
}

/// Remove the marks.
pub fn clear() {
    RANGES.with(|r| r.borrow_mut().clear());
    highlight("tyr-find", &[]);
    highlight("tyr-find-current", &[]);
}

/// Find again: the first match from where the reader is (`None`), the next or previous
/// one (`Some(±1)`), or the same one (`Some(0)`, after the view changed).
pub fn refresh(step: Option<isize>) {
    let f = store().find;
    let q = f.query.get_untracked();
    let Some(root) = container() else {
        clear();
        f.count.set(0);
        return;
    };
    let (nodes, runs) = runs(&root);
    let mut ranges = Vec::new();
    for ((a, ao), (b, bo)) in matches(&runs, &q) {
        let Ok(r) = web_sys::Range::new() else {
            continue;
        };
        if r.set_start(&nodes[a], ao).is_ok() && r.set_end(&nodes[b], bo).is_ok() {
            ranges.push(r);
        }
    }
    let n = ranges.len();
    f.count.set(n);
    highlight("tyr-find", &ranges);
    if n == 0 {
        highlight("tyr-find-current", &[]);
        RANGES.with(|r| *r.borrow_mut() = ranges);
        return;
    }
    let cur = f.current.get_untracked();
    let at = match step {
        // The first match at or below the top of the view.
        None => {
            let top = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("main"))
                .map_or(0.0, |m| m.get_bounding_client_rect().top());
            ranges
                .iter()
                .position(|r| r.get_bounding_client_rect().top() >= top)
                .unwrap_or(0)
        }
        Some(by) => (cur as isize + by).rem_euclid(n as isize) as usize,
    };
    f.current.set(at);
    highlight("tyr-find-current", std::slice::from_ref(&ranges[at]));
    if step != Some(0) {
        show(&ranges[at]);
    }
    RANGES.with(|r| *r.borrow_mut() = ranges);
}

/// Scroll `r` into the middle of the view when it is not in view.
fn show(r: &web_sys::Range) {
    let Some(main) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("main"))
    else {
        return;
    };
    let (m, b) = (
        main.get_bounding_client_rect(),
        r.get_bounding_client_rect(),
    );
    if b.top() >= m.top() + 40.0 && b.bottom() <= m.bottom() - 8.0 {
        return;
    }
    let mid = b.top() - m.top() - m.height() / 2.0;
    main.set_scroll_top(main.scroll_top() + mid as i32);
}

/// Open the bar (Ctrl+F), its text selected; false where find does not work.
pub fn open() -> bool {
    let s = store();
    if !available(s.route.with_untracked(|r| r.persp)) || container().is_none() {
        return false;
    }
    let opens = !s.find.open.get_untracked();
    s.find.open.set(true);
    watch();
    // The bar is drawn after this: focus its input then.
    let focus = wasm_bindgen::closure::Closure::once_into_js(move || {
        // By now Go to, whose command opened it, gave the keyboard back.
        if opens {
            WAS.set(Some(crate::keyboard::was()));
        }
        if let Some(i) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("find-input"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
        {
            crate::keyboard::give(&i);
            i.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(focus.unchecked_ref(), 0);
    }
    refresh(None);
    true
}

/// Close the bar: the keyboard is back where it was, a text being edited at its caret.
pub fn close() {
    let had = crate::keyboard::nowhere() || crate::keyboard::is_in(".find-bar");
    store().find.open.set(false);
    if let Some(w) = WAS.take().filter(|_| had) {
        w.back();
    }
    OBSERVER.with(|o| {
        if let Some(o) = o.borrow_mut().take() {
            o.disconnect();
        }
    });
    clear();
}

/// Find again when the view changes (a revision, Items only, another item), keeping the
/// current match.
fn watch() {
    OBSERVER.with(|o| {
        if o.borrow().is_some() {
            return;
        }
        let Some(main) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("main"))
        else {
            return;
        };
        let due = std::rc::Rc::new(std::cell::Cell::new(false));
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if due.replace(true) {
                return;
            }
            let due = due.clone();
            let later = wasm_bindgen::closure::Closure::once_into_js(move || {
                due.set(false);
                if store().find.open.get_untracked() {
                    refresh(Some(0));
                }
            });
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                    later.unchecked_ref(),
                    120,
                );
            }
        });
        let Ok(obs) = web_sys::MutationObserver::new(cb.as_ref().unchecked_ref()) else {
            return;
        };
        cb.forget();
        let init = web_sys::MutationObserverInit::new();
        init.set_child_list(true);
        init.set_subtree(true);
        init.set_character_data(true);
        init.set_attributes(true);
        init.set_attribute_filter(&js_sys::Array::of1(&"class".into()));
        let _ = obs.observe_with_options(&main, &init);
        *o.borrow_mut() = Some(obs);
    });
}

/// The find bar, over the view's top right.
#[component]
pub fn FindBar() -> impl IntoView {
    let s = store();
    let f = s.find;
    // Leaving Browse and Document closes it.
    crate::effects::effect(move || {
        let p = s.route.with(|r| r.persp);
        if !available(p) && f.open.get_untracked() {
            close();
        }
    });
    let place = move || {
        let r = s.route.get();
        match (r.persp, r.file, r.item) {
            (Persp::Document, Some(file), _) => file,
            (_, _, Some(i)) => s
                .index
                .with(|x| x.find(&i).map_or(i.clone(), crate::state::Row::name)),
            _ => String::new(),
        }
    };
    view! {
        <div class="find-anchor">
            <Show when=move || f.open.get()>
                <div class="find-bar no-find" role="search" aria-label="Find in this view">
                    {icon(Icon::Search)}
                    <label class="find-where" for="find-input">{part(move || format!("Find in {}", place()))}</label>
                    <input id="find-input" type="text" autocomplete="off" spellcheck="false"
                        prop:value=move || f.query.get()
                        on:input=move |ev| { f.query.set(event_target_value(&ev)); refresh(None); }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            match ev.key().as_str() {
                                "Enter" => { ev.prevent_default(); refresh(Some(if ev.shift_key() { -1 } else { 1 })); }
                                "Escape" => { ev.prevent_default(); ev.stop_propagation(); close(); }
                                _ => {}
                            }
                        }/>
                    <span class="find-count" aria-live="polite">{part(move || {
                        let (n, q) = (f.count.get(), f.query.get());
                        if q.is_empty() { String::new() } else if n == 0 { "No matches".into() } else { format!("{} of {n}", f.current.get().min(n - 1) + 1) }
                    })}</span>
                    <button class="icon sm" title="Previous match (Shift+Enter)" aria-label="Previous match" on:click=move |_| refresh(Some(-1))>{icon(Icon::ChevronUp)}</button>
                    <button class="icon sm" title="Next match (Enter)" aria-label="Next match" on:click=move |_| refresh(Some(1))>{icon(Icon::ChevronDown)}</button>
                    <button class="icon sm" title="Close (Esc)" aria-label="Close find" on:click=move |_| close()>{icon(Icon::X)}</button>
                </div>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="09476e07-c0d5-4ba1-9971-0ab0640865df" type="unittest">
    /// Find matches over the text runs of one block, as the browser has split them
    /// (`**brake** light`), never over two blocks; case is ignored, offsets count UTF-16
    /// as a DOM range does, and an empty text finds nothing.
    /// <tyr-link type="verifies" target="5b610156-48e7-4330-97e2-b59112328280"></tyr-link>
    /// </tyr-item>
    #[test]
    fn matches_over_runs() {
        let runs = vec![
            (0, "The ".to_string()),
            (0, "Brake".to_string()),
            (0, " light".to_string()),
            (1, "brake".to_string()),
            (2, " light ✓ brake light".to_string()),
        ];
        let m = matches(&runs, "brake light");
        // In block 0 over two runs, and once in block 2; not from block 1 into block 2.
        assert_eq!(m, vec![((1, 0), (2, 6)), ((4, 9), (4, 20))]);
        assert!(matches(&runs, "").is_empty());
        assert_eq!(matches(&runs, "✓"), vec![((4, 7), (4, 8))]);
    }
}
