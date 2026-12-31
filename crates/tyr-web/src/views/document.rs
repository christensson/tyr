//! Document: a whole file with its items laid out as its model says, the outline beside it.

use super::*;
use crate::build::{Prose, ProseEdit};
use crate::drafts::Of;
use crate::pictures::Images;

pub(super) fn document() -> AnyView {
    let s = store();
    let items_only = RwSignal::new(false);
    let ed = DocEdit {
        editing: RwSignal::new(None),
        prose: StoredValue::new(None),
        referring: RwSignal::new(false),
        draft: RwSignal::new(String::new()),
        about: RwSignal::new(Value::Null),
    };
    // The document shown: another item focused in it reads nothing again and keeps an
    // editor open.
    let place = crate::effects::memo(move || s.route.with(|r| (r.project.clone(), r.file.clone())));
    // Raised when a change concerns the document (its file, or items it lists): read
    // again then, not on every change of the project.
    let version = crate::effects::memo(move || {
        let (p, f) = place.get();
        let key = crate::state::doc_key(&p, f.as_deref().unwrap_or(""));
        // Its lists show items by their own projects' models.
        let models = s.defs_told.with(|t| t.1);
        models + s.doc_versions.with(|v| v.get(&key).copied().unwrap_or(0))
    });
    // While the user edits prose or builds a reference, the document is not read again:
    // a redraw would take the editor away. Changes made meanwhile show when they finish;
    // a save based on stale text is refused (`expected`).
    let shown_rev = Memo::new(move |prev: Option<&u64>| match prev {
        Some(p) if ed.busy() => *p,
        _ => version.get(),
    });
    // The document waits while the form of its own fields is open; the form does not: it
    // follows them.
    crate::effects::effect(move || {
        if !doc_form_open() || version.get() == shown_rev.get() {
            return;
        }
        let (p, Some(f)) = place.get_untracked() else {
            return;
        };
        // An answer to an older change is not taken: the next one is asked for already.
        let asked = version.get_untracked();
        leptos::task::spawn_local(async move {
            let r = api::read(&p, "doc", json!({"file": f})).await;
            if let Ok(v) = r
                && place.try_get_untracked() == Some((p, Some(f.clone())))
                && version.try_get_untracked() == Some(asked)
            {
                ed.about.try_set(doc_about(&v, &f));
            }
        });
    });
    // The form of the fields of a document left is closed; its draft is kept.
    let drawn = StoredValue::new(None::<String>);
    let leave = move || {
        if let Some(Some(f)) = drawn.try_get_value() {
            crate::edit::leave_forms(&f);
        }
    };
    crate::effects::effect(move || {
        let (_, file) = place.get();
        leave();
        drawn.set_value(file);
    });
    on_cleanup(leave);
    // Another document, or another project: nothing stays open.
    crate::effects::effect(move || {
        place.track();
        // Leaving for another perspective (an editor opened in Browse) closes nothing.
        if store().route.with_untracked(|r| r.persp != Persp::Document) {
            return;
        }
        ed.editing.set(None);
        store().text_edit.set(None);
        store().field_edit.set(None);
        ed.referring.set(false);
    });
    // Whether the project may be written, and whether its model declares fields for
    // documents: known once the server's hello and the model have come, which may be after
    // the document. Read below, so that the body is built again then; Memos, so that only
    // a change of them does that, not every revision.
    let can_write = crate::effects::memo(crate::edit::writable);
    let doc_declared = crate::effects::memo(move || {
        s.model
            .with(|m| !crate::edit::type_fields_in(m, crate::edit::DOC_TYPE).is_empty())
    });
    // Whether it is read at all: after a switch of projects it is not at first, and a document
    // kept from before is drawn at once.
    let modelled = crate::effects::memo(move || s.model.with(|m| !m.is_null()));
    let can_new = crate::effects::memo(move || {
        let (_, f) = place.get();
        f.is_some_and(|f| crate::itemize::can_new(&f))
    });
    // A document shown before and not changed since is not read again.
    let about = move || format!("{:?}", place.get());
    let doc = crate::effects::resource_for(about, move || {
        let (p, file) = place.get();
        let asked = shown_rev.get();
        async move {
            let f = file?;
            // Its images are known before it is drawn: they keep their places free, so that
            // a heading scrolled to stays where it is while they load; so are the models of the
            // items it lists.
            if let Some(v) = s.doc_cached(&p, &f) {
                s.defs_for(items_of(&v)).await;
                Images::of_document(&p, &v).answered().await;
                return Some(Ok(v));
            }
            let r = api::op(&p, "doc", json!({"file": f, "item_text": true})).await;
            if let Ok((v, _)) = &r {
                s.defs_for(items_of(v)).await;
                Images::of_document(&p, v).answered().await;
            }
            // Kept unless a change came meanwhile (it is read again for that). One the
            // read missed, followed before its answer came, is read again too.
            if let Ok((v, rev)) = &r
                && version.get_untracked() == asked
            {
                if *rev >= s.rev.get_untracked() {
                    s.doc_keep(&p, &f, v.clone(), *rev);
                } else {
                    s.doc_versions
                        .update(|d| *d.entry(crate::state::doc_key(&p, &f)).or_default() += 1);
                }
            }
            Some(r.map(|(v, _)| v))
        }
    });
    // Scroll to the focused item once the document is shown, when the file or the focused
    // item changes; never for the same document read again (a change on disk or by an
    // agent): the view stays where the reader is. The first document shown after the
    // page opened at a line (`#l12`) goes to that line instead.
    let scrolled: StoredValue<Option<DocPlace>> = StoredValue::new(None);
    crate::effects::effect(move || {
        let shown = doc.get();
        // By its id, as the document marks it focused: known once the items are read, and
        // nothing is scrolled to before.
        let named = s.route.with(|r| r.item.clone());
        let (item, unread) = s.index.with(|x| {
            let id = named.as_ref().and_then(|i| x.find(i).map(|r| r.id.clone()));
            (id, x.rows.is_empty())
        });
        let Some(Some(Ok(v))) = shown else {
            return;
        };
        if named.is_some() && item.is_none() && unread {
            return;
        }
        let now = DocPlace {
            project: place.get_untracked().0,
            file: v["file"].as_str().unwrap_or("").to_string(),
            // One the items read do not hold (another project's): by its name.
            item: item.or(named),
        };
        if !should_scroll(scrolled.get_value().as_ref(), &now) {
            return;
        }
        let file = now.file.clone();
        scrolled.set_value(Some(now));
        // Taken only once its own file is drawn, not the one shown while it loads.
        let anchor = ANCHOR.with(|x| {
            let mut x = x.borrow_mut();
            let mine = x.as_ref().is_some_and(|(f, _)| *f == file);
            if mine { x.take().map(|(_, a)| a) } else { None }
        });
        if let Some(a) = anchor {
            after_draw(move || match line_of_hash(&a) {
                Some(line) => scroll_near(line),
                None => scroll_to_anchor(&a, &v),
            });
            return;
        }
        if hash_pending() {
            let outline = Rc::new(doc_outline(&v));
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                scroll_to_hash(outline, items_only);
            });
            if let Some(w) = web_sys::window() {
                use wasm_bindgen::JsCast;
                let _ = w.request_animation_frame(cb.unchecked_ref());
            }
            return;
        }
        crate::shell::scroll_to_focus();
    });
    view! {
        <div class="document">
            {crate::itemize::unfinished()}
            {part(move || match doc.get() {
                None => view! { <p class="muted pad">{crate::shell::loading("Loading…")}</p> }.into_any(),
                Some(None) => crate::itemize::or_page(move || {
                    let files: Vec<String> = s.index.with(|i| i.files());
                    view! {
                        <div class="pad">
                            <h2>"Documents"</h2>
                            {crate::itemize::start()}
                            <ul class="files">{files.into_iter().map(|f| {
                                let f2 = f.clone();
                                let mut r = s.route.get_untracked();
                                r.file = Some(f2);
                                let href = r.url();
                                view! { <li><a href=href on:click=move |ev| {
                                    if ev.ctrl_key() || ev.meta_key() || ev.shift_key() { return; }
                                    ev.prevent_default();
                                    s.go(r.clone());
                                }>{icon(Icon::File)}<span>{f}</span></a></li> }
                            }).collect_view()}</ul>
                        </div>
                    }.into_any()
                }),
                Some(Some(Err(e))) => view! { <p class="pad error-text">{crate::shell::said(&e.message)}</p> }.into_any(),
                Some(Some(Ok(v))) => {
                    let t0 = api::perf::now();
                    // Built untracked: only a document read again, or the project becoming
                    // writable or its model coming, builds it again. Its parts read what
                    // they show in their own closures; a signal read here, such as the
                    // project's revision behind `writable`, would take an open editor away
                    // on every change.
                    modelled.track();
                    let may = May { write: can_write.get(), new: can_new.get(), declared: doc_declared.get() };
                    let body = untrack(|| doc_body(v, items_only, ed, version, shown_rev, may));
                    api::perf::painted("document built and drawn", t0);
                    body
                }
            })}
        </div>
    }
    .into_any()
}

/// The items of a document as `doc` gives it (`Null` for the text between them).
fn items_of(v: &Value) -> impl Iterator<Item = &Value> {
    (v["parts"].as_array().into_iter().flatten()).map(|p| &p["item"])
}

/// An item's values where the document's layout places them (`doc`'s `placed`), each with
/// its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Laid {
    /// The item's type, for its names and values as its project's model shows them (ADR 0037,
    /// 0070).
    pub ty: TypeOf,
    pub left: Vec<(String, Value)>,
    pub right: Vec<(String, Value)>,
    /// With the kind of a value of several lines (`text`, `markdown`): a block.
    pub before: Vec<(String, Value, Option<String>)>,
    pub after: Vec<(String, Value, Option<String>)>,
}

impl From<&Value> for Laid {
    fn from(v: &Value) -> Self {
        let place = |p: &str| -> Vec<(String, Value)> {
            v[p].as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            (
                                x["name"].as_str().unwrap_or("").to_string(),
                                x["value"].clone(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let blocks = |p: &str| -> Vec<(String, Value, Option<String>)> {
            (v[p].as_array().into_iter().flatten())
                .map(|x| {
                    (
                        x["name"].as_str().unwrap_or("").to_string(),
                        x["value"].clone(),
                        x["kind"].as_str().map(str::to_string),
                    )
                })
                .collect()
        };
        Laid {
            ty: TypeOf::default(),
            left: place("left"),
            right: place("right"),
            before: blocks("before"),
            after: blocks("after"),
        }
    }
}

impl Laid {
    /// With the item's type.
    pub fn typed(mut self, ty: &TypeOf) -> Laid {
        self.ty = ty.clone();
        self
    }

    /// The left margin's values, as the model shows them.
    pub fn left_text(&self) -> String {
        (self.left.iter())
            .map(|(n, v)| crate::words::value_text(&self.ty, n, v))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

thread_local! {
    /// The file a followed link opens and the heading it names, scrolled to once that
    /// file is drawn.
    static ANCHOR: std::cell::RefCell<Option<(String, String)>> =
        const { std::cell::RefCell::new(None) };
}

/// Document at `line` of `file` of this project.
pub fn open_at_line(file: String, line: usize) {
    let s = store();
    ANCHOR.with(|x| *x.borrow_mut() = Some((file.clone(), format!("#l{line}"))));
    s.go(crate::state::Route {
        persp: crate::state::Persp::Document,
        file: Some(file),
        item: None,
        ..s.route.get_untracked()
    });
}

/// Follow a link of the prose to `file` of this project, at the heading `anchor` names
/// (none when empty): the same document scrolls there now.
pub fn follow_doc_link(file: String, anchor: String) {
    let s = store();
    if s.route.with_untracked(|r| r.file.as_deref() == Some(&file)) {
        let project = s.route.with_untracked(|r| r.project.clone());
        let v = s.doc_cached(&project, &file).unwrap_or_default();
        scroll_to_anchor(&anchor, &v);
        return;
    }
    let to = Some((file.clone(), anchor)).filter(|(_, a)| !a.is_empty());
    ANCHOR.with(|x| *x.borrow_mut() = to);
    s.open_file(file);
}

/// Show `line` of the document `file` of this project.
pub fn open_at(file: String, line: usize) {
    let s = store();
    let here = |r: &crate::state::Route| {
        r.persp == Persp::Document && r.file.as_deref() == Some(file.as_str())
    };
    if s.route.with_untracked(here) {
        return scroll_near(line);
    }
    // No heading's anchor has a `#`.
    ANCHOR.set(Some((file.clone(), format!("#l{line}"))));
    s.open_file(file);
}

/// Scroll to what is drawn of `line`: the heading, item or text that starts there or last
/// before it.
fn scroll_near(line: usize) {
    use wasm_bindgen::JsCast;
    let list = (web_sys::window().and_then(|w| w.document()))
        .and_then(|d| d.query_selector_all(".doc [id^=l]").ok());
    let Some(list) = list else { return };
    let e = (0..list.length())
        .filter_map(|k| list.item(k)?.dyn_into::<web_sys::Element>().ok())
        .filter_map(|e| Some((line_of_hash(&format!("#{}", e.id()))?, e)))
        .filter(|(l, _)| *l <= line)
        .max_by_key(|(l, _)| *l);
    if let Some((_, e)) = e {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Start);
        e.scroll_into_view_with_scroll_into_view_options(&o);
    }
}

/// Run `f` after the next draw.
fn after_draw(f: impl FnOnce() + 'static) {
    let cb = wasm_bindgen::closure::Closure::once_into_js(f);
    if let Some(w) = web_sys::window() {
        use wasm_bindgen::JsCast;
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}

/// A drawn heading's words as they are written: a formula's source, no footnote's number.
fn heading_text(h: &web_sys::Element) -> String {
    use wasm_bindgen::JsCast;
    let Ok(h) = h.clone_node_with_deep(true) else {
        return String::new();
    };
    if let Some(e) = h.dyn_ref::<web_sys::Element>() {
        while let Ok(Some(x)) = e.query_selector("math, sup.fn") {
            x.remove();
        }
    }
    h.text_content().unwrap_or_default()
}

/// The heading of document `v` at which an anchor stands that its text writes itself, such as
/// `<a id="x">`: the one on its line or just below, else the last one above.
pub(super) fn heading_at_anchor(v: &Value, anchor: &str) -> Option<OutlineEntry> {
    let mut text = String::new();
    let mut lines = 1;
    for p in v["parts"].as_array()? {
        let (Some(line), Some(t)) = (p["line"].as_u64(), p["text"].as_str()) else {
            continue;
        };
        while lines < line as usize {
            text.push('\n');
            lines += 1;
        }
        text.push_str(t);
        text.push('\n');
        lines += t.matches('\n').count() + 1;
    }
    let line = tyr_core::markdown::heading_for_anchor(&text, anchor)? + 1;
    let mut heads = doc_outline(v);
    let next = heads
        .iter()
        .position(|h| (line..=line + 2).contains(&h.line));
    let at = next.or_else(|| heads.iter().rposition(|h| h.line < line))?;
    Some(heads.swap_remove(at))
}

/// Scroll the document `v` to its heading whose anchor is `anchor` (as code hosts make
/// them, or as the text writes it), when it has one.
fn scroll_to_anchor(anchor: &str, v: &Value) {
    let hs = (web_sys::window().and_then(|w| w.document()))
        .and_then(|d| d.query_selector_all(".doc .md-h").ok());
    let Some(hs) = hs else { return };
    use wasm_bindgen::JsCast;
    let hs: Vec<web_sys::Element> = (0..hs.length())
        .filter_map(|k| hs.item(k)?.dyn_into::<web_sys::Element>().ok())
        .collect();
    // The headings in order as one text, so that a repeated one is numbered as in the file.
    let text: String = (hs.iter())
        .map(|h| format!("# {}\n", heading_text(h).replace('\n', " ")))
        .collect();
    let drawn = tyr_core::markdown::heading_for_anchor(&text, anchor)
        .and_then(|k| hs.get(k).cloned())
        .or_else(|| {
            let d = web_sys::window()?.document()?;
            heading_element(&d, &heading_at_anchor(v, anchor)?)
        });
    if let Some(h) = drawn {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Start);
        h.scroll_into_view_with_scroll_into_view_options(&o);
    }
}

/// A prose part for reading: its front matter as written, the rest rendered.
fn prose_read(t: &str) -> String {
    let from = Source::of_document();
    let read = |t: &str| markdown_read(t, false, Read::Prose, from.as_ref());
    match crate::md::front_matter(t) {
        Some((front, rest)) => front + &read(rest),
        None => read(t),
    }
}

/// A value at an item's right edge: a status as its pill, a web link as its title, anything
/// else as text; a fixed value as the model shows it (ADR 0037).
fn laid_value(ty: &TypeOf, name: &str, v: &Value) -> AnyView {
    match v.as_str() {
        Some(st) if crate::state::is_status(name) => crate::words::status_pill(ty, st),
        _ => {
            let title = crate::words::name_text(ty, name);
            view! { <span class="laid-value" title=title>{crate::words::value_view(ty, name, v)}</span> }.into_any()
        }
    }
}

/// A line of values by name before or after an item's text: `asil D · latency_ms 10`;
/// values of several lines below it, as blocks ([`field_blocks`]). `place` is its class:
/// `before` or `after`; `own` the item, for the blocks' Edit; `from` its file.
pub(crate) fn laid_line(
    values: &[(String, Value, Option<String>)],
    ty: &TypeOf,
    place: &'static str,
    own: Option<&OwnId>,
    from: Option<&Source>,
) -> Option<AnyView> {
    let (blocks, line): (Vec<_>, Vec<_>) =
        values.iter().cloned().partition(|(_, _, k)| k.is_some());
    (!values.is_empty()).then(|| {
        view! {
            {(!line.is_empty()).then(|| view! {
                <div class=format!("laid-line {place}")>
                    {line.iter().map(|(n, v, _)| view! {
                        <span class="laid-pair"><span class="laid-name">{crate::words::name_view(ty, n)}</span>" "{crate::words::value_view(ty, n, v)}</span>
                    }).collect_view()}
                </div>
            })}
            {(!blocks.is_empty()).then(|| view! {
                <div class=format!("laid-blocks {place}")>{field_blocks(&blocks, ty, own, from)}</div>
            })}
        }
        .into_any()
    })
}

/// An item's body in a document (and in Search): the values placed at its right edge, its
/// text and the line of values after it.
pub(crate) fn laid_body(
    html: String,
    laid: &Laid,
    obsolete: bool,
    own: Option<&OwnId>,
    from: Option<&Source>,
) -> AnyView {
    let right = (!laid.right.is_empty() || obsolete).then(|| {
        view! {
            <div class="laid-right">
                {laid.right.iter().map(|(n, v)| laid_value(&laid.ty, n, v)).collect_view()}
                {obsolete.then(|| view! { <span class="laid-value">"obsolete"</span> })}
            </div>
        }
    });
    view! {
        <div class="doc-item-body">
            {right}
            {if html.trim().is_empty() {
                view! { <p class="muted">"(no text)"</p> }.into_any()
            } else {
                view! { <div class="md" data-text-of=OwnId::or_empty(own).to_string() inner_html=html></div> }.into_any()
            }}
            {laid_line(&laid.after, &laid.ty, "after", own, from)}
        </div>
    }
    .into_any()
}

/// The document `file`, read as `v`, as the item its field form sets.
fn doc_about(v: &Value, file: &str) -> Value {
    json!({"id": file, "type": crate::edit::DOC_TYPE, "fields": v["fields"]})
}

/// The document's own id, layout and fields, below its bar: the fields editable as an
/// item's when the model declares fields for documents. Nothing when it has none of them.
/// The document's id, layout and fields; `declared`: the model declares fields for
/// documents.
fn doc_fields(v: &Value, file: &str, declared: bool, about: RwSignal<Value>) -> AnyView {
    let id = v["id"].as_str().map(str::to_string);
    let layout = v["layout"].as_str().map(str::to_string);
    // Fields the model does not declare are reported by check, not shown here.
    if !declared && id.is_none() && layout.is_none() {
        return ().into_any();
    }
    about.set(doc_about(v, file));
    view! {
        <div class="doc-about">
            {(id.is_some() || layout.is_some()).then(|| view! {
                <dl class="fields">
                    {id.map(|i| view! { <dt>"id"</dt><dd><code>{i}</code></dd> })}
                    {layout.map(|l| view! { <dt>"tyr-layout"</dt><dd>{l}</dd> })}
                </dl>
            })}
            {declared.then(|| crate::edit::fields_editor(about.into(), Signal::stored(false), false))}
        </div>
    }
    .into_any()
}

/// What is open in the Document perspective; it outlives a redraw of the document.
#[derive(Clone, Copy)]
struct DocEdit {
    /// The prose part being edited, by its line.
    editing: RwSignal<Option<u64>>,
    /// That edit: where it started, and its draft.
    prose: StoredValue<Option<crate::build::ProseEdit>>,
    /// The builder is open.
    referring: RwSignal<bool>,
    /// What is typed in the prose editor.
    draft: RwSignal<String>,
    /// The document's own fields, as its form follows them while it is open.
    about: RwSignal<Value>,
}

/// Whether the form of the fields of the document shown is open.
fn doc_form_open() -> bool {
    let file = store().route.with(|r| r.file.clone());
    file.is_some_and(|f| crate::edit::form_open(&Of::Fields(f)))
}

impl DocEdit {
    fn busy(&self) -> bool {
        self.editing.with(Option::is_some)
            || self.referring.get()
            || crate::itemize::open()
            || crate::chapters::is_open()
            || doc_form_open()
            || store().text_edit.with(Option::is_some)
            || store().field_edit.with(Option::is_some)
    }
}

/// The parts of a document's text that are edited in it.
fn prose_parts(parts: &[Value]) -> Vec<Prose> {
    (parts.iter())
        .filter(|p| !is_note(p))
        .filter_map(|p| {
            Some(Prose {
                line: p["line"].as_u64()?,
                hash: p["hash"].as_str().map(str::to_string),
                text: p["text"].as_str()?.to_string(),
            })
        })
        .collect()
}

/// The drafts of the text of `file`: each one's name and place, what it started from, what was
/// typed.
fn prose_kept(project: &str, file: &str) -> Vec<(crate::build::ProseDraft, Prose, String)> {
    let all = crate::drafts::all(project, crate::drafts::PROSE);
    (all.into_iter())
        .filter_map(|l| {
            let (name, of) = l.key.split_once('/')?;
            let base = serde_json::from_str(&l.draft.base).ok();
            let base = base.filter(|_| of == file)?;
            Some(((name.to_string(), l.place), base, l.draft.text))
        })
        .collect()
}

thread_local! {
    /// The draft of a document's text to go on with once that is drawn: its place, the file.
    static GO_ON: ArcRwSignal<Option<(String, String)>> = ArcRwSignal::new(None);
}

/// Continue of the text typed for `file` and not saved, the draft at `place`.
pub fn go_on_prose(place: &str, file: &str) {
    let s = store();
    GO_ON.with(|g| g.set(Some((place.to_string(), file.to_string()))));
    s.go(crate::state::Route {
        persp: Persp::Document,
        item: None,
        file: Some(file.to_string()),
        q: None,
        view: None,
        sort: None,
        ..s.route.get_untracked()
    });
}

/// Said of a draft whose text is no longer in the document: it is there to be copied.
fn lost_text(place: String) -> AnyView {
    let at = place.clone();
    let sure = RwSignal::new(false);
    view! {
        <p class="notice left-form" role="status">"What you typed for this document is kept, but the text it was to change is gone."
            <button class="sm" on:click=move |_| if let Some(d) = crate::drafts::at(&at) { crate::shell::copy(&d.text, "the text") }>"Copy it"</button>
            <button class="sm" on:click=move |_| match sure.get_untracked() {
                true => { crate::drafts::discard(&place); crate::itemize::to_next_line(); }
                false => sure.set(true),
            }>{part(move || if sure.get() { "Really drop it" } else { "Drop it" })}</button>
        </p>
    }
    .into_any()
}

/// The document shown and the item focused in it, by id (`None` until the items are
/// read): the view is scrolled to the item when this changes, not when the document is
/// read again.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DocPlace {
    pub project: String,
    pub file: String,
    pub item: Option<String>,
}

/// Whether Document scrolls to the focused item: another file or item than the one
/// scrolled to last (`was`), never the same one read again.
pub(crate) fn should_scroll(was: Option<&DocPlace>, now: &DocPlace) -> bool {
    was != Some(now)
}

/// Where the selected item is, seen from the document's reading band (below its bar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    /// Not in this document, or nothing selected.
    Absent,
    InView,
    Above,
    Below,
}

/// Where an item drawn from `top` to `bottom` is, for a reading band from `band.0` to
/// `band.1` (window coordinates): in view while a line of it (24 px, or all of a shorter
/// one) shows there.
pub(crate) fn spot_of(item: Option<(f64, f64)>, band: (f64, f64)) -> Spot {
    let Some((top, bottom)) = item else {
        return Spot::Absent;
    };
    let shown = bottom.min(band.1) - top.max(band.0);
    if shown >= 24f64.min(bottom - top) && shown > 0.0 {
        Spot::InView
    } else if top < band.0 {
        Spot::Above
    } else {
        Spot::Below
    }
}

/// How far to scroll for an item drawn from `top` to `bottom` to stand a third down the
/// reading band `band`, with what is above it in view; one taller than two thirds of the
/// band, its top 12 px below the bar.
pub(crate) fn landing(item: (f64, f64), band: (f64, f64)) -> f64 {
    let (top, bottom) = item;
    let room = band.1 - band.0;
    let to = if bottom - top <= room * 2.0 / 3.0 {
        band.0 + room / 3.0
    } else {
        band.0 + 12.0
    };
    top - to
}

/// The selected item drawn in the document shown, at its first place.
fn focused_in_doc(d: &web_sys::Document) -> Vec<web_sys::Element> {
    use wasm_bindgen::JsCast;
    let Ok(list) = d.query_selector_all(".doc .doc-item.focused") else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| {
            list.item(i)
                .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
        })
        .collect()
}

/// Where the selected item is now ([`spot_of`]); in view if any place of it is.
fn spot_now() -> Spot {
    let Some(d) = web_sys::window().and_then(|w| w.document()) else {
        return Spot::Absent;
    };
    let band = reading_band(&d);
    let spots: Vec<Spot> = (focused_in_doc(&d).iter())
        .map(|e| {
            let r = e.get_bounding_client_rect();
            spot_of(Some((r.top(), r.bottom())), band)
        })
        .collect();
    if spots.contains(&Spot::InView) {
        Spot::InView
    } else {
        spots.first().copied().unwrap_or(Spot::Absent)
    }
}

/// `L`, the document bar's button: scroll the selected item into view, a third down
/// ([`landing`]), leaving the selection and the address as they are. Whether the item is
/// in the document shown.
pub fn show_selected() -> bool {
    let Some(w) = web_sys::window() else {
        return false;
    };
    let Some(d) = w.document() else {
        return false;
    };
    let Some(el) = focused_in_doc(&d).into_iter().next() else {
        return false;
    };
    let r = el.get_bounding_client_rect();
    // `#main` scrolls; under 760 px the page does, and the bar may be lower than where it
    // sticks (at the window's top) until the page has scrolled to it: the band is measured
    // from where it will stand.
    let main = d.get_element_by_id("main");
    let window_h = (w.inner_height().ok().and_then(|h| h.as_f64())).unwrap_or(0.0);
    let bar_h = (d.query_selector(".doc-bar").ok().flatten())
        .map_or(0.0, |b| b.get_bounding_client_rect().height());
    let band = match &main {
        Some(m) if m.scroll_height() > m.client_height() + 1 => {
            let mr = m.get_bounding_client_rect();
            (mr.top() + bar_h, mr.bottom().min(window_h))
        }
        _ => (bar_h, window_h),
    };
    let by = landing((r.top(), r.bottom()), band).round();
    let before = main.as_ref().map_or(0, web_sys::Element::scroll_top);
    if let Some(m) = &main {
        m.set_scroll_top(before + by as i32);
    }
    if main.as_ref().map_or(0, web_sys::Element::scroll_top) == before {
        w.scroll_by_with_x_and_y(0.0, by);
    }
    true
}

/// A heading of the Document outline (levels 1–3), as `tyr_core::markdown::headings`
/// reads the document's prose: underlined headings too, never a line in a code block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutlineEntry {
    pub level: usize,
    /// As written.
    pub text: String,
    /// Its line in the file.
    pub line: usize,
    /// The line of the prose part it stands in (the part's element is `l{part}`)…
    pub part: usize,
    /// …and its place among that part's headings, of any level (`.md-h` as drawn).
    pub nth: usize,
    /// The line of the first part after it that Items only leaves shown (an item or a
    /// table): where it goes while prose is hidden.
    pub after: Option<usize>,
}

/// The outline of `doc`'s parts: the headings of its prose, levels 1–3. None for a file
/// of code: its prose is code.
pub(crate) fn outline_of(parts: &[Value], markdown: bool) -> Vec<OutlineEntry> {
    if !markdown {
        return Vec::new();
    }
    let line_of = |p: &Value| p["line"].as_u64().unwrap_or(0) as usize;
    let mut out = Vec::new();
    for p in parts {
        let Some(t) = p["text"].as_str() else {
            continue;
        };
        let part = line_of(p);
        for (nth, (k, level, text)) in tyr_core::markdown::headings(t).into_iter().enumerate() {
            if level > 3 {
                continue;
            }
            let line = part + k;
            let after = (parts.iter())
                .find(|q| q.get("text").is_none() && line_of(q) > line)
                .map(line_of);
            out.push(OutlineEntry {
                level,
                text,
                line,
                part,
                nth,
                after,
            });
        }
    }
    out
}

/// The outline of document `v` as `doc` gives it.
fn doc_outline(v: &Value) -> Vec<OutlineEntry> {
    let file = v["file"].as_str().unwrap_or("");
    let parts = v["parts"].as_array().map_or(&[][..], Vec::as_slice);
    outline_of(parts, file.ends_with(".md") || file.ends_with(".markdown"))
}

/// Whether a heading drawn as `rendered` (its text content) is the one written as
/// `written`: their letters and digits alike, the written one's Markdown (emphasis, code,
/// a link's address after its label) left aside.
pub(crate) fn heading_matches(rendered: &str, written: &str) -> bool {
    let alnum = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).collect() };
    let r = alnum(rendered);
    !r.is_empty() && alnum(written).starts_with(&r)
}

/// The element of outline heading `e` in the document drawn: its part's `nth` heading,
/// else the part's heading with its text, else the part.
fn heading_element(d: &web_sys::Document, e: &OutlineEntry) -> Option<web_sys::Element> {
    use wasm_bindgen::JsCast;
    let part = d.get_element_by_id(&format!("l{}", e.part))?;
    let md = if part.class_list().contains("md") {
        Some(part.clone())
    } else {
        part.query_selector(":scope > .md").ok().flatten()
    };
    let Some(hs) = md.and_then(|m| m.query_selector_all(":scope > .md-h").ok()) else {
        return Some(part);
    };
    let get = |i: u32| {
        hs.item(i)
            .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
    };
    let text = heading_text;
    let nth = get(e.nth as u32);
    (nth.clone().filter(|h| heading_matches(&text(h), &e.text)))
        .or_else(|| {
            (0..hs.length())
                .filter_map(get)
                .find(|h| heading_matches(&text(h), &e.text))
        })
        .or(nth)
        .or(Some(part))
}

/// Where outline heading `e` goes: its heading, or with Items only the first part shown
/// after it.
fn heading_target(
    d: &web_sys::Document,
    e: &OutlineEntry,
    items_only: bool,
) -> Option<web_sys::Element> {
    if items_only {
        e.after.and_then(|l| d.get_element_by_id(&format!("l{l}")))
    } else {
        heading_element(d, e)
    }
}

/// The band of the window the document is read in: from the document bar's bottom edge
/// to the bottom of the window (or of `#main`, when it ends higher).
fn reading_band(d: &web_sys::Document) -> (f64, f64) {
    let top = (d.query_selector(".doc-bar").ok().flatten())
        .map_or(0.0, |b| b.get_bounding_client_rect().bottom());
    let window = web_sys::window()
        .and_then(|w| w.inner_height().ok())
        .and_then(|h| h.as_f64())
        .unwrap_or(0.0);
    let main =
        (d.get_element_by_id("main")).map_or(window, |m| m.get_bounding_client_rect().bottom());
    (top, window.min(main))
}

/// Whether element `el` shows in the reading band.
fn in_band(d: &web_sys::Document, el: &web_sys::Element) -> bool {
    let (top, bottom) = reading_band(d);
    let r = el.get_bounding_client_rect();
    r.bottom() > top && r.top() < bottom
}

thread_local! {
    /// The listener [`on_doc_scroll`] added last, with its number.
    static DOC_SCROLL: RefCell<Option<(u64, js_sys::Function)>> = const { RefCell::new(None) };
    static DOC_SCROLL_N: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run `f` once a frame while anything scrolls (the document in `#main`, or the page
/// under 760 px) or the window's size changes, until its owner is gone. One at a time:
/// the document drawn again takes the place of the one before.
fn on_doc_scroll(f: impl Fn() + 'static) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else {
        return;
    };
    let pending = Rc::new(std::cell::Cell::new(false));
    let f = Rc::new(f);
    let cb: js_sys::Function = Closure::<dyn FnMut()>::new(move || {
        if pending.replace(true) {
            return;
        }
        let (p, f) = (pending.clone(), f.clone());
        let frame = Closure::once_into_js(move || {
            p.set(false);
            f();
        });
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(frame.unchecked_ref());
        }
    })
    .into_js_value()
    .unchecked_into();
    let _ = w.add_event_listener_with_callback_and_bool("scroll", &cb, true);
    let _ = w.add_event_listener_with_callback("resize", &cb);
    let remove = |cb: &js_sys::Function| {
        if let Some(w) = web_sys::window() {
            let _ = w.remove_event_listener_with_callback_and_bool("scroll", cb, true);
            let _ = w.remove_event_listener_with_callback("resize", cb);
        }
    };
    let n = DOC_SCROLL_N.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    if let Some((_, old)) = DOC_SCROLL.with(|d| d.borrow_mut().replace((n, cb))) {
        remove(&old);
    }
    on_cleanup(move || {
        let mine = DOC_SCROLL.with(|d| {
            let mut d = d.borrow_mut();
            if d.as_ref().is_some_and(|(m, _)| *m == n) {
                d.take()
            } else {
                None
            }
        });
        if let Some((_, cb)) = mine {
            remove(&cb);
        }
    });
}

/// Scroll the document to outline heading `e`: the heading at the top, below the document
/// bar (its `scroll-margin-top`); with Items only, the first part shown after it. The
/// selection and the address stay. Whether there was a place to go to.
fn scroll_to_heading(e: &OutlineEntry, items_only: bool) -> bool {
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| heading_target(&d, e, items_only))
    else {
        return false;
    };
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    el.scroll_into_view_with_scroll_into_view_options(&o);
    true
}

/// The line an address's fragment names (`#l12`), if any.
pub(crate) fn line_of_hash(hash: &str) -> Option<usize> {
    hash.strip_prefix("#l")?.parse().ok()
}

thread_local! {
    /// The address's `#lN` was scrolled to (once, when the page opened on it).
    static HASH_DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The address names a line (`#l12`) not scrolled to yet.
fn hash_pending() -> bool {
    !HASH_DONE.with(std::cell::Cell::get)
        && web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .and_then(|h| line_of_hash(&h))
            .is_some()
}

/// Scroll to line `line` (an outline heading's, else the part starting there); whether
/// it is in the document.
fn scroll_to_line(outline: &[OutlineEntry], line: usize, items_only: bool) -> bool {
    if let Some(e) = outline.iter().find(|e| e.line == line) {
        return scroll_to_heading(e, items_only);
    }
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(&format!("l{line}")))
    else {
        return false;
    };
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    el.scroll_into_view_with_scroll_into_view_options(&o);
    true
}

/// Where the reader is: `#main`'s scroll and the page's (under 760 px the page scrolls).
fn scrolled_to() -> (i32, i32) {
    let w = web_sys::window();
    let main = (w.as_ref().and_then(|w| w.document()))
        .and_then(|d| d.get_element_by_id("main"))
        .map_or(0, |m| m.scroll_top());
    let page = (w.as_ref().and_then(|w| w.scroll_y().ok())).unwrap_or(0.0) as i32;
    (main, page)
}

/// Scroll to the line the address names (`#l12`, a copied outline link), the first time
/// a document is shown after the page opened. What is drawn above it may still grow as
/// the project's model and items come in (moving it down without a scroll), so it is
/// scrolled to again for two seconds, until the reader scrolls.
fn scroll_to_hash(outline: Rc<Vec<OutlineEntry>>, items_only: RwSignal<bool>) {
    if HASH_DONE.with(|h| h.replace(true)) {
        return;
    }
    let Some(line) = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .and_then(|h| line_of_hash(&h))
    else {
        return;
    };
    fn again(
        outline: Rc<Vec<OutlineEntry>>,
        items_only: RwSignal<bool>,
        line: usize,
        round: u32,
        was: Option<(i32, i32)>,
    ) {
        if was.is_some_and(|w| w != scrolled_to()) {
            return;
        }
        let only = items_only.try_get_untracked().unwrap_or(false);
        if !scroll_to_line(&outline, line, only) || round >= 8 {
            return;
        }
        let at = scrolled_to();
        set_timeout(
            move || again(outline, items_only, line, round + 1, Some(at)),
            std::time::Duration::from_millis(250),
        );
    }
    again(outline, items_only, line, 0, None);
}

/// What may be done in the document shown.
#[derive(Clone, Copy)]
struct May {
    /// The project is writable.
    write: bool,
    /// Some item type may be in the file.
    new: bool,
    /// The model declares fields for documents.
    declared: bool,
}

fn doc_body(
    v: Value,
    items_only: RwSignal<bool>,
    ed: DocEdit,
    version: Memo<u64>,
    shown_rev: Memo<u64>,
    may: May,
) -> AnyView {
    let s = store();
    let May {
        write: can_write,
        new: can_new,
        declared,
    } = may;
    let file = v["file"].as_str().unwrap_or("").to_string();
    let parts = v["parts"].as_array().cloned().unwrap_or_default();
    let outline = doc_outline(&v);
    let focus = move || {
        s.route
            .with(|r| r.item.clone())
            .and_then(|i| s.index.with(|x| x.find(&i).map(|r| r.id.clone())))
    };
    let code_file = !file.ends_with(".md") && !file.ends_with(".markdown");
    let editable = !code_file && can_write;
    let DocEdit {
        editing,
        prose,
        referring,
        draft,
        about,
    } = ed;
    let file2 = file.clone();
    // The texts typed for this document and not saved, at the parts they belong to.
    let (texts, of_file) = (prose_parts(&parts), file.clone());
    let unsaved = crate::effects::memo(move || match editable {
        true => {
            crate::drafts::follow();
            crate::build::prose_drafts(&texts, prose_kept(&s.project(), &of_file))
        }
        false => Vec::new(),
    });
    let shown = file.clone();
    let ref_file = StoredValue::new(file.clone());
    // Of two for one text, the one gone on with.
    let chosen = StoredValue::new(None::<String>);
    crate::effects::effect(move || {
        let Some((place, _)) = GO_ON.with(|g| g.get()).filter(|(_, f)| *f == shown) else {
            return;
        };
        GO_ON.with(|g| g.set(None));
        let at = unsaved.with_untracked(|u| u.iter().find(|((_, p), _)| *p == place).map(|u| u.1));
        // What was typed is the document's text by now, saved from elsewhere.
        if at.is_none() {
            crate::drafts::discard(&place);
            s.toast("This text is in the document already", false);
        }
        // One whose text is gone is named above the document.
        if let Some(Some(line)) = at {
            chosen.set_value(Some(place));
            items_only.set(false);
            request_animation_frame(move || {
                if let Some(b) = crate::keyboard::shown(&format!("#l{line} > .edit-prose")) {
                    b.click();
                }
            });
        }
    });
    let close_prose = Callback::new(move |()| {
        let Some(line) = editing.get_untracked() else {
            return;
        };
        editing.set(None);
        let (button, block) = (format!("#l{line} > .edit-prose"), format!("#l{line}"));
        crate::keyboard::after(&[&button, &block]);
    });
    // The headings a new list or table may end the section of.
    let headings = crate::build::chapters(outline.iter().map(|e| (e.text.as_str(), e.line)));
    let written = written_by_line(&parts);
    let tables: std::collections::HashSet<u64> = (parts.iter())
        .filter(|p| p.get("table").is_some())
        .filter_map(|p| p["line"].as_u64())
        .collect();
    // Its prose, block by block, for choosing text to make items of (ADR 0039).
    crate::itemize::drawing(&file, &parts);
    crate::effects::effect(move || {
        let _ = crate::itemize::choice();
        request_animation_frame(crate::itemize::show_chosen);
    });
    // The outline's heading scrolled to last, `aria-current` until it is out of view.
    let at_heading = RwSignal::new(None::<usize>);
    // Where the selected item is: the bar offers to show it while it is out of view.
    let spot = RwSignal::new(Spot::Absent);
    let measure = move || {
        let now = spot_now();
        if spot.try_get_untracked().is_some_and(|was| was != now) {
            spot.try_set(now);
        }
    };
    crate::effects::effect(move || {
        let _ = focus();
        let _ = items_only.get();
        request_animation_frame(move || {
            measure();
            crate::itemize::settle();
            crate::chapters::settle();
        });
    });
    // Nothing to read in it: said, with a button where an item may go in it.
    let blank = |p: &Value| p["text"].as_str().is_some_and(|t| t.trim().is_empty());
    let empty = parts.iter().all(blank);
    {
        let outline = outline.clone();
        on_doc_scroll(move || {
            measure();
            let Some(Some(line)) = at_heading.try_get_untracked() else {
                return;
            };
            let Some(d) = web_sys::window().and_then(|w| w.document()) else {
                return;
            };
            let items_only = items_only.try_get_untracked().unwrap_or(false);
            let shown = (outline.iter().find(|e| e.line == line))
                .and_then(|e| heading_target(&d, e, items_only))
                .is_some_and(|h| in_band(&d, &h));
            if !shown {
                at_heading.try_set(None);
            }
        });
    }
    view! {
        <div class="doc-wrap">
            <div class="doc-bar">
                <span class="path" title=file.clone()>{icon(Icon::File)}<bdi>{file.clone()}</bdi></span>
                <label class="check"><input type="checkbox" prop:checked=move || items_only.get() on:change=move |ev| items_only.set(event_target_checked(&ev))/>"Items only"</label>
                {part(move || (ed.busy() && version.get() != shown_rev.get()).then(|| view! {
                    <span class="notice" role="status">"Changed meanwhile: shown when you finish"</span>
                }))}
                {can_new.then(|| view! {
                    <button class="sm new-item" title="New item at the end of the document (tyr create TYPE FILE)"
                        on:click=move |_| crate::itemize::open_new(None)>{icon(Icon::Plus)}"New item"</button>
                })}
                {editable.then(|| view! {
                    <span class="doc-more" inner_html=crate::chapters::dots(0, "More for the document")
                        on:click=|_| crate::chapters::press(0)></span>
                    {crate::chapters::menu()}
                })}
                {(editable).then(|| view! {
                    <button class="sm" data-opens=crate::build::refers(&file) on:click=move |_| ref_file.with_value(|f| crate::build::toggle_refer(referring, f)) aria-expanded=move || referring.get().to_string()
                        title="Write a reference, a list kept by a query, or a table into the document (tyr ref FILE)">{icon(Icon::Reference)}"Insert reference…"</button>
                })}
                {part(move || {
                    // Shown only while the selected item is out of view; hidden, it keeps
                    // the bar's layout and is out of the tab order.
                    let sp = spot.get();
                    let away = matches!(sp, Spot::Above | Spot::Below);
                    let name = focus().and_then(|id| s.index.with(|x| x.find(&id).map(Row::name))).unwrap_or_default();
                    let (arrow, side) = if sp == Spot::Above { ("↑", "above") } else { ("↓", "below") };
                    let label = format!("Show the selected item {name}, {side} (L)");
                    view! {
                        <button class="sm ghost to-focus" style:visibility=if away { "visible" } else { "hidden" }
                            title=label.clone() aria-label=label on:click=move |_| { show_selected(); }>
                            {icon(Icon::LocateFixed)}<bdi class="to-focus-name">{name}</bdi><span class="to-focus-dir" aria-hidden="true">{arrow}</span>
                        </button>
                    }
                })}
            </div>
            {part(move || {
                let lost = unsaved.with(|u| u.iter().filter(|(_, at)| at.is_none()).map(|(n, _)| n.clone()).collect::<Vec<_>>());
                lost.into_iter().map(|(_, place)| lost_text(place)).collect_view()
            })}
            {doc_fields(&v, &file, declared, about)}
            {editable.then(crate::itemize::bar)}
            {editable.then(crate::chapters::bar)}
            {part(move || referring.get().then(|| { let (f, own) = (file2.clone(), file2.clone()); view! { <div class="pad">{crate::build::refer_form(f.clone(), format!("Write into {f}"), Signal::stored(None), crate::build::Kind::Reference, headings.clone(), move || crate::build::close_refer(referring, &own))}</div> } }))}
            <div class="doc-grid" style=crate::panes::style(&[Pane::Outline])>
                <nav class="outline" id="outline" aria-label="Outline" class:closed=move || !crate::panes::is_open(Pane::Outline)
                    class:drawer=move || crate::panes::is_drawer(Pane::Outline)>
                    {crate::panes::rail(Pane::Outline)}
                    <div class="outline-head"><span>"Outline"</span>{crate::panes::close_button(Pane::Outline)}</div>
                    // A heading scrolls the document to it and changes nothing else: not
                    // the selection, the address or the history. Its address (`#lN`) is
                    // for a new tab or a copied link, which scrolls there when opened.
                    {outline.into_iter().map(|e| {
                        let (line, after, text) = (e.line, e.after, e.text.clone());
                        let tip = text.clone();
                        let hidden = move || items_only.get() && after.is_none();
                        view! {
                            <a href=format!("#l{line}") class=format!("o{}", e.level)
                                class:dim=hidden
                                title=move || if hidden() { format!("{tip} (hidden by Items only)") } else { tip.clone() }
                                aria-current=move || (at_heading.get() == Some(line)).then_some("location")
                                on:click=move |ev| {
                                    if ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.button() != 0 { return; }
                                    ev.prevent_default();
                                    if scroll_to_heading(&e, items_only.get_untracked()) {
                                        at_heading.set(Some(line));
                                    }
                                }>{text}</a>
                        }
                    }).collect_view()}
                </nav>
                <Splitter pane=Pane::Outline/>
                <div class="doc" on:click=move |ev| { if !crate::itemize::click(&ev) { follow_refs(ev) } }
                    on:mouseup=move |_| { if editable { crate::itemize::selected(); crate::splitting::selected(); } }>
                    {editable.then(crate::chapters::menu)}
                    {empty.then(|| view! {
                        <p class="nothing"><span class="muted">"Nothing here yet."</span>
                            {can_new.then(|| view! {
                                <button class="sm" title="New item in this document (tyr create TYPE FILE)"
                                    on:click=move |_| crate::itemize::open_new(None)>{icon(Icon::Plus)}"New item"</button>
                            })}
                            {editable.then(|| view! {
                                <button class="sm" title="A first heading in this document (tyr doc FILE --add)"
                                    on:click=move |_| crate::chapters::open(crate::chapters::Kind::New, 0, false)>{icon(Icon::Plus)}"New chapter"</button>
                            })}
                        </p>
                        {parts.is_empty().then(|| crate::itemize::slot(0))}
                    })}
                    {parts.into_iter().enumerate().map(|(k, p)| {
                        // Below each part, where a new item's form may stand.
                        let slot = editable.then(|| crate::itemize::slot(k));
                        let drawn = (|| {
                        let line = p["line"].as_u64().unwrap_or(0);
                        if let Some(t) = p["text"].as_str() {
                            if is_note(&p) {
                                // The reason's first line: the next ones point into the query.
                                // Shown with Items only, as in the TUI; no address of its own
                                // where its table has that line's.
                                let why = t.lines().next().unwrap_or("").to_string();
                                let id = (!tables.contains(&line)).then(|| format!("l{line}"));
                                return view! { <div class="prose md" id=id><p class="muted">{why}</p></div> }.into_any();
                            }
                            if !editable {
                                let t = t.to_string();
                                let html = move || if code_file { format!("<pre class=\"code\"><code>{}</code></pre>", crate::md::escape(&t)) } else { prose_read(&t) };
                                return view! { <div class="prose md" id=format!("l{line}") class:hidden=move || items_only.get() inner_html=html></div> }.into_any();
                            }
                            let (f, t, hash) = (file.clone(), t.to_string(), p["hash"].as_str().map(str::to_string));
                            return view! {
                                <div class="prose editable" id=format!("l{line}") class:hidden=move || items_only.get()>
                                    {part(move || if editing.get() == Some(line) {
                                        let part = || Prose { line, hash: hash.clone(), text: t.clone() };
                                        let e = prose.get_value().unwrap_or_else(|| ProseEdit::open(part(), None));
                                        crate::build::prose_editor(f.clone(), e, draft, close_prose)
                                    } else {
                                        let part = crate::itemize::part(k, line, &t, can_new);
                                        let here = Prose { line, hash: hash.clone(), text: t.clone() };
                                        let left = move || unsaved.with(|u| {
                                            let mut here: Vec<_> = u.iter().filter(|(_, at)| *at == Some(line)).map(|(d, _)| d).collect();
                                            crate::sort::by_key(&mut here, |d| chosen.with_value(|c| c.as_ref() != Some(&d.1)));
                                            here.first().map(|d| (*d).clone())
                                        });
                                        view! {
                                            <button class="sm ghost edit-prose" class:unsaved=move || left().is_some() title="Edit this text (tyr doc FILE --replace)"
                                                on:click=move |_| if !crate::itemize::in_the_way() {
                                                    let e = ProseEdit::open(here.clone(), untrack(left));
                                                    draft.set(e.typed.clone());
                                                    prose.set_value(Some(e));
                                                    // Another part's editor open: this one's in its place.
                                                    editing.set(Some(line));
                                                }>{icon(Icon::Pencil)}{crate::effects::part(move || if left().is_some() { "Edit (unsaved)" } else { "Edit" })}</button>
                                            {part}
                                        }.into_any()
                                    })}
                                </div>
                            }.into_any();
                        }
                        if let Some(t) = p.get("table") {
                            // A `<tyr-table>`: its rows as they are now, as the TUI shows them;
                            // a row a reference names can be taken out alone (Unlist).
                            let named = named_rows(t);
                            let remove = editable.then(|| remove_block(file.clone(), line, &p["list_hash"], "table", t["written"].as_u64().unwrap_or(0) as usize));
                            let unlist = (editable && named.iter().any(|(id, _)| !id.is_empty())).then(|| {
                                let rows = named.iter().filter(|(id, _)| !id.is_empty()).map(|(id, name)| view! {
                                    <span class="named-row"><bdi>{name.clone()}</bdi>{remove_entry(file.clone(), line, &p["list_hash"], id.clone(), name.clone())}</span>
                                }).collect_view();
                                view! { <div class="named-rows" title="Rows a reference names: take one out of the table alone">{rows}</div> }
                            });
                            return view! { <div class="doc-table" id=format!("l{line}")>
                                {remove}
                                <div class="md" inner_html=table_html(t)></div>
                                {unlist}
                            </div> }.into_any();
                        }
                        let it = &p["item"];
                        let name = it["item"].as_str().unwrap_or("").to_string();
                        let ty = TypeOf::of_item(it);
                        let obsolete = it["obsolete"].as_bool().unwrap_or(false);
                        let listed = p["listed"].as_bool().unwrap_or(false);
                        // The text with its own heading, at its level, as the TUI shows it.
                        // Its id as `doc` gives it, so that its buttons do not wait for the
                        // index; none for another project's item.
                        let own = OwnId::of_item(it);
                        let id = OwnId::or_empty(own.as_ref()).to_string();
                        let text = it["text"].as_str().unwrap_or("").to_string();
                        let from = Source::of_listed(it);
                        let from2 = from.clone();
                        let read = {
                            let (id, from) = (id.clone(), from.clone());
                            move |t: &str| markdown_read(t, false, Read::item(Some(id.as_str()).filter(|id| !id.is_empty())), from.as_ref())
                        };
                        // The values the document's layout places, as `doc` gives them.
                        // The margin is empty, as in the TUI, when the layout places the id
                        // elsewhere and nothing on the left; the key when `doc` gives none.
                        let laid = Laid::from(&it["placed"]).typed(&ty);
                        let label = if it.get("placed").is_some() {
                            laid.left_text()
                        } else {
                            name.clone()
                        };
                        let tip = format!("{name} · {}", ty.name());
                        // A row of its own above the margin and the text, so that the key
                        // stands beside the item's first line, as in the TUI.
                        let before = laid.before.clone();
                        let id2 = id.clone();
                        let n2 = name.clone();
                        // Its text, or a field, edited in place (ADR 0027): only its own body
                        // is built again when an editor opens or closes.
                        let ed_here = crate::edit::InPlace::new(own.clone(), !listed);
                        let own2 = own.clone();
                        // The text is edited in place, as in Browse (`text_editor`); the
                        // fields and links beside it, in the inspector. An item listed here
                        // (also written elsewhere) is edited where it is written.
                        let writable = can_write && !id.is_empty() && !listed;
                        // A listed item: out of this list (`tyr ref FILE ITEM --remove --line N`), or,
                        // found by its query, the list whole (`--remove --line N`).
                        let unlist = (editable && listed && !id.is_empty()).then(|| {
                            if p["found"].as_bool() == Some(true) {
                                remove_block(file.clone(), line, &p["list_hash"], "list", written.get(&line).copied().unwrap_or(0))
                            } else {
                                remove_entry(file.clone(), line, &p["list_hash"], id.clone(), name.clone())
                            }
                        });
                        let tools = writable.then(|| {
                            let id6 = id.clone();
                            let focused = Signal::derive(move || focus().as_deref() == Some(id6.as_str()));
                            view! {
                                <span class="margin-tools">{ed_here.button(name.clone(), focused)}{ed_here.move_button(name.clone())}</span>
                            }
                        });
                        // Read in its own closure: the items it refers to and the check, which
                        // says which of its queries fail, may come after the document.
                        let body = move || ed_here.editor().unwrap_or_else(|| laid_body(read(&text), &laid, obsolete, own2.as_ref(), from2.as_ref()));
                        // Anywhere on the item selects it; references in its text follow
                        // their target instead (`follow_refs` above).
                        view! {
                            <div class="doc-item" class:focused=move || focus().as_deref() == Some(id2.as_str()) class:listed=listed id=format!("l{line}")
                                class:obsolete=obsolete
                                on:click=move |ev| {
                                    let on_link = ev.target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                                        .is_some_and(|e| e.closest("a, button, [data-item], .doc-item-body.editing").ok().flatten().is_some());
                                    if !on_link && selecting() { crate::shell::focus_in_place(&n2) }
                                }>
                                {laid_line(&before, &ty, "before", own.as_ref(), from.as_ref())}
                                <div class="margin">
                                    <span class="key" title=tip>{label}</span>
                                    {(!id.is_empty()).then(|| marks(&id))}
                                    {tools}
                                    {unlist}
                                </div>
                                {crate::effects::part(body)}
                            </div>
                        }.into_any()
                        })();
                        view! { {drawn} {slot} }
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
    .into_any()
}

/// A button that removes the list or table on `line` of the document `file`, whole (`tyr
/// ref FILE --remove --line N`), after a second click. `hash`: of what is drawn, so that it
/// goes, and no other that is on its line by then.
fn remove_block(
    file: String,
    line: u64,
    hash: &Value,
    what: &'static str,
    written: usize,
) -> AnyView {
    let hash = hash.clone();
    let armed = RwSignal::new(false);
    let confirm = capitalized(&tyr_core::refs::removal(what, written));
    let to = |ev: &web_sys::MouseEvent, sel| {
        crate::keyboard::within(crate::shell::around(ev, ".remove-ref"), sel)
    };
    view! {
        <span class="remove-ref">
            {part(move || if armed.get() {
                let args = json!({"from": file, "remove": true, "line": line, "expected": hash});
                view! {
                    <button class="sm danger" on:click=move |ev| {
                        ev.stop_propagation();
                        let next = block_after(&ev);
                        armed.set(false);
                        crate::edit::write("ref", args.clone(), "Removed", move |_| next());
                    }>{confirm.clone()}</button>
                    <button class="sm" data-no on:click=move |ev| { ev.stop_propagation(); to(&ev, "button"); armed.set(false); }>"Keep"</button>
                }.into_any()
            } else {
                view! {
                    <button class="sm ghost" title=format!("Remove this {what} from the document, its rows with it (tyr ref FILE --remove --line {line})")
                        on:click=move |ev| { ev.stop_propagation(); to(&ev, "[data-no]"); armed.set(true); }>{icon(Icon::Trash)}{format!("Remove {what}…")}</button>
                }.into_any()
            })}
        </span>
    }
    .into_any()
}

/// Gives the keyboard to the block that takes the place of the one `ev` is in, which is to be
/// removed from the document, else to the one before it.
fn block_after(ev: &web_sys::MouseEvent) -> impl Fn() + use<> {
    let block = crate::shell::around(ev, ".doc > *");
    let place = std::iter::successors(block, |b| b.previous_element_sibling()).count();
    let at = |k: usize| format!(".doc > :is(.doc-item, .doc-table, .prose):nth-child({k})");
    let sels = [at(place), at(place.saturating_sub(1))];
    // Off the button at once: drawn again, it can be the next block's, for the same key.
    crate::keyboard::now(&[&sels[0]]);
    move || crate::keyboard::after(&[&sels[0], &sels[1]])
}

/// The words with their first letter in capitals.
pub(crate) fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The rows of a table (as `doc` gives it) that a reference names: each item's id (empty
/// for an item of another project or none) and name.
pub fn named_rows(t: &Value) -> Vec<(String, String)> {
    (t["rows"].as_array().into_iter().flatten())
        .filter(|r| r["named"] == true)
        .map(|r| {
            let it = &r["item"];
            let name = (it["item"].as_str().or(r["text"].as_str())).unwrap_or("");
            (doc_item_id(it), name.to_string())
        })
        .collect()
}

/// For each list's line, how many of its entries a reference names (`listed`, not
/// `found`): the written references removing the list takes along.
pub fn written_by_line(parts: &[Value]) -> std::collections::HashMap<u64, usize> {
    let mut m = std::collections::HashMap::new();
    for p in parts {
        if p["listed"] == true && p["found"] != true && p.get("table").is_none() {
            *m.entry(p["line"].as_u64().unwrap_or(0)).or_insert(0) += 1;
        }
    }
    m
}

/// A button that takes the item `id` out of the document's list on `line` (`tyr ref FILE
/// ITEM --remove --line N`), not out of its other lists or tables; the list goes too when
/// it was its last entry.
fn remove_entry(file: String, line: u64, hash: &Value, id: String, name: String) -> AnyView {
    let hash = hash.clone();
    view! {
        <button class="sm ghost edit-item" title=format!("Take {name} out of this list (tyr ref FILE {name} --remove --line {line})")
            on:click=move |ev| {
                ev.stop_propagation();
                let next = block_after(&ev);
                crate::edit::write("ref", json!({"from": file, "to": [id], "remove": true, "line": line, "expected": hash}), "Removed", move |_| next());
            }>{icon(Icon::X)}"Unlist"</button>
    }
    .into_any()
}

/// Whether a text part of `doc`'s answer is what tyr says of a list or a table there (a
/// query that fails or finds nothing, a reference to none), not prose of the file to edit.
pub(super) fn is_note(part: &Value) -> bool {
    part["listed"] == true && part["text"].is_string()
}

/// The id of an item of `doc`'s answer (`item_text` gives it), or empty for an item of
/// another project: this project's operations do not write it.
pub(super) fn doc_item_id(it: &Value) -> String {
    OwnId::or_empty(OwnId::of_item(it).as_ref()).to_string()
}

/// A document's `<tyr-table>` as HTML, from `doc`'s `table` (its columns, their headings and
/// its rows): a heading per column, a row per item, its key (or else first) cell a link to the
/// item, a broken reference's row marked; a note where no item matches or the columns are not
/// valid, as in the TUI. The headings are the core's, as the table's text writes them
/// (ADR 0071): the model of the project shown does not know another project's names.
pub(super) fn table_html(t: &Value) -> String {
    use crate::md::escape;
    let words = |v: &Value| -> Vec<String> {
        let of = v.as_array().into_iter().flatten();
        of.filter_map(|c| c.as_str().map(str::to_string)).collect()
    };
    let columns = words(&t["columns"]);
    let rows = t["rows"].as_array().cloned().unwrap_or_default();
    let note = |n: &str| format!("<p class=\"muted\">{}</p>", escape(n));
    if columns.is_empty() {
        return note("A table without valid columns (see tyr check)");
    }
    // What its queries ask and find; the note after it says why one fails.
    let of = |k: &str| (t["caption"][k].as_str().unwrap_or_default()).to_string();
    let caption = tyr_core::refs::Caption {
        finds: of("finds"),
        asks: of("asks"),
        more: of("more"),
    };
    let above = match caption.finds.is_empty() {
        true => String::new(),
        false => format!(
            "<div class=\"tyr-block-label\">{}</div>",
            crate::md::caption_html(&caption)
        ),
    };
    if rows.is_empty() {
        return match above.is_empty() && t["fails"] != true {
            true => note("No item matches the table"),
            false => above,
        };
    }
    let link = columns
        .iter()
        .position(|c| *c == "key")
        .or_else(|| columns.iter().position(|c| *c == "id"))
        .unwrap_or(0);
    let mut out = above + "<div class=\"table-wrap\"><table><thead><tr>";
    for h in words(&t["headings"]) {
        out.push_str(&format!("<th>{}</th>", escape(&h)));
    }
    out.push_str("</tr></thead><tbody>");
    for r in &rows {
        let item = r["item"]["item"].as_str();
        match (item, r["text"].as_str()) {
            (None, Some(target)) => out.push_str(&format!(
                "<tr class=\"broken\" title=\"{}\">",
                escape(&format!("A reference to {target}, which does not exist"))
            )),
            _ if r["item"]["obsolete"].as_bool() == Some(true) => {
                out.push_str("<tr class=\"obsolete\">")
            }
            _ => out.push_str("<tr>"),
        }
        let cells = r["cells"].as_array().cloned().unwrap_or_default();
        for k in 0..columns.len() {
            let c = escape(cells.get(k).and_then(Value::as_str).unwrap_or(""));
            match item {
                Some(i) if k == link && r["item"]["project"].is_null() => out.push_str(&format!(
                    "<td><a class=\"ref\" href=\"?item={}\" data-item=\"{}\">{c}</a></td>",
                    escape(&crate::state::encode(i)),
                    escape(i)
                )),
                _ => out.push_str(&format!("<td>{c}</td>")),
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div>");
    out
}
