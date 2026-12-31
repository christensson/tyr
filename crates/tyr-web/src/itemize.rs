//! Items made of a document's text (ADR 0039): blocks of Document's prose chosen with a
//! handle in the margin, a text selection or `V` and the arrows, the form that makes items
//! of them in one `create`, and Turn back into text (`delete` with `keep_text`). What a
//! block is and how the text splits come from tyr-core (`markdown::blocks`,
//! `create::prose`), as in the TUI. The same form asks for a new item under a heading or at
//! the document's end (`itemize/new_item.rs`, ADR 0051).

use std::cell::RefCell;

use crate::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use crate::drafts::{self, Of};
use crate::edit::{write, write_boxed};
use crate::icons::{Icon, icon};
use crate::md::Noted;
use crate::md::escape;
use crate::pictures::Source;
use crate::shell::{Read, markdown_part};
use crate::state::store;
use tyr_core::api::create::key::{free_after, number_prefix, says_taken};
use tyr_core::api::create::prose::{self as itemize, FromText, Look, Row, Split};
use tyr_core::markdown::{Block, BlockKind};

use crate::asked::{Asked, At, Refused, asked, key_field, offered, values_of, why_refused};

mod form;
pub mod like;
pub(crate) mod new_item;
pub use form::form_body;
use form::*;
pub(crate) use form::{field_row, mark_unchosen, shell_word, target_with, ticked};
pub use new_item::{
    Beside, in_the_way, land, like_focused, on_page, open_beside, open_file, open_new, or_page,
    page_of, page_renamed, settle, slot, start, to_next_line, unfinished, ways,
};
pub(crate) use new_item::{Places, Spot};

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
    /// Which part each of them is.
    at: Vec<(String, usize)>,
    heads: Vec<new_item::DrawnHead>,
    /// How many parts it has, of any kind.
    count: usize,
}

impl Drawn {
    /// The text of the part on `line`.
    fn text_at(&self, line: u64) -> String {
        (self.parts.iter())
            .find(|p| p.line == line)
            .map_or_else(String::new, |p| p.text.clone())
    }

    /// The line of the part with `text` now, the nearest to `line` of equal ones.
    fn line_of(&self, text: &str, line: u64) -> Option<u64> {
        (self.parts.iter())
            .filter(|p| p.text == text)
            .map(|p| p.line)
            .min_by_key(|l| l.abs_diff(line))
    }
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
    /// Where the user was before the page without a document, for Cancel.
    back: ArcRwSignal<Option<crate::state::Route>>,
    /// The item whose page in Browse the form stands on instead, as the address names it.
    page: ArcRwSignal<Option<String>>,
    /// The document it stands in, where it is on no item's page.
    host: ArcRwSignal<String>,
    /// The name of its draft, and whether it is one from before.
    draft: ArcRwSignal<String>,
    restored: ArcRwSignal<bool>,
    /// The form of a text chosen in a document left meanwhile, with that text.
    aside: ArcRwSignal<Option<(Choice, String)>>,
    /// The project the form was opened in: a form in Browse waits there.
    home: ArcRwSignal<String>,
    /// The selector of the button that opened it.
    opener: ArcRwSignal<String>,
    /// What is typed in the form: kept here, so that the document drawn again keeps it.
    title: ArcRwSignal<String>,
    text: ArcRwSignal<String>,
    /// The title of the document a new item makes.
    doc_title: ArcRwSignal<String>,
    /// What the form says in red: why it was refused, or that it is in the way of another.
    said: ArcRwSignal<String>,
    /// Another answer was given.
    answered: ArcRwSignal<bool>,
    /// The other answers: the type, a value for every item, values per item, links.
    ty: ArcRwSignal<String>,
    values: ArcRwSignal<Vec<(String, String)>>,
    per_item: ArcRwSignal<Vec<Vec<(String, String)>>>,
    links: ArcRwSignal<Vec<(String, String)>>,
    /// How to split the text chosen, where the user said.
    split: ArcRwSignal<Option<Split>>,
    /// Changed when the form is filled in as an item, or no longer: it is drawn anew.
    remade: ArcRwSignal<u32>,
    /// Changed when a place is asked for again without a change of the places offered.
    placed: ArcRwSignal<u32>,
    /// The file was typed: another type leaves it.
    file_typed: ArcRwSignal<bool>,
    /// Counts the forms let go: whether the one a write was sent from is still open.
    gone: ArcRwSignal<u32>,
    /// An item was made or moved: the keyboard goes to it once it is drawn, one moved on
    /// this line of the document.
    landed: ArcRwSignal<bool>,
    landed_on: ArcRwSignal<Option<u64>>,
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
            back: ArcRwSignal::new(None),
            page: ArcRwSignal::new(None),
            host: ArcRwSignal::new(String::new()),
            draft: ArcRwSignal::new(String::new()),
            restored: ArcRwSignal::new(false),
            aside: ArcRwSignal::new(None),
            home: ArcRwSignal::new(String::new()),
            opener: ArcRwSignal::new(String::new()),
            title: ArcRwSignal::new(String::new()),
            text: ArcRwSignal::new(String::new()),
            doc_title: ArcRwSignal::new(String::new()),
            said: ArcRwSignal::new(String::new()),
            answered: ArcRwSignal::new(false),
            ty: ArcRwSignal::new(String::new()),
            values: ArcRwSignal::new(Vec::new()),
            per_item: ArcRwSignal::new(Vec::new()),
            links: ArcRwSignal::new(Vec::new()),
            split: ArcRwSignal::new(None),
            remade: ArcRwSignal::new(0),
            placed: ArcRwSignal::new(0),
            file_typed: ArcRwSignal::new(false),
            gone: ArcRwSignal::new(0),
            landed: ArcRwSignal::new(false),
            landed_on: ArcRwSignal::new(None),
        })
        .clone()
    })
}

/// The choice, if any.
pub fn choice() -> Option<Choice> {
    st().choice.get()
}

/// Let the chosen text go, and the form with it: made, cancelled, or nothing typed.
pub fn let_go() {
    let s = st();
    if s.new.with_untracked(Option::is_some) {
        let of = Of::New(s.draft.get_untracked());
        drafts::drop(&s.home.get_untracked(), &of);
    }
    put_aside();
}

/// The text chosen, without a form, is no longer: another form is about its chapter.
pub(crate) fn unchoose() {
    st().choice.set(None);
}

/// The form goes from the page; a new item's draft stays.
fn put_aside() {
    let s = st();
    s.aside.set(None);
    s.restored.set(false);
    s.choice.set(None);
    s.form.set(false);
    s.stand.set(None);
    s.back.set(None);
    s.page.set(None);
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
    s.doc_title.set(String::new());
    s.said.set(String::new());
    s.answered.set(false);
    s.values.set(Vec::new());
    s.per_item.set(Vec::new());
    s.links.set(Vec::new());
    s.split.set(None);
    s.file_typed.set(false);
}

/// Whether a form is open in the document: it then waits with changes, as for an editor.
pub fn open() -> bool {
    let s = st();
    s.stand.with(Option::is_some) || (s.form.get() && s.choice.with(Option::is_some))
}

/// Whether a form is open, in the document or in Browse, or left in another document.
fn opened_now() -> bool {
    untrack(open)
        || st().page.with_untracked(Option::is_some)
        || st().aside.with_untracked(Option::is_some)
}

/// Whether something was typed or answered in the form open.
fn typed() -> bool {
    let s = st();
    let blank = |t: &String| t.trim().is_empty();
    s.answered.get_untracked()
        || [s.title, s.text, s.doc_title]
            .iter()
            .any(|t| !t.with_untracked(blank))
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
    let state = st();
    // Also the page without a document, where the form of a new one may stand: not for a
    // document drawn once more while the view is on its way there.
    let elsewhere = state.new.with_untracked(Option::is_some)
        && state.page.with_untracked(Option::is_none)
        && state.host.with_untracked(|h| h != file)
        && (store().route).with_untracked(|r| r.file.as_deref() == Some(file));
    let other = other || elsewhere;
    let mut d = Drawn {
        project,
        file: file.to_string(),
        heads: new_item::drawn_heads(parts),
        count: parts.len(),
        ..Default::default()
    };
    for (k, p) in parts.iter().enumerate() {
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
            d.at.push((id.clone(), k));
            d.items.push((
                id,
                it["type"].as_str().unwrap_or("").to_string(),
                d.parts.len(),
            ));
        }
    }
    let chosen = state.choice.with_untracked(Option::is_some);
    // Another document: what was chosen in the one before goes. A form something was typed
    // in is only put aside: a new item's draft says so (`unfinished`), and one of chosen
    // text waits for its document.
    if other && (chosen || untrack(open)) {
        let form = untrack(open)
            .then(|| state.choice.get_untracked())
            .flatten();
        match form.filter(|_| typed()) {
            Some(c) => {
                let text = DRAWN.with(|d| d.borrow().text_at(c.line));
                state.choice.set(None);
                state.form.set(false);
                state.aside.set(Some((c, text)));
            }
            None if untrack(open) && typed() => put_aside(),
            None => let_go(),
        }
    }
    // The text a form was opened for: where it is now.
    let back = (state.aside.get_untracked())
        .filter(|(c, _)| c.file == file && state.home.get_untracked() == d.project);
    let here = || {
        let c = state.choice.get_untracked().filter(|_| untrack(open))?;
        let text = DRAWN.with(|d| d.borrow().text_at(c.line));
        Some((c, text))
    };
    if let Some((mut c, text)) = back.or_else(here) {
        state.aside.set(None);
        match d.line_of(&text, c.line) {
            Some(line) => {
                c.line = line;
                state.choice.set(Some(c));
                state.form.set(true);
            }
            None => {
                state.choice.set(None);
                state.form.set(false);
                store().toast(
                    "The text you chose was changed meanwhile: choose it again; what you typed is still in the form",
                    true,
                );
            }
        }
    }
    // Drawn again with the form open (back from another perspective), or gone on with: where
    // the item will be.
    if state.page.with_untracked(Option::is_none)
        && state.home.get_untracked() == d.project
        && state.host.get_untracked() == d.file
    {
        let at = (state.new).with_untracked(|n| n.as_ref().map(|n| new_item::stand_in(&d, n)));
        if at.is_some() && state.stand.get_untracked() != at {
            state.stand.set(at);
        }
    }
    let made = st().made;
    let ids: Vec<String> = d.items.iter().map(|(i, _, _)| i.clone()).collect();
    let now = made.with_untracked(|m| m.clone().and_then(|m| still_made(m, file, &ids)));
    if made.with_untracked(|m| *m != now) {
        made.set(now);
    }
    DRAWN.with(|x| *x.borrow_mut() = d);
    crate::chapters::drawn();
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
/// `notes`: the text's footnotes, which stay where they are written, each to be edited there.
/// `button` gives what stands after the block starting on a line of the file.
fn prose_blocks(
    line: u64,
    text: &str,
    read: &dyn Fn(&str) -> String,
    button: &dyn Fn(usize) -> Option<String>,
    notes: Option<&crate::md::Noted>,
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
        let html = notes.and_then(|n| n.in_place(b.lines.start, &lines[b.lines.clone()], read));
        let html = html.unwrap_or_else(|| read(&chunk));
        let mut block = marked(&html, line, out.len());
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
/// that one below the form. `can_new`: its headings get New item, and each the menu of its chapter.
pub fn part(k: usize, line: u64, text: &str, can_new: bool) -> AnyView {
    let button = move |at: usize| {
        DRAWN.with(|d| {
            let d = d.borrow();
            let h = d.heads.iter().find(|h| h.line == at)?;
            let new = match can_new {
                true => new_item::button(h),
                false => String::new(),
            };
            Some(new + &crate::chapters::button(h))
        })
    };
    let text = text.to_string();
    // What the references read follows the items, which may come after the document. Set in
    // the elements below: an open form between them is not drawn again.
    let blocks = crate::effects::memo(move || {
        let from = Source::of_document();
        let noted = Noted::take(&text, &crate::md::text_id(&text));
        let notes = noted.as_ref().map(|(_, n)| n);
        let read = |t: &str| markdown_part(t, false, Read::Prose, from.as_ref(), notes);
        if let Some((body, n)) = &noted {
            n.count(body, &read);
        }
        prose_blocks(line, &text, &read, &button, notes)
    });
    let (state, choice) = (st(), st().choice);
    // The block the form follows, and whether that is a chapter's: changes only as a form
    // opens, closes or moves.
    let after = crate::effects::memo(move || {
        if let Some(b) = crate::chapters::stands_in(k) {
            return Some((b, true));
        }
        if let Some((at, Some(b))) = state.stand.get()
            && at == k
        {
            return Some((b, false));
        }
        let open = state.form.get();
        state.choice.with(|c| match c {
            Some(c) if open && c.line == line => Some((*c.range().end(), false)),
            _ => None,
        })
    });
    view! {
        {crate::effects::part(move || {
            let n = blocks.with_untracked(Vec::len);
            let after = after.get();
            let cut = after.map_or(n, |(b, _)| (b + 1).min(n));
            let md = |from: usize, to: usize| {
                let choice = choice.clone();
                let html = move || {
                    // New nodes: the chosen blocks are marked again, when this part holds them.
                    if choice.with_untracked(|c| c.as_ref().is_some_and(|c| c.line == line)) {
                        request_animation_frame(show_chosen);
                    }
                    blocks.with(|b| b[from.min(b.len())..to.min(b.len())].concat())
                };
                view! { <div class="md" data-part=line.to_string() inner_html=html></div> }
            };
            let rest = (cut < n).then(|| md(cut, n));
            let form = after.map(|(_, chapter)| match chapter {
                true => crate::chapters::form(),
                false => form_body(),
            });
            view! { {md(0, cut)} {form} {rest} }
        })}
    }
    .into_any()
}

/// `html` with `data-b="k"` on its first element and the handle in it (before a table or a
/// rule, which hold no button: the box a table scrolls in would cut it off).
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
        _ if html.starts_with("<div class=\"table-wrap\"") => {
            format!("{handle}{}{attr}{}", &html[..tag_end], &html[tag_end..])
        }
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
pub(crate) fn blocked() -> Option<String> {
    if !crate::edit::writable() {
        return Some(
            crate::edit::read_only_why(None).unwrap_or_else(|| "This project is read-only".into()),
        );
    }
    let file = DRAWN.with(|d| d.borrow().file.clone());
    if file.is_empty() {
        return Some("No document is shown".into());
    }
    if !is_markdown(&file) {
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
            if e.tag_name() == "BUTTON" {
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
/// when it was one. A heading's New item opens its form, its ⋯ its menu.
pub fn click(ev: &web_sys::MouseEvent) -> bool {
    if let Some(l) = target_with(ev, "data-chapter-menu").and_then(|l| l.parse().ok()) {
        crate::chapters::press(l);
        return true;
    }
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
/// ↑ ↓ (j k) the block before or after alone, Shift the range, `c` or Enter the form, `m` a
/// heading's chapter to another place, Esc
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
            None => open_form(),
        },
        "m" => match untrack(chapter_chosen) {
            Some(line) => crate::chapters::open(crate::chapters::Kind::Move, line, false),
            None => store().toast_warn("Choose a heading alone to move its chapter"),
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

/// The form for items of the chosen text is opened.
fn open_form() {
    // One asked for before, of a chapter say, no longer opens over it.
    new_item::OPENS.with(crate::latest::Latest::forget);
    st().home.set(store().project());
    st().form.set(true);
}

/// The chosen part and blocks, from the document drawn.
fn chosen_part() -> Option<(Choice, Part, Vec<Block>)> {
    let c = st().choice.get()?;
    let part = DRAWN.with(|d| d.borrow().parts.iter().find(|p| p.line == c.line).cloned())?;
    let blocks = part.blocks.get(c.range())?.to_vec();
    Some((c, part, blocks))
}

/// The line of the heading chosen, when nothing else is.
pub(crate) fn heading_alone_chosen() -> Option<usize> {
    let (_, part, blocks) = chosen_part()?;
    new_item::heading_alone(part.line, &blocks)
}

/// That line, where an item may go under the heading.
fn heading_chosen() -> Option<usize> {
    let line = heading_alone_chosen()?;
    can_new(&choice()?.file).then_some(line)
}

/// That line, where its chapter can be moved: not the document's title.
fn chapter_chosen() -> Option<usize> {
    let line = heading_alone_chosen()?;
    DRAWN
        .with(|d| {
            let d = d.borrow();
            d.heads.iter().any(|h| h.line == line && !h.title)
        })
        .then_some(line)
}

/// The project and the file of the document drawn last.
pub(crate) fn document_drawn() -> (String, String) {
    DRAWN.with(|d| {
        let d = d.borrow();
        (d.project.clone(), d.file.clone())
    })
}

/// Its headings.
pub(crate) fn heads_drawn() -> Vec<new_item::DrawnHead> {
    DRAWN.with(|d| d.borrow().heads.clone())
}

/// Where a form at its end stands: below its last part.
pub(crate) fn end_drawn() -> new_item::Stand {
    (DRAWN.with(|d| d.borrow().count.saturating_sub(1)), None)
}

/// The element of its heading on `line`.
pub(crate) fn heading_drawn(line: usize) -> Option<web_sys::Element> {
    let (part, block) = DRAWN.with(|d| {
        (d.borrow().parts.iter()).find_map(|p| {
            let at = |b: &Block| p.line as usize + b.lines.start == line;
            Some((p.line, p.blocks.iter().position(at)?))
        })
    })?;
    let all = block_elements().into_iter();
    all.into_iter()
        .find(|(l, b, _)| (*l, *b) == (part, block))
        .map(|(_, _, e)| e)
}

/// Whether a new item may be written into `file`, a Markdown document: some type may be
/// in it (tracked).
pub fn can_new(file: &str) -> bool {
    is_markdown(file)
        && crate::edit::writable()
        && (store().model).with(|m| !types_for(m, file).is_empty())
}

/// The bar under Document's bar: what is chosen, or what was made.
pub fn bar() -> AnyView {
    view! {
        {crate::effects::part(move || {
            if let Some((_, _, blocks)) = chosen_part() {
                let words = itemize::chosen_words(&blocks);
                return view! {
                    <div class="choose-bar" role="status">
                        <span>{format!("{words} chosen")}</span>
                        {match heading_chosen() {
                            Some(line) => view! { <button class="sm primary" aria-keyshortcuts="c" title="New item under this heading (tyr create --under)" on:click=move |_| open_new(Some(line))>{icon(Icon::Plus)}"New item"</button> }.into_any(),
                            None => view! { <button class="sm primary" aria-keyshortcuts="c" on:click=move |_| open_form()>{icon(Icon::SquarePlus)}"Make items…"</button> }.into_any(),
                        }}
                        {chapter_chosen().map(|line| view! {
                            <button class="sm" aria-keyshortcuts="m" title="Move the chapter with its items (tyr doc FILE --move)" on:click=move |_| crate::chapters::open(crate::chapters::Kind::Move, line, false)>{icon(Icon::Move)}"Move…"</button>
                        })}
                        <button class="sm ghost" aria-keyshortcuts="Escape" on:click=move |_| let_go()>"Let go"</button>
                        <span class="muted">"↑ ↓ the next block, Shift+↑ ↓ more, Shift+click a handle"</span>
                    </div>
                }.into_any();
            }
            if let Some(part) = crate::splitting::part_bar() {
                return part;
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
        })}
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
pub fn turn_back_blocked(v: &Value) -> Memo<Option<String>> {
    let in_code = !is_markdown(v["file"].as_str().unwrap_or(""));
    let id = v["id"].as_str().unwrap_or("").to_string();
    crate::effects::memo(move || {
        if in_code {
            return Some("It is in a source file: its text has no place as prose".into());
        }
        store().index.with(|i| {
            let links = |r: &&crate::state::Row| {
                (r.links.iter()).any(|l| l.project.is_none() && l.target == id)
            };
            let mut from = i.rows.iter().filter(links);
            let one = from.next()?.name();
            Some(match from.count() {
                0 => format!("{one} links to it"),
                n => format!("{one} and {n} more link to it"),
            })
        })
    })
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
            // As the core matches `paths`: `*` and `?` take a `/` too.
            [b'*', rest @ ..] => (0..=s.len()).any(|i| go(rest, &s[i..])),
            [b'?', rest @ ..] => !s.is_empty() && go(rest, &s[1..]),
            [c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..]),
        }
    }
    go(pat.as_bytes(), path.as_bytes())
}

pub(crate) fn is_markdown(file: &str) -> bool {
    let end = file.rsplit_once('.').map_or("", |(_, e)| e);
    ["md", "markdown"]
        .iter()
        .any(|e| end.eq_ignore_ascii_case(e))
}

/// The item types `file` may hold, by the model's `files` and `paths`.
pub(crate) fn types_for(m: &Value, file: &str) -> Vec<(String, Vec<String>)> {
    let lower = file.to_lowercase();
    let ends = |f: &Value| {
        (f["extensions"].as_array().into_iter().flatten())
            .any(|x| x.as_str().is_some_and(|x| lower.ends_with(x)))
    };
    let kinds: Vec<String> = (m["files"].as_array().into_iter().flatten())
        .filter(|f| ends(f))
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
            // A file of no kind the model knows holds no items.
            (!kinds.is_empty() && files.is_empty() || files.iter().any(|f| kinds.contains(f)))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="4c59efd2-b886-4249-89fc-87099dff4759" type="unittest">
    /// The form offers the types whose files and paths allow the file, as the model's
    /// globs write them and the core matches them (`*`, `**`, `?`, all of which take a `/`; other wildcards left to the core).
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn globs_as_the_model_writes_them() {
        assert!(glob("sources/**", "sources/a.md"));
        assert!(glob("sources/**", "sources/x/a.md"));
        assert!(!glob("sources/**", "reqs/a.md"));
        assert!(glob("reqs/*.md", "reqs/a.md"));
        assert!(glob("reqs/*.md", "reqs/x/a.md"));
        assert!(!glob("reqs/*.md", "reqs/a.rs"));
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
        // The box a table scrolls in would cut the handle off.
        let w = marked("<div class=\"table-wrap\"><table></table></div>", 1, 3);
        assert!(
            w.starts_with("<button")
                && w.contains("<div class=\"table-wrap\" data-b=\"3\"><table>"),
            "{w}"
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
        let b = prose_blocks(
            7,
            "One.\n\n## Two\n\n- three\n- four\n",
            &read,
            &|_| None,
            None,
        );
        assert_eq!(b.len(), 3, "{b:?}");
        for (k, h) in b.iter().enumerate() {
            assert!(h.contains(&format!("data-b=\"{k}\"")), "{k}: {h}");
            assert!(h.contains("data-part=\"7\""), "{h}");
        }
        assert!(b[0].contains("One.") && b[1].contains("Two") && b[2].contains("four"));
        let f = prose_blocks(1, "---\ntitle: x\n---\n\nText.\n", &read, &|_| None, None);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            f[0].contains("title") && f[0].contains("data-b=\"0\""),
            "{f:?}"
        );
        assert!(f[0].find("title") < f[0].find("Text."));
        assert_eq!(
            prose_blocks(1, "---\ntitle: x\n---\n", &read, &|_| None, None).len(),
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

    /// <tyr-item id="d994d6a4-897a-495c-b098-08e29bbdac52" type="unittest">
    /// The form for chosen text forgets a form asked for before it that is still on its way,
    /// a chapter's or a new item's: two are never open.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_of_chosen_text_forget_the_form_on_its_way() {
        let src = include_str!("itemize.rs");
        let open = &src[src.find("\nfn open_form() {").unwrap()..];
        let open = &open[..open.find("\n}\n").unwrap()];
        assert!(open.contains("new_item::OPENS.with(crate::latest::Latest::forget)"));
    }

    /// <tyr-item id="05b7cdeb-e9fb-43c0-8efd-5660fab9e790" type="unittest">
    /// A form for chosen text, left for another document and come back to, finds its text
    /// again wherever that stands now, the nearest of equal ones; not a text changed
    /// meanwhile, which has to be chosen again.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn chosen_text_is_found_again() {
        let part = |line, text: &str| Part {
            line,
            text: text.into(),
            hash: None,
            blocks: Vec::new(),
        };
        let d = Drawn {
            parts: vec![part(3, "Alpha."), part(20, "Beta."), part(40, "Alpha.")],
            ..Default::default()
        };
        assert_eq!(d.text_at(20), "Beta.");
        assert_eq!(d.line_of("Beta.", 9), Some(20));
        assert_eq!(d.line_of("Alpha.", 35), Some(40));
        assert_eq!(d.line_of("Beta, changed.", 20), None);
    }
}
