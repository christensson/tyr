//! The panes beside the perspective: the tree, the item pane (inspector) and the Document
//! outline. Each is resized by dragging its edge (or with ← → on it), and opened or closed
//! (`t`, `i`, `o`, or its button); both are kept across visits. A window too narrow for a
//! pane closes it to a rail on its own, without saving that, and its rail opens it as a
//! drawer over the perspective.

use crate::prelude::*;

use crate::icons::{Icon, icon};
use crate::state::{Persp, save, saved, store};

/// A pane beside the perspective.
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

    /// The pane's element.
    pub fn id(self) -> &'static str {
        match self {
            Pane::Nav => "nav",
            Pane::Inspector => "inspector",
            Pane::Outline => "outline",
        }
    }

    /// The pane as the user names it, and its key.
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Pane::Nav => ("tree", "t"),
            Pane::Inspector => ("item pane", "i"),
            Pane::Outline => ("outline", "o"),
        }
    }

    /// Dragging the edge to the right widens the pane (else it narrows it: the inspector
    /// is at the right edge).
    fn grows_right(self) -> bool {
        self != Pane::Inspector
    }
}

/// The main area keeps at least this width beside the panes.
const MAIN_MIN: i32 = 360;

/// What Review and Impact keep beside the item pane: a list, and the diff or the cards that
/// are judged, which a narrower part wraps to a few words a line. The tree is open there only
/// where the user opened it in that perspective: with the item pane closed it leaves
/// [`MAIN_MIN`] as everywhere.
const PAIR_MIN: i32 = 720;

/// The width the panes leave the perspective, `inspector` whether the item pane is open.
fn main_min(inspector: bool, own: OwnTree) -> i32 {
    match (inspector, own) {
        (true, OwnTree::Review | OwnTree::Impact) => PAIR_MIN,
        _ => MAIN_MIN,
    }
}

/// A closed pane's width: its rail.
pub const RAIL: i32 = 28;

/// Below this window width the panes are stacked (the CSS does it), and none closes on
/// its own. The CSS says it as `@media (max-width: 759.98px)`, so that a window exactly
/// this wide is wide in both (DESIGN.md: "under 760 px").
pub const STACKED: i32 = 760;

/// `w` within `min`–`max`, and no wider than `room` (what leaves the main area its
/// least width), though never under `min`.
pub fn clamp_width(w: i32, min: i32, max: i32, room: i32) -> i32 {
    w.min(max).min(room).max(min)
}

/// What the user chose for each pane, `None` leaving it to the perspective: the tree,
/// the item pane, the outline, the tree in Review, Search, Impact and Log (which have
/// their own), and Model's tree and item pane.
pub type Choices = [Option<bool>; 9];

/// The perspectives that keep their own choice of the tree, closed at first: they need
/// the width for their two parts (a list and what it shows), as the TUI shows there only
/// the list and what it changed. Model keeps its own choice of the item pane too, also
/// closed at first: it needs the width and uses neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnTree {
    No,
    Review,
    Search,
    Impact,
    Log,
    Model,
}

impl OwnTree {
    pub fn of(p: Persp) -> OwnTree {
        match p {
            Persp::Review => OwnTree::Review,
            Persp::Search => OwnTree::Search,
            Persp::Impact => OwnTree::Impact,
            Persp::Log => OwnTree::Log,
            Persp::Model => OwnTree::Model,
            _ => OwnTree::No,
        }
    }
}

fn choice_at(p: Pane, own: OwnTree) -> usize {
    match (p, own) {
        (Pane::Nav, OwnTree::Review) => 3,
        (Pane::Nav, OwnTree::Search) => 4,
        (Pane::Nav, OwnTree::Impact) => 5,
        (Pane::Nav, OwnTree::Log) => 6,
        (Pane::Nav, OwnTree::Model) => 7,
        (Pane::Inspector, OwnTree::Model) => 8,
        _ => p.index(),
    }
}

/// The stored choices, at the places `choice_at` gives: the panes as every perspective
/// shares them first (open at first), then a perspective's own (closed at first, see
/// `wanted`).
const CHOICE_KEYS: [&str; 9] = [
    "tyr-open-nav",
    "tyr-open-insp",
    "tyr-open-outline",
    "tyr-open-nav-review",
    "tyr-open-nav-search",
    "tyr-open-nav-impact",
    "tyr-open-nav-log",
    "tyr-open-nav-model",
    "tyr-open-insp-model",
];

/// Whether the user wants `p` open in a window `win` wide: as chosen, else every pane but
/// those with a choice of their own in the perspective (`OwnTree`), and but the tree where
/// the panes are stacked: it would stand above the perspective and push it down.
pub fn wanted(c: &Choices, p: Pane, own: OwnTree, win: i32) -> bool {
    let at = choice_at(p, own);
    // The shared choices come first in `CHOICE_KEYS`; a perspective's own start closed.
    c[at].unwrap_or(at < Pane::ALL.len() && (p != Pane::Nav || win >= STACKED))
}

/// The panes as laid out: which are open, and how wide each is when open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub open: [bool; 3],
    pub widths: [i32; 3],
}

/// What a pane takes: its width when open, else its rail; the outline only in Document.
fn taken(p: Pane, open: [bool; 3], ws: [i32; 3], doc: bool) -> i32 {
    match (p, open[p.index()]) {
        (Pane::Outline, _) if !doc => 0,
        (_, true) => ws[p.index()],
        (_, false) => RAIL,
    }
}

/// The perspective as its panes are laid out: which have its own choice (`OwnTree`), and
/// whether it is Document (the outline).
type Shown = (OwnTree, bool);

/// How wide `p` may be in a window `win` wide, beside the others as they are.
fn room_in(p: Pane, open: [bool; 3], ws: [i32; 3], win: i32, (own, doc): Shown) -> i32 {
    let others: i32 = Pane::ALL
        .into_iter()
        .filter(|&o| o != p)
        // The outline shares the main area with the document: the tree and the item
        // pane leave room for both, not for the outline itself.
        .filter(|&o| p == Pane::Outline || o != Pane::Outline)
        .map(|o| taken(o, open, ws, doc))
        .sum();
    let inspector = p == Pane::Inspector || open[Pane::Inspector.index()];
    win - others - main_min(inspector, own)
}

/// The panes of the perspective `shown` in a window `win` wide: those `want`ed open, less
/// those it has no room for (an open pane needs its width, at most its default, and the
/// perspective its [`main_min`]), the item pane closing first, then the tree, then the outline;
/// and the widths `ws` made to fit, in the same order.
pub fn lay_out(want: [bool; 3], ws: [i32; 3], win: i32, shown: Shown) -> Layout {
    let (own, doc) = shown;
    let mut open = want;
    if win >= STACKED {
        let modest = Pane::ALL.map(|p| ws[p.index()].min(p.spec().1));
        for p in [Pane::Inspector, Pane::Nav, Pane::Outline] {
            let need: i32 = Pane::ALL
                .into_iter()
                .map(|q| taken(q, open, modest, doc))
                .sum::<i32>()
                + main_min(p == Pane::Inspector, own);
            if need <= win {
                break;
            }
            if p != Pane::Outline || doc {
                open[p.index()] = false;
            }
        }
    }
    let mut widths = ws;
    for p in [Pane::Inspector, Pane::Nav, Pane::Outline] {
        let (_, _, min, max) = p.spec();
        widths[p.index()] = clamp_width(
            widths[p.index()],
            min,
            max,
            room_in(p, open, widths, win, shown),
        );
    }
    Layout { open, widths }
}

fn window_width() -> i32 {
    web_sys::window()
        .and_then(|w| w.inner_width().ok())
        .and_then(|v| v.as_f64())
        .unwrap_or(1440.0) as i32
}

/// The panes' state: the widths and choices saved by an earlier visit (else the
/// defaults), and the window's width, kept as the window is resized.
#[derive(Clone, Copy)]
pub struct Panes {
    /// The widths the user set (fitted to the window only as laid out).
    pub widths: RwSignal<[i32; 3]>,
    pub choices: RwSignal<Choices>,
    /// The pane open as a drawer over the perspective, when the window has no room for it.
    pub drawer: RwSignal<Option<Pane>>,
    pub win: RwSignal<i32>,
    /// The share of Review's height (percent) the item card takes over the changed target.
    pub review_share: RwSignal<i32>,
    /// The share of Search's height (percent) the list of matches takes over the items
    /// read.
    pub search_share: RwSignal<i32>,
    /// The share of the Log's width (percent) its list of commits takes beside the diff.
    pub log_share: RwSignal<i32>,
    /// The share of Impact's width its list of changes takes beside the diff.
    pub impact_share: RwSignal<i32>,
    /// The share of Review's width its list of links takes beside the two cards.
    pub review_list_share: RwSignal<i32>,
    /// The most of the navigator's height (percent) the pinned items take over the tree.
    pub pins_share: RwSignal<i32>,
    /// The share of the navigator's height (percent) the focused item's trace takes over
    /// the tree.
    pub current_share: RwSignal<i32>,
}

/// Review's item card: where its share is saved, the default, the least and the most.
pub const REVIEW_SHARE: (&str, i32, i32, i32) = ("tyr-h-review", 40, 15, 85);

/// Search's list of matches, likewise.
pub const SEARCH_SHARE: (&str, i32, i32, i32) = ("tyr-h-search", 35, 15, 85);

/// The Log's list of commits beside its diff, likewise: a share of the width.
pub const LOG_SHARE: (&str, i32, i32, i32) = ("tyr-w-log", 40, 20, 70);

/// Impact's list of changes beside its diff.
pub const IMPACT_SHARE: (&str, i32, i32, i32) = ("tyr-w-impact", 40, 20, 70);

/// Review's list of links beside its cards (`tyr-h-review` is the cards' own share).
pub const REVIEW_LIST_SHARE: (&str, i32, i32, i32) = ("tyr-w-review", 40, 20, 70);

/// The pinned items over the tree: the most of the navigator's height they take (they
/// fit their rows up to it).
pub const PINS_SHARE: (&str, i32, i32, i32) = ("tyr-h-pins", 30, 10, 50);

/// The focused item's trace (Current) over the tree: the share of the navigator's height
/// it takes while unfolded, whatever its rows, so that the tree under it stays put.
pub const CURRENT_SHARE: (&str, i32, i32, i32) = ("tyr-h-current", 25, 10, 40);

/// The most of the navigator's height the pinned items and Current take together, so
/// that the tree keeps room (the CSS also keeps it at least 30 % and six rows).
pub const SECTIONS_MOST: i32 = 60;

/// The shares Pinned and Current are given, `(pins, current)`, from those set: together
/// at most [`SECTIONS_MOST`], Current giving way first, each at least its least share.
pub fn section_shares(pins: i32, current: i32) -> (i32, i32) {
    let (_, _, cur_min, _) = CURRENT_SHARE;
    (pins, current.min(SECTIONS_MOST - pins).max(cur_min))
}

/// The least width (px) of a list beside its diff, as the CSS's `minmax(300px, …)`.
pub const LIST_LEAST: i32 = 300;

/// A share in percent kept within `min` and `max`, and, of an `extent` in pixels, never
/// under `least` pixels (when that leaves room under `max`): a drag below the CSS's least
/// width would move nothing on the screen while the share moved on.
pub fn clamp_share(p: i32, min: i32, max: i32, least: i32, extent: f64) -> i32 {
    let floor = if least > 0 && extent > 0.0 {
        (f64::from(least) * 100.0 / extent).ceil() as i32
    } else {
        0
    };
    p.clamp(min.max(floor).min(max), max)
}

/// A height or a width shared by two parts of a perspective, divided by a
/// [`ShareSplitter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    /// Review's item card over the changed target.
    Review,
    /// Search's list of matches over the items read.
    Search,
    /// The Log's list of commits beside the diff.
    Log,
    /// Impact's list of changes beside the diff.
    Impact,
    /// Review's list of links beside the cards.
    ReviewList,
    /// The pinned items over the tree, in the navigator.
    Pins,
    /// The focused item's trace over the tree, in the navigator.
    Current,
}

impl Share {
    pub fn spec(self) -> (&'static str, i32, i32, i32) {
        match self {
            Share::Review => REVIEW_SHARE,
            Share::Search => SEARCH_SHARE,
            Share::Log => LOG_SHARE,
            Share::Impact => IMPACT_SHARE,
            Share::ReviewList => REVIEW_LIST_SHARE,
            Share::Pins => PINS_SHARE,
            Share::Current => CURRENT_SHARE,
        }
    }

    pub fn signal(self) -> RwSignal<i32> {
        match self {
            Share::Review => store().panes.review_share,
            Share::Search => store().panes.search_share,
            Share::Log => store().panes.log_share,
            Share::Impact => store().panes.impact_share,
            Share::ReviewList => store().panes.review_list_share,
            Share::Pins => store().panes.pins_share,
            Share::Current => store().panes.current_share,
        }
    }

    /// Whether the two parts sit side by side (a share of the width), not one above the
    /// other (of the height).
    pub fn across(self) -> bool {
        matches!(self, Share::Log | Share::Impact | Share::ReviewList)
    }

    /// The separator's class, its `aria-orientation` and the keys that make the first
    /// part smaller and larger.
    pub fn axis(self) -> (&'static str, &'static str, (&'static str, &'static str)) {
        if self.across() {
            (
                "splitter list-split",
                "vertical",
                ("ArrowLeft", "ArrowRight"),
            )
        } else {
            ("hsplit", "horizontal", ("ArrowUp", "ArrowDown"))
        }
    }

    /// The least the first part takes, in pixels: a list beside its diff, as the CSS.
    fn least_px(self) -> i32 {
        if self.across() { LIST_LEAST } else { 0 }
    }

    /// The style giving the share to the CSS: `--list-share` on the parts side by side.
    pub fn style(self) -> impl Fn() -> String + Copy + Send + Sync + 'static {
        let share = self.signal();
        move || format!("--list-share: {}%", share.get())
    }

    pub fn clamp(self, p: i32) -> i32 {
        let (_, _, min, max) = self.spec();
        p.clamp(min, max)
    }

    /// What the separator is named, and the element it resizes.
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Share::Review => ("Resize the item and the changed target", "review-item-card"),
            Share::Search => ("Resize the matches and the items read", "search-results"),
            Share::Log => ("Resize the commits and the diff", "log-list"),
            Share::Impact => ("Resize the changes and the diff", "impact-list"),
            Share::ReviewList => ("Resize the links and the cards", "review-list"),
            Share::Pins => ("Resize the pinned items and the tree", "pins"),
            Share::Current => ("Resize the current trace and the tree", "current"),
        }
    }
}

impl Panes {
    pub fn load() -> Self {
        let widths = Pane::ALL.map(|p| {
            let (key, def, min, max) = p.spec();
            saved(key)
                .and_then(|v| v.parse().ok())
                .unwrap_or(def)
                .clamp(min, max)
        });
        let choices = CHOICE_KEYS.map(|k| saved(k).map(|v| v == "1"));
        let win = RwSignal::new(window_width());
        let drawer = RwSignal::new(None::<Pane>);
        if let Some(w) = web_sys::window() {
            let cb = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
                win.set(window_width());
            });
            let _ = w.add_event_listener_with_callback(
                "resize",
                wasm_bindgen::JsCast::unchecked_ref(cb.as_ref()),
            );
            cb.forget();
            // A click outside the drawer closes it.
            let cb = wasm_bindgen::closure::Closure::<dyn Fn(web_sys::Event)>::new(
                move |ev: web_sys::Event| {
                    // Stacked, it stands above the perspective: closed under the pointer, the
                    // click would meet what moves up into its place.
                    let over = win.get_untracked() >= STACKED;
                    let Some(p) = drawer.get_untracked().filter(|_| over) else {
                        return;
                    };
                    let inside = ev
                        .target()
                        .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                        .and_then(|e| e.closest(&format!("#{}", p.id())).ok().flatten())
                        .is_some();
                    if !inside {
                        drawer.set(None);
                    }
                },
            );
            let _ = w.add_event_listener_with_callback(
                "pointerdown",
                wasm_bindgen::JsCast::unchecked_ref(cb.as_ref()),
            );
            cb.forget();
        }
        let share_of = |s: Share| {
            saved(s.spec().0)
                .and_then(|v| v.parse().ok())
                .map_or(s.spec().1, |v| s.clamp(v))
        };
        Panes {
            widths: RwSignal::new(widths),
            choices: RwSignal::new(choices),
            drawer,
            win,
            review_share: RwSignal::new(share_of(Share::Review)),
            search_share: RwSignal::new(share_of(Share::Search)),
            log_share: RwSignal::new(share_of(Share::Log)),
            impact_share: RwSignal::new(share_of(Share::Impact)),
            review_list_share: RwSignal::new(share_of(Share::ReviewList)),
            pins_share: RwSignal::new(share_of(Share::Pins)),
            current_share: RwSignal::new(share_of(Share::Current)),
        }
    }
}

/// The perspective shown.
fn persp() -> Shown {
    store()
        .route
        .with(|r| (OwnTree::of(r.persp), r.persp == Persp::Document))
}

/// The panes as laid out now (tracked).
pub fn layout() -> Layout {
    let p = &store().panes;
    let (shown, win) = (persp(), p.win.get());
    let want = (p.choices).with(|c| Pane::ALL.map(|q| wanted(c, q, shown.0, win)));
    lay_out(want, p.widths.get(), win, shown)
}

/// Whether `p` is open in place (tracked).
pub fn is_open(p: Pane) -> bool {
    layout().open[p.index()]
}

/// Whether `p` is open as a drawer (tracked).
pub fn is_drawer(p: Pane) -> bool {
    store().panes.drawer.get() == Some(p) && !is_open(p)
}

/// The drawer goes when the perspective changes, or when the window has room for its pane
/// again.
pub fn close_stale_drawer() {
    let s = store();
    // Only the perspective: going to another item keeps the drawer.
    let persp = crate::effects::memo(move || s.route.with(|r| r.persp));
    crate::effects::effect(move || {
        let _ = persp.get();
        if s.panes.drawer.with_untracked(Option::is_some) {
            s.panes.drawer.set(None);
        }
    });
    crate::effects::effect(move || {
        if let Some(p) = s.panes.drawer.get()
            && is_open(p)
        {
            s.panes.drawer.set(None);
        }
    });
}

/// What becomes of a pane that was open and is not laid out open any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closed {
    /// It closes to its rail, which gets the keyboard if it was in the pane.
    ToRail,
    /// It stays, as a drawer.
    Drawer,
}

/// A pane closed: by the user (`chosen` closed), by another perspective, or because the window
/// narrowed. Only the last may come while the user is `typing` in it: then it stays.
fn closed(same_persp: bool, chosen: Option<bool>, typing: bool) -> Closed {
    match same_persp && chosen != Some(false) && typing {
        true => Closed::Drawer,
        false => Closed::ToRail,
    }
}

/// What can be typed in.
const FIELDS: &str = ":is([data-form], input, textarea, select, [contenteditable])";

/// Follows the panes that close on their own, for the keyboard ([`closed`]).
pub fn keep_the_keyboard() {
    let s = store();
    let was = StoredValue::new(None::<(Persp, [bool; 3])>);
    crate::effects::effect(move || {
        let now = (s.route.with(|r| r.persp), layout().open);
        let Some((persp, open)) = was.try_update_value(|w| w.replace(now)).flatten() else {
            return;
        };
        for p in Pane::ALL {
            let i = p.index();
            if now.1[i] {
                // Open again as the window widens: its rail goes.
                if !open[i] {
                    off_the_rail(p);
                }
                continue;
            }
            if !open[i] {
                continue;
            }
            let at = choice_at(p, OwnTree::of(now.0));
            let chosen = s.panes.choices.with_untracked(|c| c[at]);
            let typing = crate::keyboard::is_in(&format!("#{} {FIELDS}", p.id()));
            match closed(persp == now.0, chosen, typing) {
                Closed::Drawer => s.panes.drawer.set(Some(p)),
                Closed::ToRail => left(p),
            }
        }
    });
}

/// Open or close `p`, as its key and buttons do. Open in place when the window has room
/// (the choice is saved), else as a drawer over the perspective (nothing saved).
pub fn toggle(p: Pane) {
    let ps = &store().panes;
    if untrack(|| is_drawer(p)) {
        ps.drawer.set(None);
        left(p);
        return;
    }
    let shown = untrack(persp);
    let (own, doc) = shown;
    if p == Pane::Outline && !doc {
        store().toast("The outline is in the Document perspective", false);
        return;
    }
    let win = ps.win.get_untracked();
    let mut want = ps
        .choices
        .with_untracked(|c| Pane::ALL.map(|q| wanted(c, q, own, win)));
    let now = untrack(layout);
    let open = !now.open[p.index()];
    if open {
        off_the_rail(p);
    }
    want[p.index()] = open;
    if open && !lay_out(want, ps.widths.get_untracked(), win, shown).open[p.index()] {
        ps.drawer.set(Some(p));
        return;
    }
    ps.drawer.set(None);
    let at = choice_at(p, own);
    ps.choices.update(|c| c[at] = Some(open));
    save(CHOICE_KEYS[at], if open { "1" } else { "0" });
    if !open {
        left(p);
    }
}

/// `p` opens, by its key or on its own, and its rail goes: the keyboard, if the rail had it,
/// to the button that closes the pane.
fn off_the_rail(p: Pane) {
    if crate::keyboard::is_in(&format!("#{} > .rail", p.id())) {
        crate::keyboard::to(&[&format!("#{} .pane-close", p.id())]);
    }
}

/// `p` closed: the keyboard, if it was in there, to the button that opens it, else the item.
pub fn left(p: Pane) {
    let id = format!("#{}", p.id());
    if crate::keyboard::is_in(&id) {
        crate::keyboard::after(&[&format!("{id} > .rail")]);
    }
}

/// The width of `p` when open, as laid out now.
pub fn width(p: Pane) -> i32 {
    layout().widths[p.index()]
}

/// The style that gives the panes' widths to the layout: a closed pane's column is its
/// rail; a drawer is as wide as the pane would be, within the window.
pub fn style(panes: &[Pane]) -> impl Fn() -> String + Copy + Send + Sync + 'static {
    let panes: [Option<Pane>; 3] = std::array::from_fn(|i| panes.get(i).copied());
    move || {
        let l = layout();
        let win = store().panes.win.get();
        panes
            .iter()
            .flatten()
            .map(|p| {
                let w = l.widths[p.index()];
                let col = if l.open[p.index()] { w } else { RAIL };
                let drawer = store()
                    .panes
                    .widths
                    .with(|ws| ws[p.index()])
                    .min(win - 2 * RAIL - 48);
                format!("{}: {col}px; {}-open: {drawer}px;", p.var(), p.var())
            })
            .collect()
    }
}

/// The rail of a closed pane: a button that opens it (`t`, `i` or `o`).
pub fn rail(p: Pane) -> AnyView {
    let (name, key) = p.name();
    let label = match p {
        Pane::Nav => "Tree",
        Pane::Inspector => "Item",
        Pane::Outline => "Outline",
    };
    let shape = if p == Pane::Inspector {
        Icon::PanelRight
    } else {
        Icon::PanelLeft
    };
    view! {
        <button class="rail" aria-expanded="false" aria-controls=p.id()
            title=format!("Open the {name} ({key})") aria-label=format!("Open the {name}")
            on:click=move |_| { toggle(p); crate::keyboard::to(&[&format!("#{} .pane-close", p.id())]); }>
            {icon(shape)}<span class="rail-label">{label}</span>
        </button>
    }
    .into_any()
}

/// The button in an open pane's header that closes it (or its drawer).
pub fn close_button(p: Pane) -> AnyView {
    let (name, key) = p.name();
    let shape = if p == Pane::Inspector {
        Icon::ChevronRight
    } else {
        Icon::ChevronLeft
    };
    view! {
        <button class="icon sm pane-close" aria-expanded="true" aria-controls=p.id()
            title=format!("Close the {name} ({key})") aria-label=format!("Close the {name}")
            on:click=move |_| { toggle(p); crate::keyboard::to(&[&format!("#{} > .rail", p.id())]); }>{icon(shape)}</button>
    }
    .into_any()
}

/// How wide `p` may be with the window as wide as it is.
fn room(p: Pane) -> i32 {
    let ps = &store().panes;
    let l = untrack(layout);
    let shown = untrack(persp);
    room_in(p, l.open, l.widths, ps.win.get_untracked(), shown)
}

/// The most `p` may be now, as the separator announces it.
fn most(p: Pane) -> i32 {
    let (_, _, min, max) = p.spec();
    max.min(room(p)).max(min)
}

fn set(p: Pane, w: i32) {
    let (_, _, min, max) = p.spec();
    let w = clamp_width(w, min, max, room(p));
    store().panes.widths.update(|ws| ws[p.index()] = w);
}

fn keep(p: Pane) {
    save(p.spec().0, &untrack(|| width(p)).to_string());
}

/// The whole page shows the resizing cursor while a separator is dragged: across for a
/// width, up and down for a height (`rows`).
pub(crate) fn resizing(on: bool, rows: bool) {
    if let Some(b) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.body())
    {
        let c = b.class_list();
        let _ = if on {
            c.add_1("resizing")
                .and_then(|()| if rows { c.add_1("rows") } else { Ok(()) })
        } else {
            c.remove_2("resizing", "rows")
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
            resizing(false, false);
            keep(pane);
        }
    };
    let controls = pane.id();
    let class = match pane {
        Pane::Nav => "splitter nav-split",
        Pane::Inspector => "splitter insp-split",
        Pane::Outline => "splitter outline-split",
    };
    let label = format!("Resize the {}", pane.name().0);
    let title = format!("{label} (drag, or ← →; double-click resets)");
    // Only an open pane has an edge; rebuilt when it opens or closes, not while dragging.
    let open = crate::effects::memo(move || is_open(pane));
    move || {
        open.get().then(|| { let (label, title) = (label.clone(), title.clone()); view! {
        <div class=class role="separator" aria-orientation="vertical" tabindex="0"
            aria-label=label title=title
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
                start.set(Some((ev.client_x(), untrack(|| width(pane)))));
                resizing(true, false);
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
                set(pane, untrack(|| width(pane)) + sign * d);
                keep(pane);
            }>
        </div>
    } })
    }
}

/// The extent of an element's content box, its width (`across`) or its height: its
/// client extent less its padding.
fn content_extent(e: &web_sys::Element, across: bool) -> f64 {
    let sides = if across {
        ["padding-left", "padding-right"]
    } else {
        ["padding-top", "padding-bottom"]
    };
    let pad = web_sys::window()
        .and_then(|w| w.get_computed_style(e).ok().flatten())
        .map_or(0.0, |st| {
            sides
                .iter()
                .filter_map(|p| st.get_property_value(p).ok())
                .filter_map(|v| v.trim_end_matches("px").parse::<f64>().ok())
                .sum()
        });
    let client = if across {
        e.client_width()
    } else {
        e.client_height()
    };
    f64::from(client) - pad
}

/// The item pane where it is not seen: in its place, or over the page as a drawer.
pub fn show_inspector() {
    show(Pane::Inspector);
}

/// The tree for its filter, where it is not seen: as a drawer, so that the choice to have it
/// closed stands.
pub fn show_tree_to_filter() {
    if !untrack(|| is_open(Pane::Nav)) {
        store().panes.drawer.set(Some(Pane::Nav));
    }
}

/// `p` where it is not seen, likewise.
pub fn show(p: Pane) {
    if !untrack(|| is_open(p) || is_drawer(p)) {
        toggle(p);
    }
}

/// The edge between two parts of a perspective: stacked (Review's cards, Search's
/// matches and items), a horizontal separator that sets the upper part's share of the
/// height, dragged or with ↑ ↓; side by side (a list and its diff in the Log, Impact and
/// Review), a vertical one that sets the list's share of the width, dragged or with ← →
/// (Shift: further). A double-click or Home sets the default again. Kept as the pane
/// widths are.
#[component]
pub fn ShareSplitter(#[prop(default = Share::Review)] which: Share) -> impl IntoView {
    let share = which.signal();
    let (key, def, min, max) = which.spec();
    let (label, controls) = which.label();
    let across = which.across();
    let least = which.least_px();
    let (class, orientation, (less, more)) = which.axis();
    let keys = if across { "← →" } else { "↑ ↓" };
    let title = format!("{label} (drag, or {keys}; double-click resets)");
    // Where a drag started: the pointer's x or y, the share then and the parts' extent
    // (the content box, which the share is of).
    let start = RwSignal::new(None::<(i32, i32, f64)>);
    let set = move |p: i32, extent: f64| share.set(clamp_share(p, min, max, least, extent));
    // The parts' extent now, for a key or a double-click.
    let extent = move |ev: &web_sys::Event| {
        ev.current_target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
            .and_then(|el| el.parent_element())
            .map_or(0.0, |p| content_extent(&p, across))
    };
    let keep = move || save(key, &share.get_untracked().to_string());
    let end = move || {
        if start.try_get_untracked().flatten().is_some() {
            start.try_set(None);
            resizing(false, !across);
            keep();
        }
    };
    // Gone while dragged: the drag ends all the same.
    on_cleanup(end);
    view! {
        <div class=class role="separator" aria-orientation=orientation tabindex="0"
            aria-label=label
            title=title
            aria-controls=controls aria-valuemin=min.to_string() aria-valuemax=max.to_string()
            aria-valuenow=move || share.get().to_string() aria-valuetext=move || format!("{} percent", share.get())
            class:dragging=move || start.with(Option::is_some)
            on:pointerdown=move |ev: web_sys::PointerEvent| {
                if ev.button() != 0 {
                    return;
                }
                ev.prevent_default();
                let el = ev.current_target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok());
                let Some(el) = el else { return };
                let _ = el.set_pointer_capture(ev.pointer_id());
                let h = el.parent_element().map_or(0.0, |p| content_extent(&p, across));
                let at = if across { ev.client_x() } else { ev.client_y() };
                // From the share as shown: one under the least width moves at once.
                let from = clamp_share(share.get_untracked(), min, max, least, h);
                start.set(Some((at, from, h.max(1.0))));
                resizing(true, !across);
            }
            on:pointermove=move |ev: web_sys::PointerEvent| {
                if let Some((at, p, h)) = start.get_untracked() {
                    let now = if across { ev.client_x() } else { ev.client_y() };
                    set(p + (f64::from(now - at) * 100.0 / h).round() as i32, h);
                }
            }
            on:pointerup=move |_| end()
            on:pointercancel=move |_| end()
            on:lostpointercapture=move |_| end()
            on:dblclick=move |ev: web_sys::MouseEvent| { set(def, extent(&ev)); keep(); }
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                let step = if ev.shift_key() { 15 } else { 5 };
                let d = match ev.key().as_str() {
                    k if k == less => -step,
                    k if k == more => step,
                    "Home" => { ev.prevent_default(); set(def, extent(&ev)); keep(); return; }
                    _ => return,
                };
                ev.prevent_default();
                ev.stop_propagation();
                let e = extent(&ev);
                set(clamp_share(share.get_untracked(), min, max, least, e) + d, e);
                keep();
            }>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="4cdb626e-ed61-44c8-b6a9-d5f875c6fe2c" type="unittest">
    /// The pinned items and Current leave the tree room: together they take at most 60 %
    /// of the navigator, Current giving way first and never under its least share;
    /// Current takes 10–40 %, 25 % at first. The CSS keeps the tree at least 30 % of the
    /// navigator and six rows, lets Current shrink before the pins, and draws Current with
    /// nothing to trace as one line.
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn shares_leave_the_tree_room() {
        assert_eq!(CURRENT_SHARE, ("tyr-h-current", 25, 10, 40));
        assert_eq!(section_shares(30, 25), (30, 25));
        assert_eq!(section_shares(30, 40), (30, 30));
        assert_eq!(section_shares(50, 40), (50, 10));
        assert_eq!(PINS_SHARE, ("tyr-h-pins", 30, 10, 50));
        assert_eq!(section_shares(10, 40), (10, 40));
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".tree").contains("min-height: max(156px, 30%)"));
        assert!(rule(".current").contains("flex: 0 100 auto"));
        assert!(rule(".pins").contains("flex: 0 1 auto"));
        assert!(rule(".current.folded, .current.untraced").contains("height: auto"));
        // `.empty` is the empty states' class (centred, 48 px of padding): not Current's.
        assert!(rule(".empty").contains("padding: 48px"));
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("crate::panes::section_shares("));
        let current = include_str!("current.rs");
        assert!(current.contains("class:untraced=move || root.with(Option::is_none)"));
    }

    /// <tyr-item id="1feae5af-17d2-4d8f-9a8f-af00f745c5d2" type="unittest">
    /// Under 760 px the stacked navigator may take 70 % of the window's height (480 px at
    /// least) and the tree keeps six rows (156 px) with its head whole: Pinned and Current
    /// give way, scrolling after two to five rows (a list of one row keeps its own height).
    /// <tyr-link type="verifies" target="3f1e19ee-c12d-4a86-b7bd-4c2570a45dc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn narrow_navigator_keeps_the_tree() {
        let css = include_str!("../static/tyr.css");
        let narrow = &css[css
            .find(".nav { max-height: max(70vh, 480px);")
            .expect("the narrow navigator")..];
        let narrow = &narrow[..narrow.find("\n}").unwrap_or(narrow.len())];
        for rule in [
            ".tree { flex: 1 1 auto; min-height: 156px; }",
            ".pins-list { flex: 0 1 auto; min-height: 0; max-height: 140px; }",
            ".cur-list { flex: 0 1 auto; min-height: 0; max-height: 104px; }",
            ".pins-list:has(.row ~ .row), .cur-list:has(.row ~ .row) { min-height: 52px; }",
            ".pins:has(.row ~ .row) { min-height: 84px; }",
            ".current:has(.row ~ .row) { min-height: 80px; }",
        ] {
            assert!(narrow.contains(rule), "{rule}");
        }
    }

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
        let ws = lay_out([true; 3], [600, 720, 480], 1280, (OwnTree::No, false)).widths;
        assert_eq!(ws[0] + ws[1] + MAIN_MIN, 1280, "{ws:?}");
        assert_eq!(ws, [600, 320, 120], "{ws:?}");
        // The defaults fit a 1280px window as they are.
        let def = Pane::ALL.map(|p| p.spec().1);
        assert_eq!(
            lay_out([true; 3], def, 1280, (OwnTree::No, true)).widths,
            def
        );
    }

    /// <tyr-item id="5d91316c-f990-43fb-9b99-951495099ed3" type="unittest">
    /// Each pane is open as the user chose, else as the perspective likes (the tree closed
    /// in Review, Search, Impact and Log, the tree and the item pane in Model, each
    /// keeping its own choice, at a place of its own among the stored keys); a window
    /// without room closes the item pane
    /// first, then the tree, then the outline (only in Document), not under 760 px, and a
    /// closed pane leaves its rail.
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn panes_close_as_chosen_and_for_room() {
        let owns = [
            OwnTree::Review,
            OwnTree::Search,
            OwnTree::Impact,
            OwnTree::Log,
            OwnTree::Model,
        ];
        let none: Choices = [None; 9];
        assert!(wanted(&none, Pane::Nav, OwnTree::No, 1440));
        for own in owns {
            assert!(
                !wanted(&none, Pane::Nav, own, 1440),
                "{own:?} starts without the tree"
            );
            assert_eq!(
                wanted(&none, Pane::Inspector, own, 1440),
                own != OwnTree::Model,
                "{own:?}'s item pane"
            );
            assert!(wanted(&none, Pane::Outline, own, 1440));
        }
        assert_eq!(OwnTree::of(Persp::Impact), OwnTree::Impact);
        assert_eq!(OwnTree::of(Persp::Log), OwnTree::Log);
        assert_eq!(OwnTree::of(Persp::Model), OwnTree::Model);
        assert_eq!(OwnTree::of(Persp::Check), OwnTree::No);
        let mut chosen: Choices = [None; 9];
        chosen[..5].copy_from_slice(&[Some(false), None, None, Some(true), Some(true)]);
        assert!(!wanted(&chosen, Pane::Nav, OwnTree::No, 1440));
        assert!(
            wanted(&chosen, Pane::Nav, OwnTree::Review, 1440),
            "Review keeps its own choice"
        );
        assert!(
            wanted(&chosen, Pane::Nav, OwnTree::Search, 1440),
            "Search keeps its own choice"
        );
        let mut impact = none;
        impact[5] = Some(true);
        assert!(wanted(&impact, Pane::Nav, OwnTree::Impact, 1440));
        assert!(
            !wanted(&impact, Pane::Nav, OwnTree::Log, 1440),
            "Log keeps its own"
        );
        assert!(!wanted(&impact, Pane::Nav, OwnTree::Review, 1440));
        // Model's item pane opened is Model's alone; the others' choices are not Model's.
        let mut model = none;
        model[8] = Some(true);
        assert!(wanted(&model, Pane::Inspector, OwnTree::Model, 1440));
        assert!(!wanted(&model, Pane::Nav, OwnTree::Model, 1440));
        let mut shared = none;
        shared[0] = Some(true);
        shared[1] = Some(false);
        assert!(!wanted(&shared, Pane::Inspector, OwnTree::No, 1440));
        assert!(!wanted(&shared, Pane::Nav, OwnTree::Model, 1440));
        assert!(!wanted(&shared, Pane::Inspector, OwnTree::Model, 1440));
        // Every perspective's tree is stored apart, each at a key of its own.
        let mut at: Vec<usize> = [OwnTree::No]
            .into_iter()
            .chain(owns)
            .map(|own| choice_at(Pane::Nav, own))
            .chain([Pane::Inspector, Pane::Outline].map(|p| choice_at(p, OwnTree::No)))
            .chain([choice_at(Pane::Inspector, OwnTree::Model)])
            .collect();
        crate::sort::plain(&mut at);
        at.dedup();
        assert_eq!(at, (0..CHOICE_KEYS.len()).collect::<Vec<_>>());
        let def = Pane::ALL.map(|p| p.spec().1);
        let open = |win, doc| lay_out([true; 3], def, win, (OwnTree::No, doc)).open;
        assert_eq!(open(1440, true), [true; 3]);
        // The outline counts only in Document.
        assert_eq!(open(980, false), [true; 3]);
        assert_eq!(open(979, false), [true, false, true]);
        assert_eq!(open(900, true), [true, false, true]);
        assert_eq!(open(800, true), [false, false, true]);
        // Stacked: nothing closes on its own.
        assert_eq!(open(700, true), [true; 3]);
        // The tree closed to its rail, the item pane keeps all of its width.
        let l = lay_out(
            [false, true, true],
            [600, 720, 200],
            1280,
            (OwnTree::No, false),
        );
        assert_eq!(l.widths[1], 720);
        // Narrow panes need less: a 200px tree stays open where the default would not.
        assert_eq!(
            lay_out([true; 3], [200, 260, 120], 820, (OwnTree::No, false)).open,
            [true; 3]
        );
    }

    /// <tyr-item id="82e22555-aa6e-44c8-8273-94a81be3a792" type="unittest">
    /// A pane that closes leaves the keyboard to its rail, by the user's choice or on its own;
    /// one with a field being typed in stays as a drawer where the window narrowed, and not
    /// where the user closed it or went to another perspective. The key that goes to the
    /// tree's filter opens a closed tree.
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_pane_typed_in_stays_as_the_window_narrows() {
        for chosen in [None, Some(true)] {
            assert_eq!(closed(true, chosen, true), Closed::Drawer);
            assert_eq!(closed(true, chosen, false), Closed::ToRail);
            assert_eq!(closed(false, chosen, true), Closed::ToRail);
        }
        assert_eq!(closed(true, Some(false), true), Closed::ToRail);
        // The app follows its panes from the start, and the filter's key opens the tree.
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("crate::panes::keep_the_keyboard();"));
        let f = "crate::panes::show_tree_to_filter();";
        let then = shell.split(f).nth(1).unwrap().trim_start();
        assert!(then.starts_with(r##"crate::keyboard::to(&["#filter"]);"##));
    }

    /// <tyr-item id="25fe3783-f925-4900-8407-b648b6c677dc" type="unittest">
    /// Review and Impact keep 720 px beside the item pane, which closes to its rail there
    /// under 1088 px; the tree the user opened there, with the item pane closed, stays as long
    /// as in the other perspectives. Under 760 px, where the panes are stacked, the tree is
    /// folded unless the user chose to have it open, and the item pane is open. A row of
    /// Impact's list goes on in a second line where its title would have no room.
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// <tyr-link type="verifies" target="11e7a6f3-13a7-4b65-bba1-164bbacd179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_diff_has_room_in_a_narrow_window() {
        let none: Choices = [None; 9];
        let def = Pane::ALL.map(|p| p.spec().1);
        let open = |c: &Choices, own, win| {
            let want = Pane::ALL.map(|p| wanted(c, p, own, win));
            let l = lay_out(want, def, win, (own, false));
            (l.open[0], l.open[1])
        };
        for own in [OwnTree::Review, OwnTree::Impact] {
            assert_eq!(open(&none, own, 1088), (false, true), "{own:?}");
            assert_eq!(open(&none, own, 1087), (false, false), "{own:?}");
            assert_eq!(open(&none, own, 760), (false, false), "{own:?}");
            // Opened by the user, it is not closed for the diff's sake.
            let mut tree = none;
            tree[choice_at(Pane::Nav, own)] = Some(true);
            for win in [1339, 1087, 760] {
                assert_eq!(open(&tree, own, win), (true, false), "{own:?} at {win}");
            }
            assert_eq!(open(&tree, own, 1340), (true, true), "{own:?}");
            // A wide item pane gives way to the diff, not to less than its least width.
            let wide = |win| lay_out([false, true, true], [280, 720, 200], win, (own, false));
            assert_eq!(wide(1440).widths[1], 1440 - RAIL - PAIR_MIN);
            assert_eq!(wide(1088).widths[1], 340);
        }
        // The tree, widened, gives way to the diff while the item pane is open, and does not
        // close it.
        let both = |nav, win| lay_out([true; 3], [nav, 340, 200], win, (OwnTree::Impact, false));
        let l = both(600, 1340);
        assert_eq!(l.open, [true; 3]);
        assert_eq!(1340 - l.widths[0] - l.widths[1], PAIR_MIN);
        let shown = (OwnTree::Impact, false);
        let most = room_in(Pane::Nav, [true; 3], [200, 340, 200], 1300, shown);
        assert_eq!(both(most, 1300).open, [true; 3]);
        assert_eq!(open(&none, OwnTree::Log, 900), (false, true));
        assert_eq!(open(&none, OwnTree::No, 980), (true, true));
        // Stacked.
        assert_eq!(open(&none, OwnTree::No, STACKED), (true, false));
        assert_eq!(open(&none, OwnTree::No, STACKED - 1), (false, true));
        let mut chosen = none;
        chosen[0] = Some(true);
        assert_eq!(open(&chosen, OwnTree::No, 400), (true, true));
        assert_eq!(open(&none, OwnTree::Review, 700), (false, true));
        let css = include_str!("../static/tyr.css");
        assert!(css.contains("#impact-list .queue li { flex-wrap: wrap; }"));
        assert!(css.contains("#impact-list .queue li > .ltitle { flex-basis: 6em; }"));
    }

    /// <tyr-item id="ef36b830-f5c0-4902-a528-d58a018855a2" type="unittest">
    /// The Log's, Impact's and Review's lists each share the width with the diff (or
    /// the cards) beside them by a vertical separator on the list's border, each kept
    /// under its own key: from 20 % to 70 %, 40 % at first, and never under 300 px, a
    /// share too small for that taken up to it; the stacked shares keep their bounds.
    /// <tyr-link type="verifies" target="11e7a6f3-13a7-4b65-bba1-164bbacd179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lists_share_the_width_with_their_diff() {
        let across = [
            (Share::Log, "tyr-w-log", "log-list", "diff_panel(args)"),
            (
                Share::Impact,
                "tyr-w-impact",
                "impact-list",
                "diff_panel_with(args",
            ),
            (
                Share::ReviewList,
                "tyr-w-review",
                "review-list",
                "class=\"review-cards\"",
            ),
        ];
        for (which, key, list, after) in across {
            assert!(which.across(), "{which:?}");
            assert_eq!(which.least_px(), LIST_LEAST);
            assert_eq!(which.spec(), (key, 40, 20, 70));
            assert_eq!(which.label().1, list);
            // In views/: the share on the grid, then the list, its separator, the diff.
            let views = crate::views::SOURCE;
            let style = format!("class=\"split\" style=crate::panes::Share::{which:?}.style()");
            let at = views.find(&style).unwrap_or_else(|| panic!("no {style}"));
            let next = |from: usize, s: &str| {
                from + views[from..]
                    .find(s)
                    .unwrap_or_else(|| panic!("no {s} after {from}"))
            };
            let id = next(at, &format!("id=\"{list}\""));
            let sep = next(
                id,
                &format!("<crate::panes::ShareSplitter which=crate::panes::Share::{which:?}/>"),
            );
            next(sep, after);
        }
        let keys: Vec<&str> = [
            Share::Review,
            Share::Search,
            Share::Log,
            Share::Impact,
            Share::ReviewList,
        ]
        .iter()
        .map(|s| s.spec().0)
        .collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "{keys:?}");
        for s in [Share::Review, Share::Search] {
            assert!(!s.across() && s.least_px() == 0, "{s:?}");
            assert_eq!(s.axis(), ("hsplit", "horizontal", ("ArrowUp", "ArrowDown")));
        }
        for s in [Share::Log, Share::Impact, Share::ReviewList] {
            assert_eq!(
                s.axis(),
                (
                    "splitter list-split",
                    "vertical",
                    ("ArrowLeft", "ArrowRight")
                )
            );
        }
        // The separator's class, orientation and keys come from `axis`.
        let code = include_str!("panes.rs");
        assert!(code.contains("let (class, orientation, (less, more)) = which.axis();"));
        assert!(code.contains("<div class=class role=\"separator\" aria-orientation=orientation"));
        assert!(code.contains("resizing(true, !across)"));
        // Within 20–70 %, and never under 300 px of the width.
        assert_eq!(clamp_share(10, 20, 70, 300, 2000.0), 20);
        assert_eq!(clamp_share(20, 20, 70, 300, 1000.0), 30);
        assert_eq!(clamp_share(90, 20, 70, 300, 1000.0), 70);
        assert_eq!(clamp_share(50, 20, 70, 300, 400.0), 70);
        assert_eq!(clamp_share(45, 20, 70, 300, 1000.0), 45);
        // Without a least width (the stacked shares), only the bounds.
        assert_eq!(clamp_share(5, 15, 85, 0, 600.0), 15);
        assert_eq!(clamp_share(95, 15, 85, 0, 600.0), 85);
        assert_eq!(clamp_share(60, 15, 85, 0, 0.0), 60);
        // The CSS: the list's column and the separator's place follow the same share.
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".split").contains("minmax(300px, var(--list-share, 40%)) minmax(0, 1fr)"));
        assert!(rule(".split").contains("position: relative"));
        assert!(rule(".list-split").contains("left: max(300px, var(--list-share, 40%))"));
    }

    /// <tyr-item id="f849afd3-6830-4df1-a9bb-35808c51bf7a" type="unittest">
    /// In the Log, Impact and Review the list and the diff (or the cards) beside it each
    /// scroll on its own and the perspective not at all, the diff's placed labels kept
    /// inside their part; stacked below 760 px the page scrolls instead. Each part (in
    /// Review, each card's body) is focusable, the list and the diff labelled regions, so
    /// that Page Down, Home and End scroll it once it is clicked or tabbed into, its focus
    /// ring shown for the keyboard only. The switches above a diff stick
    /// at the top of its part, on the part's background, as the diff scrolls.
    /// <tyr-link type="verifies" target="11e7a6f3-13a7-4b65-bba1-164bbacd179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lists_and_diffs_scroll_on_their_own() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        let split = rule(".split");
        for d in [
            "grid-template-rows: minmax(0, 1fr)",
            "height: 100%",
            "min-height: 0",
        ] {
            assert!(split.contains(d), "{d}");
        }
        let parts = rule(".split > .list-pane, .split > .diff-pane");
        assert!(parts.contains("overflow: auto") && parts.contains("position: relative"));
        assert!(rule(".rcard-body").contains("position: relative"));
        assert!(
            !css.contains("review-split"),
            "Review has its own grid again"
        );
        // Stacked, the page scrolls: the parts grow with what they show (a rule of the
        // narrow block).
        let reset = css
            .lines()
            .find(|l| l.starts_with("  .split, "))
            .expect("the parts reset");
        assert!(reset.contains(".split > .list-pane, .split > .diff-pane"));
        assert!(reset.contains("height: auto") && reset.contains("overflow: visible"));
        assert!(
            css.lines()
                .any(|l| l == "  .split { grid-template-rows: none; }")
        );
        // Log and Impact put their diff in such a part. Each part is a region the
        // keyboard scrolls once it is clicked or tabbed into, its ring for the keyboard.
        let views = crate::views::SOURCE;
        let region = "tabindex=\"0\" role=\"region\"";
        let diff = format!("<div class=\"pad diff-pane\" {region} aria-label=\"Diff\">");
        assert_eq!(views.matches(&diff).count(), 2);
        for (list, label) in [
            ("log-list", "Commits"),
            ("impact-list", "Changes"),
            ("review-list", "Links to review"),
        ] {
            let pane = format!("id=\"{list}\" {region} aria-label=\"{label}\"");
            assert!(views.contains(&pane), "{pane}");
        }
        // Review's card bodies: in their labelled sections already, not regions again.
        assert_eq!(
            views
                .matches("<div class=\"rcard-body\" tabindex=\"0\">")
                .count(),
            3
        );
        let ring = rule(
            ".split > .list-pane:focus-visible, .split > .diff-pane:focus-visible, \
             .rcard-body:focus-visible",
        );
        assert!(ring.contains("outline-offset: -2px"));
        let bar = rule(".diff-bar");
        // At the part's very top: over its padding (`.pad`'s, the card body's).
        for d in [
            "position: sticky",
            "top: calc(-1 * var(--s4))",
            "background: var(--bg)",
        ] {
            assert!(bar.contains(d), "{d}");
        }
        assert!(rule(".pad").contains("padding: var(--s4) "));
        let card = rule(".rcard-body .diff-bar");
        assert!(card.contains("top: calc(-1 * var(--s3))") && card.contains("var(--panel)"));
        assert!(rule(".rcard-body").contains("padding: var(--s3) "));
    }

    /// <tyr-item id="5c46e8bb-ab99-4caf-8f7c-2ef577f3fc96" type="unittest">
    /// A window exactly 760 px wide is wide in the CSS as in the code: every narrow
    /// layout rule applies below `STACKED`, at `max-width: 759.98px`, and the panes stack
    /// at 759 px but not at 760.
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn stacked_below_760_in_css_and_code() {
        let css = include_str!("../static/tyr.css");
        let widths: Vec<&str> = css
            .split("@media (max-width: ")
            .skip(1)
            .filter_map(|b| b.split(')').next())
            .collect();
        assert!(!widths.is_empty());
        let narrow = format!("{}.98px", STACKED - 1);
        assert!(widths.iter().all(|w| *w == narrow), "{widths:?}");
        // At 760 px the panes still close for room; at 759 they stack and stay open.
        assert_eq!(
            lay_out([true; 3], [300; 3], 760, (OwnTree::No, true)).open,
            [false, false, true]
        );
        assert_eq!(
            lay_out([true; 3], [300; 3], 759, (OwnTree::No, true)).open,
            [true; 3]
        );
    }
}
