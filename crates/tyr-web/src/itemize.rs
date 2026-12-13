//! Items made of a document's text (ADR 0039): blocks of Document's prose chosen with a
//! handle in the margin, a text selection or `V` and the arrows, the form that makes items
//! of them in one `create`, and Turn back into text (`delete` with `keep_text`). What a
//! block is and how the text splits come from tyr-core (`markdown::blocks`,
//! `create::prose`), as in the TUI.

use std::cell::RefCell;

use leptos::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use crate::edit::write;
use crate::icons::{Icon, icon};
use crate::md::escape;
use crate::shell::{Read, markdown_read};
use crate::state::store;
use tyr_core::api::create::prose::{self as itemize, Split};
use tyr_core::markdown::{Block, BlockKind};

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
    file: String,
    parts: Vec<Part>,
    /// Items of the document: (id, type, the number of prose parts before it).
    items: Vec<(String, String, usize)>,
}

/// Reference counted, not owned by a view: the view that first asks comes and goes.
#[derive(Clone)]
struct State {
    choice: ArcRwSignal<Option<Choice>>,
    form: ArcRwSignal<bool>,
    made: ArcRwSignal<Option<Made>>,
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
    st().choice.set(None);
    st().form.set(false);
}

/// Document starts drawing `file`: the parts and items it draws are noted.
pub fn drawing(file: &str, parts: &[Value]) {
    let mut d = Drawn {
        file: file.to_string(),
        ..Default::default()
    };
    for p in parts {
        if let Some(t) = p["text"].as_str() {
            let blocks = (tyr_core::markdown::blocks(t).into_iter())
                .filter(|b| b.kind != BlockKind::FrontMatter)
                .collect();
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
    let other = st()
        .choice
        .with_untracked(|c| c.as_ref().is_some_and(|c| c.file != file));
    if other {
        let_go();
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
fn prose_blocks(line: u64, text: &str, read: &dyn Fn(&str) -> String) -> Vec<String> {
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
        let block = marked(&read(&chunk), line, out.len());
        out.push(std::mem::take(&mut front) + &block);
    }
    if !front.is_empty() {
        out.push(front);
    }
    out
}

/// A prose part that text may be chosen in: its blocks, and the form right after the
/// last block chosen while it is open there, the blocks after that one below the form.
pub fn part(line: u64, text: &str) -> AnyView {
    let blocks = prose_blocks(line, text, &|t| markdown_read(t, false, Read::Prose));
    let (state, choice) = (st(), st().choice);
    // The block the form follows: changes only as the form opens, closes or moves.
    let after = crate::effects::memo(move || {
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
            view! { {md(blocks[..cut].concat())} {form(line)} {rest} }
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
/// when it was one.
pub fn click(ev: &web_sys::MouseEvent) -> bool {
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
    let blocks = block_elements();
    let here = blocks
        .iter()
        .position(|(l, b, _)| *l == c.line && *b == c.head);
    let shift = e.shift_key();
    match k.as_str() {
        "Escape" => let_go(),
        "c" | "Enter" => state.form.set(true),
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

/// The bar under Document's bar: what is chosen, or what was made.
pub fn bar() -> AnyView {
    view! {
        {move || {
            if let Some((_, _, blocks)) = chosen_part() {
                let words = itemize::chosen_words(&blocks);
                return view! {
                    <div class="choose-bar" role="status">
                        <span>{format!("{words} chosen")}</span>
                        <button class="sm primary" aria-keyshortcuts="c" on:click=move |_| st().form.set(true)>{icon(Icon::SquarePlus)}"Make items…"</button>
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

/// A field a new item must be given.
#[derive(Clone, PartialEq)]
struct Need {
    name: String,
    /// The values to choose from (an enum's, a bool's): nothing is chosen at first.
    values: Vec<String>,
    unique: bool,
    hint: String,
}

/// The required fields of type `ty` in model `m` (derived ones left out).
fn needs(m: &Value, ty: &str) -> Vec<Need> {
    (m["items"].as_array().into_iter().flatten())
        .find(|t| t["name"] == ty)
        .and_then(|t| t["fields"].as_array())
        .into_iter()
        .flatten()
        .filter(|f| f["required"].as_bool() == Some(true) && f.get("derive").is_none())
        .map(|f| Need {
            name: f["name"].as_str().unwrap_or("").to_string(),
            values: match f["type"].as_str() {
                Some("bool") => vec!["true".into(), "false".into()],
                _ => (f["values"].as_array().into_iter().flatten())
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
            },
            unique: f["unique"].as_bool() == Some(true),
            hint: (f["regex"].as_str().or(f["type"].as_str()))
                .unwrap_or("")
                .to_string(),
        })
        .collect()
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
#[derive(Clone)]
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

/// The form right after the last chosen block: how to split it, the type, a title, the required
/// fields and links, the items it makes and the command; Make writes them in one `create`.
fn form(line: u64) -> AnyView {
    let state = st();
    view! {
        {move || {
            let open = state.form.get() && state.choice.with(|c| c.as_ref().is_some_and(|c| c.line == line));
            if open { form_body() } else { ().into_any() }
        }}
    }
    .into_any()
}

fn form_body() -> AnyView {
    let s = store();
    let Some((c, part, blocks)) = chosen_part() else {
        return ().into_any();
    };
    let model = StoredValue::new(s.model.get_untracked());
    let file = StoredValue::new(c.file.clone());
    let types = model.with_value(|m| types_for(m, &c.file));
    if types.is_empty() {
        return view! { <div class="edit-form make-items" role="alert">{format!("No item type may be in {} (the model's files and paths)", c.file)}</div> }.into_any();
    }
    // The type of the nearest item above, else the one most items of the document have.
    let (above, nearest) = DRAWN.with(|d| {
        let d = d.borrow();
        let k = d.parts.iter().position(|p| p.line == c.line).unwrap_or(0);
        let above = d.items.iter().rev().find(|(_, _, at)| *at <= k).cloned();
        let mut counts: Vec<(String, usize)> = Vec::new();
        for (_, t, _) in &d.items {
            match counts.iter_mut().find(|(x, _)| x == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t.clone(), 1)),
            }
        }
        let most = counts.into_iter().max_by_key(|(_, n)| *n).map(|(t, _)| t);
        (above.map(|a| a.1).or(most), d.items.clone())
    });
    let nearest = StoredValue::new(nearest);
    let start =
        (above.filter(|t| types.iter().any(|(x, _)| x == t))).unwrap_or_else(|| types[0].0.clone());
    let ty = RwSignal::new(start);
    // What the choice makes for the type and split, worked out where it is read (cheap
    // for a choice's few blocks; a memo of its own costs the wasm more).
    let hash = StoredValue::new(part.hash.clone());
    let split = RwSignal::new(None::<Split>);
    let chosen = StoredValue::new((part, blocks, types));
    let plan = move || -> Plan {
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
    let title = RwSignal::new(String::new());
    // Values: a choice for all (nothing chosen), a key for all, others per item.
    let values: RwSignal<Vec<(String, String)>> = RwSignal::new(Vec::new());
    let per_item: RwSignal<Vec<Vec<(String, String)>>> = RwSignal::new(Vec::new());
    let links: RwSignal<Vec<(String, String)>> = RwSignal::new(Vec::new());
    let busy = RwSignal::new(false);
    // The key's prefix: the nearest item of the type above, else the type's most common.
    let key_for = move |t: &str| -> String {
        let (like, rows_like) = s.index.with_untracked(|i| {
            let mine: Option<String> = nearest.with_value(|n| {
                (n.iter().rev())
                    .filter(|(_, x, _)| x == t)
                    .find_map(|(id, _, _)| i.find(id).and_then(|r| r.key.clone()))
            });
            let any = i
                .rows
                .iter()
                .filter(|r| r.ty == t)
                .find_map(|r| r.key.clone());
            (mine, any)
        });
        like.or(rows_like)
            .and_then(|k| crate::edit::next_key_like(&k))
            .unwrap_or_default()
    };
    // Each required link: the target the nearest item of the type above has, else the
    // first item it may reach.
    let link_choices = move |t: &str| -> Vec<(String, Vec<(String, String)>)> {
        let rules: Vec<(String, Vec<String>)> = model.with_value(|m| {
            (m["links"].as_array().into_iter().flatten())
                .filter(|l| l["require_outgoing"].as_bool() == Some(true))
                .filter(|l| {
                    let f: Vec<&str> = l["from"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str())
                        .collect();
                    f.is_empty() || f.contains(&t)
                })
                .map(|l| {
                    let to = l["to"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect();
                    (l["name"].as_str().unwrap_or("").to_string(), to)
                })
                .collect()
        });
        s.index.with_untracked(|i| {
            rules
                .into_iter()
                .map(|(name, to)| {
                    let near = nearest
                        .with_value(|n| {
                            n.iter()
                                .rev()
                                .find(|(_, x, _)| x == t)
                                .map(|(id, _, _)| id.clone())
                        })
                        .and_then(|id| i.find(&id))
                        .and_then(|r| r.links.iter().find(|l| l.ty == name && l.project.is_none()))
                        .map(|l| l.target.clone());
                    let mut opts: Vec<(String, String)> = (i.rows.iter())
                        .filter(|r| to.is_empty() || to.contains(&r.ty))
                        .map(|r| {
                            (
                                r.id.clone(),
                                format!("{} {}", r.name(), r.title.clone().unwrap_or_default()),
                            )
                        })
                        .collect();
                    if let Some(n) = near
                        && let Some(k) = opts.iter().position(|(id, _)| *id == n)
                    {
                        let o = opts.remove(k);
                        opts.insert(0, o);
                    }
                    (name, opts)
                })
                .collect()
        })
    };
    let model2 = s.model;
    let fields = crate::effects::memo(move || model2.with(|m| needs(m, &ty.get())));
    // A type taken (the first, or chosen): its key suggested, its choices unchosen, its
    // links' first target.
    let take = move |t: String| {
        let mut v = Vec::new();
        for n in model2
            .with_untracked(|m| needs(m, &t))
            .iter()
            .filter(|n| n.values.is_empty() && n.unique)
        {
            v.push((n.name.clone(), key_for(&t)));
        }
        values.set(v);
        per_item.set(Vec::new());
        links.set(
            link_choices(&t)
                .into_iter()
                .filter_map(|(n, o)| o.first().map(|(id, _)| (n, id.clone())))
                .collect(),
        );
        ty.set(t);
    };
    take(ty.get_untracked());
    let value_of = move |name: &str| {
        values.with(|v| {
            v.iter()
                .find(|(n, _)| n == name)
                .map(|(_, x)| x.clone())
                .unwrap_or_default()
        })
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
        fields.with(|f| {
            let chosen = (f.iter())
                .filter(|x| {
                    (!x.values.is_empty() || x.unique) && value_of(&x.name).trim().is_empty()
                })
                .map(|x| x.name.clone());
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
                .map(|x| x.name.clone());
            chosen.chain(given).collect()
        })
    };
    let args = move || -> Value {
        let list = items();
        let n = list.len();
        let all: Vec<String> = values.with(|v| {
            v.iter()
                .filter(|(_, x)| !x.is_empty())
                .map(|(n, x)| format!("{n}={x}"))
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
            let mut a = json!({"prose": it.prose, "line": it.line, "fields": f, "link": link});
            let t = title.get();
            if n == 1 && !it.headed && !t.trim().is_empty() {
                a["title"] = json!(t.trim());
            }
            a
        };
        let mut a =
            json!({"type": ty.get(), "file": file.get_value(), "expected": hash.get_value()});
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
        let n = a["items"].as_array().map_or(1, Vec::len);
        let (t, f) = (
            a["type"].as_str().unwrap_or("").to_string(),
            a["file"].as_str().unwrap_or("").to_string(),
        );
        if n == 1 {
            // The text shortened to its first line: what is run quotes it whole.
            let mut cmd = format!(
                "tyr create {t} {f} --prose {} --line {}",
                shell_word(&first_line(a["prose"].as_str().unwrap_or(""))),
                a["line"]
            );
            if let Some(x) = a["title"].as_str() {
                cmd.push_str(&format!(" --title {}", shell_word(x)));
            }
            for x in a["fields"].as_array().into_iter().flatten() {
                cmd.push_str(&format!(" -f {}", shell_word(x.as_str().unwrap_or(""))));
            }
            for x in a["link"].as_array().into_iter().flatten() {
                cmd.push_str(&format!(" -l {}", shell_word(x.as_str().unwrap_or(""))));
            }
            cmd
        } else {
            format!("tyr create {t} {f} --from items.json   ({n} items)")
        }
    };
    let make = move || {
        if busy.get_untracked() || !missing().is_empty() || untrack(items).is_empty() {
            return;
        }
        busy.set(true);
        let file = file.get_value();
        write("create", args(), "Made", move |r| {
            busy.try_set(false);
            let Ok(v) = r else { return };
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
            let_go();
            // An item just made is not in the index yet: focused by its key.
            if let Some(first) = names.first() {
                store().focus(first);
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
    let close = move || st().form.set(false);
    // Opened after the chosen text, which may be long: brought into view, its first control
    // focused (what still needs a choice first).
    request_animation_frame(|| {
        let Some(d) = doc() else { return };
        let Ok(Some(f)) = d.query_selector(".make-items") else {
            return;
        };
        let opts = web_sys::ScrollIntoViewOptions::new();
        opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
        f.scroll_into_view_with_scroll_into_view_options(&opts);
        let first = f
            .query_selector("select.unchosen, .seg button.active, select, input")
            .ok()
            .flatten();
        if let Some(e) = first.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = e.focus();
        }
    });
    // The form's controls as HTML, set again when the type or the split changes: a view
    // per control would cost the wasm dearly. Their answers come back by `data-*`.
    let controls = move || -> String {
        let t = ty.get();
        let p = plan();
        let f = fields.get();
        let mut h = String::from(
            "<div class=\"row\"><span class=\"label\">Make</span><div class=\"seg\" role=\"group\" aria-label=\"How to split the text\">",
        );
        for (sp, n) in &p.offered {
            let on = *sp == p.now;
            h.push_str(&format!(
                "<button type=\"button\" data-split=\"{sp:?}\" aria-pressed=\"{on}\"{}>{} ({n})</button>",
                if on { " class=\"active\"" } else { "" },
                sp.label()
            ));
        }
        h.push_str(
            "</div></div><label class=\"row\"><span class=\"label\">Type</span><select data-type>",
        );
        for x in model.with_value(|m| types_names(m, &file.get_value())) {
            let sel = if x == t { " selected" } else { "" };
            h.push_str(&format!("<option{sel}>{}</option>", escape(&x)));
        }
        h.push_str("</select></label>");
        if p.items.len() == 1 && !p.items[0].headed {
            let first: String = p.items[0].title.chars().take(80).collect();
            h.push_str(&format!(
                "<label class=\"row\"><span class=\"label\">Title</span><input type=\"text\" data-title placeholder=\"None: the first line is the title\" value=\"{}\"><span class=\"muted hint\">“{}”</span></label>",
                escape(&title.get_untracked()), escape(&first)
            ));
        }
        for n in f.iter().filter(|n| !n.values.is_empty() || n.unique) {
            let name = escape(&n.name);
            let now = untrack(|| value_of(&n.name));
            if n.values.is_empty() {
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{name}</span><input type=\"text\" data-value=\"{name}\" value=\"{}\"><span class=\"muted hint\">{} · # counts up</span></label>",
                    escape(&now), escape(&n.hint)
                ));
            } else {
                let opts: String = (n.values.iter())
                    .map(|v| {
                        format!(
                            "<option{}>{}</option>",
                            if *v == now { " selected" } else { "" },
                            escape(v)
                        )
                    })
                    .collect();
                let (unchosen, sel) = if now.is_empty() {
                    (" class=\"unchosen\"", " selected")
                } else {
                    ("", "")
                };
                h.push_str(&format!(
                    "<label class=\"row\"><span class=\"label\">{name}</span><select required{unchosen} data-value=\"{name}\"><option value=\"\"{sel} disabled>Choose…</option>{opts}</select></label>"
                ));
            }
        }
        let chosen_links = links.get_untracked();
        for (name, opts) in link_choices(&t) {
            let now = chosen_links
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let opts: String = (opts.iter())
                .map(|(id, label)| {
                    format!(
                        "<option value=\"{}\"{}>{}</option>",
                        escape(id),
                        if *id == now { " selected" } else { "" },
                        escape(label)
                    )
                })
                .collect();
            h.push_str(&format!(
                "<label class=\"row\"><span class=\"label\">{0}</span><select data-link=\"{0}\">{opts}</select></label>",
                escape(&name)
            ));
        }
        let asked: Vec<&str> = (f.iter())
            .filter(|n| n.values.is_empty() && !n.unique)
            .map(|n| n.name.as_str())
            .collect();
        h.push_str(
            "<table class=\"items-preview\"><thead><tr><th>#</th><th>Title</th><th>First line</th>",
        );
        for a in &asked {
            h.push_str(&format!("<th>{}</th>", escape(a)));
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
        let value = match (
            e.dyn_ref::<web_sys::HtmlInputElement>(),
            e.dyn_ref::<web_sys::HtmlSelectElement>(),
        ) {
            (Some(i), _) => i.value(),
            (_, Some(s)) => s.value(),
            _ => return,
        };
        if e.has_attribute("data-type") {
            take(value);
        } else if e.has_attribute("data-title") {
            title.set(value);
        } else if let (Some(k), Some(name)) = (
            e.get_attribute("data-k").and_then(|k| k.parse().ok()),
            e.get_attribute("data-item"),
        ) {
            set_item_value(k, name, value);
        } else if let Some(name) = e.get_attribute("data-value") {
            let _ = e
                .class_list()
                .toggle_with_force("unchosen", value.is_empty());
            set_value(name, value);
        } else if let Some(name) = e.get_attribute("data-link") {
            links.update(|l| match l.iter_mut().find(|(x, _)| *x == name) {
                Some(x) => x.1 = value,
                None => l.push((name, value)),
            });
        }
    };
    view! {
        <div class="edit-form make-items" role="group" aria-label="Make items of the chosen text"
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
            <div class="asked" inner_html=controls></div>
            <pre class="cmd">{command}</pre>
            <div class="form-actions" inner_html=move || {
                let n = items().len();
                let m = missing();
                let ready = n > 0 && m.is_empty() && !busy.get();
                let label = if n == 1 { "Make 1 item".to_string() } else { format!("Make {n} items") };
                let tip = if m.is_empty() { "Make them (Ctrl+Enter)".to_string() } else { format!("Give {} first", m.join(", ")) };
                let note = if n == 0 {
                    "Nothing to make: a heading alone stays the document's; choose the text under it too".to_string()
                } else if m.is_empty() {
                    String::new()
                } else {
                    format!("Give {} for every item", m.join(", "))
                };
                format!(
                    "<button type=\"button\" class=\"primary\" data-act=\"make\" aria-keyshortcuts=\"Control+Enter\" title=\"{}\"{}>{label}</button><button type=\"button\" data-act=\"cancel\">Cancel</button><span class=\"muted\">{}</span>",
                    escape(&tip), if ready { "" } else { " disabled" }, escape(&note)
                )
            }
            on:click=move |ev| match target_with(&ev, "data-act").as_deref() {
                Some("make") => make(),
                Some("cancel") => close(),
                _ => {}
            }></div>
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

fn types_names(m: &Value, file: &str) -> Vec<String> {
    types_for(m, file).into_iter().map(|(t, _)| t).collect()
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
        let b = prose_blocks(7, "One.\n\n## Two\n\n- three\n- four\n", &read);
        assert_eq!(b.len(), 3, "{b:?}");
        for (k, h) in b.iter().enumerate() {
            assert!(h.contains(&format!("data-b=\"{k}\"")), "{k}: {h}");
            assert!(h.contains("data-part=\"7\""), "{h}");
        }
        assert!(b[0].contains("One.") && b[1].contains("Two") && b[2].contains("four"));
        let f = prose_blocks(1, "---\ntitle: x\n---\n\nText.\n", &read);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            f[0].contains("title") && f[0].contains("data-b=\"0\""),
            "{f:?}"
        );
        assert!(f[0].find("title") < f[0].find("Text."));
        assert_eq!(prose_blocks(1, "---\ntitle: x\n---\n", &read).len(), 1);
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

    /// <tyr-item id="ceac7045-af18-440b-bf3b-bdd3604e4662" type="unittest">
    /// The form asks every required field a type has, derived ones left out: an enum's
    /// values and a bool's to choose from (nothing chosen), a unique key, a string.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn required_fields_are_asked() {
        let m = serde_json::json!({"items": [{"name": "req", "fields": [
            {"name": "key", "type": "pattern", "regex": "R-\\d+", "required": true, "unique": true},
            {"name": "status", "type": "enum", "values": ["draft", "done"], "required": true},
            {"name": "safe", "type": "bool", "required": true},
            {"name": "clause", "type": "string", "required": true},
            {"name": "full", "type": "string", "required": true, "derive": "{key}"},
            {"name": "note", "type": "string"}
        ]}]});
        let n = needs(&m, "req");
        let names: Vec<&str> = n.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["key", "status", "safe", "clause"]);
        assert!(n[0].unique && n[0].values.is_empty());
        assert_eq!(n[1].values, ["draft", "done"]);
        assert_eq!(n[2].values, ["true", "false"]);
        assert!(!n[3].unique && n[3].values.is_empty());
        assert!(needs(&m, "other").is_empty());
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
