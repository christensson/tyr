//! Pane widths: the tree, the inspector and the Document outline are resized by dragging
//! their edge (or with ← → on it), and keep their width across visits.

use leptos::prelude::*;

use crate::state::{save, saved, store};

/// A pane with a width the user sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Nav,
    Inspector,
    Outline,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Pane::Nav, Pane::Inspector, Pane::Outline];

    fn index(self) -> usize {
        self as usize
    }

    /// The saved width's key, the default, the least and the most.
    fn spec(self) -> (&'static str, i32, i32, i32) {
        match self {
            Pane::Nav => ("tyr-w-nav", 280, 200, 600),
            Pane::Inspector => ("tyr-w-insp", 340, 260, 720),
            Pane::Outline => ("tyr-w-outline", 200, 120, 480),
        }
    }

    /// The CSS variable the width is given to.
    pub fn var(self) -> &'static str {
        match self {
            Pane::Nav => "--nav-w",
            Pane::Inspector => "--insp-w",
            Pane::Outline => "--outline-w",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Pane::Nav => "Resize the tree",
            Pane::Inspector => "Resize the item pane",
            Pane::Outline => "Resize the outline",
        }
    }

    /// Dragging the edge to the right widens the pane (else it narrows it: the inspector
    /// is at the right edge).
    fn grows_right(self) -> bool {
        self != Pane::Inspector
    }
}

/// The main area keeps at least this width beside the tree and the inspector.
const MAIN_MIN: i32 = 360;

/// `w` within `min`–`max`, and no wider than `room` (what leaves the main area its
/// least width), though never under `min`.
pub fn clamp_width(w: i32, min: i32, max: i32, room: i32) -> i32 {
    w.min(max).min(room).max(min)
}

/// Below this window width the inspector is under the perspective, not beside it.
const INSPECTOR_BELOW: i32 = 1100;

/// How wide `p` may be in a window `win` wide, the others as wide as `ws`.
fn room_in(p: Pane, ws: [i32; 3], win: i32) -> i32 {
    let insp = if win > INSPECTOR_BELOW { ws[1] } else { 0 };
    match p {
        Pane::Nav => win - insp - MAIN_MIN,
        Pane::Inspector => win - ws[0] - MAIN_MIN,
        // The outline shares the main area with the document.
        Pane::Outline => win - ws[0] - insp - MAIN_MIN,
    }
}

/// `ws` made to fit a window `win` wide: the inspector gives way first, then the tree,
/// then the outline.
pub fn fit(mut ws: [i32; 3], win: i32) -> [i32; 3] {
    for p in [Pane::Inspector, Pane::Nav, Pane::Outline] {
        let (_, _, min, max) = p.spec();
        ws[p.index()] = clamp_width(ws[p.index()], min, max, room_in(p, ws, win));
    }
    ws
}

fn window_width() -> i32 {
    web_sys::window()
        .and_then(|w| w.inner_width().ok())
        .and_then(|v| v.as_f64())
        .unwrap_or(1440.0) as i32
}

/// The widths saved by an earlier visit (else the defaults), fitted to the window, and
/// fitted again whenever the window is resized (not saved: a wider window gets them back
/// after a reload).
pub fn load() -> [i32; 3] {
    let ws = Pane::ALL.map(|p| {
        let (key, def, _, _) = p.spec();
        saved(key).and_then(|v| v.parse().ok()).unwrap_or(def)
    });
    if let Some(w) = web_sys::window() {
        let cb = wasm_bindgen::closure::Closure::<dyn Fn()>::new(|| {
            store().widths.update(|ws| *ws = fit(*ws, window_width()));
        });
        let _ = w.add_event_listener_with_callback(
            "resize",
            wasm_bindgen::JsCast::unchecked_ref(cb.as_ref()),
        );
        cb.forget();
    }
    fit(ws, window_width())
}

/// The width of `p` now.
pub fn width(p: Pane) -> i32 {
    store().widths.with(|w| w[p.index()])
}

/// The style that gives the panes' widths to the layout.
pub fn style(panes: &[Pane]) -> impl Fn() -> String + Copy + Send + Sync + 'static {
    let panes: [Option<Pane>; 3] = std::array::from_fn(|i| panes.get(i).copied());
    move || {
        panes
            .iter()
            .flatten()
            .map(|p| format!("{}: {}px;", p.var(), width(*p)))
            .collect()
    }
}

/// How wide `p` may be with the window as wide as it is.
fn room(p: Pane) -> i32 {
    room_in(p, store().widths.get_untracked(), window_width())
}

/// The most `p` may be now, as the separator announces it.
fn most(p: Pane) -> i32 {
    let (_, _, min, max) = p.spec();
    max.min(room(p)).max(min)
}

fn set(p: Pane, w: i32) {
    let (_, _, min, max) = p.spec();
    let w = clamp_width(w, min, max, room(p));
    store().widths.update(|ws| ws[p.index()] = w);
}

fn keep(p: Pane) {
    save(p.spec().0, &width(p).to_string());
}

fn resizing(on: bool) {
    if let Some(b) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.body())
    {
        let _ = if on {
            b.class_list().add_1("resizing")
        } else {
            b.class_list().remove_1("resizing")
        };
    }
}

/// The draggable edge of pane `p`: a separator, as screen readers know it, that ← and →
/// move too (Shift: further); a double-click or Home sets the default width again.
#[component]
pub fn Splitter(pane: Pane) -> impl IntoView {
    let (_, def, min, _) = pane.spec();
    let sign = if pane.grows_right() { 1 } else { -1 };
    // Where a drag started: the pointer's x and the width then.
    let start = RwSignal::new(None::<(i32, i32)>);
    // A drag ends however the pointer is let go: released, cancelled or captured away.
    let end = move || {
        if start.get_untracked().is_some() {
            start.set(None);
            resizing(false);
            keep(pane);
        }
    };
    let controls = match pane {
        Pane::Nav => "nav",
        Pane::Inspector => "inspector",
        Pane::Outline => "outline",
    };
    let class = match pane {
        Pane::Nav => "splitter nav-split",
        Pane::Inspector => "splitter insp-split",
        Pane::Outline => "splitter outline-split",
    };
    view! {
        <div class=class role="separator" aria-orientation="vertical" tabindex="0"
            aria-label=pane.label() title=format!("{} (drag, or ← →; double-click resets)", pane.label())
            aria-controls=controls aria-valuemin=min.to_string() aria-valuemax=move || most(pane).to_string()
            aria-valuenow=move || width(pane).to_string() aria-valuetext=move || format!("{} pixels", width(pane))
            class:dragging=move || start.with(Option::is_some)
            on:pointerdown=move |ev: web_sys::PointerEvent| {
                if ev.button() != 0 {
                    return;
                }
                ev.prevent_default();
                if let Some(t) = ev.current_target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok()) {
                    let _ = t.set_pointer_capture(ev.pointer_id());
                }
                start.set(Some((ev.client_x(), width(pane))));
                resizing(true);
            }
            on:pointermove=move |ev: web_sys::PointerEvent| {
                if let Some((x, w)) = start.get_untracked() {
                    set(pane, w + sign * (ev.client_x() - x));
                }
            }
            on:pointerup=move |_| end()
            on:pointercancel=move |_| end()
            on:lostpointercapture=move |_| end()
            on:dblclick=move |_| { set(pane, def); keep(pane); }
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                let step = if ev.shift_key() { 64 } else { 16 };
                let d = match ev.key().as_str() {
                    "ArrowLeft" => -step,
                    "ArrowRight" => step,
                    "Home" => { ev.prevent_default(); set(pane, def); keep(pane); return; }
                    _ => return,
                };
                ev.prevent_default();
                ev.stop_propagation();
                set(pane, width(pane) + sign * d);
                keep(pane);
            }>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="9ac7cd3f-b940-4748-b01f-2f8e857f91fd" type="unittest">
    /// A pane is never narrower than its least width nor wider than its most, nor than
    /// the room the window leaves; a saved width out of bounds is brought within them.
    /// <tyr-link type="verifies" target="11e7a6f3-13a7-4b65-bba1-164bbacd179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn widths_stay_within_bounds() {
        assert_eq!(clamp_width(300, 200, 600, 2000), 300);
        assert_eq!(clamp_width(100, 200, 600, 2000), 200);
        assert_eq!(clamp_width(900, 200, 600, 2000), 600);
        // A narrow window: the room wins over the most, the least over the room.
        assert_eq!(clamp_width(500, 200, 600, 400), 400);
        assert_eq!(clamp_width(500, 200, 600, 100), 200);
        for p in Pane::ALL {
            let (_, def, min, max) = p.spec();
            assert!(min <= def && def <= max, "{p:?}");
        }
        // Widths saved in a wide window leave the perspective room in a narrower one:
        // the inspector gives way first.
        let ws = fit([600, 720, 480], 1280);
        assert_eq!(ws[0] + ws[1] + MAIN_MIN, 1280, "{ws:?}");
        assert_eq!(ws, [600, 320, 120], "{ws:?}");
        // Under 1100px the inspector is below: the tree may take what it leaves.
        assert_eq!(fit([600, 720, 200], 1000)[0], 600);
        // The defaults fit a 1280px window as they are.
        let def = Pane::ALL.map(|p| p.spec().1);
        assert_eq!(fit(def, 1280), def);
    }
}
