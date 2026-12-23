//! Items made of a document's text (ADR 0039): blocks of Document's prose chosen with a
//! handle in the margin, a text selection or `V` and the arrows, the form that makes items
//! of them in one `create`, and Turn back into text (`delete` with `keep_text`). What a
//! block is and how the text splits come from tyr-core (`markdown::blocks`,
//! `create::prose`), as in the TUI. The same form asks for a new item under a heading or at
//! the document's end (`itemize/new_item.rs`, ADR 0051).

use std::cell::RefCell;

use leptos::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use crate::edit::{write, write_in_form};
use crate::icons::{Icon, icon};
use crate::md::escape;
use crate::shell::{Read, markdown_read};
use crate::state::store;
use tyr_core::api::create::key::{number_prefix, says_taken};
use tyr_core::api::create::prose::{self as itemize, Split};
use tyr_core::markdown::{Block, BlockKind};

use crate::asked::{Asked, At, Refused, asked, offered, why_refused};

mod new_item;
pub use new_item::{in_the_way, open_new, settle, slot};

/// Blocks of one prose part chosen: the part by its first line, the block chosen first and
/// the one the range reaches (indices among the part's blocks).
#[derive(Clone, PartialEq, Eq)]
pub struct Choice {
    pub file: String,
    pub line: u64,
    pub anchor: usize,
    pub head: usize,
}

impl Choice {
    fn range(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.min(self.head)..=self.anchor.max(self.head)
    }
}

/// Items just made: Turn back offers them until the next choice, while the document drawn
/// still has them.
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    pub file: String,
    pub ids: Vec<String>,
    pub names: Vec<String>,
    /// A drawing since the make showed one of them.
    pub seen: bool,
}

/// A prose part as Document drew it last.
#[derive(Clone)]
struct Part {
    line: u64,
    text: String,
    hash: Option<String>,
    blocks: Vec<Block>,
}

/// The items of the document drawn last, in order, with the part each stands after.
#[derive(Clone, Default)]
struct Drawn {
    project: String,
    file: String,
    parts: Vec<Part>,
    /// Items of the document: (id, type, the number of prose parts before it).
    items: Vec<(String, String, usize)>,
    heads: Vec<new_item::DrawnHead>,
    /// How many parts it has, of any kind.
    count: usize,
}

/// Reference counted, not owned by a view: the view that first asks comes and goes.
#[derive(Clone)]
struct State {
    choice: ArcRwSignal<Option<Choice>>,
    form: ArcRwSignal<bool>,
    made: ArcRwSignal<Option<Made>>,
    /// A new item asked for, and where its form stands (set and gone together).
    new: ArcRwSignal<Option<new_item::New>>,
    stand: ArcRwSignal<Option<new_item::Stand>>,
    /// The heading's line whose button opened it.
    opener: ArcRwSignal<Option<usize>>,
    /// What is typed in the form: kept here, so that the document drawn again keeps it.
    title: ArcRwSignal<String>,
    text: ArcRwSignal<String>,
    /// What the form says in red: why it was refused, or that it is in the way of another.
    said: ArcRwSignal<String>,
    /// Another answer was given.
    answered: ArcRwSignal<bool>,
    /// The other answers: the type, a value for every item, values per item, links.
    ty: ArcRwSignal<String>,
    values: ArcRwSignal<Vec<(String, String)>>,
    per_item: ArcRwSignal<Vec<Vec<(String, String)>>>,
    links: ArcRwSignal<Vec<(String, String)>>,
    /// Counts the forms let go: whether the one a write was sent from is still open.
    gone: ArcRwSignal<u32>,
    /// An item was made: the keyboard goes to it once it is drawn.
    landed: ArcRwSignal<bool>,
}

thread_local! {
    static STATE: std::cell::OnceCell<State> = const { std::cell::OnceCell::new() };
    static DRAWN: RefCell<Drawn> = RefCell::new(Drawn::default());
}

fn st() -> State {
    STATE.with(|s| {
        s.get_or_init(|| State {
            choice: ArcRwSignal::new(None),
            form: ArcRwSignal::new(false),
            made: ArcRwSignal::new(None),
            new: ArcRwSignal::new(None),
            stand: ArcRwSignal::new(None),
            opener: ArcRwSignal::new(None),
            title: ArcRwSignal::new(String::new()),
            text: ArcRwSignal::new(String::new()),
            said: ArcRwSignal::new(String::new()),
            answered: ArcRwSignal::new(false),
            ty: ArcRwSignal::new(String::new()),
            values: ArcRwSignal::new(Vec::new()),
            per_item: ArcRwSignal::new(Vec::new()),
            links: ArcRwSignal::new(Vec::new()),
            gone: ArcRwSignal::new(0),
            landed: ArcRwSignal::new(false),
        })
        .clone()
    })
}

/// The choice, if any.
pub fn choice() -> Option<Choice> {
    st().choice.get()
}

/// Let the chosen text go, and the form with it.
pub fn let_go() {
    let s = st();
    s.choice.set(None);
    s.form.set(false);
    s.stand.set(None);
    s.new.set(None);
    forget();
}

/// Forget what the form was given: the next one starts empty.
fn forget() {
    let s = st();
    s.gone.update(|n| *n += 1);
    s.ty.set(String::new());
    s.title.set(String::new());
    s.text.set(String::new());
    s.said.set(String::new());
    s.answered.set(false);
}

/// Whether a form is open: the document then waits with changes, as for an editor.
pub fn open() -> bool {
    let s = st();
    s.stand.with(Option::is_some) || (s.form.get() && s.choice.with(Option::is_some))
}

fn opened_now() -> bool {
    untrack(open)
}

/// Whether something was typed or answered in the form open.
fn typed() -> bool {
    let s = st();
    let blank = |t: &String| t.trim().is_empty();
    s.answered.get_untracked() || !s.title.with_untracked(blank) || !s.text.with_untracked(blank)
}

/// The blocks of prose `text` that can be chosen.
fn choosable(text: &str) -> Vec<Block> {
    (tyr_core::markdown::blocks(text).into_iter())
        .filter(|b| b.kind != BlockKind::FrontMatter)
        .collect()
}

/// Document starts drawing `file`: the parts and items it draws are noted.
pub fn drawing(file: &str, parts: &[Value]) {
    let project = untrack(|| store().project());
    let other = DRAWN.with(|d| {
        let d = d.borrow();
        d.file != file || d.project != project
    });
    let mut d = Drawn {
        project,
        file: file.to_string(),
        heads: new_item::drawn_heads(parts),
        count: parts.len(),
        ..Default::default()
    };
    for p in parts {
        if let Some(t) = p["text"].as_str() {
            let blocks = choosable(t);
            d.parts.push(Part {
                line: p["line"].as_u64().unwrap_or(0),
                text: t.to_string(),
                hash: p["hash"].as_str().map(str::to_string),
                blocks,
            });
        } else if p["listed"].as_bool() != Some(true) && p.get("item").is_some() {
            let it = &p["item"];
            // Another project's item (listed) has no place here.
            let id = match it.get("project") {
                None => it["id"].as_str().unwrap_or("").to_string(),
                Some(_) => continue,
            };
            d.items.push((
                id,
                it["type"].as_str().unwrap_or("").to_string(),
                d.parts.len(),
            ));
        }
    }
    // Another document: what was chosen in the one before goes.
    let chosen = st().choice.with_untracked(Option::is_some);
    if other && (chosen || opened_now()) {
        if opened_now() && typed() {
            store().toast(
                "The form left open in the other document is closed, with what you typed",
                true,
            );
        }
        let_go();
    }
    // Drawn again with the form open (back from another perspective): below its heading.
    let line = st().new.with_untracked(|n| n.as_ref().map(|n| n.line()));
    if let Some(line) = line {
        let at = new_item::stand(&d.heads, line, d.count);
        if st().stand.get_untracked() != Some(at) {
            st().stand.set(Some(at));
        }
    }
    let made = st().made;
    let ids: Vec<String> = d.items.iter().map(|(i, _, _)| i.clone()).collect();
    let now = made.with_untracked(|m| m.clone().and_then(|m| still_made(m, file, &ids)));
    if made.with_untracked(|m| *m != now) {
        made.set(now);
    }
    DRAWN.with(|x| *x.borrow_mut() = d);
}

/// The items just made, as a drawing of `file` with the items `drawn` leaves them: none
/// in another document; once a drawing has shown one of them, those no longer drawn go
/// (turned back, deleted, the file changed on disk), and with the last one all. A
/// document read before the make and drawn after it takes nothing away.
fn still_made(mut m: Made, file: &str, drawn: &[String]) -> Option<Made> {
    if m.file != file {
        return None;
    }
    let has: Vec<bool> = m.ids.iter().map(|i| drawn.contains(i)).collect();
    m.seen |= has.contains(&true);
    if m.seen {
        let mut k = has.iter();
        m.ids.retain(|_| *k.next().unwrap_or(&false));
        let mut k = has.iter();
        m.names.retain(|_| *k.next().unwrap_or(&false));
    }
    (!m.ids.is_empty()).then_some(m)
}

/// A prose part's HTML, one string per choosable block (`k`): each block's first element
/// carries `data-b` and, before its text, the handle that chooses it. Front matter is
/// drawn with the block after it. `read` renders a block's Markdown.
/// `button` gives what stands after the block starting on a line of the file.
fn prose_blocks(
    line: u64,
    text: &str,
    read: &dyn Fn(&str) -> String,
    button: &dyn Fn(usize) -> Option<String>,
) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut front = String::new();
    for b in tyr_core::markdown::blocks(text) {
        // What lies between blocks is blank: the renderer drops it.
        let chunk = lines[b.lines.clone()].join("\n");
        if b.kind == BlockKind::FrontMatter {
            if let Some((f, _)) = crate::md::front_matter(&chunk) {
                front.push_str(&f);
            }
            continue;
        }
        let mut block = marked(&read(&chunk), line, out.len());
        if let Some(b) = button(line as usize + b.lines.start) {
            // Beside the heading, not in it: its words stay the heading's name. The empty
            // block ends their line.
            block =
                block.replacen("class=\"md-h\"", "class=\"md-h beside\"", 1) + &b + "<div></div>";
        }
        out.push(std::mem::take(&mut front) + &block);
    }
    if !front.is_empty() {
        out.push(front);
    }
    out
}

/// The `k`-th part, prose that text may be chosen in: its blocks, and the form right after
/// the last block chosen, or where a new item goes, while it is open there, the blocks after
/// that one below the form. `can_new`: its headings get New item.
pub fn part(k: usize, line: u64, text: &str, can_new: bool) -> AnyView {
    let button = |at: usize| {
        DRAWN.with(|d| {
            let d = d.borrow();
            let h = d.heads.iter().find(|h| can_new && h.line == at)?;
            Some(new_item::button(h))
        })
    };
    let read = |t: &str| markdown_read(t, false, Read::Prose);
    let blocks = prose_blocks(line, text, &read, &button);
    let (state, choice) = (st(), st().choice);
    // The block the form follows: changes only as the form opens, closes or moves.
    let after = crate::effects::memo(move || {
        if let Some((at, Some(b))) = state.stand.get()
            && at == k
        {
            return Some(b);
        }
        let open = state.form.get();
        state.choice.with(|c| match c {
            Some(c) if open && c.line == line => Some(*c.range().end()),
            _ => None,
        })
    });
    view! {
        {move || {
            let n = blocks.len();
            let cut = after.get().map_or(n, |e| (e + 1).min(n));
            // New nodes: the chosen blocks are marked again, when this part holds them.
            if choice.with_untracked(|c| c.as_ref().is_some_and(|c| c.line == line)) {
                request_animation_frame(show_chosen);
            }
            let md = |html: String| view! { <div class="md" data-part=line.to_string() inner_html=html></div> };
            let rest = (cut < n).then(|| md(blocks[cut..].concat()));
            let form = after.get().is_some().then(form_body);
            view! { {md(blocks[..cut].concat())} {form} {rest} }
        }}
    }
    .into_any()
}

/// `html` with `data-b="k"` on its first element and the handle in it (before a table or a
/// rule, which hold no button).
fn marked(html: &str, line: u64, k: usize) -> String {
    let handle = format!(
        "<button type=\"button\" class=\"blk-h\" data-b=\"{k}\" data-part=\"{line}\" tabindex=\"-1\" title=\"Choose this text to make an item of it (V)\" aria-label=\"Choose this text to make an item of it\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg></button>",
        Icon::ChooseText.body()
    );
    let Some(end) = html.find('>') else {
        return format!("{handle}{html}");
    };
    let tag_end = if html[..end].ends_with('/') {
        end - 1
    } else {
        end
    };
    let attr = format!(" data-b=\"{k}\"");
    let name: String = html[1..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    match name.as_str() {
        "table" | "hr" => format!("{handle}{}{attr}{}", &html[..tag_end], &html[tag_end..]),
        _ => format!(
            "{}{attr}{}{handle}{}",
            &html[..tag_end],
            &html[tag_end..=end],
            &html[end + 1..]
        ),
    }
}

fn doc() -> Option<web_sys::Document> {
    web_sys::window().and_then(|w| w.document())
}

/// The block elements drawn, in order: (part line, block, element).
fn block_elements() -> Vec<(u64, usize, web_sys::Element)> {
    let mut out = Vec::new();
    let Some(d) = doc() else { return out };
    let Ok(list) = d.query_selector_all(".doc .md[data-part] > [data-b]:not(.blk-h)") else {
        return out;
    };
    for i in 0..list.length() {
        let Some(e) = list
            .item(i)
            .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        let part = (e.parent_element())
            .and_then(|p| p.get_attribute("data-part"))
            .and_then(|v| v.parse().ok());
        let b = e.get_attribute("data-b").and_then(|v| v.parse().ok());
        if let (Some(part), Some(b)) = (part, b) {
            out.push((part, b, e));
        }
    }
    out
}

/// Why text cannot be chosen in the document shown, if it cannot.
fn blocked() -> Option<String> {
    if !crate::edit::writable() {
        return Some(
            crate::edit::read_only_why(None).unwrap_or_else(|| "This project is read-only".into()),
        );
    }
    let file = DRAWN.with(|d| d.borrow().file.clone());
    if file.is_empty() {
        return Some("No document is shown".into());
    }
    if !(file.ends_with(".md") || file.ends_with(".markdown")) {
        return Some("Only a Markdown document's text is made items of".into());
    }
    None
}

/// Choose block `b` of the part on `line` alone, or with `extend` the range up to it.
fn choose(line: u64, b: usize, extend: bool) {
    if let Some(why) = blocked() {
        store().toast(why, true);
        return;
    }
    if in_the_way() {
        return;
    }
    let file = DRAWN.with(|d| d.borrow().file.clone());
    st().made.set(None);
    st().choice.update(|c| match c {
        Some(c) if extend && c.line == line && c.file == file => c.head = b,
        _ => {
            *c = Some(Choice {
                file,
                line,
                anchor: b,
                head: b,
            })
        }
    });
    show_chosen();
}

/// Mark the chosen blocks drawn (`.chosen`): every top-level element from a chosen
/// block's first to the next block's.
pub fn show_chosen() {
    let c = st().choice.get_untracked();
    let Some(d) = doc() else { return };
    let Ok(list) = d.query_selector_all(".doc .md[data-part]") else {
        return;
    };
    for i in 0..list.length() {
        let Some(md) = list
            .item(i)
            .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        let line: Option<u64> = md.get_attribute("data-part").and_then(|v| v.parse().ok());
        let kids = md.children();
        let mut cur: Option<usize> = None;
        for j in 0..kids.length() {
            let Some(e) = kids.item(j) else { continue };
            if !e.class_list().contains("blk-h")
                && let Some(b) = e.get_attribute("data-b").and_then(|v| v.parse().ok())
            {
                cur = Some(b);
            }
            if e.class_list().contains("new-item") {
                continue;
            }
            let on = match (&c, cur) {
                (Some(c), Some(b)) => Some(c.line) == line && c.range().contains(&b),
                _ => false,
            };
            let _ = e.class_list().toggle_with_force("chosen", on);
        }
    }
    if let Some(c) = &c
        && let Some((_, _, e)) = block_elements()
            .into_iter()
            .find(|(l, b, _)| *l == c.line && *b == c.head)
    {
        let opts = web_sys::ScrollIntoViewOptions::new();
        opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
        e.scroll_into_view_with_scroll_into_view_options(&opts);
    }
}

/// A click in the document: a handle chooses its block (Shift: the range up to it). True
/// when it was one. A heading's New item opens its form.
pub fn click(ev: &web_sys::MouseEvent) -> bool {
    if let Some(l) = target_with(ev, "data-line") {
        open_new(l.parse().ok());
        return true;
    }
    let Some(h) = (ev.target())
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|e| e.closest(".blk-h").ok().flatten())
    else {
        return false;
    };
    let line = h.get_attribute("data-part").and_then(|v| v.parse().ok());
    let b = h.get_attribute("data-b").and_then(|v| v.parse().ok());
    if let (Some(line), Some(b)) = (line, b) {
        ev.prevent_default();
        ev.stop_propagation();
        choose(line, b, ev.shift_key());
    }
    true
}

/// The block an element of a prose part's HTML is in: its part's line and its index.
fn block_of(node: &web_sys::Node) -> Option<(u64, usize)> {
    let mut e = match node.dyn_ref::<web_sys::Element>() {
        Some(e) => e.clone(),
        None => node.parent_element()?,
    };
    // Up to the top-level element of a part.
    loop {
        let p = e.parent_element()?;
        if p.has_attribute("data-part") && p.class_list().contains("md") {
            break;
        }
        e = p;
    }
    let line = e
        .parent_element()?
        .get_attribute("data-part")?
        .parse()
        .ok()?;
    let mut at = Some(e);
    while let Some(x) = at {
        if !x.class_list().contains("blk-h")
            && let Some(b) = x.get_attribute("data-b").and_then(|v| v.parse().ok())
        {
            return Some((line, b));
        }
        at = x.previous_element_sibling();
    }
    None
}

/// A mouse button let go in the document: a text selected in one prose part chooses the
/// blocks it touches, whole.
pub fn selected() {
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return;
    };
    if sel.is_collapsed() {
        return;
    }
    let (Some(a), Some(f)) = (sel.anchor_node(), sel.focus_node()) else {
        return;
    };
    let (Some((la, ba)), Some((lf, bf))) = (block_of(&a), block_of(&f)) else {
        return;
    };
    if la != lf || blocked().is_some() {
        return;
    }
    let _ = sel.remove_all_ranges();
    choose(la, ba, false);
    choose(lf, bf, true);
}

/// Keys in Document: `V` chooses the block at the top of the view; while text is chosen,
/// ↑ ↓ (j k) the block before or after alone, Shift the range, `c` or Enter the form, Esc
/// lets go. True when the key was one of them.
pub fn key(e: &web_sys::KeyboardEvent) -> bool {
    let k = e.key();
    let state = st();
    let chosen = state.choice.get_untracked();
    if chosen.is_none() {
        if k != "V" {
            return false;
        }
        if let Some(why) = blocked() {
            store().toast(why, true);
            return true;
        }
        // The first block whose end is below the document's bar.
        let top = doc()
            .and_then(|d| d.query_selector(".doc-bar").ok().flatten())
            .map_or(0.0, |b| b.get_bounding_client_rect().bottom());
        let blocks = block_elements();
        let at = (blocks.iter())
            .find(|(_, _, e)| e.get_bounding_client_rect().bottom() > top)
            .or(blocks.first());
        match at {
            Some((l, b, _)) => choose(*l, *b, false),
            None => store().toast("No text outside items to choose", true),
        }
        return true;
    }
    let c = chosen.expect("chosen");
    if state.form.get_untracked() {
        return false;
    }
    // Enter on a button presses it.
    let on_button = (e.target())
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| t.closest("button").ok().flatten().is_some());
    if k == "Enter" && on_button {
        return false;
    }
    let blocks = block_elements();
    let here = blocks
        .iter()
        .position(|(l, b, _)| *l == c.line && *b == c.head);
    let shift = e.shift_key();
    match k.as_str() {
        "Escape" => let_go(),
        "c" | "Enter" => match untrack(heading_chosen) {
            Some(line) => open_new(Some(line)),
            None => state.form.set(true),
        },
        "ArrowDown" | "ArrowUp" | "j" | "k" | "J" | "K" => {
            let down = matches!(k.as_str(), "ArrowDown" | "j" | "J");
            let extend = shift || k == "J" || k == "K";
            let to = here.and_then(|h| {
                if down {
                    h.checked_add(1)
                } else {
                    h.checked_sub(1)
                }
            });
            match to.and_then(|t| blocks.get(t)) {
                Some((l, b, _)) if !extend || *l == c.line => choose(*l, *b, extend),
                Some(_) => store().toast("The choice stops at an item", false),
                None => {}
            }
        }
        "V" => show_chosen(),
        _ => return false,
    }
    e.prevent_default();
    true
}

/// The chosen part and blocks, from the document drawn.
fn chosen_part() -> Option<(Choice, Part, Vec<Block>)> {
    let c = st().choice.get()?;
    let part = DRAWN.with(|d| d.borrow().parts.iter().find(|p| p.line == c.line).cloned())?;
    let blocks = part.blocks.get(c.range())?.to_vec();
    Some((c, part, blocks))
}

/// The line of the heading chosen, when nothing else is and an item may go under it.
fn heading_chosen() -> Option<usize> {
    let (c, part, blocks) = chosen_part()?;
    let line = new_item::heading_alone(part.line, &blocks)?;
    can_new(&c.file).then_some(line)
}

/// Whether a new item may be written into `file`, a Markdown document: some type may be
/// in it (tracked).
pub fn can_new(file: &str) -> bool {
    let markdown = file.ends_with(".md") || file.ends_with(".markdown");
    markdown && crate::edit::writable() && (store().model).with(|m| !types_for(m, file).is_empty())
}

/// The bar under Document's bar: what is chosen, or what was made.
pub fn bar() -> AnyView {
    view! {
        {move || {
            if let Some((_, _, blocks)) = chosen_part() {
                let words = itemize::chosen_words(&blocks);
                return view! {
                    <div class="choose-bar" role="status">
                        <span>{format!("{words} chosen")}</span>
                        {match heading_chosen() {
                            Some(line) => view! { <button class="sm primary" aria-keyshortcuts="c" title="New item under this heading (tyr create --under)" on:click=move |_| open_new(Some(line))>{icon(Icon::Plus)}"New item"</button> }.into_any(),
                            None => view! { <button class="sm primary" aria-keyshortcuts="c" on:click=move |_| st().form.set(true)>{icon(Icon::SquarePlus)}"Make items…"</button> }.into_any(),
                        }}
                        <button class="sm ghost" aria-keyshortcuts="Escape" on:click=move |_| let_go()>"Let go"</button>
                        <span class="muted">"↑ ↓ the next block, Shift+↑ ↓ more, Shift+click a handle"</span>
                    </div>
                }.into_any();
            }
            match st().made.get() {
                Some(m) => {
                    let n = m.names.len();
                    view! {
                        <div class="choose-bar" role="status">
                            <span>{format!("Made {} of the text", m.names.join(", "))}</span>
                            <button class="sm" title="Take their tags off again: the text stays as it is (tyr delete --keep-text)"
                                on:click=move |_| turn_back(m.ids.clone())>{icon(Icon::Undo)}{if n == 1 { "Turn back into text" } else { "Turn them back into text" }}</button>
                        </div>
                    }.into_any()
                }
                None => ().into_any(),
            }
        }}
    }
    .into_any()
}

/// `delete` with `keep_text`: the items' tags, fields and links go, their text stays.
pub fn turn_back(ids: Vec<String>) {
    let gone = ids.clone();
    write(
        "delete",
        json!({"items": ids, "keep_text": true}),
        "Turned back into text",
        move |r| {
            if r.is_ok() {
                // The bar after a make offers only the items still made.
                st().made.try_update(|m| {
                    if let Some(x) = m {
                        let keep: Vec<bool> = x.ids.iter().map(|i| !gone.contains(i)).collect();
                        let mut k = keep.iter();
                        x.ids.retain(|_| *k.next().unwrap_or(&false));
                        let mut k = keep.iter();
                        x.names.retain(|_| *k.next().unwrap_or(&false));
                        if x.ids.is_empty() {
                            *m = None;
                        }
                    }
                });
            }
        },
    );
}

/// Whether item `v` (as `show` gives it) may be turned back into text: in a Markdown
/// file of this project, nothing linking to it. Else why not.
pub fn turn_back_blocked(v: &Value) -> Option<String> {
    let file = v["file"].as_str().unwrap_or("");
    if !(file.ends_with(".md") || file.ends_with(".markdown")) {
        return Some("It is in a source file: its text has no place as prose".into());
    }
    let id = v["id"].as_str().unwrap_or("");
    let from: Vec<String> = store().index.with_untracked(|i| {
        (i.rows.iter())
            .filter(|r| {
                r.links
                    .iter()
                    .any(|l| l.project.is_none() && l.target == id)
            })
            .map(|r| r.name())
            .collect()
    });
    match from.as_slice() {
        [] => None,
        [one] => Some(format!("{one} links to it")),
        [one, ..] => Some(format!("{one} and {} more link to it", from.len() - 1)),
    }
}

/// Whether `path` matches the glob `pat` (`*`, `**`, `?`); a pattern with other
/// wildcards matches anything, and the core decides.
fn glob(pat: &str, path: &str) -> bool {
    if pat.contains(['[', '{', '\\']) {
        return true;
    }
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p {
            [] => s.is_empty(),
            [b'*', b'*', b'/', rest @ ..] => {
                go(rest, s) || (0..s.len()).any(|i| s[i] == b'/' && go(rest, &s[i + 1..]))
            }
            [b'*', b'*', rest @ ..] => (0..=s.len()).any(|i| go(rest, &s[i..])),
            [b'*', rest @ ..] => (0..=s.len())
                .take_while(|&i| i == 0 || s[i - 1] != b'/')
                .any(|i| go(rest, &s[i..])),
            [b'?', rest @ ..] => s.first().is_some_and(|c| *c != b'/') && go(rest, &s[1..]),
            [c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..]),
        }
    }
    go(pat.as_bytes(), path.as_bytes())
}

/// The item types Markdown file `file` may hold, by the model's `files` and `paths`.
fn types_for(m: &Value, file: &str) -> Vec<(String, Vec<String>)> {
    let markdown: Vec<String> = (m["files"].as_array().into_iter().flatten())
        .filter(|f| f["syntax"] == "markdown")
        .filter_map(|f| f["name"].as_str().map(str::to_string))
        .collect();
    let list = |v: &Value| -> Vec<String> {
        (v.as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    (m["items"].as_array().into_iter().flatten())
        .filter(|t| {
            let files = list(&t["files"]);
            let paths = list(&t["paths"]);
            (files.is_empty() || files.iter().any(|f| markdown.contains(f)))
                && (paths.is_empty() || paths.iter().any(|p| glob(p, file)))
        })
        .map(|t| {
            (
                t["name"].as_str().unwrap_or("").to_string(),
                list(&t["required_words"]),
            )
        })
        .collect()
}

/// The splits offered, the one taken, and the items it makes.
#[derive(Clone)]
struct Plan {
    offered: Vec<(Split, usize)>,
    now: Split,
    items: Vec<Planned>,
}

/// One item the form makes.
#[derive(Clone, Default)]
struct Planned {
    prose: String,
    line: u64,
    title: String,
    first: String,
    mark: Option<String>,
    /// Its text starts with a heading: that is its title.
    headed: bool,
}

fn planned(part: &Part, blocks: &[Block], words: &[String], split: Split) -> Vec<Planned> {
    let lines: Vec<&str> = part.text.lines().collect();
    itemize::proposals(&part.text, blocks, words, split)
        .into_iter()
        .map(|p| {
            let (a, b) = (&blocks[p.blocks.start], &blocks[p.blocks.end - 1]);
            let first = (lines[a.lines.start..b.lines.end].iter())
                .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .map(|l| l.trim().chars().take(80).collect())
                .unwrap_or_default();
            Planned {
                prose: lines[a.lines.start..b.lines.end].join("\n"),
                line: part.line + a.lines.start as u64,
                title: p.title,
                first,
                mark: p.mark,
                headed: matches!(a.kind, BlockKind::Heading(_)),
            }
        })
        .collect()
}

/// The form right after the last chosen block, or where a new item goes: how to split the
/// text, or the place, title and text; the type, the required fields and links, the items it
/// makes and the command; Make (Create) writes them in one `create`.
fn form_body() -> AnyView {
    let s = store();
    let state = st();
    let new = state.new.clone();
    let is_new = new.with_untracked(Option::is_some);
    let asked_for = match new.get_untracked() {
        // One item, of the text typed.
        Some(n) => {
            let part = Part {
                line: 0,
                text: String::new(),
                hash: None,
                blocks: Vec::new(),
            };
            Some((n.outline.file, part, Vec::new()))
        }
        None => untrack(chosen_part).map(|(c, part, blocks)| (c.file, part, blocks)),
    };
    let Some((doc_file, part, blocks)) = asked_for else {
        return ().into_any();
    };
    let model = StoredValue::new(s.model.get_untracked());
    let types = model.with_value(|m| types_for(m, &doc_file));
    if types.is_empty() {
        return view! { <div class="edit-form make-items" role="alert">{format!("No item type may be in {doc_file} (the model's files and paths)")}</div> }.into_any();
    }
    let file = StoredValue::new(doc_file);
    // The document's items, nearest first (above, then below): their ids and types. The type
    // is the nearest one's above, else the one most items of the document have.
    let (near, above) = DRAWN.with(|d| {
        let d = d.borrow();
        match new.get_untracked() {
            Some(n) => {
                let (ids, above) = n.near();
                let of = |id: &String| d.items.iter().find(|(i, _, _)| i == id);
                let near = ids.iter().filter_map(of);
                (
                    near.map(|(i, t, _)| (i.clone(), t.clone())).collect(),
                    above,
                )
            }
            None => {
                let k = d
                    .parts
                    .iter()
                    .position(|p| p.line == part.line)
                    .unwrap_or(0);
                nearest(&d.items, k)
            }
        }
    });
    let most = || {
        let count = |t: &String| near.iter().filter(|(_, x)| x == t).count();
        near.iter().map(|(_, t)| t).max_by_key(|t| count(t))
    };
    let start = (near.first().filter(|_| above).map(|(_, t)| t))
        .or_else(most)
        .filter(|t| types.iter().any(|(x, _)| x == *t))
        .cloned()
        .unwrap_or_else(|| types[0].0.clone());
    // The line above the item, for the key offered.
    let key_line = new.with_untracked(|n| n.as_ref().and_then(|n| n.line()));
    let key_line = (near.first().filter(|_| above))
        .and_then(|(id, _)| (s.index).with_untracked(|i| i.find(id).map(|r| r.line + 1)))
        .or(key_line);
    let nearest = StoredValue::new(near);
    // The answers outlive this view, as the title and text do: back from another
    // perspective, they are as they were.
    let ty = RwSignal::from(st().ty);
    // What the choice makes for the type and split, worked out where it is read (cheap
    // for a choice's few blocks; a memo of its own costs the wasm more).
    let hash = StoredValue::new(part.hash.clone());
    let split = RwSignal::new(None::<Split>);
    let chosen = StoredValue::new((part, blocks, types));
    let plan = move || -> Plan {
        if is_new {
            return Plan {
                offered: Vec::new(),
                now: Split::ALL[0],
                items: vec![Planned::default()],
            };
        }
        let t = ty.get();
        let s = split.get();
        chosen.with_value(|(part, blocks, types)| {
            let words = (types.iter().find(|(x, _)| *x == t))
                .map(|(_, w)| w.clone())
                .unwrap_or_default();
            let offered = itemize::splits(&part.text, blocks, &words);
            let now = s
                .filter(|s| offered.iter().any(|(x, _)| x == s))
                .unwrap_or_else(|| itemize::default_split(&part.text, blocks, &words, &offered));
            let items = planned(part, blocks, &words, now);
            Plan {
                offered,
                now,
                items,
            }
        })
    };
    let items = move || plan().items;
    // Values: a choice for all (nothing chosen), a key for all, others per item.
    let values = RwSignal::from(st().values);
    let per_item = RwSignal::from(st().per_item);
    let links = RwSignal::from(st().links);
    let busy = RwSignal::new(false);
    // A key refused because another item has it, and why.
    let refused = RwSignal::new(Refused::default());
    // The key offered: the next free one where the text is, `#` counting up for several.
    let key_for = move |f: &Asked| -> String {
        let items = items();
        let key = s.index.with_untracked(|i| {
            file.with_value(|file| {
                let at = At {
                    file,
                    line: match is_new {
                        true => key_line,
                        false => items.first().map(|p| p.line as usize),
                    },
                    ..Default::default()
                };
                model.with_value(|m| offered(i, m, &ty.get(), f, at, &refused.get()))
            })
        });
        match number_prefix(&key).filter(|_| items.len() > 1) {
            Some(p) => format!("{p}#"),
            None => key,
        }
    };
    // Each required link: what it may reach, and the target the nearest item of the type has
    // for it, first; without one nothing is chosen (a wrong trace is worse than a question).
    let link_choices = move |t: &str| -> Vec<LinkChoice> {
        let rules = model.with_value(|m| required_links(m, t));
        s.index
            .with_untracked(|i| nearest.with_value(|n| link_choices_in(i, n, t, rules)))
    };
    let model2 = s.model;
    let fields = crate::effects::memo(move || model2.with(|m| asked(m, &ty.get())));
    let types_names = move || -> Vec<String> {
        chosen.with_value(|(_, _, types)| types.iter().map(|(t, _)| t.clone()).collect())
    };
    // A type taken (the first, or chosen): its key offered, its choices unchosen, its
    // links' suggested targets.
    let take = move |t: String| {
        values.set(Vec::new());
        refused.set(Default::default());
        per_item.set(Vec::new());
        links.set(
            link_choices(&t)
                .into_iter()
                .filter_map(|l| Some((l.name, l.near?)))
                .collect(),
        );
        ty.set(t);
    };
    if ty.with_untracked(String::is_empty) {
        take(start);
    }
    // Kept as offered while the form is open, whatever others write: the key made is the
    // one shown.
    let keys = crate::effects::memo(move || {
        fields.with(|f| {
            (f.iter().filter(|f| f.unique && f.values.is_empty()))
                .map(|f| (f.name.clone(), key_for(f)))
                .collect::<Vec<_>>()
        })
    });
    let value_of = move |f: &Asked| {
        let typed = values
            .with(|v| (v.iter().find(|(n, _)| *n == f.name)).map(|(_, x)| x.trim().to_string()));
        match typed {
            Some(v) => v,
            None => keys.with(|k| {
                (k.iter().find(|(n, _)| *n == f.name)).map_or_else(String::new, |(_, x)| x.clone())
            }),
        }
    };
    let set_value = move |name: String, x: String| {
        values.update(|v| match v.iter_mut().find(|(n, _)| *n == name) {
            Some(e) => e.1 = x,
            None => v.push((name, x)),
        })
    };
    let item_value = move |k: usize, name: &str| {
        per_item.with_untracked(|p| {
            p.get(k)
                .and_then(|f| f.iter().find(|(n, _)| n == name))
                .map(|(_, x)| x.clone())
                .unwrap_or_default()
        })
    };
    let set_item_value = move |k: usize, name: String, x: String| {
        per_item.update(|p| {
            while p.len() <= k {
                p.push(Vec::new());
            }
            match p[k].iter_mut().find(|(n, _)| *n == name) {
                Some(e) => e.1 = x,
                None => p[k].push((name, x)),
            }
        })
    };
    // Every choice made and every required value given: Make waits for them (no default
    // is chosen for the user). The choices first, then the values each item needs.
    let missing = move || -> Vec<String> {
        let n = items().len();
        let t = ty.get();
        let mut out = Vec::new();
        if is_new {
            let state = st();
            if (state.new).with(|n| n.as_ref().is_some_and(|n| n.at.is_none())) {
                out.push("Place".to_string());
            }
            // A heading the text starts with is the title.
            let headed = state.text.with(|x| x.trim_start().starts_with('#'));
            if !headed && state.title.with(|x| x.trim().is_empty()) {
                out.push(crate::words::name_text(&t, "title"));
            }
        }
        let name = |f: &Asked| crate::words::name_text(&t, &f.name);
        fields.with(|f| {
            let chosen = (f.iter())
                .filter(|x| {
                    (!x.values.is_empty() || x.unique) && x.required && value_of(x).is_empty()
                })
                .map(name);
            let given = (f.iter())
                .filter(|x| x.values.is_empty() && !x.unique)
                .filter(|x| {
                    per_item.with(|p| {
                        (0..n).any(|k| {
                            (p.get(k).into_iter().flatten())
                                .find(|(m, _)| *m == x.name)
                                .is_none_or(|(_, v)| v.trim().is_empty())
                        })
                    })
                })
                .map(name);
            out.extend(chosen.chain(given));
        });
        // A link nothing can be chosen for yet is left to `check`.
        links.with(|given| {
            let unchosen = link_choices(&t)
                .into_iter()
                .filter(|l| !l.targets.is_empty() && !given.iter().any(|(n, _)| *n == l.name));
            out.extend(unchosen.map(|l| l.name));
        });
        out
    };
    let args = move || -> Value {
        let list = items();
        let n = list.len();
        let state = st();
        let all: Vec<String> = fields.with(|f| {
            (f.iter().filter(|x| !x.values.is_empty() || x.unique))
                .map(|x| (&x.name, value_of(x)))
                .filter(|(_, v)| !v.is_empty())
                .map(|(n, v)| format!("{n}={v}"))
                .collect()
        });
        let link: Vec<String> = links.with(|l| l.iter().map(|(n, t)| format!("{n}={t}")).collect());
        let one = |k: usize, it: &Planned| {
            let mut f = all.clone();
            per_item.with(|p| {
                for (name, x) in p.get(k).into_iter().flatten() {
                    if !x.is_empty() {
                        f.push(format!("{name}={x}"));
                    }
                }
            });
            let mut a = json!({"fields": f, "link": link});
            if !is_new {
                a["prose"] = json!(it.prose);
                a["line"] = json!(it.line);
            }
            let t = state.title.get();
            if n == 1 && !it.headed && !t.trim().is_empty() {
                a["title"] = json!(t.trim());
            }
            a
        };
        let mut a = match is_new {
            true => {
                let mut a = state
                    .new
                    .with(|n| n.as_ref().map(|n| n.args()))
                    .unwrap_or_default();
                let text = state.text.get();
                if !text.trim().is_empty() {
                    a["text"] = json!(text.trim_end());
                }
                a
            }
            false => json!({"file": file.get_value(), "expected": hash.get_value()}),
        };
        a["type"] = json!(ty.get());
        if n == 1 {
            let o = one(0, &list[0]);
            for (k, v) in o.as_object().into_iter().flatten() {
                a[k] = v.clone();
            }
        } else {
            a["items"] = list.iter().enumerate().map(|(k, it)| one(k, it)).collect();
        }
        a
    };
    let command = move || {
        let a = args();
        if let Some(items) = a["items"].as_array() {
            let (t, f) = (ty.get(), file.get_value());
            return format!(
                "tyr create {t} {f} --from items.json   ({} items)",
                items.len()
            );
        }
        let name = |id: &str| {
            s.index
                .with_untracked(|i| i.find(id).map_or_else(|| id.to_string(), |r| r.name()))
        };
        new_item::command(&a, &name)
    };
    let make = move || {
        if busy.get_untracked() || !missing().is_empty() || untrack(items).is_empty() {
            return;
        }
        busy.set(true);
        let file = file.get_value();
        st().said.set(String::new());
        let form = st().gone.get_untracked();
        let done = if is_new { "Created" } else { "Made" };
        write_in_form("create", args(), done, move |r| {
            busy.try_set(false);
            let v = match r {
                Ok(v) => v,
                // Taken since it was offered: the next free one is, the rest kept.
                Err(e) => {
                    // Gone meanwhile (another document): said as any other refusal.
                    if fields.try_get_untracked().is_none() {
                        store().toast(e.message, true);
                        return;
                    }
                    let taken = fields.with_untracked(|f| {
                        (f.iter().filter(|f| f.unique))
                            .map(|f| (f.name.clone(), untrack(|| value_of(f))))
                            .find(|(n, v)| says_taken(&e.message, n, v))
                    });
                    if let Some((name, v)) = taken {
                        values.update(|x| x.retain(|(n, _)| *n != name));
                        refused.set((v, e.message));
                        show_answer(format!("[data-value=\"{name}\"]"));
                    } else {
                        // The form as it is, saying why; the keyboard where it is about.
                        let title = is_new && e.message.contains("title");
                        let at = if title {
                            "[data-title]"
                        } else {
                            "[data-act=make]"
                        };
                        show_answer(at.to_string());
                        st().said.set(e.message);
                    }
                    return;
                }
            };
            let made: Vec<&Value> = match v["created"].as_array() {
                Some(a) => a.iter().collect(),
                None => vec![&v],
            };
            let ids: Vec<String> = made
                .iter()
                .filter_map(|x| x["id"].as_str().map(str::to_string))
                .collect();
            let names: Vec<String> = (made.iter())
                .map(|x| {
                    x["key"]
                        .as_str()
                        .or(x["short_id"].as_str())
                        .or(x["id"].as_str())
                        .unwrap_or("")
                        .to_string()
                })
                .collect();
            // Another form meanwhile stays, and so does what the user has gone on to.
            let here = fields.try_get_untracked().is_some();
            if st().gone.get_untracked() == form {
                let_go();
            }
            // An item just made is not in the index yet: focused by its key.
            if let Some(first) = names.first().filter(|_| here) {
                store().focus(first);
                st().landed.set(is_new);
            }
            if is_new {
                return;
            }
            // The document may have been drawn with them already (the change's event
            // came before this answer): that drawing counts as having shown them.
            let made = Made {
                file,
                ids,
                names,
                seen: false,
            };
            let made = DRAWN.with(|d| {
                let d = d.borrow();
                let drawn: Vec<String> = d.items.iter().map(|(i, _, _)| i.clone()).collect();
                still_made(made, &d.file, &drawn)
            });
            st().made.try_set(made);
        });
    };
    // Escape and Cancel with something typed ask once more.
    let armed = RwSignal::new(false);
    let close = move || {
        if typed() && !armed.get_untracked() {
            armed.set(true);
            into_view(".form-actions");
        } else {
            new_item::close_form();
        }
    };
    if is_new {
        new_item::follow_changes(file.get_value());
    }
    show_form(true);
    // What stays while the controls below are set again: another type takes nothing typed
    // away. The places are set again only when others are offered.
    let head = is_new.then(|| {
        let t = ty.get_untracked();
        let places = crate::effects::memo(|| {
            st().new.with(|n| n.as_ref().map(|n| (n.offered(), n.gone.clone())))
        });
        let place = move || places.get().map_or_else(String::new, |(o, gone)| place_row(&o, gone));
        let label = |n: &str| escape(&crate::words::name_text(&t, n));
        let state = st();
        let (title, text) = (state.title.get_untracked(), state.text.get_untracked());
        let types = types_names();
        let type_row = match types.len() {
            1 => String::new(),
            _ => type_row(&types, &t),
        };
        let html = format!(
            "{type_row}<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-title placeholder=\"What it requires, in a few words\" value=\"{}\"></label><label class=\"row tall\"><span class=\"label\">{}</span><textarea class=\"wide\" rows=\"4\" data-text placeholder=\"What it requires (Markdown). Empty: the type's template, to be replaced later\">{}</textarea></label>",
            label("title"), escape(&title), label("text"), escape(&text)
        );
        view! {
            <h4>{move || st().new.with(|n| n.as_ref().map(|n| n.title()))}</h4>
            <div inner_html=place></div>
            <div class="asked" inner_html=html></div>
        }
        .into_any()
    });
    // The form's controls as HTML, set again when the type or the split changes: a view
    // per control would cost the wasm dearly. Their answers come back by `data-*`.
    let controls = move || -> String {
        let t = ty.get();
        let p = plan();
        let f = fields.get();
        let mut h = String::new();
        if !is_new {
            h.push_str("<div class=\"row\"><span class=\"label\">Make</span><div class=\"seg\" role=\"group\" aria-label=\"How to split the text\">");
            for (sp, n) in &p.offered {
                let on = *sp == p.now;
                h.push_str(&format!(
                    "<button type=\"button\" data-split=\"{sp:?}\" aria-pressed=\"{on}\"{}>{} ({n})</button>",
                    if on { " class=\"active\"" } else { "" },
                    sp.label()
                ));
            }
            h.push_str("</div></div>");
            h.push_str(&type_row(&types_names(), &t));
        }
        if !is_new && p.items.len() == 1 && !p.items[0].headed {
            let first: String = p.items[0].title.chars().take(80).collect();
            h.push_str(&format!(
                "<label class=\"row\"><span class=\"label\">Title</span><input type=\"text\" data-title placeholder=\"None: the first line is the title\" value=\"{}\"><span class=\"muted hint\">“{}”</span></label>",
                escape(&st().title.get_untracked()), escape(&first)
            ));
        }
        for n in f.iter().filter(|n| !n.values.is_empty() || n.unique) {
            let (name, shown) = (
                escape(&n.name),
                escape(&crate::words::name_text(&t, &n.name)),
            );
            let now = untrack(|| value_of(n));
            if n.values.is_empty() {
                let none = if n.required { "" } else { " · empty: no key" };
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{shown}</span><input type=\"text\" data-value=\"{name}\" value=\"{}\"><span class=\"muted hint\">{} · # counts up{none}</span></label>",
                    escape(&now), escape(&n.hint)
                ));
                if let Some(why) = refused.with(|r| why_refused(r, &n.name).map(escape)) {
                    h.push_str(&format!("<p class=\"error-text\" role=\"alert\">{why}</p>"));
                }
            } else {
                let opts: String = (n.values.iter())
                    .map(|v| {
                        format!(
                            "<option value=\"{}\"{}>{}</option>",
                            escape(v),
                            if *v == now { " selected" } else { "" },
                            escape(&crate::words::value_text(&t, &n.name, &json!(v)))
                        )
                    })
                    .collect();
                let (unchosen, sel) = if now.is_empty() {
                    (" class=\"unchosen\"", " selected")
                } else {
                    ("", "")
                };
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{shown}</span><select required{unchosen} data-value=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
                ));
            }
        }
        let chosen_links = links.get_untracked();
        for l in link_choices(&t) {
            let now = (chosen_links.iter().find(|(n, _)| *n == l.name)).map(|(_, v)| v);
            h.push_str(&link_row(&l, now.map(String::as_str)));
        }
        let asked: Vec<&str> = (f.iter())
            .filter(|n| n.values.is_empty() && !n.unique)
            .map(|n| n.name.as_str())
            .collect();
        if is_new {
            for a in &asked {
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" class=\"wide\" data-k=\"0\" data-item=\"{}\" value=\"{}\"></label>",
                    escape(&crate::words::name_text(&t, a)), escape(a), escape(&item_value(0, a))
                ));
            }
            return h;
        }
        h.push_str(
            "<table class=\"items-preview\"><thead><tr><th>#</th><th>Title</th><th>First line</th>",
        );
        for a in &asked {
            let shown = crate::words::name_text(&t, a);
            h.push_str(&format!("<th>{}</th>", escape(&shown)));
        }
        h.push_str("</tr></thead><tbody>");
        for (k, it) in p.items.iter().enumerate() {
            let shown = escape(&it.title);
            let mark = (it.mark.as_ref())
                .map(|m| format!("<span class=\"mark-warn\">{}</span>", escape(m)))
                .unwrap_or_default();
            h.push_str(&format!(
                "<tr><td>{}</td><td class=\"t\"><span class=\"t-text\" title=\"{shown}\">{shown}</span>{mark}</td><td class=\"muted\">{}</td>",
                k + 1, escape(&it.first)
            ));
            for a in &asked {
                h.push_str(&format!(
                    "<td><input type=\"text\" data-k=\"{k}\" data-item=\"{0}\" aria-label=\"{0} of item {1}\" value=\"{2}\"></td>",
                    escape(a), k + 1, escape(&item_value(k, a))
                ));
            }
            h.push_str("</tr>");
        }
        h.push_str("</tbody></table>");
        h
    };
    // An answer given in the controls.
    let given = move |ev: web_sys::Event| {
        let Some(e) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        // A field left after typing gives its value again: nothing new was answered.
        if ev.type_() == "change" && !e.is_instance_of::<web_sys::HtmlSelectElement>() {
            return;
        }
        let value = match (
            e.dyn_ref::<web_sys::HtmlInputElement>(),
            e.dyn_ref::<web_sys::HtmlSelectElement>(),
            e.dyn_ref::<web_sys::HtmlTextAreaElement>(),
        ) {
            (Some(i), _, _) => i.value(),
            (_, Some(s), _) => s.value(),
            (_, _, Some(t)) => t.value(),
            _ => return,
        };
        let state = st();
        armed.set(false);
        if state.said.with_untracked(|x| !x.is_empty()) {
            state.said.set(String::new());
        }
        if e.has_attribute("data-type") {
            take(value);
            return;
        }
        if e.has_attribute("data-place") {
            let _ = (e.class_list()).toggle_with_force("unchosen", value.is_empty());
            // Chosen again: no longer asked for.
            let row = e.closest("label").ok().flatten();
            if let Some(why) = row.and_then(|l| l.previous_element_sibling()) {
                why.remove();
            }
            state.new.update(|n| {
                if let (Some(n), Ok(k)) = (n, value.parse::<usize>()) {
                    n.at = n.offered().into_iter().nth(k).map(|(at, _)| at);
                }
            });
            return;
        }
        if e.has_attribute("data-title") {
            state.title.set(value);
            return;
        }
        if e.has_attribute("data-text") {
            state.text.set(value);
            return;
        }
        state.answered.set(true);
        if let (Some(k), Some(name)) = (
            e.get_attribute("data-k").and_then(|k| k.parse().ok()),
            e.get_attribute("data-item"),
        ) {
            set_item_value(k, name, value);
        } else if let Some(name) = e.get_attribute("data-value") {
            let _ = e
                .class_list()
                .toggle_with_force("unchosen", value.is_empty());
            // Why the key before was refused: not said of the one typed.
            let why = e.closest("label").ok().flatten();
            if let Some(why) = why.and_then(|l| l.next_element_sibling())
                && why.class_list().contains("error-text")
            {
                why.remove();
                refused.update_untracked(|r| *r = Default::default());
            }
            set_value(name, value);
        } else if let Some(name) = e.get_attribute("data-link") {
            let _ = (e.class_list()).toggle_with_force("unchosen", value.is_empty());
            links.update(|l| match l.iter_mut().find(|(x, _)| *x == name) {
                Some(x) => x.1 = value,
                None => l.push((name, value)),
            });
        }
    };
    view! {
        <div class="edit-form make-items" role="group" aria-label=move || {
                (st().new.with(|n| n.as_ref().map(|n| n.title())))
                    .unwrap_or_else(|| "Make items of the chosen text".to_string())
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" { ev.prevent_default(); ev.stop_propagation(); close(); }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); make(); }
            }
            on:click=move |ev| {
                if let Some(b) = target_with(&ev, "data-split") {
                    split.set(Split::ALL.into_iter().find(|x| format!("{x:?}") == b));
                }
            }
            on:input=given
            on:change=given>
            {head}
            <div class="asked" inner_html=controls></div>
            <pre class="cmd" hidden=move || st().new.with(|n| n.as_ref().is_some_and(|n| n.at.is_none()))>{command}</pre>
            {move || Some(st().said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text" role="alert">{e}</p> })}
            <div class="form-actions"
            on:click=move |ev| match target_with(&ev, "data-act").as_deref() {
                Some("make") => make(),
                Some("cancel") => close(),
                _ => {}
            }><span class="btns" inner_html=move || {
                let n = items().len();
                let m = missing();
                let ready = n > 0 && m.is_empty() && !busy.get();
                let label = match (is_new, n) {
                    (true, _) => "Create".to_string(),
                    (_, 1) => "Make 1 item".to_string(),
                    _ => format!("Make {n} items"),
                };
                let tip = match (m.is_empty(), is_new) {
                    (true, true) => "Create it (Ctrl+Enter)".to_string(),
                    (true, false) => "Make them (Ctrl+Enter)".to_string(),
                    _ => format!("Give {} first", m.join(", ")),
                };
                format!(
                    "<button type=\"button\" class=\"primary\" data-act=\"make\" aria-keyshortcuts=\"Control+Enter\" title=\"{}\"{}>{label}</button><button type=\"button\" data-act=\"cancel\">Cancel</button>",
                    escape(&tip), if ready { "" } else { " disabled" }
                )
            }></span>
            // Beside the buttons, which stay where they are under the pointer.
            <span role="status" class=move || if armed.get() { "notice" } else { "muted" }>{move || {
                let (n, m) = (items().len(), missing());
                if armed.get() {
                    "Escape or Cancel again drops what you typed".to_string()
                } else if n == 0 {
                    "Nothing to make: a heading alone stays the document's; choose the text under it too".to_string()
                } else if m.is_empty() {
                    String::new()
                } else if is_new {
                    format!("Give {} first", m.join(", "))
                } else {
                    format!("Give {} for every item", m.join(", "))
                }
            }}</span></div>
        </div>
    }
    .into_any()
}

/// The value of attribute `attr` on the element an event came from or the nearest
/// element around it that has one.
fn target_with(ev: &web_sys::Event, attr: &str) -> Option<String> {
    let e = ev.target()?.dyn_into::<web_sys::Element>().ok()?;
    e.closest(&format!("[{attr}]")).ok()??.get_attribute(attr)
}

/// The document's items `items` (id, type, the number of prose parts before each) nearest
/// to prose part `k`, first those above it, and whether there is one.
fn nearest(items: &[(String, String, usize)], k: usize) -> (Vec<(String, String)>, bool) {
    let (above, below): (Vec<_>, Vec<_>) = items.iter().partition(|(_, _, at)| *at <= k);
    let first = !above.is_empty();
    let near = above.into_iter().rev().chain(below);
    (
        near.map(|(i, t, _)| (i.clone(), t.clone())).collect(),
        first,
    )
}

/// A link a new item needs: its type, the items it may reach (id, shown), and the one to
/// start on, if any.
#[derive(Debug, PartialEq)]
struct LinkChoice {
    name: String,
    targets: Vec<(String, String)>,
    near: Option<String>,
}

/// The link types an item of type `t` must have one of, with the types each may reach.
fn required_links(m: &Value, t: &str) -> Vec<(String, Vec<String>)> {
    let list = |v: &Value| -> Vec<String> {
        (v.as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    (m["links"].as_array().into_iter().flatten())
        .filter(|l| l["require_outgoing"].as_bool() == Some(true))
        .filter(|l| {
            let from = list(&l["from"]);
            from.is_empty() || from.iter().any(|f| f == t)
        })
        .map(|l| (l["name"].as_str().unwrap_or("").to_string(), list(&l["to"])))
        .collect()
}

/// What each of `rules` ([`required_links`]) may reach in `idx`. One is suggested, and
/// first, only where an item of type `t` in the document has it (`near`: the document's
/// items, nearest first).
fn link_choices_in(
    idx: &crate::state::Index,
    near: &[(String, String)],
    t: &str,
    rules: Vec<(String, Vec<String>)>,
) -> Vec<LinkChoice> {
    let choice = |(name, to): (String, Vec<String>)| {
        let mut targets: Vec<(String, String)> = (idx.rows.iter())
            .filter(|r| to.is_empty() || to.contains(&r.ty))
            .map(|r| {
                let title = r.title.clone().unwrap_or_default();
                (r.id.clone(), format!("{} {title}", r.name()))
            })
            .collect();
        let suggested = (near.iter().filter(|(_, x)| x == t))
            .filter_map(|(id, _)| idx.find(id))
            .flat_map(|r| {
                r.links
                    .iter()
                    .filter(|l| l.ty == name && l.project.is_none())
            })
            .find_map(|l| targets.iter().position(|(id, _)| *id == l.target));
        let near = suggested.map(|k| {
            let one = targets.remove(k);
            targets.insert(0, one);
            targets[0].0.clone()
        });
        LinkChoice {
            name,
            targets,
            near,
        }
    };
    rules.into_iter().map(choice).collect()
}

/// A required link's row: its targets, `now` chosen, or nothing yet.
fn link_row(l: &LinkChoice, now: Option<&str>) -> String {
    let name = escape(&l.name);
    if l.targets.is_empty() {
        return format!(
            "<p class=\"row\"><span class=\"label\">{name}</span><span class=\"muted\">no item to link to yet: link it later</span></p>"
        );
    }
    let mut opts = String::new();
    for (id, label) in &l.targets {
        opts.push_str(&format!(
            "<option value=\"{}\"{}>{}</option>",
            escape(id),
            if now == Some(id) { " selected" } else { "" },
            escape(label)
        ));
    }
    let (class, sel) = match now {
        None => (" class=\"unchosen\"", " selected"),
        Some(_) => ("", ""),
    };
    format!(
        "<label class=\"row\"><span class=\"label\">{name}</span><select required{class} data-link=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
    )
}

/// The row with the item's type, `now` chosen, of `types`.
fn type_row(types: &[String], now: &str) -> String {
    let mut h =
        "<label class=\"row\"><span class=\"label\">Type</span><select data-type>".to_string();
    for x in types {
        let sel = if x == now { " selected" } else { "" };
        h.push_str(&format!("<option{sel}>{}</option>", escape(x)));
    }
    h.push_str("</select></label>");
    h
}

/// A new item's place: the `offered` ones to choose from (the first is where the form was
/// opened for), said when there is one; when the heading it was for is `gone`, that is said
/// and nothing is chosen.
fn place_row(offered: &[(new_item::Spot, String)], gone: Option<String>) -> String {
    let now = untrack(|| st().new.with(|n| n.as_ref().and_then(|n| n.at.clone())));
    let mut h = String::new();
    if let Some(g) = gone.filter(|_| now.is_none()) {
        h.push_str(&format!(
            "<p class=\"error-text\" role=\"alert\">The heading {} is no longer in the document: choose the place again</p>",
            escape(&g)
        ));
    }
    if let ([(_, words)], Some(_)) = (offered, &now) {
        h.push_str(&format!(
            "<p class=\"row\"><span class=\"label\">Place</span><span>{}</span></p>",
            escape(words)
        ));
        return h;
    }
    let mut opts = String::new();
    for (k, (at, words)) in offered.iter().enumerate() {
        opts.push_str(&format!(
            "<option value=\"{k}\"{}>{}</option>",
            if now.as_ref() == Some(at) {
                " selected"
            } else {
                ""
            },
            escape(words)
        ));
    }
    let (class, none) = match now {
        None => (
            " class=\"unchosen\"",
            "<option value=\"\" selected disabled>Choose…</option>",
        ),
        Some(_) => ("", ""),
    };
    h.push_str(&format!(
        "<label class=\"row\"><span class=\"label\">Place</span><select data-place{class}>{none}{opts}</select></label>"
    ));
    h
}

/// Bring the form into view once it is drawn; `opened`: with the keyboard in its first
/// control (a new item's title; else what still needs a choice first).
fn show_form(opened: bool) {
    request_animation_frame(move || {
        let Some(f) = doc().and_then(|d| d.query_selector(".make-items").ok().flatten()) else {
            return;
        };
        let opts = web_sys::ScrollIntoViewOptions::new();
        opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
        f.scroll_into_view_with_scroll_into_view_options(&opts);
        // The first the selectors find, in their order.
        let find = |sel: &str| f.query_selector(sel).ok().flatten();
        let first = find(".wide[data-title]").or_else(|| match opened {
            true => find("select.unchosen, .seg button.active, select, input"),
            false => find("select, input"),
        });
        if let Some(e) = first.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
}

/// The form's element `sel` in view, once drawn: a form may be taller than the window.
fn into_view(sel: &'static str) {
    request_animation_frame(move || {
        let e = doc().and_then(|d| {
            d.query_selector(&format!(".make-items {sel}"))
                .ok()
                .flatten()
        });
        if let Some(e) = e {
            let opts = web_sys::ScrollIntoViewOptions::new();
            opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
            e.scroll_into_view_with_scroll_into_view_options(&opts);
        }
    });
}

/// The keyboard to the form's control `sel`, once drawn.
fn show_answer(sel: String) {
    request_animation_frame(move || {
        let e = doc().and_then(|d| {
            d.query_selector(&format!(".make-items {sel}"))
                .ok()
                .flatten()
        });
        if let Some(e) = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
}

fn first_line(s: &str) -> String {
    match s.lines().count() {
        0 | 1 => s.to_string(),
        _ => format!("{}…", s.lines().next().unwrap_or("")),
    }
}

/// `w` as one word for a shell.
fn shell_word(w: &str) -> String {
    let plain = !w.is_empty()
        && w.chars()
            .all(|c| c.is_alphanumeric() || "-_./:=,+@%#".contains(c));
    match plain {
        true => w.to_string(),
        false => format!("'{}'", w.replace('\'', "'\\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="4c59efd2-b886-4249-89fc-87099dff4759" type="unittest">
    /// The form offers the types whose files and paths allow the file, as the model's
    /// globs write them (`*`, `**`, `?`; other wildcards left to the core).
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn globs_as_the_model_writes_them() {
        assert!(glob("sources/**", "sources/a.md"));
        assert!(glob("sources/**", "sources/x/a.md"));
        assert!(!glob("sources/**", "reqs/a.md"));
        assert!(glob("reqs/*.md", "reqs/a.md"));
        assert!(!glob("reqs/*.md", "reqs/x/a.md"));
        assert!(glob("**/*.md", "a/b/c.md"));
        assert!(glob("**/*.md", "c.md"));
        assert!(glob("req?.md", "req1.md"));
        assert!(glob("{a,b}/**", "c/x.md"));
    }

    /// <tyr-item id="1d8d6082-4863-4c86-a5b4-e8ca9295a843" type="unittest">
    /// Each block of the prose is marked on its first element (`data-b`), its handle
    /// inside a paragraph and before a table or a rule.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_block_is_marked_on_its_first_element() {
        assert_eq!(
            marked("<p>Hi</p>", 3, 1).replace('\n', ""),
            format!("<p data-b=\"1\">{}Hi</p>", marked("", 3, 1))
        );
        let t = marked("<table><tr></tr></table>", 1, 0);
        assert!(
            t.starts_with("<button") && t.contains("<table data-b=\"0\">"),
            "{t}"
        );
        let h = marked("<hr>", 1, 2);
        assert!(h.ends_with("<hr data-b=\"2\">"), "{h}");
    }

    /// <tyr-item id="95607de8-0e7d-486d-93e4-d1c79d1b40fa" type="unittest">
    /// A prose part is drawn as one string per block, the k-th marked `data-b="k"`, front
    /// matter with the block after it: the form can stand between any two blocks.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn blocks_are_drawn_one_by_one() {
        let read = |t: &str| format!("<p>{}</p>", escape(t));
        let b = prose_blocks(7, "One.\n\n## Two\n\n- three\n- four\n", &read, &|_| None);
        assert_eq!(b.len(), 3, "{b:?}");
        for (k, h) in b.iter().enumerate() {
            assert!(h.contains(&format!("data-b=\"{k}\"")), "{k}: {h}");
            assert!(h.contains("data-part=\"7\""), "{h}");
        }
        assert!(b[0].contains("One.") && b[1].contains("Two") && b[2].contains("four"));
        let f = prose_blocks(1, "---\ntitle: x\n---\n\nText.\n", &read, &|_| None);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            f[0].contains("title") && f[0].contains("data-b=\"0\""),
            "{f:?}"
        );
        assert!(f[0].find("title") < f[0].find("Text."));
        assert_eq!(
            prose_blocks(1, "---\ntitle: x\n---\n", &read, &|_| None).len(),
            1
        );
    }

    /// <tyr-item id="1643b0f8-721d-4e2d-9237-0239e88cf09f" type="unittest">
    /// Turn back offers the items made while the document drawn has them: kept until a
    /// drawing has shown them (a read from before the make), then each one no longer drawn
    /// goes, with the last all; another document drops them.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn made_items_follow_the_document() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let m = Made {
            file: "a.md".into(),
            ids: s(&["i1", "i2"]),
            names: s(&["R-1", "R-2"]),
            seen: false,
        };
        // Drawn before the make: nothing shown yet, nothing taken away.
        assert_eq!(still_made(m.clone(), "a.md", &s(&["x"])), Some(m.clone()));
        let seen = still_made(m.clone(), "a.md", &s(&["x", "i1", "i2"])).unwrap();
        assert!(seen.seen && seen.ids == m.ids);
        let one = still_made(seen.clone(), "a.md", &s(&["i2"])).unwrap();
        assert_eq!((one.ids, one.names), (s(&["i2"]), s(&["R-2"])));
        assert_eq!(still_made(seen.clone(), "a.md", &[]), None);
        assert_eq!(still_made(m.clone(), "b.md", &s(&["i1", "i2"])), None);
    }

    /// <tyr-item id="37c39d0c-733a-4038-ac7e-9270ebefa4a7" type="unittest">
    /// A required link starts on the target the nearest item of the type in the document has
    /// for it; without such an item, or none with that link, on nothing chosen, never on an
    /// unrelated item. One with nothing to link to says so instead of asking.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_required_link_is_suggested_or_asked() {
        use crate::state::{Index, Row, RowLink};
        let row = |id: &str, ty: &str, to: Option<&str>| Row {
            id: id.into(),
            key: Some(id.to_uppercase()),
            ty: ty.into(),
            title: Some("T".into()),
            file: "a.md".into(),
            line: 1,
            end_line: None,
            status: None,
            links: (to.into_iter())
                .map(|t| RowLink {
                    ty: "refines".into(),
                    target: t.into(),
                    project: None,
                })
                .collect(),
            hash: String::new(),
            obsolete: false,
            names: Vec::new(),
        };
        let rows = vec![
            row("s1", "sys", None),
            row("s2", "sys", None),
            row("r1", "req", Some("s1")),
            row("r2", "req", Some("s2")),
            row("r3", "req", None),
        ];
        let idx = Index::new(rows, Default::default(), 1);
        let m = json!({"links": [
            {"name": "refines", "from": ["req"], "to": ["sys"], "require_outgoing": true},
            {"name": "about", "from": ["req"], "to": ["plan"], "require_outgoing": true},
            {"name": "relates", "from": [], "to": []}
        ]});
        assert!(required_links(&m, "sys").is_empty());
        let near = |ids: &[(&str, &str)]| -> LinkChoice {
            let near: Vec<(String, String)> = ids
                .iter()
                .map(|(i, t)| (i.to_string(), t.to_string()))
                .collect();
            let mut c = link_choices_in(&idx, &near, "req", required_links(&m, "req"));
            assert_eq!((c.len(), c[1].targets.len()), (2, 0));
            assert!(link_row(&c[1], None).contains("no item to link to yet"));
            c.remove(0)
        };
        let c = near(&[("s1", "sys"), ("r3", "req"), ("r2", "req"), ("r1", "req")]);
        assert_eq!(c.near.as_deref(), Some("s2"));
        assert_eq!(c.targets[0], ("s2".to_string(), "S2 T".to_string()));
        assert!(!link_row(&c, c.near.as_deref()).contains("unchosen"));
        for none in [near(&[]), near(&[("r3", "req")]), near(&[("s1", "sys")])] {
            assert_eq!((none.near.as_deref(), none.targets.len()), (None, 2));
            let row = link_row(&none, None);
            assert!(
                row.contains("unchosen") && row.contains("selected disabled>Choose…"),
                "{row}"
            );
        }
        // Above first, the last one of them nearest; then below.
        let items =
            [("a", 0), ("b", 1), ("c", 2)].map(|(i, k)| (i.to_string(), "req".to_string(), k));
        let (n, above) = nearest(&items, 1);
        let ids: Vec<&str> = n.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!((ids, above), (vec!["b", "a", "c"], true));
        assert!(!nearest(&items[2..], 0).1);
    }

    /// <tyr-item id="3372fb46-1385-45ee-a341-b7c1dbe914f2" type="unittest">
    /// Nothing typed in the form goes without a word: Escape and Cancel both close through
    /// one question, another form or editor of the text asks first whether the form is in the
    /// way, the document is not read again while it is open, and a refused write is said in
    /// the form.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_typed_is_kept() {
        let code = include_str!("itemize.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let close = &code[code.find("let close = move || {").unwrap()..];
        let close = &close[..close.find("};").unwrap()];
        assert!(
            close.contains("typed() && !armed.get_untracked()"),
            "{close}"
        );
        assert_eq!(code.matches("close();").count(), 1);
        assert!(code.contains("Some(\"cancel\") => close(),"));
        let choose = &code[code.find("fn choose(").unwrap()..];
        assert!(choose[..choose.find("\n}\n").unwrap()].contains("if in_the_way()"));
        assert!(code.contains("write_in_form(\"create\""));
        // Leaving a field is no new answer: it neither takes the question back nor the reason.
        let given = &code[code.find("let given = move").unwrap()..];
        assert!(
            given.find("ev.type_() == \"change\"").unwrap()
                < given.find("armed.set(false)").unwrap()
        );
        // Closed, a form leaves nothing for the next: neither Make items' title.
        let new = include_str!("itemize/new_item.rs");
        let close = &new[new.find("fn close_form()").unwrap()..];
        assert!(close.contains("state.form.set(false);\n        forget();"));
        let document = crate::views::SOURCE;
        let busy = &document[document.find("fn busy(&self)").unwrap()..];
        assert!(busy[..busy.find("\n    }").unwrap()].contains("crate::itemize::open()"));
        assert!(document.contains("if !crate::itemize::in_the_way() { draft.set("));
    }

    /// <tyr-item id="b7297dc5-f1c4-403b-a3a9-214481afd881" type="unittest">
    /// The handle beside a block (Lucide square-dashed-text, "choose this text") stands
    /// left of a chosen block's bar with room between them, its focus ring too, and
    /// inside the document: the document's left padding and column gap hold it when no
    /// item gives the margin a width, and one column its own gutter.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_handle_keeps_off_the_chosen_bar() {
        assert!(marked("<p>Hi</p>", 1, 0).contains(Icon::ChooseText.body()));
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            let at = css
                .find(&format!("{sel} {{"))
                .unwrap_or_else(|| panic!("{sel}"));
            let r = &css[at..];
            r[..r.find('}').unwrap()].to_string()
        };
        // The number before `px` after `prop: `, as written in the rule.
        let px = |rule: &str, prop: &str| -> i32 {
            let v = &rule[rule
                .find(&format!("{prop}: "))
                .unwrap_or_else(|| panic!("{prop}: {rule}"))
                + prop.len()
                + 2..];
            v[..v.find("px").unwrap()].parse().unwrap()
        };
        let h = rule("\n.blk-h");
        let (left, width) = (px(&h, "left"), px(&h, "width"));
        assert_eq!(left, px(&rule(".md[data-part] > .blk-h"), "left"));
        // The bar: the second shadow's offset (`-9px 0 0 var(--accent)`), 3 px wide.
        let chosen = rule(".md[data-part] > .chosen");
        let bar: i32 = chosen[chosen.rfind(", -").unwrap() + 2..]
            .split("px")
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            chosen.contains(&format!("{bar}px 0 0 var(--accent)")),
            "{chosen}"
        );
        // The focus ring's outer edge past the box: the outline's width plus its offset.
        let outline = rule("\n:focus-visible");
        let width_of_ring: i32 = outline[outline.find("outline: ").unwrap() + 9..]
            .split("px")
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let ring = (width_of_ring + px(&rule(".blk-h:focus-visible"), "outline-offset")).max(0);
        assert!(left + width + ring < bar, "{left} {width} {ring} {bar}");
        // Room for it, ring and all: the document's left padding and column gap (an
        // empty margin column), and in one column its padding and the prose's gutter.
        let root = rule(":root");
        let space = |v: &str| -> i32 {
            let v = v.trim();
            match v.strip_prefix("var(") {
                Some(name) => px(&root, name.trim_end_matches(')')),
                None => v.trim_end_matches("px").parse().unwrap(),
            }
        };
        let doc = rule("\n.doc");
        let padding = &doc[doc.find("padding: ").unwrap() + 9..];
        let padding: Vec<&str> = padding[..padding.find(';').unwrap()].split(' ').collect();
        let gap = &doc[doc.find("column-gap: ").unwrap() + 12..];
        let gap = space(&gap[..gap.find(';').unwrap()]);
        assert!(space(padding[3]) + gap >= ring - left, "{doc}");
        let narrow = css
            .match_indices("@media (max-width: 759.98px) {")
            .map(|(at, _)| &css[at..])
            .find(|b| {
                b.find("\n}")
                    .is_some_and(|e| b[..e].contains(".doc-item { grid-template-columns"))
            })
            .unwrap();
        let narrow = &narrow[..narrow.find("\n}").unwrap()];
        let one = &narrow[narrow.find("  .doc {").unwrap()..];
        let one = &one[..one.find('}').unwrap()];
        let pad = &one[one.find("padding-left: ").unwrap() + 14..];
        let pad = space(&pad[..pad.find(';').unwrap()]);
        let gutter = px(
            &rule("@media (max-width: 759.98px) { .md[data-part]"),
            "padding-left",
        );
        assert!(pad + gutter >= ring - left, "{pad} {gutter}");
    }
}
