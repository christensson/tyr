//! The query builder of Search (ADR 0028): the conditions of `tyr_core::query_builder` in
//! groups, drawn as boxes with a guide line, each row with its joiner (and, or), a not
//! chip, field, comparison and value, a menu (⋯) of moves and a handle to drag it by. The
//! query it makes is shown in plain words and as CEL, and written into the search box on
//! Apply. The tree is drawn again only when its shape changes (not as a value is typed),
//! and the control that had the keys gets them back.

use leptos::prelude::*;
use tyr_core::query_builder::{
    self as qb, Builder, Catalog, Condition, Group, Joiner, MAX_DEPTH, Node, Op, Path, Quantifier,
    Section, Shape, Takes,
};
use wasm_bindgen::JsCast;

use crate::choice::{Choice, choice_box, written_view};
use crate::icons::{Icon, icon};
use crate::state::store;

/// A move the row menu offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    IntoAbove,
    IntoBelow,
    Out,
    Wrap,
    Remove,
}

impl Move {
    pub fn label(self) -> &'static str {
        match self {
            Move::Up => "Move up",
            Move::Down => "Move down",
            Move::IntoAbove => "Move into the group above",
            Move::IntoBelow => "Move into the group below",
            Move::Out => "Move out of this group",
            Move::Wrap => "Wrap in a new group",
            Move::Remove => "Remove",
        }
    }
}

/// The moves the menu of the row at `path` offers: only those that can be made.
pub fn moves(b: &Builder, path: &[usize]) -> Vec<Move> {
    let Some((&last, up)) = path.split_last() else {
        return Vec::new();
    };
    let n = b.group(up).map_or(0, |g| g.rows.len());
    let mut out = Vec::new();
    if last > 0 {
        out.push(Move::Up);
    }
    if last + 1 < n {
        out.push(Move::Down);
    }
    if b.group_beside(path, true) {
        out.push(Move::IntoAbove);
    }
    if b.group_beside(path, false) {
        out.push(Move::IntoBelow);
    }
    if !up.is_empty() {
        out.push(Move::Out);
    }
    if up.len() + 2 + b.height(path) <= MAX_DEPTH {
        out.push(Move::Wrap);
    }
    out.push(Move::Remove);
    out
}

/// Makes the move; the moved row's new path (`None` when it was removed or could not
/// move).
pub fn make(b: &mut Builder, path: &[usize], m: Move) -> Option<Path> {
    match m {
        Move::Up => b.shift(path, -1),
        Move::Down => b.shift(path, 1),
        Move::IntoAbove => b.move_into(path, true),
        Move::IntoBelow => b.move_into(path, false),
        Move::Out => b.move_out(path),
        Move::Wrap => b.wrap(path),
        Move::Remove => {
            b.remove(path);
            None
        }
    }
}

/// Where a row dragged from `from` lands when dropped on the row at `over`, before it or
/// after it: the group and the index there, `None` where it cannot go (into itself, deeper
/// than four levels, or where it is).
pub fn drop_place(
    b: &Builder,
    from: &[usize],
    over: &[usize],
    after: bool,
) -> Option<(Path, usize)> {
    let (&i, group) = over.split_last()?;
    if over.starts_with(from) || !b.fits(from, group) || group.starts_with(from) {
        return None;
    }
    let index = i + usize::from(after);
    // Onto its own place: nothing to move.
    if let Some((&fi, fgroup)) = from.split_last()
        && fgroup == group
        && (index == fi || index == fi + 1)
    {
        return None;
    }
    Some((group.to_vec(), index))
}

/// The fields by section, as the field list shows them (`<optgroup>`s), empty sections
/// left out.
pub fn sections(cat: &Catalog) -> Vec<(Section, Vec<&qb::BuilderField>)> {
    Section::ALL
        .iter()
        .map(|s| {
            (
                *s,
                cat.fields
                    .iter()
                    .filter(|f| f.section == *s)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, f)| !f.is_empty())
        .collect()
}

/// The builder with its values left out: what its drawing depends on.
fn skeleton(b: &Builder) -> Builder {
    fn strip(g: &mut Group) {
        for r in &mut g.rows {
            match &mut r.node {
                Node::Cond { cond, .. } => cond.values.clear(),
                Node::Group(inner) => strip(inner),
            }
        }
    }
    let mut s = b.clone();
    strip(&mut s.root);
    s
}

fn key_of(path: &[usize]) -> String {
    let p: Vec<String> = path.iter().map(usize::to_string).collect();
    format!("r{}", p.join("."))
}

/// What every part of the panel shares.
#[derive(Clone, Copy)]
struct Ctx {
    catalog: StoredValue<Catalog>,
    b: RwSignal<Builder>,
    /// The row whose menu is open.
    menu: RwSignal<Option<Path>>,
    /// The row being dragged.
    drag: StoredValue<Option<Path>>,
    /// Where a drop would land: the row shown with a line, and whether after it.
    drop: RwSignal<Option<(Path, bool)>>,
    /// The control that had the keys (`data-k`), given them back after a redraw.
    focus: StoredValue<Option<String>>,
}

impl Ctx {
    /// Makes a move and keeps the keys on the moved row's menu button.
    fn make(self, path: &[usize], m: Move) {
        let mut to = None;
        self.b.update(|b| to = make(b, path, m));
        self.menu.set(None);
        let k = match to {
            Some(p) => format!("{}/menu", key_of(&p)),
            None => "add/r".to_string(),
        };
        self.focus.set_value(Some(k));
        refocus(self.focus);
    }
}

/// Gives the keys back to the control named by `focus`, once the panel is drawn again.
fn refocus(focus: StoredValue<Option<String>>) {
    set_timeout(
        move || {
            let Some(k) = focus.try_get_value().flatten() else {
                return;
            };
            if let Some(el) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| {
                    d.query_selector(&format!(".builder [data-k=\"{k}\"]"))
                        .ok()
                        .flatten()
                })
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        },
        std::time::Duration::from_millis(0),
    );
}

/// The builder panel, opened on the text of the search box.
pub fn panel(
    text: String,
    close: impl Fn() + Copy + Send + Sync + 'static,
    apply: impl Fn(String) + Copy + Send + Sync + 'static,
) -> AnyView {
    let s = store();
    let catalog = StoredValue::new(
        s.model
            .with_untracked(|m| Catalog::from_model_json(m, true)),
    );
    // Words typed in the box: conditions on them; a query of the builder's parts: its
    // tree; any other query was written by hand.
    let start = qb::from_words(&text).or_else(|| catalog.with_value(|c| qb::from_cel(c, &text)));
    let by_hand = start.is_none();
    let rewrite = start
        .as_ref()
        .filter(|b| catalog.with_value(|c| qb::rewrites(c, b, &text)))
        .map(|b| catalog.with_value(|c| qb::to_cel(c, b)));
    let mut b = start.unwrap_or_default();
    if b.root.rows.is_empty() {
        b.root
            .push(Node::cond(new_condition(&catalog.get_value(), "type")));
    }
    let ctx = Ctx {
        catalog,
        b: RwSignal::new(b),
        menu: RwSignal::new(None),
        drag: StoredValue::new(None),
        drop: RwSignal::new(None),
        focus: StoredValue::new(None),
    };
    let b = ctx.b;
    // Opened by the user: the keys go to its first condition.
    crate::shell::focus_in(None, ".builder .qb-tree [data-k$=\"/field\"]");
    let cel = crate::effects::memo(move || catalog.with_value(|c| b.with(|b| qb::to_cel(c, b))));
    let words =
        crate::effects::memo(move || catalog.with_value(|c| b.with(|b| qb::describe(c, b))));
    let shape = crate::effects::memo(move || b.with(skeleton));
    let keys: Vec<String> = s.index.with_untracked(|i| {
        i.rows
            .iter()
            .filter_map(|r| r.key.clone())
            .take(2000)
            .collect()
    });
    view! {
        <div class="search-panel builder" role="dialog" aria-label="Build a query"
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                if ev.key() == "Escape" { ev.stop_propagation(); close(); }
            }
            on:focusin=move |ev: web_sys::FocusEvent| {
                if let Some(k) = ev.target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .and_then(|e| e.get_attribute("data-k"))
                {
                    ctx.focus.set_value(Some(k));
                }
            }>
            <div class="panel-head">
                <h3>"Build a query"</h3>
                <button class="icon sm ghost" aria-label="Close" title="Close (Esc)" on:click=move |_| close()>{icon(Icon::X)}</button>
            </div>
            {by_hand.then(|| view! { <p class="muted">"The query in the box was written by hand: the builder starts over, and replaces it only when applied."</p> })}
            {rewrite.map(|r| view! { <p class="muted qb-note">"Applying rewrites it as: "<code>{r}</code></p> })}
            <datalist id="builder-keys">{keys.into_iter().map(|k| view! { <option value=k></option> }).collect_view()}</datalist>
            <div class="qb-tree">
                {move || {
                    let sk = shape.get();
                    refocus(ctx.focus);
                    group_view(ctx, Vec::new(), &sk.root)
                }}
            </div>
            <p class="qb-words" aria-live="polite">{move || {
                let w = words.get();
                if w.is_empty() { "Finds every item: no whole condition yet.".to_string() } else { format!("Finds items where {w}.") }
            }}</p>
            <div class="panel-foot">
                <code class="cel-preview" title="The query the conditions make">{move || { let c = cel.get(); if c.is_empty() { "(no whole condition yet)".to_string() } else { c } }}</code>
                <button class="sm" on:click=move |_| close()>"Cancel"</button>
                <button class="primary sm" disabled=move || cel.with(String::is_empty) on:click=move |_| apply(cel.get_untracked())>{icon(Icon::Run)}"Apply"</button>
            </div>
        </div>
    }
    .into_any()
}

fn new_condition(c: &Catalog, field: &str) -> Condition {
    let f = c.field(field).or_else(|| c.fields.first());
    let op = f.map(|f| qb::ops_for(f)[0]).unwrap_or(Op::Is);
    Condition {
        field: f.map(|f| f.name.clone()).unwrap_or_default(),
        op,
        values: Vec::new(),
        link: None,
    }
}

/// The group at `path` (the root for the empty one): its quantifier, its rows, and its
/// foot with what can be added.
fn group_view(ctx: Ctx, path: Path, g: &Group) -> AnyView {
    let level = path.len() + 1;
    let q = g.quantifier();
    let offered: Vec<Quantifier> = Quantifier::OFFERED
        .iter()
        .copied()
        .chain([q].into_iter().filter(|q| !Quantifier::OFFERED.contains(q)))
        .collect();
    let runs = g.runs();
    let mixed = g.joiner().is_none();
    let p1 = path.clone();
    let quant = view! {
        <select class="qb-quant" aria-label="How many rows must hold" data-k=format!("{}/q", key_of(&path))
            on:change=move |ev| {
                let label = event_target_value(&ev);
                if let Some(q) = Quantifier::OFFERED.iter().find(|q| q.label() == label) {
                    let p = p1.clone();
                    ctx.b.update(|b| if let Some(g) = b.group_mut(&p) { g.set_quantifier(*q) });
                }
            }>
            {offered.into_iter().map(|o| view! { <option value=o.label() selected=o == q>{o.label()}</option> }).collect_view()}
        </select>
    };
    let rows = g
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let run = runs
                .iter()
                .find(|run| run.contains(&i))
                .cloned()
                .unwrap_or(i..i + 1);
            let bracket = if mixed && run.len() > 1 {
                if i == run.start {
                    "first"
                } else if i + 1 == run.end {
                    "last"
                } else {
                    "mid"
                }
            } else {
                ""
            };
            row_view(ctx, [&path[..], &[i]].concat(), r.joiner, &r.node, bracket)
        })
        .collect_view();
    let deep = level >= MAX_DEPTH;
    let (p2, p3, p4) = (path.clone(), path.clone(), path.clone());
    let n = g.rows.len();
    let gk = key_of(&path);
    view! {
        <div class="qb-group" class:qb-root=path.is_empty() role="group"
            aria-label=format!("Group: {}", q.label())>
            <div class="qb-group-head">
                {quant}<span class="muted">"the following"</span>
            </div>
            <div class="qb-rows">{rows}</div>
            <div class="qb-group-foot"
                on:dragover=move |ev: web_sys::DragEvent| {
                    let Some(from) = ctx.drag.get_value() else { return };
                    let ok = ctx.b.with_untracked(|b| !p4.starts_with(&from) && b.fits(&from, &p4));
                    if ok { ev.prevent_default(); ev.stop_propagation(); }
                }
                on:drop=move |ev: web_sys::DragEvent| {
                    ev.prevent_default();
                    ev.stop_propagation();
                    if let Some(from) = ctx.drag.get_value() {
                        let p = p3.clone();
                        let mut to = None;
                        ctx.b.update(|b| to = b.move_to(&from, &p, n));
                        if let Some(to) = to { ctx.focus.set_value(Some(format!("{}/menu", key_of(&to)))); }
                    }
                    ctx.drag.set_value(None);
                    ctx.drop.set(None);
                }>
                <button class="sm ghost" data-k=format!("{gk}/add") on:click=move |_| {
                    let p = p2.clone();
                    let mut to = None;
                    ctx.b.update(|b| {
                        let c = ctx.catalog.with_value(|c| new_condition(c, "title"));
                        let n = b.group(&p).map_or(0, |g| g.rows.len());
                        to = b.insert(&p, n, Node::cond(c));
                    });
                    if let Some(to) = to { ctx.focus.set_value(Some(format!("{}/field", key_of(&to)))); }
                }>{icon(Icon::Plus)}"Condition"</button>
                <button class="sm ghost" data-k=format!("{gk}/group") disabled=deep
                    title=if deep { "Groups go four levels deep at most" } else { "A group of its own, with one condition" }
                    on:click={
                        let p = path.clone();
                        move |_| {
                            let p = p.clone();
                            let mut to = None;
                            ctx.b.update(|b| {
                                let c = ctx.catalog.with_value(|c| new_condition(c, "title"));
                                let inner = Group { not: false, rows: Vec::new() };
                                let n = b.group(&p).map_or(0, |g| g.rows.len());
                                if let Some(at) = b.insert(&p, n, Node::Group(inner)) {
                                    to = b.insert(&at, 0, Node::cond(c));
                                }
                            });
                            if let Some(to) = to { ctx.focus.set_value(Some(format!("{}/field", key_of(&to)))); }
                        }
                    }>{icon(Icon::Plus)}"Group"</button>
                {deep.then(|| view! { <span class="muted qb-limit">"Four levels at most"</span> })}
            </div>
        </div>
    }
    .into_any()
}

/// A row: the handle, its joiner, then a condition or a group, and its menu.
fn row_view(ctx: Ctx, path: Path, joiner: Joiner, node: &Node, bracket: &'static str) -> AnyView {
    let k = key_of(&path);
    let first = path.last() == Some(&0);
    let pj = path.clone();
    let join = if first {
        view! { <span class="qb-join muted">"where"</span> }.into_any()
    } else {
        view! {
            <select class="qb-join" aria-label="Joined with" data-k=format!("{k}/join")
                on:change=move |ev| {
                    let j = if event_target_value(&ev) == "or" { Joiner::Or } else { Joiner::And };
                    let p = pj.clone();
                    ctx.b.update(|b| b.set_joiner(&p, j));
                }>
                <option value="and" selected=joiner == Joiner::And>"and"</option>
                <option value="or" selected=joiner == Joiner::Or>"or"</option>
            </select>
        }
        .into_any()
    };
    let body = match node {
        Node::Cond { cond, not } => condition_view(ctx, path.clone(), cond, *not),
        Node::Group(g) => group_view(ctx, path.clone(), g),
    };
    let is_group = matches!(node, Node::Group(_));
    let (pd, pdo, pdr, pm) = (path.clone(), path.clone(), path.clone(), path.clone());
    let here = path.clone();
    let line = move |after: bool| {
        let h = here.clone();
        move || {
            ctx.drop
                .with(|d| d.as_ref().is_some_and(|(p, a)| *p == h && *a == after))
        }
    };
    view! {
        <div class="qb-row" class:qb-row-group=is_group data-run=bracket
            class:qb-drop-before=line(false) class:qb-drop-after=line(true)
            on:dragover=move |ev: web_sys::DragEvent| {
                let Some(from) = ctx.drag.get_value() else { return };
                ev.stop_propagation();
                let after = ev.current_target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .map(|e| { let r = e.get_bounding_client_rect(); f64::from(ev.client_y()) > r.top() + r.height() / 2.0 })
                    .unwrap_or(false);
                let ok = ctx.b.with_untracked(|b| drop_place(b, &from, &pdo, after).is_some());
                if ok {
                    ev.prevent_default();
                    let want = Some((pdo.clone(), after));
                    if ctx.drop.with_untracked(|d| *d != want) { ctx.drop.set(want); }
                } else if ctx.drop.with_untracked(Option::is_some) {
                    ctx.drop.set(None);
                }
            }
            on:drop=move |ev: web_sys::DragEvent| {
                ev.prevent_default();
                ev.stop_propagation();
                let Some(from) = ctx.drag.get_value() else { return };
                let after = ctx.drop.with_untracked(|d| d.as_ref().is_some_and(|(_, a)| *a));
                let mut to = None;
                ctx.b.update(|b| {
                    if let Some((g, i)) = drop_place(b, &from, &pdr, after) {
                        to = b.move_to(&from, &g, i);
                    }
                });
                if let Some(to) = to { ctx.focus.set_value(Some(format!("{}/menu", key_of(&to)))); }
                ctx.drag.set_value(None);
                ctx.drop.set(None);
            }>
            <span class="qb-bracket" aria-hidden="true"></span>
            <span class="qb-grip" draggable="true" title="Drag to move" aria-hidden="true"
                on:dragstart=move |ev: web_sys::DragEvent| {
                    ev.stop_propagation();
                    if let Some(dt) = ev.data_transfer() {
                        let _ = dt.set_data("text/plain", "tyr-builder-row");
                        dt.set_effect_allowed("move");
                    }
                    ctx.drag.set_value(Some(pd.clone()));
                }
                on:dragend=move |_| { ctx.drag.set_value(None); ctx.drop.set(None); }>
                {icon(Icon::Grip)}
            </span>
            {join}
            <div class="qb-body">{body}</div>
            {row_menu(ctx, pm, k)}
        </div>
    }
    .into_any()
}

/// The ⋯ button of a row and, when open, its menu of moves.
fn row_menu(ctx: Ctx, path: Path, k: String) -> AnyView {
    let moves = ctx.b.with_untracked(|b| moves(b, &path));
    let (p1, p2) = (path.clone(), path.clone());
    let open = move || ctx.menu.with(|m| m.as_ref() == Some(&p1));
    let open2 = open.clone();
    let k1 = k.clone();
    // The menu opens above the button when there is no room for it below.
    let up = RwSignal::new(false);
    view! {
        <span class="qb-menu-at">
            <button class="icon xs ghost qb-menu-btn" aria-label="Move or remove" title="Move or remove"
                aria-haspopup="menu" aria-expanded=move || open2().to_string() data-k=format!("{k}/menu")
                on:click=move |_| {
                    let p = p2.clone();
                    let was = ctx.menu.with_untracked(|m| m.as_ref() == Some(&p));
                    up.set(false);
                    ctx.menu.set((!was).then_some(p));
                    if !was {
                        place(&k1, up);
                        ctx.focus.set_value(Some(format!("{k1}/m0")));
                        refocus(ctx.focus);
                    }
                }>{icon(Icon::Ellipsis)}</button>
            {move || {
                let p = path.clone();
                let k = k.clone();
                open().then(|| {
                    let n = moves.len();
                    let kb = k.clone();
                    view! {
                        <div class="qb-menu" class:up=move || up.get() role="menu"
                            on:keydown=move |ev: web_sys::KeyboardEvent| {
                                let key = ev.key();
                                if key == "Escape" {
                                    ev.stop_propagation();
                                    ev.prevent_default();
                                    ctx.menu.set(None);
                                    ctx.focus.set_value(Some(format!("{kb}/menu")));
                                    refocus(ctx.focus);
                                } else if key == "ArrowDown" || key == "ArrowUp" {
                                    ev.prevent_default();
                                    let at = ctx.focus.get_value()
                                        .and_then(|f| f.rsplit_once("/m").and_then(|(_, i)| i.parse::<usize>().ok()))
                                        .unwrap_or(0);
                                    let next = if key == "ArrowDown" { (at + 1) % n } else { (at + n - 1) % n };
                                    ctx.focus.set_value(Some(format!("{kb}/m{next}")));
                                    refocus(ctx.focus);
                                }
                            }>
                            {moves.iter().enumerate().map(|(i, m)| {
                                let (m, p) = (*m, p.clone());
                                view! {
                                    <button role="menuitem" class="sm ghost" data-k=format!("{k}/m{i}")
                                        on:click=move |_| ctx.make(&p, m)>{m.label()}</button>
                                }
                            }).collect_view()}
                        </div>
                    }
                })
            }}
        </span>
    }
    .into_any()
}

/// Whether a menu opens upward: only when it needs more room than there is below its
/// button and fits above it (pixels of the builder's visible part).
pub(crate) fn menu_up(below: f64, above: f64, need: f64) -> bool {
    need > below && need <= above
}

/// Once the menu of the row `k` is drawn, opens it upward when it fits only there
/// (`measure`): in a microtask after the one that draws it, so before the page is
/// painted and before the menu's first item takes the keys; else after the draw.
fn place(k: &str, up: RwSignal<bool>) {
    let k = k.to_string();
    leptos::task::spawn_local(async move {
        if !measure(&k, up) {
            set_timeout(
                move || {
                    measure(&k, up);
                },
                std::time::Duration::from_millis(0),
            );
        }
    });
}

/// Measures the open menu of the row `k` against the part of the builder in view and
/// opens it upward when it fits only there; when it fits neither way it stays below,
/// scrolled into view as far as it goes. False when the menu is not drawn yet.
fn measure(k: &str, up: RwSignal<bool>) -> bool {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return true;
    };
    let find = |sel: &str| doc.query_selector(sel).ok().flatten();
    let (Some(btn), Some(menu), Some(panel)) = (
        find(&format!(".builder [data-k=\"{k}/menu\"]")),
        find(&format!(".builder [data-k=\"{k}/m0\"]")).and_then(|m| m.parent_element()),
        find(".builder"),
    ) else {
        return false;
    };
    // The part of the panel in view: within the main area (which scrolls under 760 px)
    // and the window.
    let height = web_sys::window()
        .and_then(|w| w.inner_height().ok())
        .and_then(|h| h.as_f64())
        .unwrap_or(f64::MAX);
    let (top, bottom) = doc
        .get_element_by_id("main")
        .map(|m| m.get_bounding_client_rect())
        .map_or((0.0, height), |m| {
            (m.top().max(0.0), m.bottom().min(height))
        });
    let (b, p) = (
        btn.get_bounding_client_rect(),
        panel.get_bounding_client_rect(),
    );
    let below = p.bottom().min(bottom) - b.bottom();
    let above = b.top() - p.top().max(top);
    let need = menu.get_bounding_client_rect().height() + 2.0;
    if menu_up(below, above, need) {
        // At once too, so that the menu is never laid out below first.
        let _ = menu.class_list().add_1("up");
        up.set(true);
    } else if need > below {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Nearest);
        menu.scroll_into_view_with_scroll_into_view_options(&o);
    }
    true
}

/// A condition: the not chip, field, link type where it must be chosen, comparison,
/// value, and the link type where it narrows reaching.
fn condition_view(ctx: Ctx, path: Path, skel: &Condition, not: bool) -> AnyView {
    let k = key_of(&path);
    let c = ctx.b.with_untracked(|b| match b.node(&path) {
        Some(Node::Cond { cond, .. }) => cond.clone(),
        _ => skel.clone(),
    });
    let cat = ctx.catalog.get_value();
    let Some(field) = cat.field(&c.field).cloned() else {
        return ().into_any();
    };
    let ops = qb::ops_for(&field);
    let values: Vec<String> = qb::values_for(&cat, &field, c.op).to_vec();
    let ps = StoredValue::new(path.clone());
    let set = move |f: Box<dyn FnOnce(&mut Condition)>| {
        let p = ps.get_value();
        ctx.b.update(|b| {
            if let Some(c) = b.condition_mut(&p) {
                f(c);
            }
        })
    };
    let pn = path.clone();
    let not_chip = view! {
        <button class="qb-not" aria-pressed=not.to_string() data-k=format!("{k}/not")
            title="Negate this condition: items where it does not hold"
            on:click=move |_| { let p = pn.clone(); ctx.b.update(|b| b.toggle_not(&p)); }>"not"</button>
    };
    // The field: in plain words with the name as written beside a field of the model or
    // its documents that reads otherwise, under its section's heading.
    let field_choices: Vec<Choice> = sections(&cat)
        .into_iter()
        .flat_map(|(s, fields)| {
            fields.into_iter().map(move |f| {
                let written = matches!(s, Section::Item | Section::Document)
                    && tyr_core::display::reads_apart(&f.name, &f.label);
                Choice {
                    written: written.then(|| f.name.clone()),
                    value: f.name.clone(),
                    shown: f.label.clone(),
                    group: Some(s.label()),
                    project: None,
                }
            })
        })
        .collect();
    let pf = path.clone();
    let field_now = Signal::derive(move || {
        ctx.b.with(|b| match b.node(&pf) {
            Some(Node::Cond { cond, .. }) => cond.field.clone(),
            _ => String::new(),
        })
    });
    let field_select = choice_box(
        "Field".into(),
        field_choices,
        field_now,
        None,
        Some(format!("{k}/field")),
        Callback::new(move |name: String| {
            let c = ctx.catalog.with_value(|cat| new_condition(cat, &name));
            set(Box::new(move |x| *x = c));
        }),
    );
    let op_select = (ops.len() > 1).then(|| view! {
        <select aria-label="Comparison" data-k=format!("{k}/op") on:change=move |ev| {
            let label = event_target_value(&ev);
            if let Some(op) = ops_all().into_iter().find(|o| o.label() == label) {
                set(Box::new(move |x| { x.op = op; x.values.clear(); if x.takes_link() == Some(false) { x.link = None; } }));
            }
        }>
            {ops.iter().map(|o| { let sel = *o == c.op; view! { <option value=o.label() selected=sel>{o.label()}</option> } }).collect_view()}
        </select>
    });
    let vk = format!("{k}/value");
    let shown_values: Vec<Choice> = (values.iter())
        .map(|v| Choice::new(v, cat.value_label(&c.field, v).to_string()))
        .collect();
    let value = match c.op.takes() {
        Takes::Nothing => ().into_any(),
        Takes::Several => view! {
            <span class="choices" role="group" aria-label="Values">
                {shown_values.into_iter().enumerate().map(|(i, ch)| {
                    let (v2, on) = (ch.value.clone(), c.values.contains(&ch.value));
                    let tip = ch.written.clone();
                    view! { <label class="check" title=tip><input type="checkbox" prop:checked=on data-k=format!("{vk}{i}") on:change=move |ev| {
                        let on = event_target_checked(&ev);
                        let v3 = v2.clone();
                        set(Box::new(move |x| { x.values.retain(|y| *y != v3); if on { x.values.push(v3); } }));
                    }/><span>{ch.shown}</span>{written_view(ch.written)}</label> }
                }).collect_view()}
            </span>
        }.into_any(),
        Takes::One if !values.is_empty() => {
            let pv = path.clone();
            let now = Signal::derive(move || {
                ctx.b.with(|b| match b.node(&pv) {
                    Some(Node::Cond { cond, .. }) => cond.values.first().cloned().unwrap_or_default(),
                    _ => String::new(),
                })
            });
            choice_box(
                "Value".into(),
                shown_values,
                now,
                Some("choose…"),
                Some(vk),
                Callback::new(move |v: String| set(Box::new(move |x| x.values = vec![v]))),
            )
        }
        Takes::One => {
            let item = c.names_item();
            let cur = c.values.first().cloned().unwrap_or_default();
            let number = matches!(field.shape, Shape::Number | Shape::Count);
            let placeholder = if item { "item key" } else if number { "number" } else { "text" };
            view! {
                <input type="text" aria-label="Value" placeholder=placeholder prop:value=cur data-k=vk
                    class:qb-num=number inputmode=number.then_some("decimal")
                    list=item.then_some("builder-keys")
                    on:input=move |ev| { let v = event_target_value(&ev); set(Box::new(move |x| x.values = vec![v])); }/>
            }.into_any()
        }
    };
    let link = |required: bool| {
        let cur = c.link.clone().unwrap_or_default();
        let (label, any, along) = if required {
            ("Link type", "choose a link type…", "")
        } else {
            ("Along links of type", "along any link", "along ")
        };
        let types = cat.link_types.clone();
        view! {
            <select aria-label=label data-k=format!("{k}/link") on:change=move |ev| {
                let v = event_target_value(&ev);
                set(Box::new(move |x| x.link = (!v.is_empty()).then_some(v)));
            }>
                <option value="" selected=cur.is_empty() disabled=required>{any}</option>
                {types.iter().map(|t| { let sel = *t == cur; view! { <option value=t.clone() selected=sel>{format!("{along}{t}")}</option> } }).collect_view()}
            </select>
        }
    };
    let (link_before, link_after) = match c.takes_link() {
        Some(true) => (Some(link(true)), None),
        Some(false) => (None, Some(link(false))),
        None => (None, None),
    };
    view! {
        <div class="condition" class:qb-negated=not>
            {not_chip}{field_select}{link_before}{op_select}{value}{link_after}
        </div>
    }
    .into_any()
}

pub fn ops_all() -> Vec<Op> {
    vec![
        Op::Is,
        Op::IsNot,
        Op::AnyOf,
        Op::Contains,
        Op::StartsWith,
        Op::Matches,
        Op::Greater,
        Op::Less,
        Op::Includes,
        Op::IsEmpty,
        Op::IsTrue,
        Op::IsFalse,
        Op::IsSet,
        Op::NotSet,
        Op::LinksTo,
        Op::LinkedFrom,
        Op::Reaches,
        Op::ReachedBy,
        Op::Related,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cat() -> Catalog {
        Catalog::from_model_json(
            &json!({"items": [{"name": "req", "fields": [
            {"name": "key", "type": "pattern", "required": true},
            {"name": "asil", "type": "enum", "values": ["A", "B"]},
            {"name": "tags", "type": "enum", "values": ["x"], "multiple": true},
        ]}], "documents": {"fields": [{"name": "owner", "type": "string"}]},
        "links": [{"name": "refines"}, {"name": "verifies"}]}),
            true,
        )
    }

    /// `type == "req" && (asil == "A" || asil == "B")`.
    fn sample() -> Builder {
        qb::from_cel(&cat(), r#"type == "req" && (asil == "A" || asil == "B")"#).unwrap()
    }

    /// <tyr-item id="4c1fddf4-92f2-4adc-883c-053e8ee07eeb" type="unittest">
    /// A row's menu offers only the moves it can make (into the group above or below only
    /// beside one, out only from a group, a new group only within four levels), and each
    /// move keeps the query whole: into a group and out again, wrapped, removed; a drop
    /// lands before or after the row it is over, never into the dragged group itself.
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_move_by_menu_and_drop() {
        let c = cat();
        let b = sample();
        assert_eq!(
            moves(&b, &[0]),
            [Move::Down, Move::IntoBelow, Move::Wrap, Move::Remove]
        );
        assert_eq!(
            moves(&b, &[1, 1]),
            [Move::Up, Move::Out, Move::Wrap, Move::Remove]
        );
        let mut m = b.clone();
        let p = make(&mut m, &[0], Move::IntoBelow).unwrap();
        assert_eq!(p, [0, 0]);
        assert_eq!(
            qb::to_cel(&c, &m),
            r#"(type == "req" || asil == "A" || asil == "B")"#
        );
        let p = make(&mut m, &p, Move::Out).unwrap();
        assert_eq!(p, [1]);
        let p = make(&mut m, &p, Move::Up).unwrap();
        assert_eq!(p, [0]);
        assert_eq!(qb::to_cel(&c, &m), qb::to_cel(&c, &b));
        let p = make(&mut m, &[0], Move::Wrap).unwrap();
        assert_eq!(p, [0, 0]);
        assert_eq!(make(&mut m, &[1], Move::Remove), None);
        assert_eq!(qb::to_cel(&c, &m), r#"(type == "req")"#);
        // Four levels: no wrapping, no group within the deepest.
        let mut deep = sample();
        let p = deep.wrap(&[1, 0]).unwrap();
        let p = deep.wrap(&p).unwrap();
        assert!(!moves(&deep, &p).contains(&Move::Wrap));
        assert!(moves(&deep, &[1, 1]).contains(&Move::Wrap));
        // Drops: after the last row of the group; not into itself; not where it is.
        assert_eq!(drop_place(&b, &[0], &[1, 1], true), Some((vec![1], 2)));
        assert_eq!(drop_place(&b, &[1], &[1, 0], false), None);
        assert_eq!(drop_place(&b, &[0], &[0], true), None);
        assert_eq!(drop_place(&b, &[0], &[1], false), None);
        assert_eq!(drop_place(&b, &[0], &[1], true), Some((vec![], 2)));
        let mut d = b.clone();
        let (g, i) = drop_place(&d, &[1, 1], &[0], false).unwrap();
        assert_eq!(d.move_to(&[1, 1], &g, i), Some(vec![0]));
        assert_eq!(
            qb::to_cel(&c, &d),
            r#"asil == "B" && type == "req" && (asil == "A")"#
        );
    }

    /// <tyr-item id="09287783-75ec-4036-8624-845ff97ed364" type="unittest">
    /// A row's menu opens above its button only when it needs more room than there is
    /// below and fits above, else below (also when it fits neither way), and the rule
    /// that opens it upward is in the style sheet.
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn row_menu_opens_above_without_room_below() {
        assert!(!menu_up(300.0, 0.0, 200.0));
        assert!(!menu_up(200.0, 400.0, 200.0));
        assert!(menu_up(80.0, 400.0, 200.0));
        assert!(!menu_up(80.0, 150.0, 200.0));
        let css = include_str!("../static/tyr.css");
        let rule = css
            .lines()
            .find(|l| l.starts_with(".qb-menu.up {"))
            .expect("a rule for the menu opened upward");
        assert!(
            rule.contains("top: auto") && rule.contains("bottom: calc(100% + 2px)"),
            "{rule}"
        );
    }

    /// <tyr-item id="68609ae1-b7ce-4dd5-a2ee-46cc35bed777" type="unittest">
    /// The field list comes in the core's four sections, each an optgroup with its fields
    /// in order; the groups' guide line, the precedence bracket, the not chip and the drop
    /// line take their colours from the theme's tokens, and rows keep to the width under
    /// 760 px.
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn groups_are_drawn_by_sections_and_tokens() {
        let c = cat();
        let s = sections(&c);
        let names: Vec<&str> = s.iter().map(|(s, _)| s.label()).collect();
        assert_eq!(
            names,
            ["This item", "Counts", "Its document", "Other items (links)"]
        );
        let fields = |i: usize| -> Vec<&str> { s[i].1.iter().map(|f| f.label.as_str()).collect() };
        assert_eq!(fields(0)[..2], ["Type", "Key"]);
        assert!(
            fields(1).contains(&"Number of links of type"),
            "{:?}",
            fields(1)
        );
        assert!(fields(2).contains(&"Document's owner"), "{:?}", fields(2));
        assert_eq!(fields(3)[0], "Has a link of type");
        let total: usize = s.iter().map(|(_, f)| f.len()).sum();
        assert_eq!(total, c.fields.len());
        let css = include_str!("../static/tyr.css");
        for sel in [
            ".qb-group .qb-group",
            ".qb-row[data-run=\"first\"] > .qb-bracket",
            "button.qb-not[aria-pressed=\"true\"]",
            ".qb-row.qb-drop-before::before, .qb-row.qb-drop-after::after",
        ] {
            let rule = css
                .lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"));
            assert!(rule.contains("var(--"), "{rule}");
            assert!(!rule.contains('#'), "{rule}");
        }
        assert!(css.contains("grid-template-columns: 4px 12px 3.6em minmax(0, 1fr) auto"));
    }
}
