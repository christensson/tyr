//! **Split…** (ADR 0064): one form, on the item's page in Browse, that deals the pieces of its
//! text and the links to it to the item and a new one, shows both texts and how many reviews
//! come, and writes all with `ops/split`. What is shown, what was answered and all the words
//! about it are the core's ([`Form`]), which the terminal UI holds too; it is the draft as well.
//! After it a line over Browse and Document says what became of the two.

use serde_json::json;
use wasm_bindgen::JsCast;

use tyr_core::api::ItemSummary;
use tyr_core::api::split::Way;
use tyr_core::api::split::form::{Done, Form, Shown, ShownLink, short};
use tyr_core::api::split::pieces::Answer;
use tyr_core::api::split::undo::{May, Undone};

use crate::asked::{Asked, At, Refused, asked, offered, why_refused};
use crate::drafts::{self, Of};
use crate::icons::{Icon, icon};
use crate::itemize::target_with;
use crate::latest::{Latest, Question};
use crate::leave::AGAIN;
use crate::md::{code_spans, escape};
use crate::prelude::*;
use crate::shell::{Read, markdown_read};
use crate::state::{Persp, Pick, Route, TypeOf, store};

const FORM: &str = ".split-form";
/// What is said of an item deleted while its form is open.
const GONE: &str = "is no longer in the project";

/// The item being split; its form once it is read.
#[derive(Clone, PartialEq)]
struct Open {
    project: String,
    id: String,
    form: Option<Form>,
}

/// Reference counted, not owned by a view: the page drawn again takes nothing away.
#[derive(Clone)]
struct State {
    open: ArcRwSignal<Option<Open>>,
    /// Why nothing was written, or [`AGAIN`].
    said: ArcRwSignal<String>,
    busy: ArcRwSignal<bool>,
    /// The fields taken are shown, to change them.
    more: ArcRwSignal<bool>,
    refused: ArcRwSignal<Refused>,
    /// What a split of this project did, said until it is closed.
    done: ArcRwSignal<Option<(String, Done)>>,
    /// Whether that can still be undone, as the server said last.
    may: ArcRwSignal<Option<May>>,
    /// The item part of whose text is selected in Document: its id and name.
    part: ArcRwSignal<Option<(String, String)>>,
}

thread_local! {
    static STATE: std::cell::OnceCell<State> = const { std::cell::OnceCell::new() };
    static ASKS: Latest = Latest::default();
    static OFFERS: Latest = Latest::default();
    /// Where it was opened from, when that was not the item's page.
    static BACK: std::cell::RefCell<Option<Route>> = const { std::cell::RefCell::new(None) };
}

fn st() -> State {
    STATE.with(|s| {
        s.get_or_init(|| State {
            open: ArcRwSignal::new(None),
            said: ArcRwSignal::new(String::new()),
            busy: ArcRwSignal::new(false),
            more: ArcRwSignal::new(false),
            refused: ArcRwSignal::new(Refused::default()),
            done: ArcRwSignal::new(done_here()),
            may: ArcRwSignal::new(None),
            part: ArcRwSignal::new(None),
        })
        .clone()
    })
}

/// Where this tab keeps what the last split did: a page loaded again still offers to undo it.
const DONE: &str = "tyr-split-done";

fn tab() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn done_here() -> Option<(String, Done)> {
    let text = tab()?.get_item(DONE).ok()??;
    serde_json::from_str(&text).ok()
}

/// The line over Browse and Document says this from now on, or goes.
fn say_done(done: Option<(String, Done)>) {
    if let Some(tab) = tab() {
        let _ = match done.as_ref().and_then(|d| serde_json::to_string(d).ok()) {
            Some(text) => tab.set_item(DONE, &text),
            None => tab.remove_item(DONE),
        };
    }
    let s = st();
    let may = done.as_ref().is_some_and(|(_, d)| d.undo.is_some());
    s.may.set(may.then_some(May { may, why: None }));
    s.done.set(done);
}

/// The project and what undoes the split that the line tells of (untracked).
fn undoes() -> Option<(String, serde_json::Value)> {
    let done = st().done;
    done.with_untracked(|d| {
        let (project, d) = d.as_ref()?;
        Some((
            project.clone(),
            json!({"undo": d.undo.as_ref()?, "new": d.new}),
        ))
    })
}

/// Ask whether the split can still be undone: it is offered only then, and else the line says why
/// not, or is not shown where nothing is left of the split.
fn may_undo() {
    let Some((project, args)) = undoes() else {
        return;
    };
    let look = Question::new(async move {
        let r = crate::api::op_as::<May>(&project, "may_undo_split", args).await;
        r.map(|(may, _)| may)
    });
    OFFERS.with(Clone::clone).ask(0, look, |r| {
        let may = st().may;
        let now = r.ok();
        if may.with_untracked(|m| *m != now) {
            may.set(now);
        }
    });
}

/// A write is answered. A form opened meanwhile, whose look was not taken, is read now.
fn free() {
    let s = st();
    s.busy.set(false);
    let unread = |o: &Option<Open>| o.as_ref().is_some_and(|o| o.form.is_none());
    if s.open.with_untracked(unread) {
        ask(None, true);
    }
}

/// Take the split back; the server refuses where a file is another by now.
fn undo() {
    let (s, state) = (store(), st());
    let Some((project, mut args)) = undoes().filter(|_| !state.busy.get_untracked()) else {
        return;
    };
    args.as_object_mut().map(|a| a.remove("new"));
    state.busy.set(true);
    leptos::task::spawn_local(async move {
        let r = crate::api::op_as::<Undone>(&project, "undo_split", args).await;
        s.waited();
        free();
        match r {
            Ok((u, _)) => {
                say_done(None);
                s.written();
                s.toast(u.said, false);
                let r = s.route.get_untracked();
                if r.project == project {
                    s.go(Route {
                        item: Some(u.item),
                        ..r
                    });
                    crate::keyboard::after(&["[data-split]"]);
                }
            }
            Err(e) => {
                s.toast(e.message, true);
                may_undo();
            }
        }
    });
}

/// What `f` reads of the form that is open (untracked).
fn with<T>(f: impl FnOnce(&Form) -> T) -> Option<T> {
    let open = st().open;
    open.with_untracked(|o| o.as_ref()?.form.as_ref().map(f))
}

/// Whether the form of item `id` is open (followed).
pub fn is_open(id: &str) -> bool {
    st().open.with(|o| o.as_ref().is_some_and(|o| o.id == id))
}

/// Whether the page shows the form of item `id`.
pub fn on_page(id: &str) -> bool {
    is_open(id) && store().route.with_untracked(|r| r.persp == Persp::Browse)
}

/// Whether the form is that of the item the address names `item` (followed). Of an item deleted
/// meanwhile it stays, with what was typed, while the address names it.
pub fn is_of(item: Option<&str>) -> bool {
    let (Some(item), open) = (item, st().open) else {
        return false;
    };
    let id = store().index.with(|i| i.find(item).map(|r| r.id.clone()));
    open.with(|o| {
        o.as_ref().is_some_and(|o| match &id {
            Some(id) => o.id == *id,
            None => o.id.starts_with(item) || o.form.as_ref().is_some_and(|f| f.name() == item),
        })
    })
}

/// Browse is on `item` now, or on none: a form of another one goes from the page; what was
/// answered in it is kept as its draft.
pub fn page_is_of(item: Option<&str>) {
    if untrack(|| st().open.with(Option::is_some) && !is_of(item)) {
        put(None);
    }
}

fn put(open: Option<Open>) {
    ASKS.with(Latest::forget);
    let s = st();
    s.said.set(String::new());
    s.more.set(false);
    s.refused.set(Refused::default());
    s.open.set(open);
}

/// **Split the focused item…** of Go to.
pub fn open_focused() {
    let s = store();
    let item = s.route.with_untracked(|r| r.item.clone());
    let id = item.and_then(|n| s.index.with_untracked(|i| i.find(&n).map(|r| r.id.clone())));
    match id {
        _ if crate::edit::say_read_only(None) => {}
        Some(id) => open(&id),
        None => s.toast("Nothing to split: focus an item", false),
    }
}

/// The form of item `id`, on its page in Browse, with its draft; else what is selected in its
/// text starts on the new one.
pub fn open(id: &str) {
    let s = store();
    let found = (s.index).with_untracked(|x| x.find(id).map(|r| (r.name(), r.obsolete)));
    let Some((name, obsolete)) = found.filter(|_| crate::edit::writable()) else {
        return;
    };
    if obsolete {
        return s.toast(
            format!("{name} is obsolete: bring it back before you split it"),
            true,
        );
    }
    // Before the page with it is drawn again.
    let chosen = selected_in(id);
    st().part.set(None);
    let r = s.route.get_untracked();
    let shown = r.persp == Persp::Browse && crate::edit::shown_here(id, true);
    if let Some(to) = crate::edit::editor_route(&r, &name, shown) {
        BACK.set(Some(r));
        s.panes.drawer.set(None);
        s.go(to);
    } else if untrack(|| is_open(id)) {
        return crate::keyboard::to(&[".split-form input"]);
    } else {
        BACK.set(None);
        s.panes.drawer.set(None);
    }
    let project = s.project();
    let kept = drafts::open(&project, &Of::Split(id.into()));
    let form = kept.and_then(|d| serde_json::from_str(&d.text).ok());
    let busy = st().busy.get_untracked();
    if busy && untrack(|| is_open(id)) {
        return;
    }
    put(Some(Open {
        project,
        id: id.into(),
        form,
    }));
    ask(chosen, true);
}

/// Read the item and what links to it again: the form follows, or starts, with the letters
/// `chosen` on the new one. One just `opened` gets the keyboard.
fn ask(chosen: Option<(usize, usize)>, opened: bool) {
    let (s, state) = (store(), st());
    let ours = |o: &Open| o.project == store().project();
    let Some(o) = state.open.get_untracked().filter(ours) else {
        return;
    };
    let (project, args) = (o.project, json!({"item": o.id}));
    let look = Question::new(async move {
        let r = crate::api::op_as::<Shown>(&project, "split_look", args).await;
        r.map(|(shown, _)| shown)
    });
    ASKS.with(Clone::clone).ask(0, look, move |r| {
        let state = st();
        // Being written: what it wrote is no change under it.
        if state.busy.get_untracked() {
            return;
        }
        let shown = match r {
            Ok(shown) => shown,
            // Of an item that is gone, what was typed stays to be copied.
            Err(e) if with(|_| ()).is_some() => {
                let gone =
                    with(|f| format!("{} {GONE}", f.name())).filter(|_| e.kind == "not_found");
                return state.said.set(gone.unwrap_or(e.message));
            }
            Err(e) => {
                close();
                return s.toast(e.message, true);
            }
        };
        if state.said.with_untracked(|t| t.ends_with(GONE)) {
            state.said.set(String::new());
        }
        let far: Vec<_> = shown.like.links.iter().map(|l| l.to.clone()).collect();
        crate::finder::remember(&far);
        let first = with(|_| ()).is_none();
        state.open.update(|o| {
            let Some(o) = o else { return };
            match &mut o.form {
                Some(form) => form.follow(shown),
                None => {
                    let mut form = Form::new(shown);
                    if let Some((from, to)) = chosen {
                        form.select(from, to, &letters);
                    }
                    o.form = Some(form);
                }
            }
        });
        if opened {
            crate::keyboard::to(&[".split-form input"]);
        }
        // A draft follows its item, but none comes back that was dropped.
        let of = Of::Split(
            state
                .open
                .with_untracked(|o| o.as_ref().map_or(String::new(), |o| o.id.clone())),
        );
        if first || drafts::mine(&store().project(), &of).is_some() {
            keep();
        }
    });
}

/// The form is its own draft, while something is answered in it.
fn keep() {
    let Some(o) = st().open.get_untracked() else {
        return;
    };
    let Some(form) = o.form else { return };
    let of = Of::Split(o.id);
    match serde_json::to_string(&form) {
        Ok(text) if form.answered() => {
            drafts::keep(&o.project, &of, &form.shown.like.hash, &text);
        }
        _ => drafts::drop(&o.project, &of),
    }
}

/// Something is answered or typed in the form.
fn give(f: impl FnOnce(&mut Form)) {
    let s = st();
    // Sent: what is given now would be lost with the form.
    if s.busy.get_untracked() {
        return;
    }
    if s.said.with_untracked(|t| !t.is_empty()) {
        s.said.set(String::new());
    }
    s.open.update(|o| {
        if let Some(form) = o.as_mut().and_then(|o| o.form.as_mut()) {
            f(form);
        }
    });
    keep();
}

/// The form goes from the page, back to where it was opened.
fn close() {
    put(None);
    if let Some(r) = BACK.take() {
        store().go(r);
    }
    crate::keyboard::after(&["[data-split]"]);
}

/// The form of item `id` goes, wherever it is; its draft stays.
pub fn let_go(id: &str) {
    if untrack(|| is_open(id)) {
        put(None);
    }
}

/// What a draft holds, to copy it where its item is gone.
pub fn copied(text: &str) -> Option<String> {
    let f: Form = serde_json::from_str(text).ok()?;
    let title = f.title.trim();
    let title = if title.is_empty() {
        String::new()
    } else {
        format!("{title}\n\n")
    };
    let new: Vec<String> = match f.each {
        false => vec![format!("{title}{}", f.takes().trim())],
        true => (f.ones().into_iter())
            .map(|k| format!("{}\n\n{}", f.title_of(k), f.takes_of(k).trim()))
            .collect(),
    };
    Some(format!("{}\n\n{}\n", f.keeps().trim(), new.join("\n\n")))
}

/// How many letters and digits a piece of Markdown shows.
fn letters(text: &str) -> usize {
    let e = web_sys::window().and_then(|w| w.document()?.create_element("div").ok());
    e.map_or(0, |e| {
        e.set_inner_html(&crate::shell::markdown(text, false));
        count(&e.text_content().unwrap_or_default())
    })
}

fn count(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

/// The element with an item's text (`data-text-of`: its id) that all of the selection is in,
/// and the selection.
fn selection() -> Option<(web_sys::Element, web_sys::Range)> {
    let sel = web_sys::window()?.get_selection().ok()??;
    let range = sel.get_range_at(0).ok().filter(|r| !r.collapsed())?;
    let node = range.common_ancestor_container().ok()?;
    let e = match node.dyn_ref::<web_sys::Element>() {
        Some(e) => e.clone(),
        None => node.parent_element()?,
    };
    let text = e.closest("[data-text-of]").ok()??;
    let some = count(&String::from(range.to_string())) > 0;
    some.then_some((text, range))
}

/// Which letters of the text of item `id` are selected, counted from its start below the title.
fn selected_in(id: &str) -> Option<(usize, usize)> {
    let (text, range) = selection()?;
    if text.get_attribute("data-text-of").as_deref() != Some(id) {
        return None;
    }
    let before = web_sys::window()?.document()?.create_range().ok()?;
    before.set_start(&text, 0).ok()?;
    let (node, at) = (range.start_container().ok()?, range.start_offset().ok()?);
    before.set_end(&node, at).ok()?;
    let from = count(&String::from(before.to_string()));
    let chosen = count(&String::from(range.to_string()));
    // Document shows the title with the text, Browse above it.
    let title = text.query_selector(":scope > :is(h1, h2, h3, h4, h5, h6):first-child");
    let title = title.ok().flatten().and_then(|t| t.text_content());
    let title = title.map_or(0, |t| count(&t));
    (from + chosen > title).then(|| (from.saturating_sub(title), from + chosen - title))
}

/// A mouse button let go in Document: a selection in an item's text is offered to be split off.
pub fn selected() {
    let s = store();
    let id = selection().and_then(|(e, _)| e.get_attribute("data-text-of"));
    let part = id.filter(|_| crate::edit::writable()).and_then(|id| {
        s.index
            .with_untracked(|i| i.find(&id).map(|r| (r.id.clone(), r.name())))
    });
    if st().part.with_untracked(|p| *p != part) {
        st().part.set(part);
    }
}

/// The bar under Document's while part of an item's text is selected.
pub fn part_bar() -> Option<AnyView> {
    let (id, name) = st().part.get()?;
    Some(
        view! {
            <div class="choose-bar" role="status">
                <span>{format!("Part of {name} selected")}</span>
                <button class="sm primary" title="Split it in two, this part to the new one" on:click=move |_| open(&id)>{icon(Icon::Split)}"Split…"</button>
            </div>
        }
        .into_any(),
    )
}

const WORDS: [(&str, &str, Answer); 3] = [
    ("stays", "Stays", Answer::Stays),
    ("new", "New one", Answer::New),
    ("both", "Both", Answer::Both),
];

/// The three answers for the piece or link `name`, `label` what it is.
fn choices(name: &str, label: &str) -> String {
    let one = |(value, word, _): &(&str, &str, Answer)| {
        format!(
            "<label><input type=\"radio\" name=\"{name}\" value=\"{value}\"><span>{word}</span></label>"
        )
    };
    let all: String = WORDS.iter().map(one).collect();
    format!(
        "<div class=\"seg dealt\" role=\"radiogroup\" aria-label=\"{}\">{all}</div>",
        escape(label)
    )
}

/// The rows of the pieces: each drawn as it reads (`read`), with its answers.
fn pieces_html(f: &Form, read: &dyn Fn(&str) -> String) -> String {
    (f.pieces().iter().enumerate())
        .map(|(k, p)| {
            let text = &f.shown.text[p.range.clone()];
            let leads = if p.leads {
                "<p class=\"muted small\">leads the list</p>"
            } else {
                ""
            };
            format!(
                "<div class=\"deal\"><div><div class=\"md\">{}</div>{leads}<p class=\"small\" data-nth=\"{k}\"></p></div>{}</div>",
                read(text),
                choices(&format!("p{k}"), &short(text, 80))
            )
        })
        .collect()
}

/// A box for each part that link `k`, called `label`, may be about: the item `old`, and the new
/// ones by number.
fn boxes(k: usize, label: &str, old: &str, ones: &[usize]) -> String {
    let one = |value: &str, word: &str| {
        format!(
            "<label class=\"check\"><input type=\"checkbox\" name=\"a{k}\" value=\"{value}\">{word}</label>"
        )
    };
    let mut all = one("old", &escape(old));
    for (n, p) in ones.iter().enumerate() {
        all.push_str(&one(&p.to_string(), &(n + 1).to_string()));
    }
    format!(
        "<div class=\"boxes\" role=\"group\" aria-label=\"{}\">{all}<button type=\"button\" class=\"sm ghost\" data-all=\"{k}\">All</button></div>",
        escape(label)
    )
}

/// The rows of the new items where each piece gets one: a title, and the text on a line, opened
/// to be edited. What is typed is not in it, as in [`parts`].
fn ones_html(ones: &[usize]) -> String {
    let row = |(n, k): (usize, &usize)| {
        let n = n + 1;
        format!(
            "<div class=\"one\"><span class=\"muted\">{n}</span><input type=\"text\" data-title-of=\"{k}\" aria-label=\"Title {n}\" placeholder=\"What it requires, in a few words\"><details><summary data-line=\"{k}\"></summary><textarea rows=\"5\" data-text=\"{k}\" aria-label=\"Text {n}\"></textarea><button type=\"button\" class=\"sm\" data-again=\"{k}\">Write it again from the pieces</button></details></div>"
        )
    };
    ones.iter().enumerate().map(row).collect()
}

/// What the last rows are: the links to the item, and those it has itself downstream.
fn rows_name(f: &Form) -> String {
    let has = |way: Way| f.shown.links.iter().any(|l| l.link.way == way);
    let to = format!("hat links to {}", f.name());
    match (has(Way::Down), has(Way::To)) {
        (true, true) => format!("Its links downstream, and w{to}"),
        (true, false) => "Its links downstream".into(),
        _ => format!("W{to}"),
    }
}

/// The rows of the links that lead `up`, or the others: what the item at the other end says, and
/// the code below it, unfolded; then what `ask` asks of it.
fn links_html(
    links: &[(usize, &ShownLink)],
    up: bool,
    read: &dyn Fn(&ItemSummary, &str) -> String,
    ask: &dyn Fn(usize, &str) -> String,
) -> String {
    (links.iter().filter(|(_, l)| up == (l.link.way == Way::Up)))
        .map(|&(k, l)| {
            let from = &l.link.from;
            let key = from.key.as_ref().filter(|_| !from.title.is_empty());
            let key = key.map_or(String::new(), |_| format!("<span class=\"key\">{}</span> ", escape(&from.full_name())));
            // As it reads from the item.
            let way = if l.link.way == Way::To { "" } else { " →" };
            let title = if from.title.is_empty() { from.name() } else { from.title.clone() };
            let mut more = match l.text.is_empty() {
                true => String::new(),
                false => format!("<div class=\"md\">{}</div>", read(from, &l.text)),
            };
            if let Some(c) = &l.code {
                more.push_str(&format!(
                    "<pre class=\"code-below\">{}</pre>",
                    escape(&c.lines.join("\n"))
                ));
                if let Some(rest) = c.more_lines() {
                    more.push_str(&format!("<p class=\"muted code-more\">{rest}</p>"));
                }
            }
            if more.is_empty() {
                more = "<p class=\"muted\">(no text)</p>".into();
            }
            format!(
                "<div class=\"deal\"><details><summary><span class=\"ltype\">{}{way}</span> {key}{} <span class=\"muted small\">{}:{}</span></summary>{more}</details>{}</div>",
                escape(&l.link.link_type),
                escape(&title),
                escape(&from.file),
                from.line,
                ask(k, &l.name())
            )
        })
        .collect()
}

/// The value the form holds for the field `f`: the one given, else what is taken.
fn value_of(form: &Form, f: &Asked) -> String {
    let taken = || form.shown.like.fields.iter().find(|t| t.name == f.name);
    let given = form.fields.get(&f.name).cloned();
    given.unwrap_or_else(|| taken().map_or(String::new(), |t| t.value.clone()))
}

/// The key offered to the new item where none was given: its field, and the next free one.
fn next_key(form: &Form) -> Option<(Asked, String)> {
    let s = store();
    let item = &form.shown.like.item;
    let at = At {
        beside: Some(&item.id),
        file: &item.file,
        ..At::default()
    };
    let refused = st().refused.get();
    s.model.with(|m| {
        let all = asked(m, &item.item_type);
        let f = all.into_iter().find(|f| f.unique && !f.optional)?;
        let next = s
            .index
            .with(|i| offered(i, m, &item.item_type, &f, at, &refused));
        Some((f, next))
    })
}

/// The fields of the new item that still need a value, as they are shown.
fn missing(form: &Form) -> Vec<String> {
    let ty = &form.shown.like.item.item_type;
    let key = next_key(form);
    let all = store().model.with(|m| asked(m, ty));
    (all.iter())
        .filter_map(|f| {
            let mut now = value_of(form, f);
            if let Some((_, next)) = key.as_ref().filter(|(k, _)| k.name == f.name)
                && !form.fields.contains_key(&f.name)
            {
                now = next.clone();
            }
            f.missing(
                now.trim(),
                crate::words::name_text(&TypeOf::own(ty), &f.name),
            )
        })
        .collect()
}

/// The key, and the fields to fill in: those a new item must have and does not take, and with
/// `more` all of them.
fn fields_html(form: &Form, more: bool) -> String {
    let ty = &form.shown.like.item.item_type;
    let key = next_key(form);
    let mut out = String::new();
    if let Some((f, next)) = &key {
        let given = form.fields.get(&f.name);
        let free = match (form.each, given) {
            (true, _) => "the others take the next free ones",
            (_, None) => "next free",
            _ => "",
        };
        out.push_str(&format!(
            "<label class=\"row\"><span class=\"label\">{}</span><input type=\"text\" data-value=\"{}\" value=\"{}\"><span class=\"muted hint\">{free}</span></label>",
            escape(&crate::words::name_text(&TypeOf::own(ty), &f.name)),
            escape(&f.name),
            escape(given.unwrap_or(next)),
        ));
        if let Some(why) = st()
            .refused
            .with(|r| why_refused(r, &f.name).map(code_spans))
        {
            out.push_str(&format!("<p class=\"error-text\">{why}</p>"));
        }
    }
    let all = store().model.with(|m| asked(m, ty));
    for f in &all {
        let taken = form.shown.like.fields.iter().any(|t| t.name == f.name);
        let is_key = key.as_ref().is_some_and(|(k, _)| k.name == f.name);
        if !is_key && (more || f.required && !taken) {
            out.push_str(&crate::itemize::field_row(ty, f, &value_of(form, f)));
        }
    }
    out
}

/// What the new item takes, on a line, and what not.
fn taken_html(form: &Form, more: bool) -> String {
    let l = &form.shown.like;
    let mut taken = l.taken_fields(&|n| form.fields.contains_key(n));
    if taken.is_empty() {
        taken = "its type".into();
    }
    let button = match more {
        true => "",
        false => " <button type=\"button\" class=\"sm\" data-change>Change</button>",
    };
    let not = match l.left_out.is_empty() {
        true => String::new(),
        false => format!(
            "<p class=\"muted small\">Not taken: {}</p>",
            escape(&l.left_out.join(", "))
        ),
    };
    let links = match form.links_taken() {
        Some(links) => format!("<p class=\"small\">{}</p>", escape(&links)),
        None => String::new(),
    };
    format!(
        "<p class=\"small\">As {}: {}{button}</p>{links}{not}",
        escape(&form.name()),
        escape(&taken)
    )
}

/// What changed on disk under an answer, to be read before the split goes on.
fn changed_html(f: &Form) -> String {
    if f.changed.is_empty() {
        return String::new();
    }
    let lines: String = (f.changed.iter())
        .map(|c| format!("<li>{}</li>", escape(c)))
        .collect();
    format!(
        "<div class=\"banner\" role=\"alert\"><ul>{lines}</ul><button type=\"button\" class=\"sm\" data-seen>Go on</button></div>"
    )
}

/// A slot for each part, so that the browser app needs no code of its own for each.
const ONE: &str = "<h4 data-part=\"head\"></h4><h5>1 · Its text: what goes to the new one?</h5><div class=\"seg dealt each\" role=\"radiogroup\" aria-label=\"How many new items\"><label><input type=\"radio\" name=\"each\" value=\"one\"><span>One new item</span></label><label><input type=\"radio\" name=\"each\" value=\"each\"><span>One per piece</span></label></div><div class=\"deals\" data-part=\"pieces\"></div><h5>2 · The texts</h5>";
const NEW: &str = "<h6 data-part=\"new\"></h6><div data-part=\"ones\"></div><label class=\"row single\"><span class=\"label\">Title</span><input type=\"text\" class=\"wide\" data-title placeholder=\"What it requires, in a few words\"></label>";
const AS: &str = "<div data-part=\"again-new\"></div><div class=\"asked\" data-part=\"fields\"></div><div data-part=\"taken\"></div>";
const THREE: &str =
    "<div data-part=\"notes\"></div><div data-part=\"links\"></div><div data-part=\"lacks\"></div>";
const FOOT: &str = "<div data-part=\"changed\"></div><p class=\"error-text\" role=\"alert\" data-part=\"said\"></p><button type=\"button\" class=\"primary\" aria-keyshortcuts=\"Control+Enter\" title=\"Ctrl+Enter\" data-part=\"go\"></button><button type=\"button\" data-cancel>Cancel</button><span role=\"status\" data-part=\"status\"></span><span class=\"muted\" role=\"status\" data-part=\"comes\"></span>";

/// The parts of the form by name, as HTML. The answers chosen are not in it: a row drawn again
/// as it is answered would lose the keyboard.
fn parts(f: &Form, more: bool, said: &str, waits: Option<&str>) -> Vec<(&'static str, String)> {
    let id = f.shown.like.item.id.clone();
    let name = f.name();
    let again = |whose: &str, edited: bool| match edited {
        true => format!(
            "<p class=\"small\">You changed this text. <button type=\"button\" class=\"sm\" data-again=\"{whose}\">Write it again from the pieces</button></p>"
        ),
        false => String::new(),
    };
    let notices = |all: Vec<String>| -> String {
        (all.iter())
            .map(|n| format!("<p class=\"notice\">{}</p>", escape(n)))
            .collect()
    };
    let elsewhere = (f.elsewhere())
        .map(|e| format!("<p class=\"muted small\">{}</p>", escape(&e)))
        .unwrap_or_default();
    let ones = f.ones();
    let asked: Vec<_> = (f.shown.links.iter().enumerate())
        .filter(|(k, _)| f.asks(*k))
        .collect();
    let rows = |up: bool| {
        links_html(
            &asked,
            up,
            &|of, t| {
                let read = match of.project {
                    Some(_) => Read::Elsewhere,
                    None => Read::Item(&of.id),
                };
                markdown_read(t, false, read, None)
            },
            &|k, who| match f.each {
                true => boxes(k, who, &name, &ones),
                false => choices(&format!("l{k}"), who),
            },
        )
    };
    let (own, to) = (rows(true), rows(false));
    let mut links = String::new();
    let say = " <span class=\"muted\" data-part=\"to-say\"></span></h5>";
    if !own.is_empty() {
        let say = if to.is_empty() { say } else { "</h5>" };
        links = format!(
            "<h5>3 · Its own links: which part keeps each?{say}<div class=\"deals\">{own}</div>"
        );
    }
    links += &match to.is_empty() {
        true => format!(
            "<p class=\"muted\">Nothing links to {}.</p>{elsewhere}",
            escape(&name)
        ),
        false => format!(
            "<h5>{} · {}: which part is each about?{say}<div class=\"deals\">{to}</div>{elsewhere}",
            if own.is_empty() { 3 } else { 4 },
            escape(&rows_name(f)),
        ),
    };
    let asks = said == AGAIN;
    let new = match (f.each, ones.is_empty()) {
        (false, _) => "The new one",
        (true, false) => "The new ones",
        (true, true) => "The new ones: say above which pieces get one",
    };
    let status = match (asks, waits) {
        (true, _) => format!("<span class=\"notice leave-asks\">{AGAIN}</span>"),
        (_, Some(w)) => format!("<span class=\"muted\">{}.</span>", escape(w)),
        _ => String::new(),
    };
    let title = &f.shown.like.item.title;
    vec![
        (
            "head",
            format!("Split {} · {}", escape(&name), escape(title)),
        ),
        ("changed", changed_html(f)),
        (
            "pieces",
            pieces_html(f, &|t| markdown_read(t, false, Read::Item(&id), None)),
        ),
        ("kept", format!("{} keeps", escape(&name))),
        (
            "keeps",
            markdown_read(&f.keeps(), false, Read::Item(&id), None),
        ),
        ("again-kept", again("kept", f.kept.is_some())),
        ("new", new.into()),
        ("ones", ones_html(&ones)),
        ("again-new", again("new", f.text.is_some() && !f.each)),
        ("fields", fields_html(f, more)),
        ("taken", taken_html(f, more)),
        ("notes", notices(f.notes())),
        ("links", links),
        ("lacks", notices(f.lacks())),
        ("to-say", escape(&f.to_say().unwrap_or_default())),
        (
            "said",
            if asks {
                String::new()
            } else {
                code_spans(said)
            },
        ),
        ("status", status),
        ("comes", escape(&f.comes())),
    ]
}

/// The page of the item in Browse while it is split.
pub fn page() -> AnyView {
    let read = crate::effects::memo(|| {
        st().open
            .with(|o| o.as_ref().is_some_and(|o| o.form.is_some()))
    });
    view! {
        <div class="browse"><article class="item-page">
            {part(move || match read.get() {
                true => form(),
                false => crate::shell::loading_block("Loading…"),
            })}
        </article></div>
    }
    .into_any()
}

/// The editor of one of the two texts.
fn editor(new: bool, text: RwSignal<String>) -> AnyView {
    let rich = crate::state::saved("tyr-editor").as_deref() != Some("plain");
    let rich = RwSignal::new(rich);
    let typed = Callback::new(move |t: String| {
        give(|f| f.edit(new, t.clone()));
        text.set(t);
    });
    let label = match new {
        true => "Text of the new one".to_string(),
        false => with(|f| format!("What {} keeps", f.name())).unwrap_or_default(),
    };
    let file = with(|f| f.shown.like.item.file.clone());
    crate::wysiwyg::text_box(
        rich,
        text,
        label.into(),
        typed,
        Callback::new(|()| go()),
        file.map(|f| (f.clone(), f)),
        crate::wysiwyg::Headings::Levels,
        (Signal::stored(false), 4),
    )
}

fn form() -> AnyView {
    let s = store();
    let node: NodeRef<leptos::html::Div> = NodeRef::new();
    let drawn = StoredValue::new(Vec::<(&'static str, String)>::new());
    let text_of = |new: bool| with(|f| if new { f.takes() } else { f.keeps() }).unwrap_or_default();
    let new_text = RwSignal::new(text_of(true));
    let kept_text = RwSignal::new(text_of(false));
    let editing = RwSignal::new(with(|f| f.kept.is_some()).unwrap_or(false));
    // The files again when the project changes, and once the server is back.
    let was = StoredValue::new(None::<(u64, bool)>);
    crate::effects::effect(move || {
        let now = Some((s.rev.get(), s.live.get()));
        let had = was.get_value();
        was.set_value(now);
        if had.is_some() && had != now {
            ask(None, false);
        }
    });
    crate::effects::effect(move || {
        let state = st();
        let (Some(node), Some(f)) = (node.get(), state.open.get().and_then(|o| o.form)) else {
            return;
        };
        let root: &web_sys::Element = &node;
        let find = |sel: &str| root.query_selector(sel).ok().flatten();
        for (text, now) in [(new_text, f.takes()), (kept_text, f.keeps())] {
            // Not under who types: a space typed last is not in the one kept.
            if text.with_untracked(|t| t.trim() != now.trim()) {
                text.set(now);
            }
        }
        let waits = f.waits(&missing(&f));
        let busy = state.busy.get();
        let said = state.said.get();
        // Read again also where it is drawn anew by another choice.
        editing.track();
        for (name, html) in parts(&f, state.more.get(), &said, waits.as_deref()) {
            let Some(e) = find(&format!("[data-part={name}]")) else {
                drawn.update_value(|d| d.retain(|(n, _)| *n != name));
                continue;
            };
            let same = |d: &Vec<(&str, String)>| d.iter().any(|(n, h)| *n == name && *h == html);
            // One drawn anew with the part around it is empty.
            if drawn.with_value(same) && (html.is_empty() || e.has_child_nodes()) {
                continue;
            }
            crate::keyboard::keep(FORM, true);
            e.set_inner_html(&html);
            drawn.update_value(|d| {
                d.retain(|(n, _)| *n != name);
                d.push((name, html));
            });
        }
        let _ = root.toggle_attribute_with_force("data-each", f.each);
        let check = |sel: &str, is: bool| {
            let e = find(sel).and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
            if let Some(e) = e.filter(|e| e.checked() != is) {
                e.set_checked(is);
            }
        };
        let pieces = f.answers().into_iter().map(Some);
        let links = (0..f.links.len()).map(|k| f.said(k)).collect();
        for (kind, answers) in [("p", pieces.collect::<Vec<_>>()), ("l", links)] {
            for (k, a) in answers.iter().enumerate() {
                for (value, _, of) in &WORDS {
                    let sel = format!("input[name={kind}{k}][value={value}]");
                    check(&sel, *a == Some(*of));
                }
            }
        }
        let how = if f.each { "each" } else { "one" };
        check(&format!("input[name=each][value={how}]"), true);
        for k in 0..f.links.len() * usize::from(f.each) {
            check(&format!("input[name=a{k}][value=old]"), f.is_about(k, None));
            for one in f.ones() {
                let sel = format!("input[name=a{k}][value='{one}']");
                check(&sel, f.is_about(k, Some(one)));
            }
        }
        let ones = f.ones();
        for k in 0..f.given.len() {
            let n = ones.iter().position(|one| *one == k);
            let nth = n.map(|n| format!("new item {}", n + 1)).unwrap_or_default();
            if let Some(e) = find(&format!("[data-nth='{k}']")) {
                e.set_text_content(Some(&nth));
            }
        }
        for k in ones {
            let text = f.takes_of(k);
            if let Some(e) = find(&format!("[data-line='{k}']")) {
                e.set_text_content(Some(&short(&text, 160)));
            }
            let e = find(&format!("[data-title-of='{k}']"));
            let e = e.and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
            if let Some(e) = e.filter(|e| e.value() != f.title_of(k)) {
                e.set_value(f.title_of(k));
            }
            let e = find(&format!("[data-text='{k}']"));
            let e = e.and_then(|e| e.dyn_into::<web_sys::HtmlTextAreaElement>().ok());
            if let Some(e) = e.filter(|e| e.value().trim() != text.trim()) {
                e.set_value(&text);
            }
            if let Some(e) = find(&format!("[data-again='{k}']")) {
                let edited = f.own.get(&k).is_some_and(|o| o.text.is_some());
                let _ = e.toggle_attribute_with_force("hidden", !edited);
            }
        }
        let title =
            find("[data-title]").and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
        if let Some(e) = title.filter(|e| e.value() != f.title) {
            e.set_value(&f.title);
        }
        let _ = root.set_attribute("aria-label", &format!("Split {}", f.name()));
        let _ = root.set_attribute("aria-busy", if busy { "true" } else { "false" });
        if let Some(e) = find("[data-part=go]") {
            let can = waits.is_none() && !busy;
            // Not `disabled`: a look at a change would take the keyboard from it.
            let _ = e.set_attribute("aria-disabled", if can { "false" } else { "true" });
            e.set_inner_html(&match busy {
                true => crate::icons::spinner_html() + "Split",
                false => "Split".into(),
            });
        }
    });
    // Escape and Cancel: what is answered is dropped by the second one only.
    let out = || {
        if crate::leave::builder_first(FORM) {
            return;
        }
        let state = st();
        let typed = with(Form::answered).unwrap_or(false);
        let asked = state.said.with_untracked(|s| s == AGAIN);
        match state.busy.get_untracked() || crate::leave::goes(typed, asked) {
            true => {
                if let Some(o) = state
                    .open
                    .get_untracked()
                    .filter(|_| !state.busy.get_untracked())
                {
                    drafts::drop(&o.project, &Of::Split(o.id));
                }
                close();
            }
            false => state.said.set(AGAIN.into()),
        }
    };
    let id = with(|f| f.shown.like.item.id.clone()).unwrap_or_default();
    view! {
        <div class="edit-form split-form" role="group" node_ref=node data-form=Of::Split(id).key()
            // Before the editor's own: what is typed while it is written would be lost.
            on:beforeinput:capture=move |ev| if st().busy.get_untracked() { ev.prevent_default(); ev.stop_propagation(); }
            on:change=changed
            on:input=changed
            on:click=move |ev| {
                if target_with(&ev, "data-cancel").is_some() {
                    out();
                } else if target_with(&ev, "data-part").is_some_and(|p| p == "go") {
                    go();
                } else if target_with(&ev, "data-seen").is_some() {
                    give(Form::go_on);
                    crate::keyboard::to(&[".split-form input:not(:checked)"]);
                } else if target_with(&ev, "data-change").is_some() {
                    st().more.set(true);
                    crate::keyboard::to(&[".split-form [data-part=fields] :is(input, select, textarea)"]);
                } else if let Some(k) = target_with(&ev, "data-all").and_then(|k| k.parse().ok()) {
                    give(|f| f.about_all(k));
                } else if let Some(whose) = target_with(&ev, "data-again") {
                    again(&ev, &whose);
                } else {
                    crate::shell::follow_refs(ev);
                }
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    out();
                }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) && !ev.default_prevented() {
                    ev.prevent_default();
                    go();
                }
            }>
            <div class="asks" inner_html=ONE></div>
            <div class="two">
                <div>
                    <h6><span data-part="kept"></span>" "
                        {part(move || (!editing.get()).then(|| view! {
                            <button type="button" class="sm" on:click=move |_| {
                                editing.set(true);
                                crate::keyboard::to(&[".split-form .keeps :is(.rich, textarea)"]);
                            }>{icon(Icon::Pencil)}"Edit"</button>
                        }))}</h6>
                    <div class="keeps">
                        {part(move || match editing.get() {
                            true => editor(false, kept_text),
                            false => view! { <div class="md" data-part="keeps"></div> }.into_any(),
                        })}
                    </div>
                    <div data-part="again-kept"></div>
                    <p class="muted small">"Its fields stay as they are."</p>
                </div>
                <div>
                    <div class="asks" inner_html=NEW></div>
                    <div class="takes">{editor(true, new_text)}</div>
                    <div class="asks" inner_html=AS></div>
                </div>
            </div>
            <div class="asks" inner_html=THREE></div>
            <div class="form-actions" inner_html=FOOT></div>
        </div>
    }
    .into_any()
}

/// What was typed in a text goes for the one dealt: asked once more on the button itself.
fn again(ev: &web_sys::MouseEvent, whose: &str) {
    let Some(b) = crate::shell::around(ev, "[data-again]") else {
        return;
    };
    if !b.has_attribute("data-sure") {
        let _ = b.set_attribute("data-sure", "");
        return b.set_inner_html("Really drop what you typed");
    }
    if let Ok(one) = whose.parse::<usize>() {
        let _ = b.remove_attribute("data-sure");
        b.set_inner_html("Write it again from the pieces");
        give(|f| f.own.entry(one).or_default().text = None);
        return crate::keyboard::to(&[&format!(".split-form [data-text='{one}']")]);
    }
    give(|f| match whose {
        "new" => f.text = None,
        _ => f.kept = None,
    });
    crate::keyboard::to(&[&format!(
        ".split-form .{} :is(.rich, textarea)",
        if whose == "new" { "takes" } else { "keeps" }
    )]);
}

/// An answer chosen, or a value typed.
fn changed(ev: web_sys::Event) {
    let Some(e) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    // The text's editor says itself what it holds.
    if matches!(e.closest(".keeps, .takes"), Ok(Some(_))) {
        return;
    }
    let value = match (
        e.dyn_ref::<web_sys::HtmlInputElement>(),
        e.dyn_ref::<web_sys::HtmlSelectElement>(),
        e.dyn_ref::<web_sys::HtmlTextAreaElement>(),
    ) {
        (Some(i), ..) if i.type_() == "checkbox" => crate::itemize::ticked(&e),
        (Some(i), ..) => i.value(),
        (_, Some(s), _) => s.value(),
        (.., Some(t)) => t.value(),
        _ => return,
    };
    let name = e.get_attribute("name").unwrap_or_default();
    if let Some((_, _, a)) = WORDS.iter().find(|(v, ..)| *v == value)
        && let Some((kind, k)) = name.split_at_checked(1)
        && let Ok(k) = k.parse::<usize>()
    {
        // Comes twice, as `input` and as `change`.
        return give(|f| match kind {
            "p" => f.give(k, *a),
            _ => {
                if let Some(link) = f.links.get_mut(k) {
                    *link = Some(*a);
                }
            }
        });
    }
    if name == "each" {
        return give(|f| f.set_each(value == "each"));
    }
    if let Some(k) = name.strip_prefix('a').and_then(|k| k.parse().ok())
        && let Some(i) = e.dyn_ref::<web_sys::HtmlInputElement>()
    {
        let part = i.value().parse().ok();
        return give(|f| f.about(k, part, i.checked()));
    }
    let of = |attr: &str| e.get_attribute(attr).and_then(|k| k.parse::<usize>().ok());
    if let Some(k) = of("data-title-of") {
        if with(|f| f.title_of(k) != value) == Some(true) {
            give(|f| f.set_title_of(k, value));
        }
        return;
    }
    if let Some(k) = of("data-text") {
        return give(|f| f.edit_of(k, value));
    }
    if e.has_attribute("data-title") {
        if with(|f| f.title != value) == Some(true) {
            give(|f| f.title = value);
        }
        return;
    }
    let field = e
        .get_attribute("data-value")
        .or(e.get_attribute("data-own"));
    let Some(field) = field else { return };
    if ev.type_() == "change" && !e.is_instance_of::<web_sys::HtmlSelectElement>() {
        return;
    }
    crate::itemize::mark_unchosen(&e, value.is_empty() && e.has_attribute("required"));
    give(|f| {
        let taken = f.shown.like.fields.iter().find(|t| t.name == field);
        match taken.is_some_and(|t| t.value == value) {
            true => f.fields.remove(&field),
            false => f.fields.insert(field, value),
        };
    });
}

/// Write what the form shows, once it waits for nothing.
fn go() {
    let (s, state) = (store(), st());
    let Some(Open {
        project,
        id,
        form: Some(form),
    }) = state.open.get_untracked()
    else {
        return;
    };
    if state.busy.get_untracked() {
        return;
    }
    if untrack(|| form.waits(&missing(&form))).is_some() {
        let mut ones = form.ones().into_iter();
        if let Some(k) = ones.find(|k| form.title_of(*k).trim().is_empty()) {
            crate::keyboard::to(&[&format!(".split-form [data-title-of='{k}']")]);
        } else if !form.each && form.title.trim().is_empty() {
            crate::keyboard::to(&[".split-form [data-title]"]);
        }
        return;
    }
    let mut sent = form.clone();
    // The key as it is shown.
    let key = untrack(|| next_key(&form)).filter(|(_, next)| !next.is_empty());
    let mut value = String::new();
    if let Some((f, next)) = key {
        value = sent.fields.entry(f.name).or_insert(next).clone();
    }
    state.busy.set(true);
    state.said.set(String::new());
    let of = Of::Split(id.clone());
    let draft = drafts::mine(&project, &of);
    leptos::task::spawn_local(async move {
        let r = crate::api::op_as::<Done>(&project, "split", sent.args()).await;
        s.waited();
        let state = st();
        free();
        // Left meanwhile, for another page or project: nobody is taken back.
        let here = store().project() == project && untrack(|| is_open(&id));
        match r {
            Ok((v, at)) => {
                s.wrote_at(at, std::slice::from_ref(&id));
                // Not another window's, gone on with meanwhile.
                drafts::saved(&project, &of, draft.as_ref());
                let new = v.new.clone();
                say_done(Some((project, v)));
                s.written();
                if here {
                    put(None);
                    let mut r = BACK.take().unwrap_or_else(|| s.route.get_untracked());
                    r.item = Some(new);
                    s.go(r);
                    crate::keyboard::to(&[".split-done button"]);
                }
            }
            Err(e) if here => {
                state.refused.set((value, e.message.clone()));
                state.said.set(e.message);
                // What changed on disk meanwhile.
                ask(None, false);
            }
            Err(e) => s.toast(e.message, true),
        }
    });
}

/// What the line says of a split: the core's words, and what the check finds.
fn words(d: &Done) -> String {
    let mut words = d.said.clone();
    if !d.notes.is_empty() {
        words.push_str(&format!(" {}.", d.notes.join("; ")));
    }
    crate::edit::with_findings(words, &d.findings).0
}

/// What stands in the place of the button that undoes the split.
fn why_not(may: Option<&May>) -> String {
    let why = may.and_then(|m| m.why.as_ref());
    why.map_or_else(String::new, |w| format!("Can't be undone any more: {w}."))
}

/// Whether nothing is left of the split: put back by another program, as by `git checkout`.
fn is_gone(may: Option<&May>) -> bool {
    may.is_some_and(|m| !m.may && m.why.is_none())
}

/// The line over Browse and Document after a split.
pub fn bar() -> AnyView {
    let done = RwSignal::from(st().done);
    let may = RwSignal::from(st().may);
    let html = move || {
        let project = store().route.with(|r| r.project.clone());
        done.with(|d| match d {
            Some((of, d)) if *of == project => {
                let review = match d.to_review {
                    0 => String::new(),
                    n => format!(
                        "<button type=\"button\" class=\"sm primary\" data-review>Review {}</button>",
                        crate::shell::counted(n, "link", "links")
                    ),
                };
                let undo = match d.undo {
                    Some(_) => format!(
                        "<button type=\"button\" class=\"sm\" data-undo title=\"Every file as it was, reviews included; possible until one of them is changed\">Undo the split</button><span class=\"muted\" data-why>{}</span>",
                        escape(&may.with_untracked(|m| why_not(m.as_ref())))
                    ),
                    None => String::new(),
                };
                format!(
                    "<p class=\"notice left-form split-done\"><span>{}</span>{review}{undo}<button type=\"button\" class=\"sm ghost\" data-close>Close</button></p>",
                    code_spans(&words(d))
                )
            }
            _ => String::new(),
        })
    };
    let s = store();
    crate::effects::effect(move || {
        s.rev.track();
        s.live.track();
        done.track();
        may_undo();
    });
    // Set in the line that stands: drawn again, a button of it would lose the keyboard.
    crate::effects::effect(move || {
        let why = may.with(|m| why_not(m.as_ref()));
        let slot = document().query_selector(".split-done [data-why]");
        if let Some(e) = slot.ok().flatten() {
            e.set_text_content(Some(&why));
        }
    });
    let no_undo = move || !may.with(|m| m.as_ref().is_some_and(|m| m.may));
    view! {
        <div role="status" hidden=move || may.with(|m| is_gone(m.as_ref())) class:no-undo=no_undo inner_html=html on:click=move |ev| {
            let s = store();
            if target_with(&ev, "data-close").is_some() {
                say_done(None);
                return crate::keyboard::after(&[]);
            }
            if target_with(&ev, "data-undo").is_some() {
                return undo();
            }
            if target_with(&ev, "data-review").is_some()
                && let Some(l) = done.with_untracked(|d| d.as_ref()?.1.first.clone()) {
                s.go(crate::views::review_at(&s.project(), l.name));
                s.pick.set(Some(Pick::Link { item: l.item, link_type: l.link_type, target: l.target }));
            }
        }></div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = include_str!("splitting.rs");

    fn body(of: &str) -> &'static str {
        let at = SOURCE.find(of).unwrap_or_else(|| panic!("{of}"));
        &SOURCE[at..at + SOURCE[at..].find("\n}\n").unwrap()]
    }

    /// Two sentences and a list, with a test and a link that has no text.
    fn a_form() -> Form {
        let item = |id: &str, key: Option<&str>, title: &str| json!({"id": id, "key": key, "type": "req", "title": title, "file": "t <a>.md", "line": 7});
        let link = |id: &str, title: &str, text: &str| {
            json!({
                "from": item(id, None, title), "link_type": "verifies", "hash": "h",
                "review": true, "text": text, "reviewed": 1, "waiting": 0, "asks": true,
            })
        };
        let text = "One <b>. Two.\n\n- a\n- b";
        let shown: Shown = serde_json::from_value(json!({
            "like": {
                "item": item("1", Some("SW-1"), "T"), "hash": "h1", "text": text,
                "fields": [], "links": [], "left_out": [], "linked": 2,
            },
            "text": text, "links": [link("2", "Is <i>on</i>", "Text"), link("3", "", "")],
            "elsewhere": [], "elsewhere_reviewed": 0, "elsewhere_waiting": 0,
        }))
        .unwrap();
        Form::new(shown)
    }

    /// <tyr-item id="d0c48e32-1c95-47ef-8c46-ce2d51211abd" type="unittest">
    /// Each piece of the text and each link has the three answers of its own, none of them
    /// chosen in what is drawn, and everything of the project in it is escaped.
    /// <tyr-link type="verifies" target="bd321bd2-7981-459e-a726-809653605343"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_piece_and_link_is_asked_for() {
        let f = a_form();
        let html = pieces_html(&f, &escape)
            + &links_html(
                &f.shown.links.iter().enumerate().collect::<Vec<_>>(),
                false,
                &|_, t| escape(t),
                &|k, who| choices(&format!("l{k}"), who),
            );
        for name in ["p0", "p1", "p2", "p3", "l0", "l1"] {
            for value in ["stays", "new", "both"] {
                let one = format!("<input type=\"radio\" name=\"{name}\" value=\"{value}\">");
                assert_eq!(html.matches(&one).count(), 1, "{one}: {html}");
            }
        }
        assert!(!html.contains("checked"), "{html}");
        assert!(!html.contains("<b>") && !html.contains("<i>") && !html.contains("<a>"));
        assert!(html.contains("Is &lt;i&gt;on"), "{html}");
        assert!(f.links.iter().all(Option::is_none));
        // One item per piece: a box for each part, none ticked, and a row for each new one.
        let html = boxes(1, "Is <i>on</i>", "S<1>", &[1, 3]) + &ones_html(&[1, 3]);
        for one in [
            "name=\"a1\" value=\"old\">S&lt;1&gt;<",
            "name=\"a1\" value=\"1\">1<",
            "name=\"a1\" value=\"3\">2<",
            "data-title-of=\"1\"",
            "data-title-of=\"3\"",
            "data-text=\"3\"",
        ] {
            assert_eq!(html.matches(one).count(), 1, "{one}: {html}");
        }
        assert!(!html.contains("checked") && !html.contains("<i>"), "{html}");
    }

    /// <tyr-item id="79368860-8f22-40fb-8061-37cc819d7516" type="unittest">
    /// What is answered and typed is kept as it is given: the draft gives the same form back,
    /// also as text to copy; a look at a change, a refused write and a form that is drawn again
    /// take nothing; nothing is given while it is being written, and only a write that was
    /// done, or the second way out, drops it.
    /// <tyr-link type="verifies" target="bd321bd2-7981-459e-a726-809653605343"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_given_is_lost() {
        let mut f = a_form();
        f.given[1] = Some(Answer::New);
        f.links[0] = Some(Answer::Both);
        f.title = "New <title>".into();
        f.edit(true, "My words".into());
        f.edit(false, "What stays".into());
        assert!(f.answered());
        let draft = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<Form>(&draft).unwrap(), f);
        let copy = copied(&draft).unwrap();
        assert_eq!(copy, "What stays\n\nNew <title>\n\nMy words\n");
        f.follow(f.shown.clone());
        assert_eq!(
            (f.takes(), f.keeps()),
            ("My words".into(), "What stays".into())
        );
        // Every change goes through one place, which keeps the draft.
        assert!(body("fn give(").contains("    keep();"));
        assert!(body("fn give(").contains("busy.get_untracked() {\n        return;"));
        assert!(body("fn ask(").contains("Some(form) => form.follow(shown)"));
        let go = body("fn go() {");
        let refused = &go[go.find("Err(e) if here").unwrap()..];
        assert!(!refused.contains("drafts::") && !refused.contains("put("));
        assert_eq!(go.matches("drafts::saved(").count(), 1);
        // Drawn again, a text that differs only at its ends is left to who types it.
        assert!(body("fn form() ").contains("t.trim() != now.trim()"));
    }

    /// <tyr-item id="6d884e09-db89-42e6-ac96-bde1bdcf8f97" type="unittest">
    /// After a split the line has the server's words, what it says of words in neither text, and
    /// the number of links to review.
    /// <tyr-link type="verifies" target="bd321bd2-7981-459e-a726-809653605343"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_line_after_a_split_says_what_was_done() {
        let mut d = Done {
            undo: None,
            said: "SW-1 is split: SW-2 Log is new.".into(),
            notes: vec!["in neither text: “and”".into()],
            findings: Vec::new(),
            to_review: 3,
            first: None,
            new: "SW-2".into(),
        };
        let said = "SW-1 is split: SW-2 Log is new. in neither text: “and”.";
        assert_eq!(words(&d), said);
        d.findings = vec!["missing-incoming-link: SW-2 needs a test".into()];
        let all = words(&d);
        assert!(
            all.starts_with(said) && all.contains("needs a test"),
            "{all}"
        );
        // In the place of the button: why not. Not answered, neither; where nothing is left of
        // the split the line is not shown.
        let may = |may: bool, why: Option<&str>| {
            let why = why.map(str::to_string);
            Some(May { may, why })
        };
        let changed = may(false, Some("docs/req.md was changed since"));
        let said = "Can't be undone any more: docs/req.md was changed since.";
        for (m, why, gone) in [
            (None, "", false),
            (may(true, None), "", false),
            (changed, said, false),
            (may(false, None), "", true),
        ] {
            assert_eq!(
                (why_not(m.as_ref()).as_str(), is_gone(m.as_ref())),
                (why, gone)
            );
        }
    }

    /// <tyr-item id="78121ddd-fcd7-4820-a4c9-b5ceae2e6ac1" type="unittest">
    /// The item's own links upstream stand apart from what links to it, each once with the three
    /// answers under the number the form knows it by, as it reads from the item, one of another
    /// project with that project's name; with one item per piece only those that are asked about
    /// stand there. A form kept before they were asked about loads as it was.
    /// <tyr-link type="verifies" target="bd321bd2-7981-459e-a726-809653605343"></tyr-link>
    /// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_own_links_are_asked_for() {
        let f = a_form();
        assert!(f.shown.links.iter().all(|l| l.link.way == Way::To));
        let mut v = serde_json::to_value(&f).unwrap();
        let mut own = v["shown"]["links"][0].clone();
        for (way, review) in [("up", true), ("up", false)] {
            (own["way"], own["review"]) = (json!(way), json!(review));
            own["from"]["key"] = json!("S-1");
            own["from"]["project"] = json!("sup");
            let links = v["shown"]["links"].as_array_mut().unwrap();
            links.insert(0, own.clone());
        }
        v["links"] = json!([null, null, null, null]);
        let mut f: Form = serde_json::from_value(v).unwrap();
        let html = |f: &Form, up: bool| {
            let asked: Vec<_> = (f.shown.links.iter().enumerate())
                .filter(|(k, _)| f.asks(*k))
                .collect();
            links_html(&asked, up, &|_, t| escape(t), &|k, who| {
                choices(&format!("l{k}"), who)
            })
        };
        let at = |html: String| -> Vec<bool> {
            (0..4)
                .map(|k| html.contains(&format!("name=\"l{k}\"")))
                .collect()
        };
        assert_eq!(at(html(&f, true)), [true, true, false, false]);
        assert_eq!(at(html(&f, false)), [false, false, true, true]);
        assert!(html(&f, true).contains("verifies →</span> <span class=\"key\">sup:S-1<"));
        assert!(!html(&f, false).contains("→"));
        // The one a review asks about later is shown at both, the other as not said.
        assert_eq!((f.said(0), f.said(1)), (None, Some(Answer::Both)));
        f.set_each(true);
        assert_eq!(at(html(&f, true)), [true, false, false, false]);
        assert_eq!(rows_name(&f), "What links to SW-1");
        f.shown.links[2].link.way = Way::Down;
        let both = "Its links downstream, and what links to SW-1";
        assert_eq!(rows_name(&f), both);
        f.shown.links.truncate(3);
        assert_eq!(rows_name(&f), "Its links downstream");
    }
}
